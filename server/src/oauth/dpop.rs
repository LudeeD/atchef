use anyhow::{Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jsonwebtoken::{
    encode,
    jwk::{AlgorithmParameters, EllipticCurve, EllipticCurveKeyParameters, Jwk},
    Algorithm, EncodingKey, Header,
};
use p256::ecdsa::SigningKey;
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub struct DpopKeyPair {
    pub private_key_pem: String,
    pub public_jwk: Jwk,
}

pub fn generate_keypair() -> Result<DpopKeyPair> {
    let signing_key = SigningKey::random(&mut OsRng);
    let private_key_pem = signing_key
        .to_pkcs8_pem(Default::default())
        .context("failed to encode private key")?
        .to_string();

    Ok(DpopKeyPair {
        private_key_pem,
        public_jwk: public_jwk(&signing_key),
    })
}

pub fn public_jwk_from_pem(private_key_pem: &str) -> Result<Jwk> {
    let signing_key =
        SigningKey::from_pkcs8_pem(private_key_pem).context("invalid private key")?;
    Ok(public_jwk(&signing_key))
}

fn public_jwk(signing_key: &SigningKey) -> Jwk {
    let point = signing_key.verifying_key().to_encoded_point(false);
    let x = URL_SAFE_NO_PAD.encode(point.x().unwrap());
    let y = URL_SAFE_NO_PAD.encode(point.y().unwrap());

    Jwk {
        common: Default::default(),
        algorithm: AlgorithmParameters::EllipticCurve(EllipticCurveKeyParameters {
            key_type: jsonwebtoken::jwk::EllipticCurveKeyType::EC,
            curve: EllipticCurve::P256,
            x,
            y,
        }),
    }
}

#[derive(Serialize, Deserialize)]
struct DpopClaims {
    jti: String,
    htm: String,
    htu: String,
    iat: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ath: Option<String>,
}

pub fn create_proof(
    private_key_pem: &str,
    public_jwk: &Jwk,
    http_method: &str,
    http_uri: &str,
    nonce: Option<&str>,
    access_token: Option<&str>,
) -> Result<String> {
    let ath = access_token.map(|token| URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes())));

    // RFC 9449: `htu` is the request URL without query and fragment
    let htu = http_uri.split(['?', '#']).next().unwrap_or(http_uri);

    let claims = DpopClaims {
        jti: Uuid::new_v4().to_string(),
        htm: http_method.to_uppercase(),
        htu: htu.to_string(),
        iat: chrono::Utc::now().timestamp(),
        nonce: nonce.map(String::from),
        ath,
    };

    let mut header = Header::new(Algorithm::ES256);
    header.typ = Some("dpop+jwt".to_string());
    header.jwk = Some(public_jwk.clone());

    let encoding_key =
        EncodingKey::from_ec_pem(private_key_pem.as_bytes()).context("invalid private key")?;

    encode(&header, &claims, &encoding_key).context("failed to encode DPoP proof")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn htu_excludes_query_and_fragment() {
        let key = generate_keypair().unwrap();
        let proof = create_proof(&key.private_key_pem, &key.public_jwk, "get", "https://pds.test/xrpc/a.b?c=d#e", None, None).unwrap();
        let payload = URL_SAFE_NO_PAD.decode(proof.split('.').nth(1).unwrap()).unwrap();
        let claims: DpopClaims = serde_json::from_slice(&payload).unwrap();
        assert_eq!(claims.htu, "https://pds.test/xrpc/a.b");
        assert_eq!(claims.htm, "GET");
    }
}
