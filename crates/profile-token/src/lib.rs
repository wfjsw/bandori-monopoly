//! Profile-session tickets.
//!
//! The profile server is the only issuer and only verifier: a ticket scopes
//! this one service's profile calls, and is never forwarded to a game server
//! (those key players by display name). A ticket is
//! `v1.<base64url(payload)>.<base64url(hmac)>` over the payload text with
//! HMAC-SHA256; verification is constant-time and checks the expiry.
//!
//! Tickets are bearer credentials: treat the string as the session token. They
//! carry the account id and the display claims, never the profile itself.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Bumped only if the payload shape changes incompatibly.
pub const VERSION: &str = "v1";

/// Default ticket lifetime: a week. The client re-authenticates silently
/// against the profile server, so this only bounds a stolen ticket.
pub const DEFAULT_TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// Maximum accepted ticket length, so a garbage header is cheap to reject.
pub const MAX_TOKEN_LEN: usize = 4096;
pub const GAME_PURPOSE: &str = "game";
pub const GAME_AUDIENCE: &str = "monopoly-game";
pub const GAME_TTL_SECS: u64 = 15 * 60;

/// What a ticket asserts. `sub` is the stable account id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    /// Issue time (Unix seconds).
    pub iat: u64,
    /// Expiry (Unix seconds).
    pub exp: u64,
    /// Account id. Stable across renames.
    pub sub: String,
    /// Display name (already cleaned by the issuer).
    pub name: String,
    /// Credential purpose. Empty is the legacy profile-only ticket.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub purpose: String,
    /// Intended verifier. Empty is the legacy profile-only ticket.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub audience: String,
    /// Former guest ids whose game seats this login is allowed to inherit.
    /// These are issued by the BFF, never trusted from a client request.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub game_aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub persona: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cn_id: String,
    /// Opaque local session id that issued this ticket, when the ticket came
    /// from an opaque session. Such tickets stop verifying once that session is
    /// logged out, and profile writes using them require that session's CSRF.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Malformed,
    Expired,
    BadSignature,
    Encoding,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::Malformed => "malformed ticket",
            Error::Expired => "ticket expired",
            Error::BadSignature => "bad ticket signature",
            Error::Encoding => "bad ticket encoding",
        })
    }
}

impl std::error::Error for Error {}

/// Current Unix seconds.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Mint a ticket for `claims` over `secret`. Refuses an empty secret.
pub fn mint(secret: &[u8], claims: &Claims) -> Result<String, Error> {
    if secret.is_empty() {
        return Err(Error::Malformed);
    }
    let payload = serde_json::to_vec(claims).map_err(|_| Error::Encoding)?;
    let body = URL_SAFE_NO_PAD.encode(&payload);
    let signing_input = format!("{VERSION}.{body}");
    let sig = sign(secret, signing_input.as_bytes());
    Ok(format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(sig)))
}

/// Mint with the default lifetime and `now()` as the issue time.
pub fn mint_now(
    secret: &[u8],
    sub: &str,
    name: &str,
    persona: &str,
    cn_id: &str,
) -> Result<String, Error> {
    let iat = now();
    mint(
        secret,
        &Claims {
            iat,
            exp: iat + DEFAULT_TTL_SECS,
            sub: sub.to_string(),
            name: name.to_string(),
            persona: persona.to_string(),
            cn_id: cn_id.to_string(),
            purpose: String::new(),
            audience: String::new(),
            game_aliases: Vec::new(),
            session_id: String::new(),
        },
    )
}

/// Mint a profile ticket bound to an opaque local session. The ticket expires
/// with that session and is verified against it on every use.
#[allow(clippy::too_many_arguments)]
pub fn mint_session(
    secret: &[u8],
    sub: &str,
    name: &str,
    persona: &str,
    cn_id: &str,
    session_id: &str,
    iat: u64,
    exp: u64,
) -> Result<String, Error> {
    mint(
        secret,
        &Claims {
            iat,
            exp,
            sub: sub.to_string(),
            name: name.to_string(),
            persona: persona.to_string(),
            cn_id: cn_id.to_string(),
            purpose: String::new(),
            audience: String::new(),
            game_aliases: Vec::new(),
            session_id: session_id.to_string(),
        },
    )
}

/// Verify `token` over `secret` and return its claims. Rejects a ticket that
/// expires at or before `now`, and one issued implausibly far in the future
/// (skew allowance of 300 s).
pub fn verify(secret: &[u8], token: &str) -> Result<Claims, Error> {
    verify_at(secret, token, now())
}

fn parse_verified(secret: &[u8], token: &str) -> Result<Claims, Error> {
    if secret.is_empty() || token.len() > MAX_TOKEN_LEN {
        return Err(Error::Malformed);
    }
    let mut parts = token.split('.');
    let (Some(version), Some(body), Some(sig), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Error::Malformed);
    };
    if version != VERSION || body.is_empty() || sig.is_empty() {
        return Err(Error::Malformed);
    }
    let given = URL_SAFE_NO_PAD.decode(sig).map_err(|_| Error::Encoding)?;
    let signing_input = format!("{VERSION}.{body}");
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|_| Error::Malformed)?;
    mac.update(signing_input.as_bytes());
    mac.verify_slice(&given).map_err(|_| Error::BadSignature)?;
    let payload = URL_SAFE_NO_PAD.decode(body).map_err(|_| Error::Encoding)?;
    serde_json::from_slice(&payload).map_err(|_| Error::Malformed)
}

/// Verify `token`'s signature and claims shape but do not enforce `exp`.
/// Used only to recognize an expired session-bound ticket so it cannot be
/// laundered into an unbound one; callers must still check expiry/session.
pub fn verify_signature(secret: &[u8], token: &str) -> Result<Claims, Error> {
    let claims = parse_verified(secret, token)?;
    if claims.sub.is_empty() {
        return Err(Error::Malformed);
    }
    Ok(claims)
}

fn verify_at(secret: &[u8], token: &str, at: u64) -> Result<Claims, Error> {
    let claims = parse_verified(secret, token)?;
    if claims.exp <= at {
        return Err(Error::Expired);
    }
    if claims.iat > at + 300 {
        return Err(Error::Malformed);
    }
    if claims.sub.is_empty() {
        return Err(Error::Malformed);
    }
    Ok(claims)
}

fn sign(secret: &[u8], input: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC accepts any key length");
    mac.update(input);
    mac.finalize().into_bytes().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = b"test-secret";

    fn claims() -> Claims {
        Claims {
            iat: now(),
            exp: now() + 60,
            sub: "a1".into(),
            name: "灯".into(),
            persona: "高松灯".into(),
            cn_id: "char_1".into(),
            purpose: String::new(),
            audience: String::new(),
            game_aliases: Vec::new(),
            session_id: String::new(),
        }
    }

    #[test]
    fn round_trip() {
        let t = mint(SECRET, &claims()).unwrap();
        let got = verify(SECRET, &t).unwrap();
        assert_eq!(got.sub, "a1");
        assert_eq!(got.name, "灯");
    }

    #[test]
    fn rejects_tamper_and_other_secret() {
        let t = mint(SECRET, &claims()).unwrap();
        // Flip one bit in the decoded signature, keeping its length.
        let (head, sig) = t.rsplit_once('.').unwrap();
        let mut raw = URL_SAFE_NO_PAD.decode(sig).unwrap();
        raw[0] ^= 1;
        let bad = format!("{head}.{}", URL_SAFE_NO_PAD.encode(raw));
        assert_eq!(verify(SECRET, &bad), Err(Error::BadSignature));
        assert_eq!(verify(b"other", &t), Err(Error::BadSignature));
    }

    #[test]
    fn rejects_expired() {
        let mut c = claims();
        c.exp = now().saturating_sub(1);
        let t = mint(SECRET, &c).unwrap();
        assert_eq!(verify(SECRET, &t), Err(Error::Expired));
    }

    #[test]
    fn game_ticket_requires_purpose_audience_and_expiry() {
        let t = mint_game(SECRET, "a1", "Same", "", "", &["old-guest".into()], now()).unwrap();
        assert_eq!(verify_game(SECRET, &t).unwrap().game_aliases, ["old-guest"]);
        assert!(verify_game(SECRET, &mint(SECRET, &claims()).unwrap()).is_err());
        let expired = mint_game(
            SECRET,
            "a1",
            "Same",
            "",
            "",
            &[],
            now().saturating_sub(GAME_TTL_SECS + 1),
        )
        .unwrap();
        assert_eq!(verify_game(SECRET, &expired), Err(Error::Expired));
    }

    #[test]
    fn rejects_shape() {
        assert_eq!(verify(SECRET, ""), Err(Error::Malformed));
        assert_eq!(verify(SECRET, "v1.abc"), Err(Error::Malformed));
        assert_eq!(verify(b"", "v1.args.arg1"), Err(Error::Malformed));
    }

    #[test]
    fn signature_check_keeps_expired_bound_ticket_recognizable() {
        let mut c = claims();
        c.exp = now().saturating_sub(1);
        c.session_id = "opaque-session".into();
        let t = mint(SECRET, &c).unwrap();
        assert_eq!(verify(SECRET, &t), Err(Error::Expired));
        assert_eq!(
            verify_signature(SECRET, &t).unwrap().session_id,
            "opaque-session"
        );
        let (head, sig) = t.rsplit_once('.').unwrap();
        let mut raw = URL_SAFE_NO_PAD.decode(sig).unwrap();
        raw[0] ^= 1;
        let bad = format!("{head}.{}", URL_SAFE_NO_PAD.encode(raw));
        assert_eq!(verify_signature(SECRET, &bad), Err(Error::BadSignature));
    }
}

/// Mint the short-lived BFF -> game credential. It is not a profile ticket:
/// verifiers must check both purpose and audience before trusting `sub`.
pub fn mint_game(
    secret: &[u8],
    sub: &str,
    name: &str,
    persona: &str,
    cn_id: &str,
    aliases: &[String],
    now: u64,
) -> Result<String, Error> {
    mint(
        secret,
        &Claims {
            iat: now,
            exp: now + GAME_TTL_SECS,
            sub: sub.to_string(),
            name: name.to_string(),
            persona: persona.to_string(),
            cn_id: cn_id.to_string(),
            purpose: GAME_PURPOSE.to_string(),
            audience: GAME_AUDIENCE.to_string(),
            game_aliases: aliases.to_vec(),
            session_id: String::new(),
        },
    )
}

/// Verify only the game credential. Legacy and future profile tickets cannot
/// accidentally become game identities by sharing the HMAC key.
pub fn verify_game(secret: &[u8], token: &str) -> Result<Claims, Error> {
    verify_game_at(secret, token, now())
}

pub fn verify_game_at(secret: &[u8], token: &str, at: u64) -> Result<Claims, Error> {
    let claims = verify_at(secret, token, at)?;
    if claims.purpose != GAME_PURPOSE || claims.audience != GAME_AUDIENCE {
        return Err(Error::Malformed);
    }
    if claims
        .game_aliases
        .iter()
        .any(|id| id.is_empty() || id == &claims.sub)
    {
        return Err(Error::Malformed);
    }
    Ok(claims)
}
