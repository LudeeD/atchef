//! Recipe lists. A list is one record, and each recipe in it is another record
//! pointing at both. All of them live in the account of the list's owner.

use axum::{
    Form,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::json;
use sqlx::SqlitePool;
use tower_sessions::Session;

use crate::{
    AppState,
    db::RecipeRow,
    handlers::{USER_KEY, refresh_and_build_agent},
    oauth::AuthenticatedUser,
    views::{base_layout_with_user, random_recipe_button, recipe_rows},
};

pub const LIST: &str = "eu.atchef.list";
pub const LIST_ITEM: &str = "eu.atchef.listItem";
const MAX_RECIPES: i64 = 200;

// --- Database ---

#[derive(sqlx::FromRow)]
pub struct List {
    pub rkey: String,
    pub uri: String,
    pub owner_did: String,
    pub owner_handle: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: String,
}

#[derive(sqlx::FromRow)]
pub struct ListSummary {
    pub rkey: String,
    pub uri: String,
    pub name: String,
    pub recipe_count: i64,
    /// Names of its first recipes, or None when it's empty
    pub preview: Option<String>,
    /// Whether the list has the recipe that was asked about
    pub has_recipe: bool,
}

#[derive(sqlx::FromRow)]
struct ListedRecipe {
    uri: String,
    #[sqlx(flatten)]
    recipe: RecipeRow,
}

pub struct ListItem<'a> {
    pub owner_did: &'a str,
    pub rkey: &'a str,
    pub list_uri: &'a str,
    pub recipe_uri: &'a str,
    pub position: i64,
    pub created_at: &'a str,
}

pub async fn save_list(pool: &SqlitePool, list: &List) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT OR REPLACE INTO lists (owner_did, rkey, uri, owner_handle, name, description, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&list.owner_did)
    .bind(&list.rkey)
    .bind(&list.uri)
    .bind(&list.owner_handle)
    .bind(&list.name)
    .bind(&list.description)
    .bind(&list.created_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_list(pool: &SqlitePool, owner_did: &str, rkey: &str) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM list_items WHERE owner_did = ? AND list_uri = ?")
        .bind(owner_did)
        .bind(format!("at://{owner_did}/{LIST}/{rkey}"))
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM lists WHERE owner_did = ? AND rkey = ?")
        .bind(owner_did)
        .bind(rkey)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn save_item(pool: &SqlitePool, item: &ListItem<'_>) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT OR REPLACE INTO list_items (owner_did, rkey, list_uri, recipe_uri, position, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(item.owner_did)
    .bind(item.rkey)
    .bind(item.list_uri)
    .bind(item.recipe_uri)
    .bind(item.position)
    .bind(item.created_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_item(pool: &SqlitePool, owner_did: &str, rkey: &str) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM list_items WHERE owner_did = ? AND rkey = ?")
        .bind(owner_did)
        .bind(rkey)
        .execute(pool)
        .await?;
    Ok(())
}

async fn get_list(pool: &SqlitePool, handle: &str, rkey: &str) -> anyhow::Result<Option<List>> {
    let list = sqlx::query_as("SELECT * FROM lists WHERE owner_handle = ? AND rkey = ?")
        .bind(handle)
        .bind(rkey)
        .fetch_optional(pool)
        .await?;
    Ok(list)
}

/// Someone's lists, newest first. Every query here matches the item's owner to the
/// list's, because anyone can publish an item that points at someone else's list.
pub async fn lists_of(pool: &SqlitePool, owner_did: &str, recipe_uri: &str) -> anyhow::Result<Vec<ListSummary>> {
    let lists = sqlx::query_as(
        "SELECT l.rkey, l.uri, l.name,
            (SELECT COUNT(DISTINCT r.uri) FROM list_items i JOIN recipes r ON r.uri = i.recipe_uri
             WHERE i.list_uri = l.uri AND i.owner_did = l.owner_did) AS recipe_count,
            (SELECT GROUP_CONCAT(name, ', ') FROM (
             SELECT r.name FROM list_items i JOIN recipes r ON r.uri = i.recipe_uri
             WHERE i.list_uri = l.uri AND i.owner_did = l.owner_did
             GROUP BY r.uri ORDER BY MIN(i.position), MIN(i.created_at) LIMIT 5)) AS preview,
            EXISTS (SELECT 1 FROM list_items i
             WHERE i.list_uri = l.uri AND i.owner_did = l.owner_did AND i.recipe_uri = ?) AS has_recipe
         FROM lists l WHERE l.owner_did = ? ORDER BY l.created_at DESC",
    )
    .bind(recipe_uri)
    .bind(owner_did)
    .fetch_all(pool)
    .await?;
    Ok(lists)
}

/// Recipes in a list, once each. Deleted and unknown recipes are left out.
async fn recipes_in(pool: &SqlitePool, list: &List) -> anyhow::Result<Vec<ListedRecipe>> {
    let recipes = sqlx::query_as(
        "SELECT r.uri, r.rkey, r.author_handle, r.name, COALESCE(r.time, 0) AS time, COALESCE(r.prep_time, 0) AS prep_time, COALESCE(r.content, '') AS content, r.language
         FROM list_items i JOIN recipes r ON r.uri = i.recipe_uri
         WHERE i.list_uri = ? AND i.owner_did = ?
         GROUP BY r.uri ORDER BY MIN(i.position), MIN(i.created_at)",
    )
    .bind(&list.uri)
    .bind(&list.owner_did)
    .fetch_all(pool)
    .await?;
    Ok(recipes)
}

/// Record keys of a list's items: all of them, or only those for one recipe.
async fn item_rkeys(pool: &SqlitePool, owner_did: &str, list_uri: &str, recipe_uri: Option<&str>) -> anyhow::Result<Vec<String>> {
    let rkeys = sqlx::query_scalar(
        "SELECT rkey FROM list_items WHERE owner_did = ?1 AND list_uri = ?2 AND (?3 IS NULL OR recipe_uri = ?3)",
    )
    .bind(owner_did)
    .bind(list_uri)
    .bind(recipe_uri)
    .fetch_all(pool)
    .await?;
    Ok(rkeys)
}

async fn recipe_uri(pool: &SqlitePool, handle: &str, rkey: &str) -> anyhow::Result<Option<String>> {
    let uri = sqlx::query_scalar("SELECT uri FROM recipes WHERE author_handle = ? AND rkey = ?")
        .bind(handle)
        .bind(rkey)
        .fetch_optional(pool)
        .await?;
    Ok(uri)
}

// --- Writing to the owner's account ---

type Agent = atproto_api::Agent<crate::oauth::DpopSession>;

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn rkey_of(uri: &str) -> String {
    uri.rsplit('/').next().unwrap_or_default().to_string()
}

fn list_record(name: &str, description: Option<&str>, created_at: &str) -> serde_json::Value {
    let mut record = json!({ "$type": LIST, "name": name, "createdAt": created_at });
    if let Some(description) = description {
        record["description"] = json!(description);
    }
    record
}

async fn create_list(
    agent: &Agent,
    pool: &SqlitePool,
    user: &AuthenticatedUser,
    name: &str,
    description: Option<&str>,
) -> anyhow::Result<List> {
    let created_at = now();
    let record = list_record(name, description, &created_at);
    let output = agent.repo().create_record(&user.did, LIST, &record).await?;
    let list = List {
        rkey: rkey_of(&output.uri),
        uri: output.uri,
        owner_did: user.did.clone(),
        owner_handle: user.handle.clone(),
        name: name.to_string(),
        description: description.map(String::from),
        created_at,
    };
    save_list(pool, &list).await?;
    Ok(list)
}

async fn add_recipe(agent: &Agent, pool: &SqlitePool, did: &str, list_uri: &str, recipe_uri: &str) -> anyhow::Result<()> {
    let (count, position): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(MAX(position) + 1, 0) FROM list_items WHERE owner_did = ? AND list_uri = ?",
    )
    .bind(did)
    .bind(list_uri)
    .fetch_one(pool)
    .await?;
    if count >= MAX_RECIPES {
        anyhow::bail!("a list can have up to {MAX_RECIPES} recipes");
    }
    let created_at = now();
    let record = json!({
        "$type": LIST_ITEM,
        "list": list_uri,
        "recipe": recipe_uri,
        "position": position,
        "createdAt": created_at,
    });
    let output = agent.repo().create_record(did, LIST_ITEM, &record).await?;
    let rkey = rkey_of(&output.uri);
    save_item(pool, &ListItem { owner_did: did, rkey: &rkey, list_uri, recipe_uri, position, created_at: &created_at }).await
}

async fn remove_items(agent: &Agent, pool: &SqlitePool, did: &str, rkeys: &[String]) -> anyhow::Result<()> {
    agent.repo().delete_records(did, LIST_ITEM, rkeys).await?;
    for rkey in rkeys {
        delete_item(pool, did, rkey).await?;
    }
    Ok(())
}

// --- Pages ---

#[derive(Deserialize, Default)]
pub struct ListForm {
    name: String,
    #[serde(default)]
    description: String,
}

impl ListForm {
    /// Name and description, trimmed and within the limits of the list record.
    fn validate(&self) -> anyhow::Result<(String, Option<String>)> {
        let name = self.name.trim();
        let description = self.description.trim().replace("\r\n", "\n");
        if name.is_empty() {
            anyhow::bail!("give your list a name");
        }
        if name.chars().count() > 64 {
            anyhow::bail!("list names can have up to 64 characters");
        }
        if description.chars().count() > 300 {
            anyhow::bail!("descriptions can have up to 300 characters");
        }
        Ok((name.to_string(), Some(description).filter(|d| !d.is_empty())))
    }
}

fn recipes_label(count: i64) -> String {
    if count == 1 { "1 recipe".into() } else { format!("{count} recipes") }
}

fn list_page(list: &List, recipes: &[ListedRecipe], is_owner: bool) -> Markup {
    let url = format!("/profile/{}/list/{}", list.owner_handle, list.rkey);
    html! {
        div class="list-banner" {
            h1 { (list.name) }
            @if let Some(description) = &list.description {
                p { (description) }
            }
            div class="meta" {
                "by " a href=(format!("/profile/{}", list.owner_handle)) { (list.owner_handle) }
                " · " (recipes_label(recipes.len() as i64))
            }
            @if is_owner || recipes.len() > 1 {
                div class="home-actions" {
                    @if recipes.len() > 1 { (random_recipe_button()) }
                    @if is_owner { a href=(format!("{url}/edit")) class="home-btn secondary" { "Edit" } }
                }
            }
        }
        @if recipes.is_empty() {
            p class="meta" {
                "No recipes here yet."
                @if is_owner { " Open one you like and choose \"Add to list\"." }
            }
            @if is_owner { p { a href="/" class="home-btn" { "Find recipes" } } }
        }
        (recipe_rows(recipes.iter().map(|listed| &listed.recipe)))
    }
}

/// The form for a new list, or for an existing one when `url` is its page.
fn list_form_page(form: &ListForm, url: Option<&str>, recipes: &[ListedRecipe], error: Option<&str>) -> Markup {
    html! {
        h1 { @if url.is_some() { "Edit List" } @else { "New List" } }
        @if let Some(error) = error {
            p class="error" { "Couldn't save: " (error) }
        }
        form method="post" action=(url.map(|url| format!("{url}/edit")).unwrap_or("/list/new".into())) class="recipe-form" {
            div class="form-group" {
                label for="name" { "Name" }
                input type="text" id="name" name="name" maxlength="64" value=(form.name) placeholder="e.g., Weeknight dinners" required;
            }
            div class="form-group" {
                label for="description" { "Description " span class="form-note" { "(optional)" } }
                textarea id="description" name="description" rows="2" maxlength="300" { (form.description) }
            }
            p class="help-text" { "Lists are public, like recipes." }
            div class="form-actions" {
                button type="submit" class="btn-primary" { @if url.is_some() { "Save Changes" } @else { "Create List" } }
                a href=(url.unwrap_or("/profile")) class="btn-secondary" { "Cancel" }
            }
        }
        @if let Some(url) = url {
            @if !recipes.is_empty() {
                div class="section-header" { h2 { "Recipes " span class="count" { (recipes.len()) } } }
                ul class="profile-list" {
                    @for ListedRecipe { uri, recipe } in recipes {
                        li {
                            span { (recipe.name) }
                            form method="post" action=(format!("{url}/remove")) class="profile-list-meta" {
                                input type="hidden" name="recipe" value=(uri);
                                button type="submit" class="link-button" { "Remove" }
                            }
                        }
                    }
                }
            }
            form method="post" action=(format!("{url}/delete")) class="delete-list" {
                button type="submit" class="link-button" onclick="return confirm('Delete this list? The recipes in it are kept.')" { "Delete this list" }
            }
        }
    }
}

/// "Add to list" on a recipe page: a link in the line under the title that opens
/// a sheet with the viewer's lists.
fn add_to_list(lists: &[ListSummary], recipe_url: &str) -> Markup {
    let saved_in: Vec<_> = lists.iter().filter(|list| list.has_recipe).collect();
    html! {
        " · "
        button type="button" class="link-button list-button" onclick="document.getElementById('list-sheet').showModal()" {
            @match saved_in.as_slice() {
                [] => "Add to list",
                [list] => { "✓ " (list.name) }
                _ => { "✓ In " (saved_in.len()) " lists" }
            }
        }
        // A click on the dialog itself, not its form, is a click on the backdrop
        dialog id="list-sheet" class="list-sheet" aria-labelledby="list-sheet-title" onclick="if (event.target === this) this.close()" {
            form method="post" action=(format!("{recipe_url}/lists")) {
                h2 id="list-sheet-title" { "Add to list" }
                div class="list-sheet-lists" {
                    @for list in lists {
                        label {
                            input type="hidden" name="shown" value=(list.rkey);
                            input type="checkbox" name="list" value=(list.rkey) checked[list.has_recipe];
                            span class="list-sheet-name" { (list.name) }
                            span class="count" { (list.recipe_count) }
                        }
                    }
                }
                input type="text" name="new" maxlength="64" placeholder="+ New list" aria-label="New list name" autocomplete="off";
                div class="list-sheet-actions" {
                    span class="form-note" { "Lists are public" }
                    button type="submit" class="home-btn" { "Done" }
                }
            }
        }
    }
}

/// The lists part of a profile. Visitors only see it when there are lists.
pub fn profile_lists(handle: &str, lists: &[ListSummary], is_owner: bool) -> Markup {
    html! {
        @if is_owner || !lists.is_empty() {
            div class="section-header" {
                h2 { "Lists " span class="count" { (lists.len()) } }
                @if is_owner {
                    a href="/list/new" class="home-btn secondary" { "+ New List" }
                }
            }
            ul class="profile-list" {
                @for list in lists {
                    li class="list-row" {
                        a href=(format!("/profile/{}/list/{}", handle, list.rkey)) {
                            span class="list-row-name" { (list.name) }
                            span class="list-row-preview" { (list.preview.as_deref().unwrap_or("No recipes yet")) }
                        }
                        div class="profile-list-meta" { span { (list.recipe_count) } }
                    }
                }
            }
        }
    }
}

// --- Handlers ---

async fn signed_in(session: &Session) -> Option<AuthenticatedUser> {
    session.get(USER_KEY).await.ok().flatten()
}

fn not_found(user: Option<&AuthenticatedUser>) -> Response {
    let content = html! {
        h1 { "List not found" }
        p { "It may have been deleted." }
        p { a href="/" { "Back to home" } }
    };
    let page = base_layout_with_user("Not Found | AtChef", content, user.map(|u| u.handle.as_str()));
    (StatusCode::NOT_FOUND, page).into_response()
}

/// Sessions keep the permissions they were approved with, which may predate lists.
fn explain(error: &anyhow::Error) -> String {
    let error = error.to_string();
    if error.to_lowercase().contains("scope") {
        "AtChef doesn't have your permission to save lists yet. Sign out, then sign in again.".into()
    } else {
        error
    }
}

fn error_page(error: &anyhow::Error, user: &AuthenticatedUser, back: &str) -> Response {
    tracing::error!("Failed to change lists of {}: {}", user.did, error);
    let content = html! {
        h1 { "That didn't save" }
        p class="error" { (explain(error)) }
        p { a href=(back) { "Go back" } }
    };
    let page = base_layout_with_user("Not saved | AtChef", content, Some(&user.handle));
    (StatusCode::INTERNAL_SERVER_ERROR, page).into_response()
}

pub async fn show(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
) -> Response {
    let user = signed_in(&session).await;
    let Ok(Some(list)) = get_list(&state.sqlite_pool, &handle, &rkey).await else {
        return not_found(user.as_ref());
    };
    let recipes = match recipes_in(&state.sqlite_pool, &list).await {
        Ok(recipes) => recipes,
        Err(e) => {
            tracing::error!("Failed to load list {}: {}", list.uri, e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let is_owner = user.as_ref().is_some_and(|u| u.did == list.owner_did);
    let content = list_page(&list, &recipes, is_owner);
    base_layout_with_user(&format!("{} | AtChef", list.name), content, user.as_ref().map(|u| u.handle.as_str())).into_response()
}

pub async fn new_form(session: Session) -> Response {
    let Some(user) = signed_in(&session).await else {
        return Redirect::to("/login").into_response();
    };
    let content = list_form_page(&ListForm::default(), None, &[], None);
    base_layout_with_user("New List | AtChef", content, Some(&user.handle)).into_response()
}

pub async fn create(State(state): State<AppState>, session: Session, Form(form): Form<ListForm>) -> Response {
    let Some(mut user) = signed_in(&session).await else {
        return Redirect::to("/login").into_response();
    };
    let result = async {
        let (name, description) = form.validate()?;
        let agent = refresh_and_build_agent(&mut user, &state, &session).await?;
        create_list(&agent, &state.sqlite_pool, &user, &name, description.as_deref()).await
    }
    .await;
    match result {
        Ok(list) => Redirect::to(&format!("/profile/{}/list/{}", user.handle, list.rkey)).into_response(),
        Err(e) => {
            tracing::error!("Failed to create list for {}: {}", user.did, e);
            let content = list_form_page(&form, None, &[], Some(&explain(&e)));
            base_layout_with_user("New List | AtChef", content, Some(&user.handle)).into_response()
        }
    }
}

/// The signed-in user and their list, or the response to send instead.
async fn owned_list(state: &AppState, session: &Session, handle: &str, rkey: &str) -> Result<(AuthenticatedUser, List), Response> {
    let Some(user) = signed_in(session).await else {
        return Err(Redirect::to("/login").into_response());
    };
    match get_list(&state.sqlite_pool, handle, rkey).await {
        Ok(Some(list)) if list.owner_did == user.did => Ok((user, list)),
        Ok(Some(_)) => Err(StatusCode::FORBIDDEN.into_response()),
        _ => Err(not_found(Some(&user))),
    }
}

pub async fn edit_form(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
) -> Response {
    let (user, list) = match owned_list(&state, &session, &handle, &rkey).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let url = format!("/profile/{handle}/list/{rkey}");
    let recipes = recipes_in(&state.sqlite_pool, &list).await.unwrap_or_default();
    let form = ListForm { name: list.name, description: list.description.unwrap_or_default() };
    let content = list_form_page(&form, Some(&url), &recipes, None);
    base_layout_with_user("Edit List | AtChef", content, Some(&user.handle)).into_response()
}

pub async fn update(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
    Form(form): Form<ListForm>,
) -> Response {
    let (mut user, mut list) = match owned_list(&state, &session, &handle, &rkey).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let url = format!("/profile/{handle}/list/{rkey}");
    let result = async {
        let (name, description) = form.validate()?;
        let agent = refresh_and_build_agent(&mut user, &state, &session).await?;
        let record = list_record(&name, description.as_deref(), &list.created_at);
        agent.repo().put_record(&user.did, LIST, &rkey, &record).await?;
        list.name = name;
        list.description = description;
        save_list(&state.sqlite_pool, &list).await
    }
    .await;
    match result {
        Ok(()) => Redirect::to(&url).into_response(),
        Err(e) => {
            tracing::error!("Failed to update list {}: {}", list.uri, e);
            let recipes = recipes_in(&state.sqlite_pool, &list).await.unwrap_or_default();
            let content = list_form_page(&form, Some(&url), &recipes, Some(&explain(&e)));
            base_layout_with_user("Edit List | AtChef", content, Some(&user.handle)).into_response()
        }
    }
}

pub async fn delete(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
) -> Response {
    let (mut user, list) = match owned_list(&state, &session, &handle, &rkey).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let result = async {
        let agent = refresh_and_build_agent(&mut user, &state, &session).await?;
        // Items first: if this stops halfway, the list is still there to delete again
        let items = item_rkeys(&state.sqlite_pool, &user.did, &list.uri, None).await?;
        remove_items(&agent, &state.sqlite_pool, &user.did, &items).await?;
        agent.repo().delete_record(&user.did, LIST, &rkey).await?;
        delete_list(&state.sqlite_pool, &user.did, &rkey).await
    }
    .await;
    match result {
        Ok(()) => Redirect::to(&format!("/profile/{handle}")).into_response(),
        Err(e) => error_page(&e, &user, &format!("/profile/{handle}/list/{rkey}")),
    }
}

#[derive(Deserialize)]
pub struct RemoveForm {
    recipe: String,
}

pub async fn remove_recipe(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
    Form(form): Form<RemoveForm>,
) -> Response {
    let (mut user, list) = match owned_list(&state, &session, &handle, &rkey).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let url = format!("/profile/{handle}/list/{rkey}/edit");
    let result = async {
        let agent = refresh_and_build_agent(&mut user, &state, &session).await?;
        let items = item_rkeys(&state.sqlite_pool, &user.did, &list.uri, Some(&form.recipe)).await?;
        remove_items(&agent, &state.sqlite_pool, &user.did, &items).await
    }
    .await;
    match result {
        Ok(()) => Redirect::to(&url).into_response(),
        Err(e) => error_page(&e, &user, &url),
    }
}

/// The "Add to list" control for a recipe, or nothing when signed out.
pub async fn recipe_control(pool: &SqlitePool, user: Option<&AuthenticatedUser>, handle: &str, rkey: &str) -> Markup {
    let Some(user) = user else { return html! {} };
    let lists = async {
        let uri = recipe_uri(pool, handle, rkey).await?.unwrap_or_default();
        lists_of(pool, &user.did, &uri).await
    }
    .await;
    match lists {
        Ok(lists) => add_to_list(&lists, &format!("/profile/{handle}/recipe/{rkey}")),
        Err(e) => {
            tracing::error!("Failed to load lists of {}: {}", user.did, e);
            html! {}
        }
    }
}

/// Saves the checkboxes on a recipe page. A field can repeat, so they come as pairs.
pub async fn save_recipe_lists(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    let Some(mut user) = signed_in(&session).await else {
        return Redirect::to("/login").into_response();
    };
    let pool = &state.sqlite_pool;
    let has = |field: &str, value: &str| fields.iter().any(|(f, v)| f == field && v == value);
    let new_name = fields.iter().find(|(f, _)| f == "new").map(|(_, v)| v.trim()).unwrap_or_default();

    let result = async {
        let recipe = recipe_uri(pool, &handle, &rkey).await?.ok_or_else(|| anyhow::anyhow!("recipe not found"))?;
        let agent = refresh_and_build_agent(&mut user, &state, &session).await?;

        for list in lists_of(pool, &user.did, &recipe).await? {
            // Leave alone lists made after this page was opened
            if !has("shown", &list.rkey) {
                continue;
            }
            match (has("list", &list.rkey), list.has_recipe) {
                (true, false) => add_recipe(&agent, pool, &user.did, &list.uri, &recipe).await?,
                (false, true) => {
                    let items = item_rkeys(pool, &user.did, &list.uri, Some(&recipe)).await?;
                    remove_items(&agent, pool, &user.did, &items).await?;
                }
                _ => {}
            }
        }
        if !new_name.is_empty() {
            let (name, _) = ListForm { name: new_name.into(), ..Default::default() }.validate()?;
            let list = create_list(&agent, pool, &user, &name, None).await?;
            add_recipe(&agent, pool, &user.did, &list.uri, &recipe).await?;
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;

    let url = format!("/profile/{handle}/recipe/{rkey}");
    match result {
        Ok(()) => Redirect::to(&url).into_response(),
        Err(e) => error_page(&e, &user, &url),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub async fn test_pool() -> SqlitePool {
        // One connection, because each in-memory connection is its own database
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        crate::db::init_db(&pool).await.unwrap();
        pool
    }

    pub async fn add_test_recipe(pool: &SqlitePool, did: &str, rkey: &str, name: &str) -> String {
        let uri = format!("at://{did}/eu.atchef.recipe/{rkey}");
        crate::db::save_recipe(pool, &uri, did, "chef.test", rkey, name, "Boil @water{}.", 1, 10, &now(), None, None, None, None, None, Some("pt")).await.unwrap();
        uri
    }

    pub async fn add_test_list(pool: &SqlitePool, did: &str, rkey: &str) -> List {
        let list = List {
            rkey: rkey.into(),
            uri: format!("at://{did}/{LIST}/{rkey}"),
            owner_did: did.into(),
            owner_handle: "me.test".into(),
            name: "Dinners <3".into(),
            description: None,
            created_at: now(),
        };
        save_list(pool, &list).await.unwrap();
        list
    }

    async fn add(pool: &SqlitePool, owner_did: &str, rkey: &str, list_uri: &str, recipe_uri: &str, position: i64) {
        save_item(pool, &ListItem { owner_did, rkey, list_uri, recipe_uri, position, created_at: "2026-01-01T00:00:00Z" }).await.unwrap();
    }

    #[tokio::test]
    async fn list_shows_each_known_recipe_once_in_order() {
        let pool = test_pool().await;
        let list = add_test_list(&pool, "did:plc:me", "l1").await;
        let soup = add_test_recipe(&pool, "did:plc:chef", "r1", "Soup").await;
        let cake = add_test_recipe(&pool, "did:plc:me", "r2", "Cake").await;
        add(&pool, "did:plc:me", "i1", &list.uri, &soup, 2).await;
        add(&pool, "did:plc:me", "i2", &list.uri, &cake, 1).await;
        add(&pool, "did:plc:me", "i3", &list.uri, &soup, 3).await; // duplicate
        add(&pool, "did:plc:me", "i4", &list.uri, "at://did:plc:chef/eu.atchef.recipe/gone", 0).await;
        // Someone else trying to put a recipe in my list
        let spam = add_test_recipe(&pool, "did:plc:spam", "r3", "Spam").await;
        add(&pool, "did:plc:spam", "i5", &list.uri, &spam, 0).await;

        let names: Vec<_> = recipes_in(&pool, &list).await.unwrap().into_iter().map(|r| r.recipe.name).collect();
        assert_eq!(names, ["Cake", "Soup"]);
        assert_eq!(recipes_in(&pool, &list).await.unwrap()[0].recipe.language.as_deref(), Some("pt"));

        let mine = lists_of(&pool, "did:plc:me", &soup).await.unwrap();
        assert_eq!((mine[0].recipe_count, mine[0].has_recipe), (2, true));
        assert_eq!(mine[0].preview.as_deref(), Some("Cake, Soup"));
        assert!(!lists_of(&pool, "did:plc:me", &spam).await.unwrap()[0].has_recipe);

        // Removing a recipe takes its duplicates with it
        assert_eq!(item_rkeys(&pool, "did:plc:me", &list.uri, Some(&soup)).await.unwrap(), ["i1", "i3"]);
        assert_eq!(item_rkeys(&pool, "did:plc:me", &list.uri, None).await.unwrap().len(), 4);

        delete_list(&pool, "did:plc:me", "l1").await.unwrap();
        assert!(get_list(&pool, "me.test", "l1").await.unwrap().is_none());
        assert!(item_rkeys(&pool, "did:plc:me", &list.uri, None).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn only_the_owner_gets_controls() {
        let pool = test_pool().await;
        let list = add_test_list(&pool, "did:plc:me", "l1").await;
        let soup = add_test_recipe(&pool, "did:plc:chef", "r1", "Soup").await;
        add(&pool, "did:plc:me", "i1", &list.uri, &soup, 0).await;
        let recipes = recipes_in(&pool, &list).await.unwrap();

        assert!(list_page(&list, &recipes, true).into_string().contains("/profile/me.test/list/l1/edit"));
        let form = ListForm { name: list.name.clone(), ..Default::default() };
        let edit = list_form_page(&form, Some("/profile/me.test/list/l1"), &recipes, None).into_string();
        assert!(edit.contains("/profile/me.test/list/l1/remove") && edit.contains("Soup"));
        let visitor = list_page(&list, &recipes, false).into_string();
        assert!(visitor.contains("Dinners &lt;3") && visitor.contains("1 recipe<"));
        assert!(!visitor.contains("<form") && !visitor.contains("Edit"));

        assert!(profile_lists("me.test", &[], false).into_string().is_empty());
        assert!(profile_lists("me.test", &[], true).into_string().contains("/list/new"));
    }

    #[test]
    fn checks_name_and_description() {
        let form = |name: &str, description: &str| ListForm { name: name.into(), description: description.into() }.validate();
        assert_eq!(form(" Soups ", "a\r\nb").unwrap(), ("Soups".into(), Some("a\nb".into())));
        assert_eq!(form("Soups", " ").unwrap().1, None);
        assert!(form("  ", "").is_err());
        assert!(form(&"a".repeat(65), "").is_err());
        assert!(form("Soups", &"a".repeat(301)).is_err());
    }
}
