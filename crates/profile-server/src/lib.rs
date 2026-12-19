//! The user profile server.
//!
//! It is **not an identity provider**. There is no password, no OAuth and no
//! external account: a player types a display name and gets an account. A real
//! IdP (Authentik / Zitadel / ...) can be placed in front later; the session
//! ticket is the seam it would plug into. Player state and the game-server
//! directory live here, apart from any game server:
//!
//! | Method | Path | Body | Response |
//! |---|---|---|---|
//! | GET    | `/api/health` | | `{service, version}` |
//! | POST   | `/api/session` | `{player, persona?, cnId?}` | `{token, player, account}` + cookie |
//! | GET    | `/api/session` | | `{token, player, account}` |
//! | POST   | `/api/logout` | | `{ok}` |
//! | GET    | `/api/profile` | | `{profile}` (`profile` is the opaque client document) |
//! | PUT    | `/api/profile` | `{profile}` | `{ok}` |
//! | GET    | `/api/servers` | | `GameServer[]` |
//! | POST   | `/api/servers` | `{name, url, note?}` | `GameServer` |
//! | DELETE | `/api/servers/{id}` | | `{ok}` |
//! | GET    | `/api/uploads` | | `Upload[]` |
//! | POST   | `/api/uploads?name=&kind=` | raw bytes | `Upload` |
//! | DELETE | `/api/uploads/{id}` | | `{ok}` |
//! | GET    | `/uploads/{id}/{file}` | | the bytes |
//!
//! Sessions are stateless HMAC tickets (`profile-token`), scoped to **this**
//! service. A game server never sees one: the client opens its own session on
//! each game server by display name. The name is the only identifier shared
//! between the two services.
//!
//! Uploads carry game data (a rule build, tables, a ruleset archive) so a
//! player can hand a server owner something to install, or share it with
//! other players. They are stored opaquely and served back at `/uploads/`.
//!
//! The profile document is opaque: this service stores and returns it, the
//! client owns its shape. The web client keeps its working copy in
//! `localStorage` and syncs here, so a different browser can restore it.

pub mod auth;
pub mod error;
pub mod oidc;
pub mod session;
pub mod store;

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use game_core::msg::Msg;
use game_core::net;
use serde::{Deserialize, Serialize};
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

use crate::auth::{Auth, ProfileAuth, COOKIE};
use crate::error::{ApiError, ApiResult};
use crate::store::{random_hex, GameServer};

pub use crate::store::Store;

/// Cap on the opaque profile document (decks, history and rewards).
pub const MAX_PROFILE: usize = 1_048_576;

/// Cap on one game-data upload (builds ship wasm and tables).
pub const MAX_UPLOAD: usize = 64 * 1024 * 1024;

pub struct App {
    pub store: Store,
    pub secret: Vec<u8>,
    pub started: u64,
    pub sessions: session::SessionStore,
    pub oidc: Option<oidc::Oidc>,
    pub app_origin: String,
    /// Function pointer permits deterministic real-HTTP expiry tests.
    pub clock: fn() -> u64,
}

pub fn now() -> u64 {
    profile_token::now()
}

impl App {
    pub fn now(&self) -> u64 {
        (self.clock)()
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionRequest {
    pub player: String,
    pub persona: String,
    pub cn_id: String,
    /// Optional purpose-scoped ticket used by the same-origin deployment.
    #[serde(deserialize_with = "deserialize_null_default")]
    pub ticket: String,
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + serde::Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(Clone)]
pub struct AccountView {
    pub id: String,
    pub name: String,
    pub persona: String,
    pub cn_id: String,
    pub has_profile: bool,
}

impl From<&store::Account> for AccountView {
    fn from(a: &store::Account) -> Self {
        Self {
            id: a.id.clone(),
            name: a.name.clone(),
            persona: a.persona.clone(),
            cn_id: a.cn_id.clone(),
            has_profile: a.profile.is_some(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub token: String,
    /// Stable identity in the same field the game server returns.
    pub account_id: String,
    pub player: String,
    pub room: Option<String>,
    pub member: i32,
    pub account: AccountView,
}

fn deserialize_profile<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Profile {
        Text(String),
        Object(serde_json::Map<String, serde_json::Value>),
    }
    match Profile::deserialize(deserializer)? {
        Profile::Text(profile) => Ok(profile),
        Profile::Object(profile) => {
            serde_json::to_string(&profile).map_err(serde::de::Error::custom)
        }
    }
}

fn view(token: String, a: &store::Account) -> SessionView {
    SessionView {
        token,
        account_id: a.id.clone(),
        player: a.name.clone(),
        room: None,
        member: 0,
        account: AccountView {
            id: a.id.clone(),
            name: a.name.clone(),
            persona: a.persona.clone(),
            cn_id: a.cn_id.clone(),
            has_profile: a.profile.is_some(),
        },
    }
}

type S = State<Arc<App>>;

/// Create an opaque, server-authenticated guest without an IdP. A request can
/// only resume the guest named by its cookie, never an arbitrary account id.
pub async fn create_guest(State(app): S, headers: header::HeaderMap) -> ApiResult<Response> {
    if let Some(existing) = oidc::local_session(&app, &headers)? {
        let account = app
            .store
            .account(&existing.account_id)
            .ok_or_else(ApiError::unauthorized)?;
        if existing.issuer.is_empty() {
            let mut touched = account.clone();
            touched.last_seen = app.now();
            app.store.update_account(touched)?;
        }
        return Ok((
            [(header::CACHE_CONTROL, "no-store".to_string())],
            Json(
                serde_json::json!({"authenticated": !existing.issuer.is_empty(), "guest": existing.issuer.is_empty(), "token": existing.id, "csrfToken": existing.csrf, "account": AccountView::from(&account), "profile": account.profile}),
            ),
        )
        .into_response());
    }
    let account = app.store.create_guest(app.now())?;
    let session = app.sessions.create_guest_session(&account.id, app.now())?;
    Ok((
        [
            (header::SET_COOKIE, session::guest_cookie(&session.id)),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Json(
            serde_json::json!({"authenticated": false, "guest": true, "token": session.id, "csrfToken": session.csrf, "account": AccountView::from(&account)}),
        ),
    )
        .into_response())
}

/// Logout is deliberately local: the server guest is retained for a later
/// login or browser restart; only the presented session is revoked.
pub async fn guest_logout(
    State(app): S,
    headers: header::HeaderMap,
) -> ApiResult<impl IntoResponse> {
    let session = oidc::require_session(&app, &headers)?;
    oidc::csrf(&headers, &session)?;
    app.sessions.remove_session(&session.id)?;
    let mut response = Json(serde_json::json!({"ok": true})).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().append(
        header::SET_COOKIE,
        header::HeaderValue::from_str(&session::clear_session_cookie()).expect("cookie"),
    );
    response.headers_mut().append(
        header::SET_COOKIE,
        header::HeaderValue::from_str(&clear_profile_cookie()).expect("cookie"),
    );
    Ok(response)
}

/// Short-lived, purpose-scoped game credentials. The browser sends its
/// HttpOnly BFF cookie only here; the game server never receives that cookie.
pub async fn game_ticket(State(app): S, headers: header::HeaderMap) -> ApiResult<Response> {
    let session = oidc::require_session(&app, &headers)?;
    let account = app
        .store
        .account(&session.account_id)
        .ok_or_else(ApiError::unauthorized)?;
    let ticket = profile_token::mint_game(
        &app.secret,
        &account.id,
        &account.name,
        &account.persona,
        &account.cn_id,
        &account.game_aliases,
        app.now(),
    )
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok((
        [(header::CACHE_CONTROL, "no-store".to_string())],
        Json(serde_json::json!({"ticket": ticket, "expiresIn": profile_token::GAME_TTL_SECS})),
    )
        .into_response())
}

pub async fn health(State(app): S) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "service": "profile",
        "version": env!("CARGO_PKG_VERSION"),
        "uptime": now().saturating_sub(app.started),
    }))
}

/// `POST /api/session` -- sign in by display name, creating the account on
/// first use (there is no password; the id, not the name, is the identity).
pub async fn create_session(
    State(app): S,
    headers: header::HeaderMap,
    Json(req): Json<SessionRequest>,
) -> ApiResult<impl IntoResponse> {
    let player = net::clean_name(&req.player);
    if player.is_empty() {
        return Err(ApiError::bad("err.name_required"));
    }
    // A session-bound ticket presented as Bearer is an identity in its own
    // right: it must resolve to its own still-live session (401 if that
    // session was logged out) and must never fall through to a name-created
    // account, which would mint an unbound ticket that outlives logout.
    // Legacy unbound tickets and opaque/cookie sessions keep their old paths.
    let presented = auth::raw_ticket_claims(&app, &headers);
    if let Some(claims) = presented.as_ref().filter(|c| !c.session_id.is_empty()) {
        let now = app.now();
        if claims.exp <= now || claims.iat > now.saturating_add(300) {
            return Err(ApiError::unauthorized());
        }
        let account = app
            .store
            .account(&claims.sub)
            .ok_or_else(ApiError::unauthorized)?;
        let session = app
            .sessions
            .session(&claims.session_id, now)?
            .filter(|session| session.account_id == claims.sub)
            .ok_or_else(ApiError::unauthorized)?;
        let game = if req.ticket.is_empty() {
            None
        } else {
            Some(
                profile_token::verify_game(&app.secret, &req.ticket)
                    .map_err(|_| ApiError::unauthorized())?,
            )
        };
        let token = if let Some(game) = game.as_ref() {
            if game.sub != account.id {
                return Err(ApiError::unauthorized());
            }
            profile_token::mint_game(
                &app.secret,
                &account.id,
                &account.name,
                &account.persona,
                &account.cn_id,
                &game.game_aliases,
                app.now(),
            )
        } else {
            profile_token::mint_session(
                &app.secret,
                &account.id,
                &account.name,
                &account.persona,
                &account.cn_id,
                &session.id,
                app.now(),
                session.expires,
            )
        }
        .map_err(|e| ApiError::internal(e.to_string()))?;
        let ttl = if game.is_some() {
            profile_token::GAME_TTL_SECS
        } else {
            profile_token::DEFAULT_TTL_SECS
        };
        let cookie = format!("{COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={ttl}");
        let body = view(token, &account);
        return Ok((
            [
                (header::SET_COOKIE, cookie),
                (header::CACHE_CONTROL, "no-store".to_string()),
            ],
            Json(body),
        ));
    }
    // Only an omitted ticket selects the legacy name-based flow. A presented
    // but invalid ticket must never silently create a different identity.
    let local = oidc::local_session(&app, &headers)?;
    let game = if req.ticket.is_empty() {
        None
    } else {
        Some(
            profile_token::verify_game(&app.secret, &req.ticket)
                .map_err(|_| ApiError::unauthorized())?,
        )
    };
    let account = if let Some(claims) = game.as_ref() {
        let current = local.as_ref().ok_or_else(ApiError::unauthorized)?;
        if claims.sub != current.account_id {
            return Err(ApiError::unauthorized());
        }
        app.store
            .account(&claims.sub)
            .ok_or_else(ApiError::unauthorized)?
    } else {
        app.store
            .ensure_account(&player, &req.persona, &req.cn_id, now())?
    };
    if app.store.account_is_linked(&account.id) {
        let legacy = auth::legacy_claims(&app, &headers);
        if !legacy.is_some_and(|claims| claims.sub == account.id)
            && !local
                .as_ref()
                .is_some_and(|session| session.account_id == account.id)
        {
            return Err(ApiError::unauthorized());
        }
    }
    let token = if let Some(ref claims) = game {
        profile_token::mint_game(
            &app.secret,
            &account.id,
            &account.name,
            &account.persona,
            &account.cn_id,
            &claims.game_aliases,
            app.now(),
        )
    } else if let Some(session) = local.as_ref().filter(|s| s.account_id == account.id) {
        profile_token::mint_session(
            &app.secret,
            &account.id,
            &account.name,
            &account.persona,
            &account.cn_id,
            &session.id,
            app.now(),
            session.expires,
        )
    } else {
        profile_token::mint_now(
            &app.secret,
            &account.id,
            &account.name,
            &account.persona,
            &account.cn_id,
        )
    }
    .map_err(|e| ApiError::internal(e.to_string()))?;
    let body = view(token.clone(), &account);
    let ttl = if game.is_some() {
        profile_token::GAME_TTL_SECS
    } else {
        profile_token::DEFAULT_TTL_SECS
    };
    let cookie = format!("{COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={ttl}");
    Ok((
        [
            (header::SET_COOKIE, cookie),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Json(body),
    ))
}

/// `GET /api/session` -- the identity behind the presented ticket. A legacy
/// (unbound) ticket caller keeps receiving a fresh legacy ticket. An opaque
/// local session receives a ticket bound to that session, so logout revokes
/// it and profile writes with it still require the session's CSRF.
pub async fn get_session(
    State(app): S,
    headers: header::HeaderMap,
    Auth(claims): Auth,
) -> ApiResult<Response> {
    let account = app
        .store
        .account(&claims.sub)
        .ok_or_else(ApiError::unauthorized)?;
    // A session-bound ticket stays bound to the session that minted it, even
    // when no cookie or opaque session is presented: the ticket alone must
    // never be traded for an unbound 7-day ticket that survives logout and
    // skips CSRF. verify_ticket already proved that session still exists and
    // belongs to this account; a gone session returns 401 from Auth above.
    let local = oidc::local_session(&app, &headers)?;
    let session = if !claims.session_id.is_empty() {
        let session = app
            .sessions
            .session(&claims.session_id, app.now())?
            .filter(|session| session.account_id == account.id)
            .ok_or_else(ApiError::unauthorized)?;
        Some(session)
    } else if let Some(session) = local.filter(|s| s.account_id == account.id) {
        Some(session)
    } else {
        None
    };
    let token = if let Some(session) = session {
        profile_token::mint_session(
            &app.secret,
            &account.id,
            &account.name,
            &account.persona,
            &account.cn_id,
            &session.id,
            app.now(),
            session.expires,
        )
    } else {
        profile_token::mint_now(
            &app.secret,
            &account.id,
            &account.name,
            &account.persona,
            &account.cn_id,
        )
    }
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok((
        [(header::CACHE_CONTROL, "no-store".to_string())],
        Json(view(token, &account)),
    )
        .into_response())
}

pub fn clear_profile_cookie() -> String {
    format!("{COOKIE}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
}

pub async fn logout() -> impl IntoResponse {
    (
        [
            (header::SET_COOKIE, clear_profile_cookie()),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Json(serde_json::json!({ "ok": true })),
    )
}

#[derive(Debug, Serialize)]
pub struct ProfileView {
    pub profile: Option<String>,
    pub revision: u64,
    pub account_id: String,
}

pub async fn get_profile(State(app): S, auth: ProfileAuth) -> ApiResult<Json<ProfileView>> {
    let a = app
        .store
        .account(&auth.account_id)
        .ok_or_else(ApiError::unauthorized)?;
    Ok(Json(ProfileView {
        profile: a.profile,
        revision: a.profile_revision,
        account_id: a.id,
    }))
}

#[derive(Debug, Deserialize)]
pub struct ProfileReq {
    #[serde(deserialize_with = "deserialize_profile")]
    pub profile: String,
    #[serde(rename = "baseRevision")]
    pub base_revision: Option<u64>,
}

pub async fn put_profile(
    State(app): S,
    headers: header::HeaderMap,
    auth: ProfileAuth,
    Json(req): Json<ProfileReq>,
) -> ApiResult<Json<serde_json::Value>> {
    if let Some(session) = auth.local_session {
        oidc::csrf(&headers, &session)?;
    }
    oidc::validate_profile(&req.profile)?;
    if req.profile.len() > MAX_PROFILE {
        return Err(ApiError::bad("err.profile.too_large"));
    }
    let (_, revision) =
        app.store
            .set_profile_revision(&auth.account_id, req.profile, req.base_revision)?;
    Ok(Json(
        serde_json::json!({ "ok": true, "revision": revision }),
    ))
}

pub async fn list_servers(State(app): S) -> Json<Vec<GameServer>> {
    Json(app.store.servers())
}

#[derive(Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[derive(Default)]
pub struct NewServer {
    pub name: String,
    pub url: String,
    pub note: String,
}

/// Uploads and server-directory mutations authenticated by a session-bound
/// ticket presented through the browser cookie (no Authorization: Bearer)
/// must send the local session CSRF token. Explicit Bearer requests (Pages
/// opaque sessions, cross-origin clients, legacy name-only tickets and game
/// tickets) keep their existing contract: a browser cannot attach
/// Authorization cross-site without a CORS preflight.
fn cookie_csrf(
    app: &App,
    headers: &header::HeaderMap,
    claims: &profile_token::Claims,
) -> ApiResult<()> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");
    if !bearer.is_empty() || claims.session_id.is_empty() {
        return Ok(());
    }
    let session = app
        .sessions
        .session(&claims.session_id, app.now())?
        .ok_or_else(ApiError::unauthorized)?;
    oidc::csrf(headers, &session)?;
    Ok(())
}

/// Mutations require a session (a free, name-only one): the directory is
/// shared, so anonymous clients must not be able to wipe or inject entries.
pub async fn add_server(
    State(app): S,
    headers: header::HeaderMap,
    Auth(claims): Auth,
    Json(req): Json<NewServer>,
) -> ApiResult<Json<GameServer>> {
    cookie_csrf(&app, &headers, &claims)?;
    if req.name.trim().is_empty() {
        return Err(ApiError::bad(Msg::new("err.server.name")));
    }
    Ok(Json(app.store.add_server(&req.name, &req.url, &req.note)?))
}

pub async fn remove_server(
    State(app): S,
    headers: header::HeaderMap,
    Auth(claims): Auth,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    cookie_csrf(&app, &headers, &claims)?;
    if !app.store.remove_server(&id)? {
        return Err(ApiError::not_found("err.server.unknown"));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub sha256: String,
    pub owner: String,
    pub created: u64,
    /// Path relative to this server, e.g. `/uploads/<id>/<name>`.
    pub url: String,
    pub download: String,
}

fn upload_view(u: store::Upload) -> UploadView {
    UploadView {
        url: format!("/uploads/{}/{}", u.id, u.name),
        download: format!("/api/uploads/{}/{}", u.id, u.name),
        id: u.id,
        name: u.name,
        kind: u.kind,
        size: u.size,
        sha256: u.sha256,
        owner: u.owner,
        created: u.created,
    }
}

pub async fn list_uploads(State(app): S) -> Json<Vec<UploadView>> {
    Json(app.store.uploads().into_iter().map(upload_view).collect())
}

#[derive(Debug, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct UploadQuery {
    pub name: String,
    pub kind: String,
}

/// `POST /api/uploads?name=build.tar.gz&kind=ruleset` -- raw body. The name is
/// only a label; the server cleans it before using it as a path component.
pub async fn put_upload(
    State(app): S,
    headers: header::HeaderMap,
    Auth(claims): Auth,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> ApiResult<Json<UploadView>> {
    cookie_csrf(&app, &headers, &claims)?;
    if body.is_empty() {
        return Err(ApiError::bad("err.upload.empty"));
    }
    if body.len() > MAX_UPLOAD {
        return Err(ApiError::bad("err.upload.too_large"));
    }
    let u = app.store.put_upload(&q.name, &q.kind, &claims.sub, &body)?;
    Ok(Json(upload_view(u)))
}

pub async fn remove_upload(
    State(app): S,
    headers: header::HeaderMap,
    Auth(claims): Auth,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    cookie_csrf(&app, &headers, &claims)?;
    if !app.store.remove_upload(&id, &claims.sub)? {
        return Err(ApiError::not_found("err.upload.unknown"));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// `GET /uploads/{id}/{file}` -- the stored bytes. Public so a game server
/// owner can fetch a shared build without an account.
pub async fn serve_upload(State(app): S, Path((id, file)): Path<(String, String)>) -> Response {
    // `{id}` is a path component. Real ids are hex; `..` is deliberately
    // allowed and resolves to the data directory itself (`uploads/../…`).
    if id.is_empty() || id == "." || id.contains(['/', '\\']) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if file
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = app.store.upload_dir(&id).join(&file);
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let mime = mime_for(&file);
            (
                [
                    (header::CONTENT_TYPE, mime),
                    (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /api/uploads/{id}/{file}` -- the same bytes with a friendly name.
pub async fn download_upload(State(app): S, Path((id, file)): Path<(String, String)>) -> Response {
    serve_upload(State(app), Path((id, file))).await
}

fn mime_for(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap_or("") {
        "wasm" => "application/wasm",
        "json" => "application/json",
        "bin" => "application/octet-stream",
        "gz" => "application/gzip",
        "zip" => "application/zip",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Build the API CORS layer. `BM_APP_ORIGIN` may list explicit origins
/// separated by commas (for a controlled Pages preview origin); an empty
/// value keeps the permissive same-origin fallback. Never combine a wildcard
/// with credentials.
pub fn cors_layer(app_origin: &str) -> CorsLayer {
    let origins: Vec<header::HeaderValue> = oidc::parse_app_origins(app_origin)
        .into_iter()
        .filter_map(|origin| match origin.parse::<header::HeaderValue>() {
            Ok(value) => Some(value),
            Err(_) => {
                eprintln!("BM_APP_ORIGIN entry ignored (invalid header value): {origin}");
                None
            }
        })
        .collect();
    if origins.is_empty() {
        return CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers([
                header::AUTHORIZATION,
                header::CONTENT_TYPE,
                header::HeaderName::from_static("x-csrf-token"),
            ]);
    }
    CorsLayer::new()
        .allow_origin(tower_http::cors::AllowOrigin::list(origins))
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::PUT,
            axum::http::Method::DELETE,
            axum::http::Method::OPTIONS,
        ])
        .allow_credentials(true)
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::HeaderName::from_static("x-csrf-token"),
        ])
}

pub fn router(app: Arc<App>, static_dir: Option<PathBuf>, game_data: Option<PathBuf>) -> Router {
    let cors = cors_layer(&app.app_origin);
    let mut router = Router::new()
        .route("/api/health", get(health))
        .route("/api/session", post(create_session).get(get_session))
        .route("/api/logout", post(logout))
        .route("/api/auth/login", get(oidc::login))
        .route("/api/auth/oidc/callback", get(oidc::callback))
        .route("/api/auth/session", get(oidc::auth_session))
        .route("/api/auth/game-ticket", post(game_ticket))
        .route("/api/auth/guest", post(create_guest))
        .route("/api/auth/guest/logout", post(guest_logout))
        .route("/api/auth/logout", post(oidc::auth_logout))
        .route("/api/auth/profile/import", post(oidc::import_profile))
        .route("/api/auth/refresh", post(oidc::refresh))
        .route("/logged-out", get(oidc::logout_page))
        .route("/api/profile", get(get_profile).put(put_profile))
        .route("/api/servers", get(list_servers).post(add_server))
        .route("/api/servers/{id}", delete(remove_server))
        .route("/api/uploads", get(list_uploads).post(put_upload))
        .route("/api/uploads/{id}", delete(remove_upload))
        .route("/api/uploads/{id}/{file}", get(download_upload))
        .route("/uploads/{id}/{file}", get(serve_upload))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD + 4096))
        .layer(cors)
        .with_state(app);
    // The SPA served here needs game tables for its first paint (the menu
    // renders from the roster / board before a game server is picked). These
    // are read-only copies; matches always run on the chosen game server.
    if let Some(dir) = game_data {
        router = router.nest_service("/data", ServeDir::new(dir));
    }
    if let Some(dir) = static_dir {
        let index = get(spa_index).with_state(dir.join("index.html"));
        router = router.fallback_service(ServeDir::new(dir).fallback(index));
    }
    router
}

async fn spa_index(State(index): State<PathBuf>, uri: Uri) -> Response {
    let path = uri.path();
    let file_like = path
        .rsplit('/')
        .next()
        .is_some_and(|last| last.contains('.'));
    if file_like || path.starts_with("/api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(&index).await {
        Ok(html) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            html,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A random secret for a single-process deployment.
pub fn random_secret() -> String {
    random_hex(32)
}
