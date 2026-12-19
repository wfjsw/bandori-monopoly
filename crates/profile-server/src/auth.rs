//! Session extraction from `Authorization: Bearer`, the `bm_profile` cookie,
//! or `?token=` (tools, and the browser's EventSource elsewhere).

use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::{request::Parts, HeaderMap};

use crate::error::ApiError;
use crate::{session::LocalSession, App};
use profile_token::Claims;

pub const COOKIE: &str = "bm_profile";

pub struct Auth(pub Claims);

fn header_token(headers: &HeaderMap) -> Option<String> {
    if let Some(v) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(t) = v.strip_prefix("Bearer ") {
            return Some(t.trim().to_string());
        }
    }
    for v in headers.get_all(axum::http::header::COOKIE) {
        let Ok(v) = v.to_str() else { continue };
        for kv in v.split(';') {
            if let Some(t) = kv.trim().strip_prefix(&format!("{COOKIE}=")) {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// Verify a profile ticket. Legacy (unbound) tickets still verify on their own;
/// a ticket minted from an opaque local session is accepted only while that
/// session still exists and belongs to the same account.
pub(crate) fn verify_ticket(app: &App, token: &str) -> Option<Claims> {
    let claims = profile_token::verify(&app.secret, token).ok()?;
    if claims.session_id.is_empty() {
        return Some(claims);
    }
    let session = app.sessions.session(&claims.session_id, app.now()).ok()??;
    if session.account_id != claims.sub {
        return None;
    }
    Some(claims)
}

pub(crate) fn legacy_claims(app: &App, headers: &HeaderMap) -> Option<Claims> {
    verify_ticket(app, &header_token(headers)?)
}

/// Claims from a profile ticket presented as Authorization: Bearer or the
/// legacy bm_profile cookie (never an opaque local session id). Only the
/// signature and shape are checked here so an expired bound ticket is still
/// recognizable; the caller verifies expiry and that the bound session still
/// exists. This lets the session handlers tell a session-bound ticket
/// (including one whose session has already expired or been logged out)
/// apart from a legacy unbound ticket before falling back to the local
/// session cookie or the name flow.
pub(crate) fn raw_ticket_claims(app: &App, headers: &HeaderMap) -> Option<Claims> {
    let token = header_token(headers)?;
    if token.is_empty() {
        return None;
    }
    profile_token::verify_signature(&app.secret, &token).ok()
}

fn token_from(parts: &Parts) -> Option<String> {
    if let Some(token) = header_token(&parts.headers) {
        return Some(token);
    }
    parts
        .uri
        .query()?
        .split('&')
        .find_map(|kv| kv.strip_prefix("token="))
        .map(str::to_string)
}

impl FromRequestParts<Arc<App>> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        app: &Arc<App>,
    ) -> Result<Self, Self::Rejection> {
        let token = token_from(parts).ok_or_else(ApiError::unauthorized)?;
        if let Some(claims) = verify_ticket(app, &token) {
            return Ok(Auth(claims));
        }
        // Legacy HMAC tickets remain valid for uploads/servers. OIDC and guest
        // Pages clients use the opaque local session (Bearer or cookie), so a
        // token that is not a legacy ticket can authenticate through that
        // store instead of failing the upload.
        if let Ok(session) = crate::oidc::require_session(app, &parts.headers) {
            let account = app
                .store
                .account(&session.account_id)
                .ok_or_else(ApiError::unauthorized)?;
            return Ok(Auth(Claims {
                iat: session.created,
                exp: session.expires,
                sub: session.account_id,
                name: account.name,
                persona: account.persona,
                cn_id: account.cn_id,
                purpose: String::new(),
                audience: String::new(),
                game_aliases: Vec::new(),
                session_id: session.id.clone(),
            }));
        }
        Err(ApiError::unauthorized())
    }
}

/// Authentication shared by profile reads and writes. Legacy tickets retain
/// their existing contract; the BFF cookie authenticates an OIDC account and
/// requires CSRF on mutations.
pub struct ProfileAuth {
    pub account_id: String,
    pub local_session: Option<LocalSession>,
}

impl FromRequestParts<Arc<App>> for ProfileAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        app: &Arc<App>,
    ) -> Result<Self, Self::Rejection> {
        if let Some(token) = token_from(parts) {
            if let Some(claims) = verify_ticket(app, &token) {
                let local_session = if claims.session_id.is_empty() {
                    None
                } else {
                    let session = app
                        .sessions
                        .session(&claims.session_id, app.now())
                        .ok()
                        .flatten()
                        .ok_or_else(ApiError::unauthorized)?;
                    if session.account_id != claims.sub {
                        return Err(ApiError::unauthorized());
                    }
                    Some(session)
                };
                return Ok(Self {
                    account_id: claims.sub,
                    local_session,
                });
            }
        }
        let session = crate::oidc::require_session(app, &parts.headers)?;
        Ok(Self {
            account_id: session.account_id.clone(),
            local_session: Some(session),
        })
    }
}
