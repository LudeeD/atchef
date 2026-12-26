pub mod client;
pub mod discovery;
pub mod dpop;
pub mod pkce;
pub mod session;
pub mod state;

pub use client::{ClientKey, OAuthClient, OAuthError};
pub use session::DpopSession;
pub use state::{AuthenticatedUser, PendingAuth};

/// One lock per account. Refresh tokens are single-use, so two concurrent
/// refreshes would invalidate the session.
pub type RefreshLocks = std::sync::Arc<
    std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
>;
