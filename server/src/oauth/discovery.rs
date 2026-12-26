use anyhow::{anyhow, Context, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct AuthServerMetadata {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub pushed_authorization_request_endpoint: String,
    pub revocation_endpoint: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DidDocument {
    id: String,
    service: Option<Vec<DidService>>,
    #[serde(rename = "alsoKnownAs")]
    also_known_as: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct DidService {
    #[allow(dead_code)]
    id: String,
    #[serde(rename = "type")]
    service_type: String,
    #[serde(rename = "serviceEndpoint")]
    service_endpoint: String,
}

#[derive(Debug, Deserialize)]
struct ResolveHandleResponse {
    did: String,
}

/// An account whose handle and DID have been verified against each other.
pub struct Identity {
    pub did: String,
    pub pds_url: String,
}

/// Resolve a handle for login. The DID document must claim the handle back,
/// otherwise anyone could point their domain at someone else's account.
pub async fn resolve_identity(client: &reqwest::Client, handle: &str) -> Result<Identity> {
    if !is_valid_handle(handle) {
        return Err(anyhow!("that is not a valid handle"));
    }
    let did = resolve_handle(client, handle).await?;
    let doc = fetch_did_document(client, &did).await?;
    if doc.id != did {
        return Err(anyhow!("DID document does not match the account"));
    }
    if !claims_handle(&doc, handle) {
        return Err(anyhow!("the account does not claim the handle {}", handle));
    }
    let pds_url = pds_from_document(doc)?;
    Ok(Identity { did, pds_url })
}

/// Handles are plain domain names. This also stops login input from smuggling
/// ports, paths or IP addresses into the URLs we fetch.
fn is_valid_handle(handle: &str) -> bool {
    let labels: Vec<&str> = handle.split('.').collect();
    handle.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !label.starts_with('-')
                && !label.ends_with('-')
        })
        && labels.last().is_some_and(|tld| tld.starts_with(|c: char| c.is_ascii_alphabetic()))
}

fn claims_handle(doc: &DidDocument, handle: &str) -> bool {
    // Only the first at:// entry counts as the account's handle
    doc.also_known_as
        .iter()
        .flatten()
        .find_map(|uri| uri.strip_prefix("at://"))
        .is_some_and(|claimed| claimed.eq_ignore_ascii_case(handle))
}

/// Resolve a handle to a DID
pub async fn resolve_handle(client: &reqwest::Client, handle: &str) -> Result<String> {
    // Try HTTPS method first (works for custom domain handles)
    let https_url = format!("https://{}/.well-known/atproto-did", handle);
    if let Ok(response) = client.get(&https_url).send().await {
        if response.status().is_success() {
            if let Ok(text) = response.text().await {
                let did = text.trim().to_string();
                if did.starts_with("did:") {
                    return Ok(did);
                }
            }
        }
    }

    // Fall back to Bluesky public API (works for *.bsky.social handles)
    let api_url = format!(
        "https://public.api.bsky.app/xrpc/com.atproto.identity.resolveHandle?handle={}",
        urlencoding::encode(handle)
    );
    let response = client
        .get(&api_url)
        .send()
        .await
        .context("failed to resolve handle")?;

    if !response.status().is_success() {
        return Err(anyhow!("handle resolution failed: {}", response.status()));
    }

    let data: ResolveHandleResponse = response.json().await.context("failed to parse response")?;
    Ok(data.did)
}

/// Resolve a DID to a handle via the DID document's alsoKnownAs field
pub async fn resolve_did_to_handle(client: &reqwest::Client, did: &str) -> Result<String> {
    let doc = fetch_did_document(client, did).await?;
    let also_known_as = doc.also_known_as.ok_or_else(|| anyhow!("no alsoKnownAs in DID document"))?;
    let at_uri = also_known_as.into_iter().next().ok_or_else(|| anyhow!("alsoKnownAs is empty"))?;
    at_uri
        .strip_prefix("at://")
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("alsoKnownAs entry is not an at:// URI: {}", at_uri))
}

/// Get the PDS URL from a DID document
pub async fn get_pds_url(client: &reqwest::Client, did: &str) -> Result<String> {
    pds_from_document(fetch_did_document(client, did).await?)
}

fn pds_from_document(doc: DidDocument) -> Result<String> {
    let services = doc.service.ok_or_else(|| anyhow!("no services in DID document"))?;

    for service in services {
        if service.service_type == "AtprotoPersonalDataServer" {
            return Ok(service.service_endpoint);
        }
    }

    Err(anyhow!("no PDS service found in DID document"))
}

async fn fetch_did_document(client: &reqwest::Client, did: &str) -> Result<DidDocument> {
    let url = if did.starts_with("did:plc:") {
        format!("https://plc.directory/{}", did)
    } else if did.starts_with("did:web:") {
        let domain = did.strip_prefix("did:web:").unwrap();
        format!("https://{}/.well-known/did.json", domain)
    } else {
        return Err(anyhow!("unsupported DID method"));
    };

    let response = client
        .get(&url)
        .send()
        .await
        .context("failed to fetch DID document")?;

    if !response.status().is_success() {
        return Err(anyhow!("DID document fetch failed: {}", response.status()));
    }

    response.json().await.context("failed to parse DID document")
}

#[derive(Debug, Deserialize)]
struct ProtectedResourceMetadata {
    authorization_servers: Vec<String>,
}

/// Get authorization server metadata from a PDS
pub async fn get_auth_server_metadata(
    client: &reqwest::Client,
    pds_url: &str,
) -> Result<AuthServerMetadata> {
    // First, get the protected resource metadata to find the authorization server
    let pr_url = format!(
        "{}/.well-known/oauth-protected-resource",
        pds_url.trim_end_matches('/')
    );

    tracing::debug!("Fetching protected resource metadata from: {}", pr_url);

    let response = client
        .get(&pr_url)
        .send()
        .await
        .context("failed to fetch protected resource metadata")?;

    if !response.status().is_success() {
        return Err(anyhow!(
            "protected resource metadata fetch failed: {} (url: {})",
            response.status(),
            pr_url
        ));
    }

    let pr_metadata: ProtectedResourceMetadata = response
        .json()
        .await
        .context("failed to parse protected resource metadata")?;

    let as_url = pr_metadata
        .authorization_servers
        .first()
        .ok_or_else(|| anyhow!("no authorization servers found"))?;

    tracing::debug!("Authorization server URL: {}", as_url);

    // Now fetch the authorization server metadata
    let as_metadata_url = format!(
        "{}/.well-known/oauth-authorization-server",
        as_url.trim_end_matches('/')
    );

    tracing::debug!("Fetching AS metadata from: {}", as_metadata_url);

    let response = client
        .get(&as_metadata_url)
        .send()
        .await
        .context("failed to fetch AS metadata")?;

    if !response.status().is_success() {
        return Err(anyhow!(
            "AS metadata fetch failed: {} (url: {})",
            response.status(),
            as_metadata_url
        ));
    }

    let metadata: AuthServerMetadata =
        response.json().await.context("failed to parse AS metadata")?;
    if metadata.issuer != as_url.trim_end_matches('/') {
        return Err(anyhow!("authorization server issuer does not match its URL"));
    }
    Ok(metadata)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_handles() {
        for ok in ["alice.bsky.social", "luis.eu", "8.cn", "a-b.example.com"] {
            assert!(is_valid_handle(ok), "{ok}");
        }
        for bad in ["alice", "127.0.0.1", "a.com:80", "a.com/x", "x@a.com", ".com", "a..com", "-a.com", ""] {
            assert!(!is_valid_handle(bad), "{bad}");
        }
    }

    #[test]
    fn handle_must_be_claimed_by_the_did_document() {
        let doc: DidDocument = serde_json::from_value(serde_json::json!({
            "id": "did:plc:abc",
            "alsoKnownAs": ["https://site.test", "at://Alice.test", "at://old.test"],
        }))
        .unwrap();
        assert!(claims_handle(&doc, "alice.test"));
        assert!(!claims_handle(&doc, "old.test"));
        assert!(!claims_handle(&doc, "mallory.test"));
    }
}
