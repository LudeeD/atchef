use anyhow::Context;
use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, post},
};
use sqlx::SqlitePool;
use std::sync::Arc;
use tower_sessions::{Expiry, SessionManagerLayer, cookie::time::Duration as CookieDuration};
use tower_sessions_sqlx_store::SqliteStore;
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod blob_cache;
mod db;
mod gemini;
mod handlers;
#[allow(dead_code)]
mod lexicons;
mod lists;
mod models;
mod oauth;
mod recipe_link;
mod sync;
mod views;

#[derive(Clone)]
pub struct AppState {
    pub http_client: reqwest::Client,
    /// For links typed in by users
    pub link_client: reqwest::Client,
    pub base_url: String,
    pub oauth: oauth::OAuthClient,
    pub refresh_locks: oauth::RefreshLocks,
    pub sqlite_pool: SqlitePool,
    pub blob_cache: Arc<blob_cache::BlobCacheService>,
    pub admin_token: Option<String>,
    pub gemini_api_key: Option<String>,
    pub gemini_model: String,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("{}=debug", env!("CARGO_CRATE_NAME")).into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let db_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "sessions.db".to_string());
    let database_url = format!("sqlite://{}?mode=rwc", db_path);
    info!("DATABASE_PATH: {}", db_path);
    let sqlite_pool = sqlx::sqlite::SqlitePool::connect(&database_url)
        .await
        .context("failed to connect to SQLite session database")
        .unwrap();
    let session_store = SqliteStore::new(sqlite_pool.clone());
    session_store
        .migrate()
        .await
        .context("failed to migrate session database")
        .unwrap();

    db::init_db(&sqlite_pool)
        .await
        .context("failed to initialize recipe database")
        .unwrap();
    let session_layer = SessionManagerLayer::new(session_store)
        .with_same_site(tower_sessions::cookie::SameSite::Lax)
        // Matches the maximum refresh token lifetime for confidential clients
        .with_expiry(Expiry::OnInactivity(CookieDuration::days(180)));

    let base_url =
        std::env::var("BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:3000".to_string());
    let secure_cookies = base_url.starts_with("https://");
    let is_loopback = base_url.starts_with("http://localhost") || base_url.starts_with("http://127.0.0.1");
    let redirect_uri = format!("{}/oauth/callback", base_url);
    let client_id = if is_loopback {
        format!(
            "http://localhost?redirect_uri={}&scope={}",
            urlencoding::encode(&redirect_uri),
            urlencoding::encode(oauth::client::SCOPE),
        )
    } else {
        format!("{}/client-metadata.json", base_url)
    };
    info!("BASE_URL:      {}", base_url);
    info!("CLIENT_ID:     {}", client_id);
    info!("Secure cookies: {}", secure_cookies);

    let session_layer = session_layer.with_secure(secure_cookies);

    // Authorization servers only accept public clients on localhost
    let client_key = if is_loopback {
        None
    } else {
        let pem = db::get_or_create_client_key(&sqlite_pool)
            .await
            .context("failed to load OAuth client key")
            .unwrap();
        Some(oauth::ClientKey::from_pem(pem).unwrap())
    };

    // Most URLs we fetch come from user-controlled identity documents
    let http_client = reqwest::Client::builder()
        .https_only(true)
        .timeout(std::time::Duration::from_secs(60))
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .context("failed to build HTTP client")
        .unwrap();

    // Initialize blob cache service
    let cache_size_mb = std::env::var("BLOB_CACHE_SIZE_MB")
        .unwrap_or_else(|_| "200".to_string())
        .parse::<u64>()
        .unwrap_or(200);
    let blob_cache = Arc::new(blob_cache::BlobCacheService::new(
        Arc::new(sqlite_pool.clone()),
        cache_size_mb,
    ));

    let admin_token = std::env::var("ADMIN_TOKEN").ok();
    if admin_token.is_none() {
        info!("ADMIN_TOKEN not set — admin routes disabled");
    }

    let state = AppState {
        oauth: oauth::OAuthClient {
            http: http_client.clone(),
            client_id,
            redirect_uri,
            key: client_key,
        },
        refresh_locks: Default::default(),
        http_client,
        link_client: recipe_link::build_client()
            .context("failed to build link client")
            .unwrap(),
        base_url,
        sqlite_pool,
        blob_cache,
        admin_token,
        gemini_api_key: std::env::var("GEMINI_API_KEY").ok().filter(|k| !k.is_empty()),
        gemini_model: std::env::var("GEMINI_MODEL")
            .unwrap_or_else(|_| "gemini-2.5-flash-lite".to_string()),
    };

    tokio::spawn(sync::run(state.http_client.clone(), state.sqlite_pool.clone()));

    let app = Router::new()
        .route("/", get(handlers::home))
        .route("/profile/{handle}", get(handlers::public_profile))
        .route("/profile/{handle}/recipe/{rkey}", get(handlers::recipe))
        .route("/profile/{handle}/recipe/{rkey}/delete", post(handlers::delete_recipe))
        .route("/profile/{handle}/recipe/{rkey}/lists", post(lists::save_recipe_lists))
        .route("/list/new", get(lists::new_form).post(lists::create))
        .route("/profile/{handle}/list/{rkey}", get(lists::show))
        .route("/profile/{handle}/list/{rkey}/edit", get(lists::edit_form).post(lists::update))
        .route("/profile/{handle}/list/{rkey}/remove", post(lists::remove_recipe))
        .route("/profile/{handle}/list/{rkey}/delete", post(lists::delete))
        .route(
            "/profile/{handle}/recipe/{rkey}/edit",
            get(handlers::edit_recipe_form).post(handlers::update_recipe),
        )
        .route("/fonts/{file}", get(handlers::font))
        .route("/blob/{cid}", get(handlers::serve_blob))
        .route(
            "/recipe/new",
            get(handlers::new_recipe_form).post(handlers::create_recipe),
        )
        .route(
            "/recipe/parse-image",
            // Axum's default limit is 2MB; allow some extra for the multipart framing
            post(handlers::parse_recipe_image)
                .layer(DefaultBodyLimit::max(handlers::MAX_PARSE_IMAGE_SIZE_BYTES + 64 * 1024)),
        )
        .route("/recipe/parse-link", post(handlers::parse_recipe_link))
        .route(
            "/login",
            get(handlers::login_page_handler).post(handlers::login_start),
        )
        .route("/oauth/callback", get(handlers::oauth_callback))
        .route("/logout", post(handlers::logout))
        .route("/profile", get(handlers::profile))
        .route("/chefs", get(handlers::chefs))
        .route("/admin", get(handlers::admin_page).post(handlers::admin_login))
        .route("/admin/cleanup", post(handlers::admin_cleanup))
        .route("/admin/fix-image-cache", post(handlers::admin_fix_image_cache))
        .route("/client-metadata.json", get(handlers::client_metadata))
        .route(
            "/.well-known/oauth-client-metadata",
            get(handlers::client_metadata),
        )
        .fallback(handlers::page_not_found)
        .layer(session_layer)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000")
        .await
        .context("failed to bind TcpListener")
        .unwrap();

    info!("Starting server at 0.0.0.0:3000");
    axum::serve(listener, app).await.unwrap();
}
