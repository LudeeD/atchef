use atproto_api::Agent;
use atrium_api::types::string::Language;
use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Form, Json,
};
use maud::Markup;
use serde::{Deserialize, Serialize};
use tower_sessions::Session;

use crate::lexicons::eu::atchef::recipe::RecordData;
use crate::models::recipe::image_ref;
use crate::models::{RecipeDetail, ProfileRecord};
use crate::oauth::{client::SCOPE, discovery, dpop, pkce, AuthenticatedUser, DpopSession, OAuthError, PendingAuth};
use crate::views::{base_layout, base_layout_with_user, edit_recipe_form_page, language_settings, login_page, not_found_page, recipe_form_page, recipe_list, recipe_page, RecipeFields};
use crate::{AppState, db, lists, recipe_link};

const PENDING_AUTH_KEY: &str = "pending_auth";
pub const USER_KEY: &str = "user";

// Image upload configuration
const MAX_IMAGE_SIZE_BYTES: usize = 1_000_000; // same as maxSize in the recipe lexicon
const ALLOWED_IMAGE_TYPES: &[&str] = &["image/png", "image/jpeg", "image/webp"];

/// Convert from our atproto_api::BlobRef to atrium_api::types::BlobRef
fn convert_blob_ref(blob_ref: &atproto_api::BlobRef) -> anyhow::Result<atrium_api::types::BlobRef> {
    use atrium_api::types::{BlobRef, TypedBlobRef, Blob};
    use std::str::FromStr;
    
    let cid = ipld_core::cid::Cid::from_str(blob_ref.cid())
        .map_err(|e| anyhow::anyhow!("Invalid CID: {}", e))?;
    
    Ok(BlobRef::Typed(TypedBlobRef::Blob(Blob {
        r#ref: atrium_api::types::CidLink(cid),
        mime_type: blob_ref.mime_type.clone(),
        size: blob_ref.size as usize,
    })))
}

pub async fn home(State(state): State<AppState>, session: Session) -> Markup {
    let recipes = db::get_all_recipes(&state.sqlite_pool)
        .await
        .unwrap_or_default();

    let user = session
        .get::<AuthenticatedUser>(USER_KEY)
        .await
        .ok()
        .flatten();

    let content = recipe_list(&recipes, user.as_ref());
    let user_handle = user.map(|u| u.handle);
    base_layout_with_user("AtChef", content, user_handle.as_deref())
}

pub async fn profile(session: Session) -> Response {
    match session.get::<AuthenticatedUser>(USER_KEY).await {
        Ok(Some(user)) => Redirect::to(&format!("/profile/{}", user.handle)).into_response(),
        _ => Redirect::to("/login").into_response(),
    }
}

#[derive(Deserialize)]
struct ListRecordsValue {
    name: String,
    #[serde(default)]
    time: i64,
}

#[derive(Deserialize)]
struct ListRecordsRecord {
    uri: String,
    value: ListRecordsValue,
}

#[derive(Deserialize)]
struct ListRecordsResponse {
    records: Vec<ListRecordsRecord>,
}

#[derive(Deserialize)]
struct ProfileRecordResponse {
    value: crate::models::ProfileRecord,
}

#[derive(Deserialize)]
struct GetRecordValue {
    name: String,
    content: String,
    portions: u64,
    time: u64,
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
struct GetRecordResponse {
    value: GetRecordValue,
}

fn time_ago(created_at: &str) -> String {
    let Ok(dt) = chrono::DateTime::parse_from_rfc3339(created_at) else {
        return "recently".to_string();
    };
    let secs = (chrono::Utc::now() - dt.to_utc()).num_seconds();
    match secs {
        s if s < 60 => "just now".to_string(),
        s if s < 3600 => format!("{} min ago", s / 60),
        s if s < 86400 => format!("{} hours ago", s / 3600),
        s => format!("{} days ago", s / 86400),
    }
}

pub async fn recipe(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
) -> Response {
    let user = session.get::<AuthenticatedUser>(USER_KEY).await.ok().flatten();
    let result = async {
        // Cache-first: try DB before hitting PDS
        let cached = db::get_recipe(&state.sqlite_pool, &handle, &rkey).await.ok().flatten();
        // Older versions of the sync saved images without their CID; refetch those
        let cached = cached.filter(|row| row.image_cid.is_some() || row.image_mime_type.is_none());
        if let Some(row) = cached {
            let author_info = crate::models::AuthorInfo::basic(row.author_handle.clone());
            
            return Ok(RecipeDetail {
                id: row.rkey.clone(),
                name: row.name,
                content: row.content,
                portions: row.portions,
                time: row.time,
                author: author_info,
                time_ago: time_ago(&row.created_at.to_rfc3339()),
                comments: vec![],
                description: row.description,
                prep_time: row.prep_time,
                cook_time: row.cook_time,
                image_cid: row.image_cid,
                image_mime_type: row.image_mime_type,
                language: row.language,
            });
        }

        let did = discovery::resolve_handle(&state.http_client, &handle).await?;
        let pds_url = discovery::get_pds_url(&state.http_client, &did).await?;
        let url = format!(
            "{}/xrpc/com.atproto.repo.getRecord?repo={}&collection=eu.atchef.recipe&rkey={}",
            pds_url.trim_end_matches('/'),
            urlencoding::encode(&did),
            urlencoding::encode(&rkey),
        );
        let response = state.http_client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow::anyhow!("record not found: {}", response.status()));
        }
        let record: GetRecordResponse = response.json().await?;

        let author_info = crate::models::AuthorInfo::basic(handle.clone());
        
        let (image_cid, image_mime_type) = image_ref(record.value.image.as_ref());
        let recipe_detail = RecipeDetail {
            id: rkey.clone(),
            name: record.value.name.clone(),
            content: record.value.content.clone(),
            portions: record.value.portions as u32,
            time: record.value.time as u32,
            author: author_info,
            time_ago: time_ago(&record.value.created_at),
            comments: vec![],
            description: record.value.description.clone(),
            prep_time: record.value.prep_time.map(|v| v as u32),
            cook_time: record.value.cook_time.map(|v| v as u32),
            image_cid,
            image_mime_type,
            language: record.value.language.clone(),
        };

        let uri = format!("at://{}/eu.atchef.recipe/{}", did, rkey);
        let _ = db::save_recipe(
            &state.sqlite_pool,
            &uri,
            &did,
            &handle,
            &rkey,
            &recipe_detail.name,
            &recipe_detail.content,
            recipe_detail.portions,
            recipe_detail.time,
            &record.value.created_at,
            recipe_detail.description.as_deref(),
            recipe_detail.prep_time,
            recipe_detail.cook_time,
            recipe_detail.image_cid.as_deref(),
            recipe_detail.image_mime_type.as_deref(),
            recipe_detail.language.as_deref(),
        )
        .await;

        Ok(recipe_detail)
    }
    .await;

    match result {
        Ok(detail) => {
            let is_owner = user.as_ref().is_some_and(|u| u.handle == handle);
            let add_to_list = lists::recipe_control(&state.sqlite_pool, user.as_ref(), &handle, &rkey).await;
            let content = recipe_page(&detail, is_owner, add_to_list);
            base_layout_with_user(&format!("{} | AtChef", detail.name), content, user.as_ref().map(|u| u.handle.as_str())).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to load recipe {}/{}: {}", handle, rkey, e);
            not_found("recipe", user.as_ref())
        }
    }
}

/// Any address the site doesn't have.
pub async fn page_not_found(session: Session) -> Response {
    let user = session.get::<AuthenticatedUser>(USER_KEY).await.ok().flatten();
    not_found("page", user.as_ref())
}

pub fn not_found(what: &str, user: Option<&AuthenticatedUser>) -> Response {
    let page = base_layout_with_user("Not Found | AtChef", not_found_page(what), user.map(|u| u.handle.as_str()));
    (StatusCode::NOT_FOUND, page).into_response()
}

pub async fn public_profile(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    session: Session,
) -> Markup {
    let viewer = session
        .get::<AuthenticatedUser>(USER_KEY)
        .await
        .ok()
        .flatten();
    let is_owner = viewer
        .as_ref()
        .map(|u| u.handle == handle)
        .unwrap_or(false);

    let result = async {
        let did = discovery::resolve_handle(&state.http_client, &handle).await?;
        let pds_url = discovery::get_pds_url(&state.http_client, &did).await?;

        // Fetch profile record (best-effort)
        let profile_url = format!(
            "{}/xrpc/com.atproto.repo.getRecord?repo={}&collection=app.bsky.actor.profile&rkey=self",
            pds_url.trim_end_matches('/'),
            urlencoding::encode(&did),
        );
        let profile = if let Ok(resp) = state.http_client.get(&profile_url).send().await {
            if resp.status().is_success() {
                resp.json::<ProfileRecordResponse>().await.ok().map(|r| r.value)
            } else {
                None
            }
        } else {
            None
        };

        let avatar_url = profile.as_ref().and_then(|p| p.avatar.as_ref()).and_then(|blob| {
            blob.reference["$link"].as_str().map(|cid| {
                format!(
                    "{}/xrpc/com.atproto.sync.getBlob?did={}&cid={}",
                    pds_url.trim_end_matches('/'),
                    urlencoding::encode(&did),
                    urlencoding::encode(cid),
                )
            })
        });
        // Bluesky creates this record, so without it there's no Bluesky profile to link to
        let on_bluesky = profile.is_some();
        let display_name = profile.as_ref().and_then(|p| p.display_name.clone()).filter(|name| !name.trim().is_empty());
        let description = profile.as_ref().and_then(|p| p.description.clone());

        let url = format!(
            "{}/xrpc/com.atproto.repo.listRecords?repo={}&collection=eu.atchef.recipe&limit=100",
            pds_url.trim_end_matches('/'),
            urlencoding::encode(&did),
        );
        let response = state.http_client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow::anyhow!("failed to list records: {}", response.status()));
        }
        let list: ListRecordsResponse = response.json().await?;
        let recipes = list.records.into_iter().map(|r| db::RecipeRow {
            rkey: r.uri.split('/').last().unwrap_or("").to_string(),
            author_handle: handle.clone(),
            name: r.value.name,
            time: r.value.time,
            prep_time: 0,
            content: String::new(), // the profile only lists names
            language: None,
        }).collect::<Vec<_>>();
        let is_member = db::is_atchef_member(&state.sqlite_pool, &did).await.unwrap_or(false);
        let lists = lists::lists_of(&state.sqlite_pool, &did, "").await?;
        Ok((recipes, lists, display_name, description, avatar_url, is_member, on_bluesky))
    }
    .await;

    match result {
        Ok((recipes, lists, display_name, description, avatar_url, is_member, on_bluesky)) => {
            let settings = if is_owner {
                language_settings(&db::get_recipe_languages(&state.sqlite_pool).await.unwrap_or_default())
            } else {
                maud::html! {}
            };
            let content = crate::views::public_profile_page(
                &handle,
                &recipes,
                lists::profile_lists(&handle, &lists, is_owner),
                settings,
                is_owner,
                display_name.as_deref(),
                description.as_deref(),
                avatar_url.as_deref(),
                is_member,
                on_bluesky,
            );
            base_layout_with_user(
                &format!("{} | AtChef", handle),
                content,
                viewer.as_ref().map(|u| u.handle.as_str()),
            )
        }
        Err(e) => {
            tracing::error!("Failed to load profile {}: {}", handle, e);
            base_layout(
                "Not Found | AtChef",
                maud::html! {
                    h1 { "Profile not found" }
                    p { a href="/" { "Back to home" } }
                },
            )
        }
    }
}

pub async fn login_page_handler(session: Session) -> Markup {
    if let Ok(Some(_)) = session.get::<AuthenticatedUser>(USER_KEY).await {
        return base_layout(
            "Already signed in | AtChef",
            maud::html! {
                h1 { "Already signed in" }
                p { "You are already signed in." }
                form method="post" action="/logout" {
                    button type="submit" { "Sign out" }
                }
            },
        );
    }

    let content = login_page(None);
    base_layout("Sign in | AtChef", content)
}

#[derive(Deserialize)]
pub struct LoginForm {
    handle: String,
}

pub async fn login_start(
    State(state): State<AppState>,
    session: Session,
    Form(form): Form<LoginForm>,
) -> Response {
    let handle = form.handle.trim().trim_start_matches('@').to_lowercase();

    let result = async {
        let discovery::Identity { did, pds_url } =
            discovery::resolve_identity(&state.http_client, &handle).await?;
        let as_metadata = discovery::get_auth_server_metadata(&state.http_client, &pds_url).await?;

        let pkce = pkce::generate();
        let dpop_keypair = dpop::generate_keypair()?;
        let oauth_state = uuid::Uuid::new_v4().to_string();

        let request_uri = state
            .oauth
            .push_authorization_request(&as_metadata, &dpop_keypair, &oauth_state, &pkce.challenge, &handle)
            .await?;

        let pending = PendingAuth {
            state: oauth_state,
            code_verifier: pkce.verifier,
            dpop_private_key_pem: dpop_keypair.private_key_pem,
            dpop_public_jwk: dpop_keypair.public_jwk,
            authorization_server: as_metadata.issuer.clone(),
            token_endpoint: as_metadata.token_endpoint.clone(),
            pds_url,
            did,
            handle: handle.clone(),
            created_at: chrono::Utc::now(),
        };

        session
            .insert(PENDING_AUTH_KEY, pending)
            .await
            .map_err(|e| anyhow::anyhow!("session error: {}", e))?;

        let auth_url = format!(
            "{}?client_id={}&request_uri={}",
            as_metadata.authorization_endpoint,
            urlencoding::encode(&state.oauth.client_id),
            urlencoding::encode(&request_uri),
        );

        Ok::<_, anyhow::Error>(auth_url)
    }
    .await;

    match result {
        Ok(auth_url) => Redirect::to(&auth_url).into_response(),
        Err(e) => {
            tracing::error!("OAuth error: {}", e);
            let content = login_page(Some(&format!("Login failed: {}", e)));
            base_layout("Sign in | AtChef", content).into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct CallbackParams {
    code: Option<String>,
    state: Option<String>,
    iss: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

pub async fn oauth_callback(
    State(state): State<AppState>,
    session: Session,
    Query(params): Query<CallbackParams>,
) -> Response {
    if let Some(error) = params.error {
        let desc = params.error_description.unwrap_or_default();
        let content = login_page(Some(&format!("Authorization failed: {} - {}", error, desc)));
        return base_layout("Sign in | AtChef", content).into_response();
    }

    let code = match params.code {
        Some(c) => c,
        None => {
            let content = login_page(Some("Missing authorization code"));
            return base_layout("Sign in | AtChef", content).into_response();
        }
    };

    let result = async {
        let pending: PendingAuth = session
            .get(PENDING_AUTH_KEY)
            .await
            .map_err(|e| anyhow::anyhow!("session error: {}", e))?
            .ok_or_else(|| anyhow::anyhow!("no pending auth found"))?;

        if params.state.as_deref() != Some(&pending.state) {
            return Err(anyhow::anyhow!("state mismatch"));
        }
        // RFC 9207: the response must come from the server we sent the user to
        if params.iss.as_deref() != Some(&pending.authorization_server) {
            return Err(anyhow::anyhow!("issuer mismatch"));
        }
        session.remove::<PendingAuth>(PENDING_AUTH_KEY).await.ok();

        let tokens = state.oauth.exchange_code(&pending, &code).await?;

        // Fetch the user's profile record
        let dpop_session = DpopSession::new(
            &tokens.sub,
            &pending.pds_url,
            &tokens.access_token,
            &pending.dpop_private_key_pem,
            pending.dpop_public_jwk.clone(),
        );
        let agent = Agent::with_http_client(dpop_session, state.http_client.clone());
        let profile = agent
            .repo()
            .get_record::<ProfileRecord>(&tokens.sub, "app.bsky.actor.profile", "self")
            .await
            .ok()
            .map(|r| r.value); // Gracefully handle errors - profile is optional

        let user = AuthenticatedUser {
            did: tokens.sub,
            handle: pending.handle,
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            expires_at: chrono::Utc::now() + chrono::Duration::seconds(tokens.expires_in as i64),
            dpop_private_key_pem: pending.dpop_private_key_pem,
            dpop_public_jwk: pending.dpop_public_jwk,
            pds_url: pending.pds_url,
            profile,
        };

        // Track user in database
        if let Err(e) = db::upsert_user(&state.sqlite_pool, &user.did, &user.handle).await {
            tracing::error!("Failed to track user: {}", e);
        }

        // New session ID on login, to prevent session fixation
        session
            .cycle_id()
            .await
            .map_err(|e| anyhow::anyhow!("session error: {}", e))?;
        session
            .insert(USER_KEY, user)
            .await
            .map_err(|e| anyhow::anyhow!("session error: {}", e))?;

        Ok(())
    }
    .await;

    match result {
        Ok(()) => Redirect::to("/").into_response(),
        Err(e) => {
            tracing::error!("OAuth callback error: {}", e);
            let content = login_page(Some(&format!("Login failed: {}", e)));
            base_layout("Sign in | AtChef", content).into_response()
        }
    }
}

pub async fn logout(State(state): State<AppState>, session: Session) -> Redirect {
    if let Ok(Some(user)) = session.remove::<AuthenticatedUser>(USER_KEY).await {
        // Best effort: the local session is gone either way
        let result = async {
            let metadata = discovery::get_auth_server_metadata(&state.http_client, &user.pds_url).await?;
            state.oauth.revoke(&metadata, &user).await
        }
        .await;
        if let Err(e) = result {
            tracing::warn!("Failed to revoke tokens on logout: {}", e);
        }
    }
    Redirect::to("/")
}

#[derive(Serialize)]
pub struct ClientMetadata {
    client_id: String,
    client_name: String,
    client_uri: String,
    redirect_uris: Vec<String>,
    grant_types: Vec<String>,
    response_types: Vec<String>,
    scope: String,
    token_endpoint_auth_method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    token_endpoint_auth_signing_alg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    jwks: Option<jsonwebtoken::jwk::JwkSet>,
    application_type: String,
    dpop_bound_access_tokens: bool,
}

pub async fn client_metadata(State(state): State<AppState>) -> Json<ClientMetadata> {
    let key = state.oauth.key.as_ref();
    Json(ClientMetadata {
        client_id: state.oauth.client_id.clone(),
        client_name: "AtChef".to_string(),
        client_uri: state.base_url.clone(),
        redirect_uris: vec![state.oauth.redirect_uri.clone()],
        grant_types: vec!["authorization_code".to_string(), "refresh_token".to_string()],
        response_types: vec!["code".to_string()],
        scope: SCOPE.to_string(),
        token_endpoint_auth_method: if key.is_some() { "private_key_jwt" } else { "none" }.to_string(),
        token_endpoint_auth_signing_alg: key.map(|_| "ES256".to_string()),
        jwks: key.map(|k| jsonwebtoken::jwk::JwkSet { keys: vec![k.public_jwk.clone()] }),
        application_type: "web".to_string(),
        dpop_bound_access_tokens: true,
    })
}

// Removed RecipeForm - replaced with multipart parsing

#[derive(Debug)]
pub struct RecipeFormData {
    name: String,
    description: String,
    portions: u64,
    prep_time: u64,
    cook_time: u64,
    content: String,
    image: Option<(Vec<u8>, String)>, // (data, mime_type)
    language: String,                 // empty if not set
}

// Photos to parse aren't stored, so we allow a larger size than uploaded images.
pub const MAX_PARSE_IMAGE_SIZE_BYTES: usize = 8 * 1024 * 1024; // 8MB

/// Parse a recipe photo into form fields via Gemini. Returns JSON for the
/// new-recipe form to prefill. Does not store the image.
pub async fn parse_recipe_image(
    State(state): State<AppState>,
    session: Session,
    mut multipart: Multipart,
) -> Result<Json<crate::gemini::ParsedRecipe>, (StatusCode, String)> {
    // Require an authenticated user.
    match session.get::<AuthenticatedUser>(USER_KEY).await {
        Ok(Some(_)) => {}
        _ => return Err((StatusCode::UNAUTHORIZED, "Not signed in".to_string())),
    }

    let api_key = state.gemini_api_key.as_deref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "Photo parsing is not configured on this server".to_string(),
        )
    })?;

    // Read the image field.
    let mut image: Option<(Vec<u8>, String)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid upload: {}", e)))?
    {
        if field.name() == Some("image") {
            let content_type = field
                .content_type()
                .unwrap_or("application/octet-stream")
                .to_string();
            if !ALLOWED_IMAGE_TYPES.contains(&content_type.as_str()) {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "Only PNG, JPEG, and WebP images are allowed".to_string(),
                ));
            }
            let data = field
                .bytes()
                .await
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid upload: {}", e)))?;
            if data.len() > MAX_PARSE_IMAGE_SIZE_BYTES {
                return Err((
                    StatusCode::BAD_REQUEST,
                    format!(
                        "Image too large. Maximum size is {}MB",
                        MAX_PARSE_IMAGE_SIZE_BYTES / 1024 / 1024
                    ),
                ));
            }
            image = Some((data.to_vec(), content_type));
        } else {
            let _ = field.bytes().await;
        }
    }

    let (data, mime_type) = image.ok_or_else(|| {
        (StatusCode::BAD_REQUEST, "No image was uploaded".to_string())
    })?;

    let recipe = crate::gemini::parse_recipe_image(
        &state.http_client,
        api_key,
        &state.gemini_model,
        &data,
        &mime_type,
    )
    .await
    .map_err(|e| {
        tracing::error!("Recipe image parsing failed: {}", e);
        (StatusCode::UNPROCESSABLE_ENTITY, e.to_string())
    })?;

    Ok(Json(recipe))
}

#[derive(Deserialize)]
pub struct ParseLinkForm {
    url: String,
}

/// Parse the recipe on a linked page into form fields via Gemini. Returns JSON
/// for the new-recipe form to prefill, with the source credited in the description.
pub async fn parse_recipe_link(
    State(state): State<AppState>,
    session: Session,
    Form(form): Form<ParseLinkForm>,
) -> Result<Json<crate::gemini::ParsedRecipe>, (StatusCode, String)> {
    match session.get::<AuthenticatedUser>(USER_KEY).await {
        Ok(Some(_)) => {}
        _ => return Err((StatusCode::UNAUTHORIZED, "Not signed in".to_string())),
    }

    let api_key = state.gemini_api_key.as_deref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "Link parsing is not configured on this server".to_string(),
        )
    })?;

    let url = recipe_link::parse_link(&form.url).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    let (url, text) = recipe_link::read_link(&state.link_client, url).await.map_err(|e| {
        tracing::warn!("Reading recipe link failed: {:#}", e);
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "We couldn't read that page. Some sites block this. Try a screenshot of the recipe instead.".to_string(),
        )
    })?;

    let mut recipe = crate::gemini::parse_recipe_text(&state.http_client, api_key, &state.gemini_model, &text)
        .await
        .map_err(|e| {
            tracing::error!("Recipe link parsing failed: {}", e);
            (StatusCode::UNPROCESSABLE_ENTITY, e.to_string())
        })?;
    recipe.description = recipe_link::credit_source(&recipe.description, &url);

    Ok(Json(recipe))
}

pub async fn new_recipe_form(session: Session) -> Response {
    match session.get::<AuthenticatedUser>(USER_KEY).await {
        Ok(Some(user)) => {
            let content = recipe_form_page(&RecipeFields::EMPTY, None);
            base_layout_with_user("New Recipe | AtChef", content, Some(&user.handle)).into_response()
        }
        _ => Redirect::to("/login").into_response(),
    }
}

impl RecipeFormData {
    /// For showing the form again after an error, without losing what was typed.
    fn fields<'a>(&'a self, image_cid: Option<&'a str>) -> RecipeFields<'a> {
        RecipeFields {
            name: &self.name,
            description: &self.description,
            portions: self.portions,
            prep_time: self.prep_time,
            cook_time: self.cook_time,
            content: &self.content,
            image_cid,
            language: Some(&self.language),
        }
    }

    fn language(&self) -> Option<Language> {
        Language::new(self.language.clone()).ok()
    }
}

/// We couldn't read the form, but the browser still has it one step back.
fn invalid_form_page(error: &anyhow::Error, user_handle: &str) -> Response {
    let content = maud::html! {
        h1 { "That didn't save" }
        p class="error" { (error) }
        p { "Go back in your browser to fix it. What you wrote should still be there." }
    };
    let page = base_layout_with_user("Not saved | AtChef", content, Some(user_handle));
    (StatusCode::BAD_REQUEST, page).into_response()
}

async fn parse_recipe_multipart(mut multipart: Multipart) -> anyhow::Result<RecipeFormData> {
    let mut name = String::new();
    let mut description = String::new();
    let mut portions: u64 = 4;
    let mut prep_time: u64 = 15;
    let mut cook_time: u64 = 30;
    let mut content = String::new();
    let mut image: Option<(Vec<u8>, String)> = None;
    let mut language = String::new();

    while let Some(field) = multipart.next_field().await? {
        let field_name = field.name().unwrap_or("").to_string();
        
        match field_name.as_str() {
            "name" => {
                name = field.text().await?;
            }
            "description" => {
                description = field.text().await?;
            }
            "portions" => {
                if let Ok(val) = field.text().await?.parse::<u64>() {
                    portions = val;
                }
            }
            "prep_time" => {
                if let Ok(val) = field.text().await?.parse::<u64>() {
                    prep_time = val;
                }
            }
            "cook_time" => {
                if let Ok(val) = field.text().await?.parse::<u64>() {
                    cook_time = val;
                }
            }
            "content" => {
                content = field.text().await?;
            }
            "language" => {
                language = field.text().await?;
            }
            "recipe-image" => {
                if let Some(file_name) = field.file_name() {
                    if !file_name.is_empty() {
                        let content_type = field.content_type().unwrap_or("application/octet-stream").to_string();
                        
                        // Validate content type
                        if !ALLOWED_IMAGE_TYPES.contains(&content_type.as_str()) {
                            return Err(anyhow::anyhow!("Invalid image type. Only PNG, JPEG, and WebP are allowed"));
                        }
                        
                        let data = field.bytes().await?;
                        
                        // Validate file size
                        if data.len() > MAX_IMAGE_SIZE_BYTES {
                            return Err(anyhow::anyhow!("Image file too large. Maximum size is {}MB", MAX_IMAGE_SIZE_BYTES / 1_000_000));
                        }
                        
                        image = Some((data.to_vec(), content_type));
                    }
                }
            }
            _ => {
                let _ = field.bytes().await;
            }
        }
    }

    if name.trim().is_empty() {
        return Err(anyhow::anyhow!("Recipe name is required"));
    }
    if content.trim().is_empty() {
        return Err(anyhow::anyhow!("Recipe content is required"));
    }

    Ok(RecipeFormData {
        name: name.trim().to_string(),
        description: description.trim().to_string(),
        portions,
        prep_time,
        cook_time,
        content: content.trim().to_string(),
        image,
        language: language.trim().to_string(),
    })
}

pub async fn create_recipe(
    State(state): State<AppState>,
    session: Session,
    multipart: Multipart,
) -> Response {
    let mut user = match session.get::<AuthenticatedUser>(USER_KEY).await {
        Ok(Some(user)) => user,
        _ => return Redirect::to("/login").into_response(),
    };

    // Parse the multipart form data
    let form = match parse_recipe_multipart(multipart).await {
        Ok(form) => form,
        Err(e) => {
            tracing::error!("Failed to parse form data: {}", e);
            return invalid_form_page(&e, &user.handle);
        }
    };

    let result = async {
        let agent = refresh_and_build_agent(&mut user, &state, &session).await?;

        let created_at = atrium_api::types::string::Datetime::now();
        // Already have form.name available, no need for separate variable

        let portions = form.portions.max(1);
        let time = (form.prep_time + form.cook_time).max(1);
        let description = if form.description.trim().is_empty() { None } else { Some(form.description.trim().to_string()) };
        let prep_time = if form.prep_time > 0 { Some(form.prep_time) } else { None };
        let cook_time = if form.cook_time > 0 { Some(form.cook_time) } else { None };

        // Handle image upload if present
        let image_blob = if let Some((image_data, mime_type)) = form.image.clone() {
            tracing::info!("Uploading image blob, size: {} bytes, type: {}", image_data.len(), mime_type);
            match agent.repo().upload_blob(image_data, &mime_type).await {
                Ok(blob_ref) => {
                    tracing::info!("Image uploaded successfully with CID: {}", blob_ref.cid());
                    Some(blob_ref)
                }
                Err(e) => {
                    tracing::error!("Failed to upload image: {}", e);
                    return Err(anyhow::anyhow!("Failed to upload image: {}", e));
                }
            }
        } else {
            None
        };

        let converted_image = if let Some(ref blob) = image_blob {
            Some(convert_blob_ref(blob)?)
        } else {
            None
        };

        let record = RecordData {
            name: form.name.clone(),
            description,
            portions: std::num::NonZeroU64::new(portions).unwrap(),
            time: std::num::NonZeroU64::new(time).unwrap(),
            prep_time,
            cook_time,
            content: form.content.clone(),
            image: converted_image,
            language: form.language(),
            created_at: created_at.clone(),
        };

        let output = agent
            .repo()
            .create_record(&user.did, "eu.atchef.recipe", &record)
            .await?;

        Ok::<_, anyhow::Error>((output, created_at, form.name.clone(), record.content, portions as u32, time as u32, record.description, record.prep_time, record.cook_time, image_blob))
    }
    .await;

    match result {
        Ok((output, created_at, recipe_name, content, portions, time, description, prep_time, cook_time, original_blob)) => {
            let rkey = output.uri.split('/').last().unwrap_or("").to_string();
            let uri = output.uri.clone();

            // Save recipe to local database for caching
            if let Err(e) = db::save_recipe(
                &state.sqlite_pool,
                &uri,
                &user.did,
                &user.handle,
                &rkey,
                &recipe_name,
                &content,
                portions,
                time,
                created_at.as_str(),
                description.as_deref(),
                prep_time.map(|v| v as u32),
                cook_time.map(|v| v as u32),
                original_blob.as_ref().map(|img| img.cid()),
                original_blob.as_ref().map(|img| img.mime_type.as_str()),
                form.language().map(|language| language.as_ref().to_string()).as_deref(),
            ).await {
                tracing::error!("Failed to save recipe to local database cache: {}", e);
                // Recipe was successfully created in AT Protocol, but local caching failed
                // This is non-critical - the recipe will still be accessible via AT Protocol
                // and will be cached when accessed through the recipe view
            }

            Redirect::to(&format!("/profile/{}/recipe/{}", user.handle, rkey)).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to create recipe: {}", e);
            let content = recipe_form_page(&form.fields(None), Some(&format!("Failed to create recipe: {}", e)));
            base_layout_with_user("New Recipe | AtChef", content, Some(&user.handle)).into_response()
        }
    }
}

fn needs_refresh(user: &AuthenticatedUser) -> bool {
    chrono::Utc::now() + chrono::Duration::seconds(30) >= user.expires_at
}

async fn refresh_session(
    user: &mut AuthenticatedUser,
    state: &AppState,
    session: &Session,
) -> anyhow::Result<()> {
    let refresh_token = user
        .refresh_token
        .clone()
        .ok_or_else(|| anyhow::anyhow!("your session has expired, please sign in again"))?;
    let metadata = discovery::get_auth_server_metadata(&state.http_client, &user.pds_url).await?;

    let tokens = match state.oauth.refresh(&metadata, user, &refresh_token).await {
        Ok(tokens) => tokens,
        Err(e) => {
            // These mean the session is dead; anything else may be temporary
            if e.downcast_ref::<OAuthError>()
                .is_some_and(|e| matches!(e.error.as_str(), "invalid_grant" | "invalid_client"))
            {
                tracing::info!("Refresh rejected for {}: {}", user.did, e);
                session.remove::<AuthenticatedUser>(USER_KEY).await?;
                session.save().await?;
                return Err(anyhow::anyhow!("your session has expired, please sign in again"));
            }
            return Err(e);
        }
    };

    user.access_token = tokens.access_token;
    user.refresh_token = tokens.refresh_token.or(Some(refresh_token));
    user.expires_at = chrono::Utc::now() + chrono::Duration::seconds(tokens.expires_in as i64);
    session.insert(USER_KEY, &*user).await?;
    // Save now, before releasing the lock, rather than at the end of the request
    session.save().await?;
    Ok(())
}

pub async fn refresh_and_build_agent(
    user: &mut AuthenticatedUser,
    state: &AppState,
    session: &Session,
) -> anyhow::Result<Agent<DpopSession>> {
    if needs_refresh(user) {
        let lock = state
            .refresh_locks
            .lock()
            .unwrap()
            .entry(user.did.clone())
            .or_default()
            .clone();
        let _guard = lock.lock().await;

        // Another request may have refreshed while we waited for the lock
        session.load().await?;
        *user = session
            .get::<AuthenticatedUser>(USER_KEY)
            .await?
            .ok_or_else(|| anyhow::anyhow!("you have been signed out, please sign in again"))?;

        if needs_refresh(user) {
            refresh_session(user, state, session).await?;
        }
    }
    let dpop_session = DpopSession::new(
        &user.did,
        &user.pds_url,
        &user.access_token,
        &user.dpop_private_key_pem,
        user.dpop_public_jwk.clone(),
    );
    Ok(Agent::with_http_client(dpop_session, state.http_client.clone()))
}

pub async fn delete_recipe(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
) -> Response {
    let mut user = match session.get::<AuthenticatedUser>(USER_KEY).await {
        Ok(Some(u)) => u,
        _ => return Redirect::to("/login").into_response(),
    };
    if user.handle != handle {
        return StatusCode::FORBIDDEN.into_response();
    }
    let result = async {
        let agent = refresh_and_build_agent(&mut user, &state, &session).await?;
        agent.repo().delete_record(&user.did, "eu.atchef.recipe", &rkey).await?;
        db::delete_recipe(&state.sqlite_pool, &rkey, &user.did).await?;
        Ok::<_, anyhow::Error>(())
    }.await;
    match result {
        Ok(_) => Redirect::to(&format!("/profile/{}", handle)).into_response(),
        Err(e) => {
            tracing::error!("Failed to delete recipe: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

pub async fn edit_recipe_form(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
) -> Response {
    let user = match session.get::<AuthenticatedUser>(USER_KEY).await {
        Ok(Some(u)) => u,
        _ => return Redirect::to("/login").into_response(),
    };
    if user.handle != handle {
        return StatusCode::FORBIDDEN.into_response();
    }
    match db::get_recipe(&state.sqlite_pool, &handle, &rkey).await {
        Ok(Some(row)) => {
            let fields = RecipeFields {
                name: &row.name,
                description: row.description.as_deref().unwrap_or_default(),
                portions: row.portions.into(),
                prep_time: row.prep_time.unwrap_or(0).into(),
                cook_time: row.cook_time.unwrap_or(0).into(),
                content: &row.content,
                image_cid: row.image_cid.as_deref(),
                language: Some(row.language.as_deref().unwrap_or_default()),
            };
            let content = edit_recipe_form_page(&handle, &rkey, &fields, None);
            base_layout_with_user("Edit Recipe | AtChef", content, Some(&user.handle)).into_response()
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn update_recipe(
    State(state): State<AppState>,
    session: Session,
    Path((handle, rkey)): Path<(String, String)>,
    multipart: Multipart,
) -> Response {
    let mut user = match session.get::<AuthenticatedUser>(USER_KEY).await {
        Ok(Some(u)) => u,
        _ => return Redirect::to("/login").into_response(),
    };
    if user.handle != handle {
        return StatusCode::FORBIDDEN.into_response();
    }
    let form = match parse_recipe_multipart(multipart).await {
        Ok(f) => f,
        Err(e) => {
            return invalid_form_page(&e, &user.handle);
        }
    };
    let result = async {
        let agent = refresh_and_build_agent(&mut user, &state, &session).await?;

        let portions = form.portions.max(1);
        let time = (form.prep_time + form.cook_time).max(1);
        let description = if form.description.trim().is_empty() { None } else { Some(form.description.trim().to_string()) };
        let prep_time = if form.prep_time > 0 { Some(form.prep_time) } else { None };
        let cook_time = if form.cook_time > 0 { Some(form.cook_time) } else { None };

        // Existing recipe, to preserve created_at
        let existing = db::get_recipe(&state.sqlite_pool, &handle, &rkey).await?
            .ok_or_else(|| anyhow::anyhow!("Recipe not found"))?;

        let image_blob = if let Some((image_data, mime_type)) = form.image.clone() {
            let blob_ref = agent.repo().upload_blob(image_data, &mime_type).await?;
            Some(blob_ref)
        } else {
            None
        };
        let converted_image = if let Some(ref blob) = image_blob {
            Some(convert_blob_ref(blob)?)
        } else {
            // Keep the current image. Read it from the PDS, not our cache: whatever
            // we write here replaces the user's record.
            let current = agent
                .repo()
                .get_record::<serde_json::Value>(&user.did, "eu.atchef.recipe", &rkey)
                .await?;
            match current.value.get("image") {
                Some(image) => Some(serde_json::from_value(image.clone())?),
                None => None,
            }
        };

        let created_at = atrium_api::types::string::Datetime::new(
            existing.created_at.with_timezone(&chrono::FixedOffset::east_opt(0).unwrap())
        );

        let record = RecordData {
            name: form.name.clone(),
            description,
            portions: std::num::NonZeroU64::new(portions).unwrap(),
            time: std::num::NonZeroU64::new(time).unwrap(),
            prep_time,
            cook_time,
            content: form.content.clone(),
            image: converted_image,
            language: form.language(),
            created_at,
        };

        agent.repo().put_record(&user.did, "eu.atchef.recipe", &rkey, &record).await?;

        let uri = format!("at://{}/eu.atchef.recipe/{}", user.did, rkey);
        let image = record.image.as_ref().map(serde_json::to_value).transpose()?;
        let (image_cid, image_mime_type) = image_ref(image.as_ref());
        db::save_recipe(
            &state.sqlite_pool,
            &uri,
            &user.did,
            &user.handle,
            &rkey,
            &form.name,
            &form.content,
            portions as u32,
            time as u32,
            &existing.created_at.to_rfc3339(),
            record.description.as_deref(),
            record.prep_time.map(|v| v as u32),
            record.cook_time.map(|v| v as u32),
            image_cid.as_deref(),
            image_mime_type.as_deref(),
            form.language().map(|language| language.as_ref().to_string()).as_deref(),
        ).await?;

        Ok::<_, anyhow::Error>(())
    }.await;
    match result {
        Ok(_) => Redirect::to(&format!("/profile/{}/recipe/{}", handle, rkey)).into_response(),
        Err(e) => {
            tracing::error!("Failed to update recipe: {}", e);
            let saved = db::get_recipe(&state.sqlite_pool, &handle, &rkey).await.ok().flatten();
            let image_cid = saved.as_ref().and_then(|r| r.image_cid.as_deref());
            let content = edit_recipe_form_page(&handle, &rkey, &form.fields(image_cid), Some(&format!("Failed to update recipe: {}", e)));
            base_layout_with_user("Edit Recipe | AtChef", content, Some(&user.handle)).into_response()
        }
    }
}

pub async fn chefs(State(state): State<AppState>, session: Session) -> Markup {
    let users = db::get_all_users(&state.sqlite_pool)
        .await
        .unwrap_or_default();
    
    let user = session
        .get::<AuthenticatedUser>(USER_KEY)
        .await
        .ok()
        .flatten();
    
    let user_handle = user.map(|u| u.handle);
    let content = crate::views::chefs_page(&users);
    base_layout_with_user("Chefs | AtChef", content, user_handle.as_deref())
}

pub async fn font(Path(file): Path<String>) -> Response {
    let data: &'static [u8] = match file.as_str() {
        "fraunces.woff2" => include_bytes!("../fonts/fraunces.woff2"),
        "source-sans-3.woff2" => include_bytes!("../fonts/source-sans-3.woff2"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, "font/woff2"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        data,
    )
        .into_response()
}

pub async fn serve_blob(
    Path(cid): Path<String>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, StatusCode> {
    let data = match state.blob_cache.get(&cid).await {
        Ok(Some(cached_blob)) => cached_blob.data,
        // Cache miss - need to fetch from PDS and cache it
        Ok(None) => match fetch_and_cache_blob(&cid, &state).await {
            Ok(Some((data, _))) => data,
            Ok(None) => return Err(StatusCode::NOT_FOUND),
            Err(e) => {
                tracing::error!("Failed to fetch blob {}: {}", cid, e);
                return Err(StatusCode::INTERNAL_SERVER_ERROR);
            }
        },
        Err(e) => {
            tracing::error!("Blob cache error for {}: {}", cid, e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    // Blobs come from servers we don't control, so never trust their declared
    // type: HTML served from our domain could act as the signed-in user.
    let Some(content_type) = image_content_type(&data) else {
        return Err(StatusCode::NOT_FOUND);
    };
    Ok((
        [
            (header::CONTENT_TYPE, content_type.to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable".to_string()),
            (header::ETAG, format!("\"{}\"", cid)),
        ],
        data,
    ))
}

/// Detect the image types we allow from their file signature.
fn image_content_type(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

async fn fetch_and_cache_blob(
    cid: &str,
    state: &AppState,
) -> anyhow::Result<Option<(Vec<u8>, String)>> {
    // First, try to find which author_did has a recipe with this image_cid
    let author_did: Option<String> = sqlx::query_scalar(
        "SELECT author_did FROM recipes WHERE image_cid = ? LIMIT 1"
    )
    .bind(cid)
    .fetch_optional(&state.sqlite_pool)
    .await?;

    let Some(did) = author_did else {
        tracing::debug!("No recipe found with image CID: {}", cid);
        return Ok(None);
    };

    // Extract PDS host from DID - AT Protocol DIDs typically follow format: did:plc:xxxxx
    // We need to resolve the DID to get the PDS URL
    let pds_url = resolve_pds_for_did(&did, &state.http_client).await?;
    
    // Fetch blob from the PDS
    let blob_url = format!("{}/xrpc/com.atproto.sync.getBlob?did={}&cid={}", 
        pds_url, 
        urlencoding::encode(&did), 
        urlencoding::encode(cid)
    );

    tracing::debug!("Fetching blob from: {}", blob_url);
    
    match state.http_client.get(&blob_url).send().await {
        Ok(response) if response.status().is_success() => {
            let content_type = response
                .headers()
                .get("content-type")
                .and_then(|ct| ct.to_str().ok())
                .unwrap_or("application/octet-stream")
                .to_string();
                
            let data = response.bytes().await?;
            
            // Cache the blob for future requests
            if let Err(e) = state.blob_cache.store(cid, data.to_vec(), &content_type).await {
                tracing::warn!("Failed to cache blob {}: {}", cid, e);
            } else {
                tracing::debug!("Successfully cached blob: {}", cid);
            }
            
            Ok(Some((data.to_vec(), content_type)))
        }
        Ok(response) => {
            tracing::warn!("Failed to fetch blob {} from {}: HTTP {}", cid, pds_url, response.status());
            Ok(None)
        }
        Err(e) => {
            tracing::warn!("Error fetching blob {} from {}: {}", cid, pds_url, e);
            Ok(None)
        }
    }
}

/// Resolve a DID to find its PDS (Personal Data Server) URL
async fn resolve_pds_for_did(did: &str, client: &reqwest::Client) -> anyhow::Result<String> {
    // For did:plc: DIDs, resolve via the PLC directory
    if did.starts_with("did:plc:") {
        let plc_url = format!("https://plc.directory/{}", did);
        
        match client.get(&plc_url).send().await {
            Ok(response) if response.status().is_success() => {
                if let Ok(doc) = response.json::<serde_json::Value>().await {
                    // Look for PDS service endpoint in the DID document
                    if let Some(services) = doc.get("service").and_then(|s| s.as_array()) {
                        for service in services {
                            if let (Some(service_type), Some(endpoint)) = (
                                service.get("type").and_then(|t| t.as_str()),
                                service.get("serviceEndpoint").and_then(|e| e.as_str())
                            ) {
                                if service_type == "AtprotoPersonalDataServer" {
                                    return Ok(endpoint.to_string());
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    
    // For did:web: DIDs, extract hostname directly
    if did.starts_with("did:web:") {
        let hostname = did.strip_prefix("did:web:").unwrap_or("");
        return Ok(format!("https://{}", hostname));
    }
    
    // Fallback to common PDS instances
    tracing::debug!("Could not resolve PDS for DID {}, trying common instances", did);
    
    // Try bsky.social first as it's the most common
    Ok("https://bsky.social".to_string())
}

// ── Admin ────────────────────────────────────────────────────────────────────

const ADMIN_SESSION_KEY: &str = "admin_authed";

async fn is_admin_authed(session: &Session) -> bool {
    matches!(session.get::<bool>(ADMIN_SESSION_KEY).await, Ok(Some(true)))
}

pub async fn admin_page(State(state): State<AppState>, session: Session) -> Response {
    if state.admin_token.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !is_admin_authed(&session).await {
        let content = crate::views::admin_login_page(None);
        return base_layout("Admin | AtChef", content).into_response();
    }
    let recipe_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recipes")
        .fetch_one(&state.sqlite_pool)
        .await
        .unwrap_or(0);
    let blob_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM blob_cache")
        .fetch_one(&state.sqlite_pool)
        .await
        .unwrap_or(0);
    let content = crate::views::admin_dashboard_page(recipe_count, blob_count);
    base_layout("Admin | AtChef", content).into_response()
}

#[derive(Deserialize)]
pub struct AdminLoginForm {
    token: String,
}

pub async fn admin_login(
    State(state): State<AppState>,
    session: Session,
    Form(form): Form<AdminLoginForm>,
) -> Response {
    let Some(ref expected) = state.admin_token else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Unconditional delay — makes brute forcing infeasible
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    if form.token == *expected {
        let _ = session.insert(ADMIN_SESSION_KEY, true).await;
        Redirect::to("/admin").into_response()
    } else {
        let content = crate::views::admin_login_page(Some("Invalid token."));
        base_layout("Admin | AtChef", content).into_response()
    }
}

/// All recipe rkeys in a user's repo. Fails unless every page could be read.
async fn list_recipe_rkeys(
    client: &reqwest::Client,
    pds_url: &str,
    did: &str,
) -> anyhow::Result<std::collections::HashSet<String>> {
    #[derive(Deserialize)]
    struct ListRecord { uri: String }
    #[derive(Deserialize)]
    struct ListResponse { records: Vec<ListRecord>, cursor: Option<String> }

    let mut rkeys = std::collections::HashSet::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut url = format!(
            "{}/xrpc/com.atproto.repo.listRecords?repo={}&collection=eu.atchef.recipe&limit=100",
            pds_url.trim_end_matches('/'),
            urlencoding::encode(did),
        );
        if let Some(c) = &cursor {
            url.push_str(&format!("&cursor={}", urlencoding::encode(c)));
        }
        let page: ListResponse = client.get(&url).send().await?.error_for_status()?.json().await?;
        if page.records.is_empty() {
            return Ok(rkeys);
        }
        rkeys.extend(page.records.iter().filter_map(|r| r.uri.split('/').last()).map(String::from));
        if page.cursor.is_none() {
            return Ok(rkeys);
        }
        cursor = page.cursor;
    }
}

pub async fn admin_cleanup(State(state): State<AppState>, session: Session) -> Response {
    if state.admin_token.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !is_admin_authed(&session).await {
        return Redirect::to("/admin").into_response();
    }

    #[derive(sqlx::FromRow)]
    struct AuthorRow { author_did: String, author_handle: String }

    let authors = sqlx::query_as::<_, AuthorRow>(
        "SELECT DISTINCT author_did, author_handle FROM recipes"
    )
    .fetch_all(&state.sqlite_pool)
    .await
    .unwrap_or_default();

    let mut deleted = 0usize;
    let mut errors: Vec<String> = Vec::new();

    for author in &authors {
        let pds_url = match discovery::get_pds_url(&state.http_client, &author.author_did).await {
            Ok(u) => u,
            Err(e) => {
                errors.push(format!("{}: failed to resolve PDS — {}", author.author_handle, e));
                continue;
            }
        };

        // Without the complete list we can't tell which recipes are stale
        let valid_rkeys = match list_recipe_rkeys(&state.http_client, &pds_url, &author.author_did).await {
            Ok(rkeys) => rkeys,
            Err(e) => {
                errors.push(format!("{}: skipped — {}", author.author_handle, e));
                continue;
            }
        };

        // Find local rkeys that no longer exist on PDS
        let local: Vec<String> = sqlx::query_scalar(
            "SELECT rkey FROM recipes WHERE author_did = ?"
        )
        .bind(&author.author_did)
        .fetch_all(&state.sqlite_pool)
        .await
        .unwrap_or_default();

        for rkey in local {
            if !valid_rkeys.contains(&rkey) {
                if let Err(e) = db::delete_recipe(&state.sqlite_pool, &rkey, &author.author_did).await {
                    errors.push(format!("failed to delete {}/{}: {}", author.author_handle, rkey, e));
                } else {
                    deleted += 1;
                }
            }
        }
    }

    let content = crate::views::admin_cleanup_result_page(authors.len(), deleted, &errors);
    base_layout("Admin | AtChef", content).into_response()
}

pub async fn admin_fix_image_cache(State(state): State<AppState>, session: Session) -> Response {
    if state.admin_token.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !is_admin_authed(&session).await {
        return Redirect::to("/admin").into_response();
    }
    let result = sqlx::query(
        "DELETE FROM recipes WHERE image_cid IS NULL AND image_mime_type IS NOT NULL"
    )
    .execute(&state.sqlite_pool)
    .await;

    let content = match result {
        Ok(r) => crate::views::admin_simple_result_page(
            "Fix image cache",
            &format!("Removed {} stale entries. They will be re-fetched from the PDS on next view.", r.rows_affected()),
        ),
        Err(e) => crate::views::admin_simple_result_page("Fix image cache", &format!("Error: {}", e)),
    };
    base_layout("Admin | AtChef", content).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::get, Router};
    use std::collections::HashMap;

    #[test]
    fn only_real_images_get_a_content_type() {
        assert_eq!(image_content_type(b"\x89PNG\r\n\x1a\n..."), Some("image/png"));
        assert_eq!(image_content_type(b"\xff\xd8\xff\xe0..."), Some("image/jpeg"));
        assert_eq!(image_content_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(image_content_type(b"<script>alert(1)</script>"), None);
        assert_eq!(image_content_type(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
        assert_eq!(image_content_type(b"RIFF"), None);
    }

    #[tokio::test]
    async fn listing_rkeys_reads_every_page_or_fails() {
        // Two pages for did:ok; the second page fails for did:broken
        async fn list(Query(q): Query<HashMap<String, String>>) -> Response {
            match (q["repo"].as_str(), q.get("cursor").map(String::as_str)) {
                (_, None) => Json(serde_json::json!({"records": [{"uri": "at://x/c/one"}], "cursor": "next"})).into_response(),
                ("did:ok", Some("next")) => Json(serde_json::json!({"records": [{"uri": "at://x/c/two"}]})).into_response(),
                _ => StatusCode::BAD_GATEWAY.into_response(),
            }
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let pds = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new().route("/xrpc/com.atproto.repo.listRecords", get(list));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let client = reqwest::Client::new();
        let rkeys = list_recipe_rkeys(&client, &pds, "did:ok").await.unwrap();
        assert_eq!(rkeys, ["one".to_string(), "two".to_string()].into());
        assert!(list_recipe_rkeys(&client, &pds, "did:broken").await.is_err());
    }

    #[test]
    fn existing_image_survives_an_edit_unchanged() {
        let image = serde_json::json!({
            "$type": "blob",
            "ref": { "$link": "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku" },
            "mimeType": "image/png",
            "size": 4321,
        });
        let blob: atrium_api::types::BlobRef = serde_json::from_value(image.clone()).unwrap();
        assert_eq!(serde_json::to_value(&blob).unwrap(), image);
    }
}
