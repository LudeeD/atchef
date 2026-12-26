//! Requests to atproto OAuth authorization servers.
//!
//! Spec: https://atproto.com/specs/oauth

use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jsonwebtoken::{
    encode,
    jwk::{AlgorithmParameters, Jwk, KeyAlgorithm, PublicKeyUse},
    Algorithm, EncodingKey, Header,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::discovery::AuthServerMetadata;
use super::dpop;

/// The recipe permissions, and the wording people see when approving them, come from
/// lexicons/eu/atchef/authManageRecipes.json. Publish changes with `goat lex publish`.
/// Permission sets can't include blobs, so image uploads are asked for separately.
pub const SCOPE: &str = "atproto include:eu.atchef.authManageRecipes blob?accept=image/*";

const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";

/// Key that authenticates AtChef itself, making it a "confidential client".
/// Not to be confused with the per-session DPoP keys.
#[derive(Clone)]
pub struct ClientKey {
    private_key_pem: String,
    kid: String,
    pub public_jwk: Jwk,
}

impl ClientKey {
    pub fn from_pem(private_key_pem: String) -> Result<Self> {
        let mut public_jwk = dpop::public_jwk_from_pem(&private_key_pem)?;
        let kid = thumbprint(&public_jwk)?;
        public_jwk.common.key_id = Some(kid.clone());
        public_jwk.common.key_algorithm = Some(KeyAlgorithm::ES256);
        public_jwk.common.public_key_use = Some(PublicKeyUse::Signature);
        Ok(Self { private_key_pem, kid, public_jwk })
    }

    fn create_assertion(&self, client_id: &str, issuer: &str) -> Result<String> {
        #[derive(Serialize)]
        struct Claims<'a> {
            iss: &'a str,
            sub: &'a str,
            aud: &'a str,
            jti: String,
            iat: i64,
            exp: i64,
        }

        let now = chrono::Utc::now().timestamp();
        let claims = Claims {
            iss: client_id,
            sub: client_id,
            aud: issuer,
            jti: uuid::Uuid::new_v4().to_string(),
            iat: now,
            exp: now + 60,
        };
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(self.kid.clone());
        let key = EncodingKey::from_ec_pem(self.private_key_pem.as_bytes())
            .context("invalid client key")?;
        encode(&header, &claims, &key).context("failed to sign client assertion")
    }
}

/// RFC 7638 thumbprint, used as a stable key ID.
fn thumbprint(jwk: &Jwk) -> Result<String> {
    let AlgorithmParameters::EllipticCurve(ec) = &jwk.algorithm else {
        return Err(anyhow!("client key must be an EC key"));
    };
    let canonical = format!(r#"{{"crv":"P-256","kty":"EC","x":"{}","y":"{}"}}"#, ec.x, ec.y);
    Ok(URL_SAFE_NO_PAD.encode(Sha256::digest(canonical.as_bytes())))
}

#[derive(Debug, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: u64,
    pub sub: String,
    token_type: String,
    scope: String,
}

impl TokenResponse {
    /// The server must have authorized the account we expect. Without this check
    /// a malicious server could sign its user in as anyone.
    fn verify(self, expected_did: &str) -> Result<Self> {
        if self.sub != expected_did {
            return Err(anyhow!("authorization server returned a different account"));
        }
        if !self.token_type.eq_ignore_ascii_case("DPoP") {
            return Err(anyhow!("authorization server did not return a DPoP token"));
        }
        if !self.scope.split(' ').any(|s| s == "atproto") {
            return Err(anyhow!("the atproto scope was not granted"));
        }
        Ok(self)
    }
}

/// An error response from the authorization server, as opposed to a network failure.
#[derive(Debug)]
pub struct OAuthError {
    pub status: u16,
    pub error: String,
    pub description: String,
}

impl std::fmt::Display for OAuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}) {}", self.error, self.status, self.description)
    }
}

impl std::error::Error for OAuthError {}

#[derive(Clone)]
pub struct OAuthClient {
    pub http: reqwest::Client,
    pub client_id: String,
    pub redirect_uri: String,
    /// `None` for localhost development, which only supports public clients.
    pub key: Option<ClientKey>,
}

impl OAuthClient {
    /// Pushed Authorization Request. Returns the `request_uri`.
    pub async fn push_authorization_request(
        &self,
        server: &AuthServerMetadata,
        dpop_key: &dpop::DpopKeyPair,
        state: &str,
        code_challenge: &str,
        login_hint: &str,
    ) -> Result<String> {
        #[derive(Deserialize)]
        struct ParResponse {
            request_uri: String,
        }

        let response = self
            .post_form(
                &server.pushed_authorization_request_endpoint,
                &server.issuer,
                &dpop_key.private_key_pem,
                &dpop_key.public_jwk,
                &[
                    ("response_type", "code"),
                    ("redirect_uri", &self.redirect_uri),
                    ("state", state),
                    ("code_challenge", code_challenge),
                    ("code_challenge_method", "S256"),
                    ("scope", SCOPE),
                    ("login_hint", login_hint),
                ],
            )
            .await?;
        let par: ParResponse = response.json().await.context("invalid PAR response")?;
        Ok(par.request_uri)
    }

    pub async fn exchange_code(
        &self,
        pending: &super::PendingAuth,
        code: &str,
    ) -> Result<TokenResponse> {
        let response = self
            .post_form(
                &pending.token_endpoint,
                &pending.authorization_server,
                &pending.dpop_private_key_pem,
                &pending.dpop_public_jwk,
                &[
                    ("grant_type", "authorization_code"),
                    ("code", code),
                    ("redirect_uri", &self.redirect_uri),
                    ("code_verifier", &pending.code_verifier),
                ],
            )
            .await?;
        let tokens: TokenResponse = response.json().await.context("invalid token response")?;
        tokens.verify(&pending.did)
    }

    pub async fn refresh(
        &self,
        server: &AuthServerMetadata,
        user: &super::AuthenticatedUser,
        refresh_token: &str,
    ) -> Result<TokenResponse> {
        let response = self
            .post_form(
                &server.token_endpoint,
                &server.issuer,
                &user.dpop_private_key_pem,
                &user.dpop_public_jwk,
                &[("grant_type", "refresh_token"), ("refresh_token", refresh_token)],
            )
            .await?;
        let tokens: TokenResponse = response.json().await.context("invalid token response")?;
        tokens.verify(&user.did)
    }

    pub async fn revoke(
        &self,
        server: &AuthServerMetadata,
        user: &super::AuthenticatedUser,
    ) -> Result<()> {
        let Some(endpoint) = &server.revocation_endpoint else {
            return Ok(());
        };
        let token = user.refresh_token.as_deref().unwrap_or(&user.access_token);
        self.post_form(
            endpoint,
            &server.issuer,
            &user.dpop_private_key_pem,
            &user.dpop_public_jwk,
            &[("token", token)],
        )
        .await?;
        Ok(())
    }

    /// POST a form with DPoP and client authentication, retrying once if the
    /// server asks for a DPoP nonce.
    async fn post_form(
        &self,
        url: &str,
        issuer: &str,
        dpop_private_key_pem: &str,
        dpop_public_jwk: &Jwk,
        params: &[(&str, &str)],
    ) -> Result<reqwest::Response> {
        let mut nonce: Option<String> = None;
        loop {
            let proof = dpop::create_proof(
                dpop_private_key_pem,
                dpop_public_jwk,
                "POST",
                url,
                nonce.as_deref(),
                None,
            )?;

            let mut form = params.to_vec();
            form.push(("client_id", &self.client_id));
            // Signed per attempt: assertions are single-use.
            let assertion = match &self.key {
                Some(key) => Some(key.create_assertion(&self.client_id, issuer)?),
                None => None,
            };
            if let Some(assertion) = &assertion {
                form.push(("client_assertion_type", ASSERTION_TYPE));
                form.push(("client_assertion", assertion));
            }

            let response = self.http.post(url).header("DPoP", proof).form(&form).send().await?;
            if response.status().is_success() {
                return Ok(response);
            }

            #[derive(Default, Deserialize)]
            struct ErrorBody {
                #[serde(default)]
                error: String,
                #[serde(default)]
                error_description: String,
            }
            let status = response.status().as_u16();
            let new_nonce = response
                .headers()
                .get("dpop-nonce")
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            let body: ErrorBody = response.json().await.unwrap_or_default();

            if body.error == "use_dpop_nonce" && nonce.is_none() && new_nonce.is_some() {
                nonce = new_nonce;
                continue;
            }
            return Err(OAuthError {
                status,
                error: body.error,
                description: body.error_description,
            }
            .into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{extract::State, http::{HeaderMap, StatusCode}, response::IntoResponse, routing::post, Form, Json, Router};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    fn tokens(sub: &str, token_type: &str, scope: &str) -> TokenResponse {
        serde_json::from_value(serde_json::json!({
            "access_token": "a", "refresh_token": "r", "expires_in": 300,
            "sub": sub, "token_type": token_type, "scope": scope,
        }))
        .unwrap()
    }

    #[test]
    fn token_response_must_match_the_expected_account() {
        assert!(tokens("did:plc:me", "DPoP", SCOPE).verify("did:plc:me").is_ok());
        assert!(tokens("did:plc:victim", "DPoP", SCOPE).verify("did:plc:me").is_err());
        assert!(tokens("did:plc:me", "Bearer", SCOPE).verify("did:plc:me").is_err());
        assert!(tokens("did:plc:me", "DPoP", "repo:atproto").verify("did:plc:me").is_err());
    }

    fn claims(jwt: &str) -> serde_json::Value {
        let payload = URL_SAFE_NO_PAD.decode(jwt.split('.').nth(1).unwrap()).unwrap();
        serde_json::from_slice(&payload).unwrap()
    }

    #[tokio::test]
    async fn retries_with_nonce_and_a_fresh_verifiable_assertion() {
        type Seen = Arc<Mutex<Vec<(serde_json::Value, String)>>>;
        async fn token(
            State(seen): State<Seen>,
            headers: HeaderMap,
            Form(form): Form<HashMap<String, String>>,
        ) -> impl IntoResponse {
            let proof = claims(headers["dpop"].to_str().unwrap());
            let has_nonce = proof["nonce"] == "n1";
            seen.lock().unwrap().push((proof, form["client_assertion"].clone()));
            if has_nonce {
                (StatusCode::OK, [("dpop-nonce", "n1")], Json(serde_json::json!({})))
            } else {
                (StatusCode::BAD_REQUEST, [("dpop-nonce", "n1")], Json(serde_json::json!({"error": "use_dpop_nonce"})))
            }
        }

        let seen = Seen::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/token", listener.local_addr().unwrap());
        let app = Router::new().route("/token", post(token)).with_state(seen.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let key = ClientKey::from_pem(dpop::generate_keypair().unwrap().private_key_pem).unwrap();
        let session_key = dpop::generate_keypair().unwrap();
        let client = OAuthClient {
            http: reqwest::Client::new(),
            client_id: "https://app.test/client-metadata.json".into(),
            redirect_uri: "https://app.test/oauth/callback".into(),
            key: Some(key.clone()),
        };
        client
            .post_form(&url, "https://issuer.test", &session_key.private_key_pem, &session_key.public_jwk, &[])
            .await
            .unwrap();

        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_ne!(seen[0].0["jti"], seen[1].0["jti"]);
        assert_ne!(claims(&seen[0].1)["jti"], claims(&seen[1].1)["jti"]);

        let mut validation = jsonwebtoken::Validation::new(Algorithm::ES256);
        validation.set_audience(&["https://issuer.test"]);
        validation.set_issuer(&[&client.client_id]);
        let decoding_key = jsonwebtoken::DecodingKey::from_jwk(&key.public_jwk).unwrap();
        let decoded = jsonwebtoken::decode::<serde_json::Value>(&seen[1].1, &decoding_key, &validation).unwrap();
        assert_eq!(decoded.header.kid, key.public_jwk.common.key_id);
        assert_eq!(decoded.claims["sub"], client.client_id);
    }
}
