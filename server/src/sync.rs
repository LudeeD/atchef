use std::time::Duration;

use futures_util::StreamExt;
use serde::Deserialize;
use sqlx::SqlitePool;
use tokio_tungstenite::connect_async;

use crate::{
    db,
    lists::{self, LIST, LIST_ITEM},
    models::recipe::image_ref,
    oauth::discovery,
};

const RECIPE: &str = "eu.atchef.recipe";

#[derive(Deserialize)]
struct JetstreamEvent {
    did: String,
    time_us: i64,
    kind: String,
    commit: Option<JetstreamCommit>,
}

#[derive(Deserialize)]
struct JetstreamCommit {
    operation: String,
    collection: String,
    rkey: String,
    record: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct RecipeRecord {
    name: String,
    content: String,
    portions: Option<u64>,
    time: Option<u64>,
    #[serde(rename = "createdAt")]
    created_at: String,
    description: Option<String>,
    #[serde(rename = "prepTime")]
    prep_time: Option<u64>,
    #[serde(rename = "cookTime")]
    cook_time: Option<u64>,
    image: Option<serde_json::Value>,
    language: Option<String>,
}

#[derive(Deserialize)]
struct ListRecord {
    name: String,
    description: Option<String>,
    #[serde(rename = "createdAt")]
    created_at: String,
}

#[derive(Deserialize)]
struct ListItemRecord {
    list: String,
    recipe: String,
    #[serde(default)]
    position: i64,
    #[serde(rename = "createdAt")]
    created_at: String,
}

pub async fn run(client: reqwest::Client, pool: SqlitePool) {
    loop {
        if let Err(e) = connect_and_consume(&client, &pool).await {
            tracing::error!("jetstream sync error: {e}, reconnecting in 5s...");
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }
}

async fn connect_and_consume(client: &reqwest::Client, pool: &SqlitePool) -> anyhow::Result<()> {
    let cursor = db::get_cursor(pool).await?;
    let mut url = format!(
        "wss://jetstream2.us-east.bsky.network/subscribe?wantedCollections={RECIPE}&wantedCollections={LIST}&wantedCollections={LIST_ITEM}"
    );
    if let Some(cursor) = cursor {
        url.push_str(&format!("&cursor={cursor}"));
    }

    tracing::info!("connecting to jetstream (cursor: {:?})", cursor);
    let (ws_stream, _) = connect_async(&url).await?;
    tracing::info!("connected to jetstream");

    let (_, mut read) = ws_stream.split();
    let mut event_count: u64 = 0;

    while let Some(msg) = read.next().await {
        let msg = msg?;
        let text = match msg {
            tokio_tungstenite::tungstenite::Message::Text(t) => t,
            _ => continue,
        };

        let event: JetstreamEvent = match serde_json::from_str(&text) {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("failed to parse jetstream event: {e}");
                continue;
            }
        };

        if event.kind != "commit" {
            event_count += 1;
            if event_count % 100 == 0 {
                let _ = db::save_cursor(pool, event.time_us).await;
            }
            continue;
        }

        let commit = match event.commit {
            Some(c) => c,
            None => continue,
        };

        let record = format!("{}/{}/{}", event.did, commit.collection, commit.rkey);
        if let Err(e) = apply_commit(client, pool, &event.did, commit).await {
            tracing::warn!("failed to sync {record}: {e}");
        }

        event_count += 1;
        if event_count % 100 == 0 {
            let _ = db::save_cursor(pool, event.time_us).await;
        }
    }

    Ok(())
}

async fn apply_commit(client: &reqwest::Client, pool: &SqlitePool, did: &str, commit: JetstreamCommit) -> anyhow::Result<()> {
    let rkey = &commit.rkey;
    let uri = format!("at://{did}/{}/{rkey}", commit.collection);

    match (commit.operation.as_str(), commit.record) {
        ("create" | "update", Some(record)) => match commit.collection.as_str() {
            RECIPE => {
                let record: RecipeRecord = serde_json::from_value(record)?;
                let handle = discovery::resolve_did_to_handle(client, did).await?;
                let (image_cid, image_mime_type) = image_ref(record.image.as_ref());
                db::save_recipe(
                    pool,
                    &uri,
                    did,
                    &handle,
                    rkey,
                    &record.name,
                    &record.content,
                    record.portions.unwrap_or(0) as u32,
                    record.time.unwrap_or(0) as u32,
                    &record.created_at,
                    record.description.as_deref(),
                    record.prep_time.map(|v| v as u32),
                    record.cook_time.map(|v| v as u32),
                    image_cid.as_deref(),
                    image_mime_type.as_deref(),
                    record.language.as_deref(),
                )
                .await
            }
            LIST => {
                let record: ListRecord = serde_json::from_value(record)?;
                let list = lists::List {
                    rkey: rkey.clone(),
                    uri,
                    owner_did: did.to_string(),
                    owner_handle: discovery::resolve_did_to_handle(client, did).await?,
                    name: record.name,
                    description: record.description,
                    created_at: record.created_at,
                };
                lists::save_list(pool, &list).await
            }
            LIST_ITEM => {
                let record: ListItemRecord = serde_json::from_value(record)?;
                let item = lists::ListItem {
                    owner_did: did,
                    rkey,
                    list_uri: &record.list,
                    recipe_uri: &record.recipe,
                    position: record.position,
                    created_at: &record.created_at,
                };
                lists::save_item(pool, &item).await
            }
            _ => Ok(()),
        },
        ("delete", _) => match commit.collection.as_str() {
            RECIPE => db::delete_recipe(pool, rkey, did).await,
            LIST => lists::delete_list(pool, did, rkey).await,
            LIST_ITEM => lists::delete_item(pool, did, rkey).await,
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::tests::{add_test_list, add_test_recipe, test_pool};

    #[tokio::test]
    async fn applies_events_to_the_right_kind_of_record() {
        let pool = test_pool().await;
        let client = reqwest::Client::new();
        let commit = |operation: &str, collection: &str, rkey: &str, record: Option<serde_json::Value>| JetstreamCommit {
            operation: operation.into(),
            collection: collection.into(),
            rkey: rkey.into(),
            record,
        };
        let me = "did:plc:me";
        // Same record key for all three, to catch mix-ups
        let recipe = add_test_recipe(&pool, me, "same", "Soup").await;
        let list = add_test_list(&pool, me, "same").await;
        let item = serde_json::json!({ "list": list.uri, "recipe": recipe, "position": 0, "createdAt": "2026-01-01T00:00:00Z" });

        apply_commit(&client, &pool, me, commit("create", LIST_ITEM, "same", Some(item.clone()))).await.unwrap();
        assert!(lists::lists_of(&pool, me, &recipe).await.unwrap()[0].has_recipe);

        // Someone else's delete doesn't touch my records
        apply_commit(&client, &pool, "did:plc:other", commit("delete", LIST, "same", None)).await.unwrap();
        apply_commit(&client, &pool, me, commit("delete", LIST_ITEM, "same", None)).await.unwrap();
        let lists = lists::lists_of(&pool, me, &recipe).await.unwrap();
        assert!(lists.len() == 1 && !lists[0].has_recipe);

        apply_commit(&client, &pool, me, commit("delete", LIST, "same", None)).await.unwrap();
        assert!(lists::lists_of(&pool, me, &recipe).await.unwrap().is_empty());
        assert_eq!(db::get_all_recipes(&pool).await.unwrap().len(), 1);

        apply_commit(&client, &pool, me, commit("delete", RECIPE, "same", None)).await.unwrap();
        assert!(db::get_all_recipes(&pool).await.unwrap().is_empty());

        assert!(apply_commit(&client, &pool, me, commit("create", LIST_ITEM, "bad", Some(serde_json::json!({})))).await.is_err());
    }
}
