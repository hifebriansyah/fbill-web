//! Who is signed in: the cookie of auth.situs.id in a browser, or the key of a phone. No storage here.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Deserialize)]
pub struct Person {
    #[serde(alias = "sub")]
    pub owner: String,
    pub email: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(default)]
    sub: String,
    exp: i64,
}

/// The person in a session of auth.situs.id: base64url(JSON) "." base64url(HMAC-SHA256), see ../auth/worker/auth.js.
pub fn read(value: &str, secret: &str, now_ms: i64) -> Option<Person> {
    let (body, signature) = value.split_once('.')?;
    if secret.is_empty() {
        return None;
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(body.as_bytes());
    mac.verify_slice(&URL_SAFE_NO_PAD.decode(signature).ok()?).ok()?;
    let json = URL_SAFE_NO_PAD.decode(body).ok()?;
    let payload: Payload = serde_json::from_slice(&json).ok()?;
    if payload.sub.is_empty() || payload.exp * 1000 <= now_ms {
        return None; // a sign-in in progress is signed with the same secret, but has no "sub"
    }
    serde_json::from_slice(&json).ok()
}

pub fn cookie<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').filter_map(|c| c.trim().split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v)
}

/// SHA-256 as base64url: how keys and codes are stored, and the PKCE challenge of a verifier.
pub fn hash(value: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(value.as_bytes()))
}

/// A new random value: 43 letters, digits, - and _.
pub fn random() -> String {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).expect("random bytes");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Is this a value of ours, or an app's (challenge, state)? Safe to put in an address or in HTML.
pub fn is_token(s: &str) -> bool {
    s.len() == 43 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed(json: &str, secret: &str) -> String {
        let body = URL_SAFE_NO_PAD.encode(json);
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(body.as_bytes());
        format!("{body}.{}", URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
    }

    #[test]
    fn reads_only_a_genuine_session() {
        let good = signed(r#"{"sub":"7","email":"a@example.com","name":"Ani","picture":null,"iat":1,"exp":100}"#, "s");
        assert_eq!(read(&good, "s", 99_000).unwrap().owner, "7");
        assert!(read(&good, "s", 100_000).is_none(), "expired");
        assert!(read(&good, "other", 1).is_none());
        assert!(read(&good, "", 1).is_none());
        assert!(read(&good.replacen('e', "f", 1), "s", 1).is_none());
        assert!(read(&signed(r#"{"s":"state","exp":100}"#, "s"), "s", 1).is_none(), "a sign-in in progress");
        assert!(read("", "s", 1).is_none() && read(".", "s", 1).is_none());
    }

    #[test]
    fn finds_the_cookie() {
        assert_eq!(cookie("a=1; situs_session=x.y=; b=2", "situs_session"), Some("x.y="));
        assert_eq!(cookie("not_situs_session=1", "situs_session"), None);
    }

    #[test]
    fn makes_the_pkce_challenge() {
        assert_eq!(hash("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"); // RFC 7636
        assert!(is_token(&random()) && random() != random());
        assert!(!is_token("a\"b") && !is_token(""));
    }
}
