//! Profile-BFF OIDC flow. Discovery/JWKS and all standard claim checks are
//! provided by `openidconnect`; browser cookies never contain IdP tokens.

use std::borrow::Cow;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use openidconnect::core::{CoreClient, CoreProviderMetadata, CoreResponseType};
use openidconnect::EndpointSet;
use openidconnect::{
    AccessTokenHash, AuthenticationFlow, AuthorizationCode, ClientId, ClientSecret, CsrfToken,
    IssuerUrl, Nonce, OAuth2TokenResponse, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl,
    RefreshToken, Scope, TokenResponse,
};
use serde::Deserialize;
use subtle::ConstantTimeEq;

use crate::error::{ApiError, ApiResult};
use crate::session::{
    browser_cookie, clear_browser_cookie, clear_session_cookie, cookie_value, session_cookie,
    LocalSession, SESSION_COOKIE,
};
use crate::{AccountView, App};

async fn async_http_client_with(
    client: openidconnect::reqwest::Client,
    request: openidconnect::HttpRequest,
) -> Result<openidconnect::HttpResponse, openidconnect::reqwest::Error> {
    let mut req = client.request(request.method().clone(), request.uri().to_string());
    req = req.headers(request.headers().clone());
    let response = req.body(request.body().clone()).send().await?;
    let status = response.status();
    let response_headers = response.headers().clone();
    let mut out = openidconnect::HttpResponse::new(response.bytes().await?.to_vec());
    *out.status_mut() = status;
    *out.headers_mut() = response_headers;
    Ok(out)
}
#[derive(Clone, Debug)]
pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub app_origin: String,
    pub project_id: String,
    /// Internal HTTPS origin for discovery/token calls only. Public metadata
    /// and token issuers remain the configured external issuer.
    pub api_origin: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Oidc {
    pub config: OidcConfig,
    pub http: openidconnect::reqwest::Client,
}

impl Oidc {
    pub fn new(mut config: OidcConfig) -> ApiResult<Self> {
        // BM_APP_ORIGIN is validated and normalized once at startup; CORS and
        // every OIDC origin selection use the same canonical list.
        config.app_origin = parse_app_origins(&config.app_origin).join(",");
        let mut http =
            openidconnect::reqwest::Client::builder().timeout(std::time::Duration::from_secs(15));
        if let Some(origin) = config
            .api_origin
            .as_deref()
            .and_then(|s| url::Url::parse(s).ok())
        {
            if origin.scheme() == "https" {
                // Nginx uses the Cloudflare Origin CA; public BFF calls still
                // verify the normal public CA. Only loopback needs this CA.
                http = http.danger_accept_invalid_certs(true);
            }
            let host = url::Url::parse(&config.issuer)
                .ok()
                .and_then(|u| u.host_str().map(str::to_string))
                .ok_or_else(|| ApiError::internal("OIDC issuer host"))?;
            if let Some(ip) = origin
                .host_str()
                .and_then(|h| h.parse::<std::net::IpAddr>().ok())
            {
                http = http.resolve(
                    &host,
                    std::net::SocketAddr::new(ip, origin.port().unwrap_or(443)),
                );
            }
        }
        let http = http
            .build()
            .map_err(|e| ApiError::internal(e.to_string()))?;
        Ok(Self { config, http })
    }

    async fn client(
        &self,
    ) -> ApiResult<
        CoreClient<
            EndpointSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointSet,
            openidconnect::EndpointMaybeSet,
        >,
    > {
        self.client_with_redirect(&self.config.redirect_uri).await
    }

    async fn client_with_redirect(
        &self,
        redirect_uri: &str,
    ) -> ApiResult<
        CoreClient<
            EndpointSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointNotSet,
            openidconnect::EndpointSet,
            openidconnect::EndpointMaybeSet,
        >,
    > {
        let issuer = IssuerUrl::new(self.config.issuer.clone())
            .map_err(|e| ApiError::internal(e.to_string()))?;
        let metadata = CoreProviderMetadata::discover_async(issuer.clone(), &|request| {
            async_http_client_with(self.http.clone(), request)
        })
        .await
        .map_err(|e| ApiError::internal(format!("OIDC discovery: {e}")))?;
        if metadata.issuer() != &issuer {
            return Err(ApiError::internal("OIDC issuer mismatch"));
        }
        let client = CoreClient::from_provider_metadata(
            metadata,
            ClientId::new(self.config.client_id.clone()),
            Some(ClientSecret::new(self.config.client_secret.clone())),
        )
        .set_token_uri(
            openidconnect::TokenUrl::new(format!("{}/oauth/v2/token", self.config.issuer))
                .map_err(|e| ApiError::internal(e.to_string()))?,
        )
        .set_redirect_uri(
            RedirectUrl::new(redirect_uri.to_string())
                .map_err(|e| ApiError::internal(e.to_string()))?,
        );
        Ok(client)
    }
}

fn header_value(value: impl AsRef<str>) -> axum::http::HeaderValue {
    axum::http::HeaderValue::from_str(value.as_ref()).expect("header value")
}

fn oidc(app: &App) -> ApiResult<&Oidc> {
    app.oidc
        .as_ref()
        .ok_or_else(|| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "err.auth.unavailable"))
}

/// The legacy same-origin SPA (served at the app origin before the Pages
/// cutover) initiates login from that host. It needs the old callback host so
/// its transaction cookie remains on the same host; Pages/Profile logins use
/// the configured Profile callback. Both URIs stay registered in the IdP.
fn request_redirect_uri(config: &OidcConfig, headers: &HeaderMap) -> String {
    let legacy_origin = config
        .app_origin
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches('/');
    let legacy_host = url::Url::parse(legacy_origin)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase));
    let request_host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|h| h.split(':').next().unwrap_or(h).to_ascii_lowercase());
    if let (Some(legacy_host), Some(request_host)) = (legacy_host, request_host) {
        if legacy_host == request_host {
            return format!("{legacy_origin}/api/auth/oidc/callback");
        }
    }
    config.redirect_uri.clone()
}

/// Opaque local session ids are `random_hex(32)`: 64 lowercase hex chars.
/// Old pre-split bundles send their HMAC game ticket as a Bearer alongside the
/// legacy cookie, so only a value of that shape is treated as an opaque
/// session id. A malformed-looking opaque id still does not fall back to the
/// cookie, while a v1 ticket (or any other bearer) does.
pub(crate) fn looks_like_opaque_session_id(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn local_session(app: &App, headers: &HeaderMap) -> ApiResult<Option<LocalSession>> {
    // Bearer is preferred for Pages and other cross-origin deployments. Keep
    // the legacy same-origin cookie as a compatibility fallback; an invalid
    // opaque Bearer never falls back to a different cookie's identity. A
    // non-opaque Bearer (legacy v1 game/name ticket) is not an opaque session
    // id at all, so the legacy cookie remains authoritative.
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| !v.is_empty());
    let id = match bearer {
        Some(value) if looks_like_opaque_session_id(value) => Some(value.to_owned()),
        Some(_) => cookie_value(headers, SESSION_COOKIE),
        None => cookie_value(headers, SESSION_COOKIE),
    };
    let Some(id) = id else {
        return Ok(None);
    };
    let now = app.now();
    let session = app.sessions.session(&id, now)?;
    if let Some(session) = &session {
        if session.issuer.is_empty() {
            app.store.touch_guest(&session.account_id, now)?;
        }
    }
    Ok(session)
}

pub(crate) fn require_session(app: &App, headers: &HeaderMap) -> ApiResult<LocalSession> {
    local_session(app, headers)?.ok_or_else(ApiError::unauthorized)
}

pub(crate) fn csrf(headers: &HeaderMap, session: &LocalSession) -> ApiResult<()> {
    let token = headers
        .get("x-csrf-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if token.as_bytes().ct_eq(session.csrf.as_bytes()).into() {
        Ok(())
    } else {
        Err(ApiError::new(StatusCode::FORBIDDEN, "err.csrf"))
    }
}

/// Normalize an app origin to `scheme://host[:port]`. Only a trailing slash is
/// normalized; paths, userinfo, query strings, fragments and wildcards are
/// rejected so allowlist comparisons stay exact.
pub(crate) fn normalize_app_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('*') || trimmed.contains('@') || trimmed.contains(',')
    {
        return None;
    }
    let url = url::Url::parse(trimmed).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    if url.query().is_some() || url.fragment().is_some() {
        return None;
    }
    if url.path() != "/" && !url.path().is_empty() {
        return None;
    }
    if url.host_str()?.is_empty() {
        return None;
    }
    Some(url.origin().ascii_serialization())
}

/// Split BM_APP_ORIGIN into exact, normalized origins. Empty and malformed
/// entries and an explicit wildcard are dropped with a startup warning so the
/// CORS layer and the OIDC allowlist always agree (the allowlist is validated
/// once here instead of being re-interpreted per request).
pub fn parse_app_origins(raw: &str) -> Vec<String> {
    let mut origins: Vec<String> = Vec::new();
    for entry in raw
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
    {
        if entry == "*" {
            eprintln!("BM_APP_ORIGIN wildcard entry ignored (must be explicit): {entry}");
            continue;
        }
        match normalize_app_origin(entry) {
            Some(origin) => {
                if !origins.contains(&origin) {
                    origins.push(origin);
                }
            }
            None => eprintln!("BM_APP_ORIGIN entry ignored (malformed): {entry}"),
        }
    }
    origins
}

fn allowed_app_origins(config: &OidcConfig) -> Vec<String> {
    parse_app_origins(&config.app_origin)
}

fn legacy_app_origin(config: &OidcConfig) -> String {
    allowed_app_origins(config)
        .first()
        .cloned()
        .unwrap_or_default()
}

/// Choose the app origin for this login transaction. Only an exact entry in
/// the BM_APP_ORIGIN allowlist is accepted; an absent, malformed or unlisted
/// value falls back to the canonical first entry (fail-closed: the selected
/// origin always comes from the allowlist). With no configured allowlist the
/// legacy same-origin relative return is kept.
/// True when the success redirect is back to the legacy same-origin app and
/// the legacy cookie already authenticates the page. The old static bundle
/// does not consume `session_id` (and the URL would retain the session id), so
/// the callback omits it there. Pages and cross-origin bm-profile logins keep
/// the one-time handoff.
fn legacy_same_origin_callback(
    config: &OidcConfig,
    app_origin: Option<&str>,
    headers: &HeaderMap,
) -> bool {
    let selected = select_app_origin(config, app_origin);
    let Some(legacy) = normalize_app_origin(&legacy_app_origin(config)) else {
        return false;
    };
    if selected != legacy {
        return false;
    }
    let legacy_host = url::Url::parse(&legacy)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase));
    let request_host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|h| h.split(':').next().unwrap_or(h).to_ascii_lowercase());
    matches!((legacy_host, request_host), (Some(a), Some(b)) if a == b)
}

fn select_app_origin(config: &OidcConfig, requested: Option<&str>) -> String {
    let allowed = allowed_app_origins(config);
    if let Some(requested) = requested {
        if let Some(normalized) = normalize_app_origin(requested) {
            if allowed.iter().any(|origin| origin == &normalized) {
                return normalized;
            }
        }
    }
    allowed
        .first()
        .cloned()
        .unwrap_or_else(|| legacy_app_origin(config))
}

fn app_return_url_for(config: &OidcConfig, app_origin: Option<&str>, return_to: &str) -> String {
    let origin = select_app_origin(config, app_origin);
    let return_to = valid_return_to(return_to).unwrap_or_else(|| "/menu".into());
    format!("{origin}{return_to}")
}

#[cfg(test)]
fn app_return_url(config: &OidcConfig, return_to: &str) -> String {
    app_return_url_for(config, None, return_to)
}

/// The first login page is a short-lived, no-cache delivery document on the
/// Profile origin. It stores the opaque bearer on the app origin and then
/// replaces the URL, so the token is not retained in history or logs.
fn app_return_url_with_session_for(
    config: &OidcConfig,
    app_origin: Option<&str>,
    return_to: &str,
    session_id: &str,
) -> String {
    let origin = select_app_origin(config, app_origin);
    let return_to = valid_return_to(return_to).unwrap_or_else(|| "/menu".into());
    let absolute = if origin.is_empty() {
        format!("https://local.invalid{return_to}")
    } else {
        format!("{origin}{return_to}")
    };
    let Ok(mut url) = url::Url::parse(&absolute) else {
        // Validated origins and return paths normally parse; never panic in a
        // request if a deployment value still slips through.
        return absolute;
    };
    // The callback URL carries exactly one server-issued session_id. Strip
    // any reserved parameter that a pre-fix transaction may still contain.
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(key, _)| key != "session_id")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    url.set_query(None);
    if !kept.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in kept {
            pairs.append_pair(&key, &value);
        }
    }
    url.query_pairs_mut().append_pair("session_id", session_id);
    if origin.is_empty() {
        format!(
            "{}{}{}",
            url.path(),
            url.query().map(|q| format!("?{q}")).unwrap_or_default(),
            url.fragment().map(|q| format!("#{q}")).unwrap_or_default()
        )
    } else {
        url.to_string()
    }
}

#[cfg(test)]
fn app_return_url_with_session(config: &OidcConfig, return_to: &str, session_id: &str) -> String {
    app_return_url_with_session_for(config, None, return_to, session_id)
}

fn valid_return_to(path: &str) -> Option<String> {
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains('\\')
        || path.contains(['\r', '\n'])
    {
        return None;
    }
    let url = url::Url::parse(&format!("https://local.invalid{path}")).ok()?;
    if url.host_str() != Some("local.invalid")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    // `session_id` belongs to the server-issued login handoff. Drop every
    // occurrence (including percent-encoded spellings, decoded by
    // query_pairs) before the transaction is stored, so a crafted return_to
    // cannot shadow the server token at the callback. Other params and the
    // fragment are preserved.
    let has_session_id = url.query_pairs().any(|(key, _)| key == "session_id");
    if !has_session_id {
        return Some(format!(
            "{}{}{}",
            url.path(),
            url.query().map(|q| format!("?{q}")).unwrap_or_default(),
            url.fragment().map(|q| format!("#{q}")).unwrap_or_default()
        ));
    }
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(key, _)| key != "session_id")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let mut cleaned = url;
    cleaned.set_query(None);
    if !kept.is_empty() {
        let mut pairs = cleaned.query_pairs_mut();
        for (key, value) in kept {
            pairs.append_pair(&key, &value);
        }
    }
    Some(format!(
        "{}{}{}",
        cleaned.path(),
        cleaned.query().map(|q| format!("?{q}")).unwrap_or_default(),
        cleaned
            .fragment()
            .map(|q| format!("#{q}"))
            .unwrap_or_default()
    ))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LoginQuery {
    /// Accept the frontend's snake_case query as well as the localized camelCase form.
    #[serde(alias = "return_to")]
    pub return_to: String,
    /// Initiating app origin (`location.origin`) sent by the Pages bundle.
    /// Absent keeps the legacy first-origin behavior.
    #[serde(alias = "app_origin")]
    pub app_origin: Option<String>,
}

pub async fn login(
    State(app): State<Arc<App>>,
    Query(q): Query<LoginQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let return_to = valid_return_to(&q.return_to).unwrap_or_else(|| "/menu".into());
    let selected_origin = select_app_origin(&oidc(&app)?.config, q.app_origin.as_deref());
    let guest = local_session(&app, &headers)?.filter(|s| s.issuer.is_empty());
    let (tx, browser) = app.sessions.create_transaction_with_app_origin(
        &return_to,
        guest.as_ref().map(|s| s.account_id.as_str()),
        (!selected_origin.is_empty()).then_some(selected_origin.as_str()),
        crate::now(),
    )?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let tx = app.sessions.update_verifier(&tx, verifier.secret()).await?;
    let redirect_uri = request_redirect_uri(&oidc(&app)?.config, &headers);
    let redirect_url =
        RedirectUrl::new(redirect_uri).map_err(|e| ApiError::internal(e.to_string()))?;
    let url = oidc(&app)?
        .client()
        .await?
        .authorize_url(
            AuthenticationFlow::AuthorizationCode::<CoreResponseType>,
            move || CsrfToken::new(tx.state.clone()),
            move || Nonce::new(tx.nonce.clone()),
        )
        .add_scope(Scope::new("profile".into()))
        .add_scope(Scope::new("offline_access".into()))
        .set_pkce_challenge(challenge)
        .set_redirect_uri(Cow::Owned(redirect_url))
        .url();
    Ok((
        [(header::SET_COOKIE, browser_cookie(&browser))],
        axum::response::Redirect::to(url.0.as_str()),
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

pub async fn callback(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(q): Query<CallbackQuery>,
) -> ApiResult<Response> {
    let browser = cookie_value(&headers, "__Host-bm_oidc")
        .ok_or_else(|| ApiError::bad("err.auth.transaction"))?;
    let state = q.state.ok_or_else(|| ApiError::bad("err.auth.state"))?;
    let tx = app
        .sessions
        .consume_transaction(&state, &browser, crate::now())?;
    let verifier = PkceCodeVerifier::new(tx.verifier.clone());
    let config = oidc(&app)?.config.clone();
    if let Some(_error) = q.error {
        return Ok((
            [
                (header::SET_COOKIE, clear_browser_cookie()),
                (header::CACHE_CONTROL, "no-store".to_string()),
                (header::REFERRER_POLICY, "no-referrer".to_string()),
            ],
            axum::response::Redirect::to(&app_return_url_for(
                &config,
                tx.app_origin.as_deref(),
                &tx.return_to,
            )),
        )
            .into_response());
    }
    let code = q.code.ok_or_else(|| ApiError::bad("err.auth.code"))?;
    let redirect_uri = request_redirect_uri(&config, &headers);
    let oidc_client = oidc(&app)?.http.clone();
    let token = oidc(&app)?
        .client_with_redirect(&redirect_uri)
        .await?
        .exchange_code(AuthorizationCode::new(code))
        .set_pkce_verifier(verifier)
        .request_async(&|request| async_http_client_with(oidc_client.clone(), request))
        .await
        .map_err(|e| {
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                game_core::msg::Msg::new("err.auth.exchange").text("detail", e.to_string()),
            )
        })?;
    let id_token = token
        .id_token()
        .ok_or_else(|| ApiError::bad("err.auth.id_token"))?;
    let client = oidc(&app)?.client().await?;
    let verifier = client.id_token_verifier().set_other_audience_verifier_fn({
        let project_id = config.project_id.clone();
        move |aud| aud.as_str() == project_id
    });
    let claims = id_token
        .claims(&verifier, &Nonce::new(tx.nonce.clone()))
        .map_err(|e| {
            ApiError::bad(
                game_core::msg::Msg::new("err.auth.id_token").text("detail", e.to_string()),
            )
        })?;
    validate_authorized_party(
        claims.audiences().len(),
        claims.authorized_party().map(|azp| azp.as_str()),
        &config.client_id,
    )?;
    if let Some(hash) = claims.access_token_hash() {
        let expected = AccessTokenHash::from_token(
            token.access_token(),
            id_token
                .signing_alg()
                .map_err(|e| ApiError::internal(e.to_string()))?,
            id_token
                .signing_key(&verifier)
                .map_err(|e| ApiError::internal(e.to_string()))?,
        )
        .map_err(|e| ApiError::internal(e.to_string()))?;
        if hash != &expected {
            return Err(ApiError::bad("err.auth.access_token_hash"));
        }
    }
    let subject = claims.subject().to_string();
    let name = claims
        .nickname()
        .and_then(|x| x.iter().next().map(|(_, v)| v.to_string()))
        .or_else(|| claims.preferred_username().map(|x| x.to_string()))
        .or_else(|| {
            claims
                .name()
                .and_then(|x| x.iter().next().map(|(_, v)| v.to_string()))
        })
        .unwrap_or_else(|| format!("Player {subject}"));
    let guest = tx
        .guest_account_id
        .as_deref()
        .and_then(|id| app.store.account(id))
        .filter(|a| a.guest);
    let account = if let Some(guest) = &guest {
        if !app.store.identity_exists(&config.issuer, &subject) {
            app.store.bind_guest_to_identity(
                &guest.id,
                &config.issuer,
                &subject,
                &name,
                crate::now(),
            )?
        } else {
            app.store
                .ensure_identity(&config.issuer, &subject, &name, crate::now())?
        }
    } else {
        app.store
            .ensure_identity(&config.issuer, &subject, &name, crate::now())?
    };
    if account.profile.is_none() {
        if let Some(guest_profile) = guest.as_ref().and_then(|g| g.profile.clone()) {
            app.store
                .set_profile_revision(&account.id, guest_profile, Some(0))?;
        }
    }
    if let Some(guest) = guest.filter(|g| g.id != account.id) {
        // An existing account gets a server-issued alias for this device's old
        // guest seats. In-place promotion needs none because sub is unchanged.
        app.store.add_game_alias(&account.id, &guest.id)?;
        if account.profile.is_some() {
            // Retain the unlinked guest profile as an explicit recovery copy.
            app.store.update_account(guest)?;
        }
    }
    let session = app.sessions.create_session(
        &account.id,
        &config.issuer,
        &subject,
        Some(token.access_token().secret().clone()),
        token.refresh_token().map(|x| x.secret().clone()),
        None::<String>,
        crate::now(),
    )?;
    let return_url = if legacy_same_origin_callback(&config, tx.app_origin.as_deref(), &headers) {
        app_return_url_for(&config, tx.app_origin.as_deref(), &tx.return_to)
    } else {
        app_return_url_with_session_for(
            &config,
            tx.app_origin.as_deref(),
            &tx.return_to,
            &session.id,
        )
    };
    let mut response = axum::response::Redirect::to(&return_url).into_response();
    response
        .headers_mut()
        .append(header::SET_COOKIE, header_value(clear_browser_cookie()));
    response.headers_mut().append(
        header::SET_COOKIE,
        header_value(session_cookie(&session.id)),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, header_value("no-store"));
    response
        .headers_mut()
        .insert(header::REFERRER_POLICY, header_value("no-referrer"));
    Ok(response)
}

pub async fn auth_session(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Response> {
    let Some(session) = local_session(&app, &headers)? else {
        return Ok((
            [(header::CACHE_CONTROL, "no-store")],
            Json(serde_json::json!({"authenticated": false})),
        )
            .into_response());
    };
    let account = app
        .store
        .account(&session.account_id)
        .ok_or_else(ApiError::unauthorized)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({
            "authenticated": !session.issuer.is_empty(), "guest": session.issuer.is_empty(),
            "token": session.id, "csrfToken": session.csrf,
            "account": AccountView::from(&account),
            "profile": account.profile,
        })),
    )
        .into_response())
}

pub async fn auth_logout(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Response> {
    let session = require_session(&app, &headers)?;
    csrf(&headers, &session)?;
    app.sessions.remove_session(&session.id)?;
    if let Some(token) = session
        .refresh_token
        .as_ref()
        .or(session.access_token.as_ref())
    {
        // A provider's discovery revocation endpoint is standard. Do not make
        // local logout fail if the IdP is already unavailable.
        let client = oidc(&app)?.client().await?;
        let client = client.set_revocation_url(
            openidconnect::RevocationUrl::new(format!(
                "{}/oauth/v2/revoke",
                oidc(&app)?.config.issuer
            ))
            .map_err(|e| ApiError::internal(e.to_string()))?,
        );
        let http = oidc(&app)?.http.clone();
        let _ = client
            .revoke_token(oauth2::StandardRevocableToken::RefreshToken(
                RefreshToken::new(token.clone()),
            ))
            .map_err(|e| ApiError::internal(e.to_string()))?
            .request_async(&|request| async_http_client_with(http.clone(), request))
            .await;
    }
    let mut response = Json(serde_json::json!({"ok": true})).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, header_value("no-store"));
    response
        .headers_mut()
        .append(header::SET_COOKIE, header_value(clear_session_cookie()));
    response.headers_mut().append(
        header::SET_COOKIE,
        header_value(crate::clear_profile_cookie()),
    );
    Ok(response)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRequest {
    #[serde(deserialize_with = "crate::deserialize_profile")]
    pub profile: String,
}

pub async fn import_profile(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(req): Json<ImportRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    let session = require_session(&app, &headers)?;
    csrf(&headers, &session)?;
    validate_profile(&req.profile)?;
    let (_, revision) =
        app.store
            .set_profile_revision(&session.account_id, req.profile.clone(), Some(0))?;
    Ok(Json(
        serde_json::json!({"ok": true, "profile": req.profile, "revision": revision}),
    ))
}

pub fn validate_profile(profile: &str) -> ApiResult<()> {
    if profile.len() > crate::MAX_PROFILE {
        return Err(ApiError::bad("err.profile.too_large"));
    }
    let value: serde_json::Value =
        serde_json::from_str(profile).map_err(|_| ApiError::bad("err.profile.invalid"))?;
    if !value.is_object() {
        return Err(ApiError::bad("err.profile.invalid"));
    }
    Ok(())
}

pub async fn refresh(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Response> {
    let session = require_session(&app, &headers)?;
    csrf(&headers, &session)?;
    let refresh = session
        .refresh_token
        .ok_or_else(|| ApiError::bad("err.auth.no_refresh"))?;
    let oidc_client = oidc(&app)?.http.clone();
    let token = oidc(&app)?
        .client()
        .await?
        .exchange_refresh_token(&RefreshToken::new(refresh))
        .request_async(&|request| async_http_client_with(oidc_client.clone(), request))
        .await
        .map_err(|_| ApiError::unauthorized())?;
    app.sessions.replace_refresh(
        &session.id,
        Some(token.access_token().secret().clone()),
        token.refresh_token().map(|t| t.secret().clone()),
    )?;
    Ok((
        [(header::CACHE_CONTROL, header_value("no-store"))],
        Json(serde_json::json!({"ok": true, "rotated": token.refresh_token().is_some()})),
    )
        .into_response())
}

pub async fn logout_page() -> impl IntoResponse {
    axum::response::Redirect::to("/")
}

fn validate_authorized_party(
    audience_count: usize,
    authorized_party: Option<&str>,
    client_id: &str,
) -> ApiResult<()> {
    if audience_count > 1 && authorized_party.is_none() {
        return Err(ApiError::bad("err.auth.azp_required"));
    }
    if authorized_party.is_some_and(|azp| azp != client_id) {
        return Err(ApiError::bad("err.auth.azp"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        app_return_url, app_return_url_for, app_return_url_with_session,
        app_return_url_with_session_for, valid_return_to, validate_authorized_party,
    };

    fn config() -> super::OidcConfig {
        super::OidcConfig {
            issuer: "https://issuer.example".into(),
            client_id: "client".into(),
            client_secret: "secret".into(),
            redirect_uri: "https://bm-profile.example/api/auth/oidc/callback".into(),
            app_origin: "https://bm.piggy.link/".into(),
            project_id: "project".into(),
            api_origin: None,
        }
    }

    #[test]
    fn login_redirect_uri_keeps_legacy_callback_on_app_host() {
        use axum::http::HeaderMap;
        let mut cfg = config();
        cfg.app_origin = "https://bm.piggy.link, https://preview.example.pages.dev".into();
        cfg.redirect_uri = "https://bm-profile.piggy.link/api/auth/oidc/callback".into();
        let mut legacy = HeaderMap::new();
        legacy.insert(axum::http::header::HOST, "bm.piggy.link".parse().unwrap());
        assert_eq!(
            super::request_redirect_uri(&cfg, &legacy),
            "https://bm.piggy.link/api/auth/oidc/callback"
        );
        let mut profile = HeaderMap::new();
        profile.insert(
            axum::http::header::HOST,
            "bm-profile.piggy.link".parse().unwrap(),
        );
        assert_eq!(
            super::request_redirect_uri(&cfg, &profile),
            "https://bm-profile.piggy.link/api/auth/oidc/callback"
        );
    }

    #[test]
    fn multiple_audiences_require_the_client_as_authorized_party() {
        assert!(validate_authorized_party(1, None, "app").is_ok());
        assert!(validate_authorized_party(2, None, "app").is_err());
        assert!(validate_authorized_party(2, Some("other"), "app").is_err());
        assert!(validate_authorized_party(2, Some("app"), "app").is_ok());
    }

    #[test]
    fn login_query_accepts_both_return_to_spellings() {
        let snake: super::LoginQuery = serde_json::from_str(r#"{"return_to":"/deck"}"#).unwrap();
        assert_eq!(snake.return_to, "/deck");
        let camel: super::LoginQuery = serde_json::from_str(r#"{"returnTo":"/deck"}"#).unwrap();
        assert_eq!(camel.return_to, "/deck");
    }

    #[test]
    fn return_to_is_a_local_path_only() {
        assert_eq!(
            valid_return_to("/menu?x=1#deck").as_deref(),
            Some("/menu?x=1#deck")
        );
        assert_eq!(valid_return_to("https://evil.example/menu"), None);
        assert_eq!(valid_return_to("//evil.example/menu"), None);
        assert_eq!(valid_return_to("/\\evil.example/menu"), None);
    }

    #[test]
    fn app_origin_selection_only_accepts_exact_allowlisted_origins() {
        let mut cfg = config();
        cfg.app_origin = "https://bm.piggy.link/, https://preview.example.pages.dev".into();
        assert_eq!(
            super::select_app_origin(&cfg, None),
            "https://bm.piggy.link"
        );
        assert_eq!(
            super::select_app_origin(&cfg, Some("https://preview.example.pages.dev")),
            "https://preview.example.pages.dev"
        );
        assert_eq!(
            super::select_app_origin(&cfg, Some("https://preview.example.pages.dev/")),
            "https://preview.example.pages.dev"
        );
        for rejected in [
            "https://evil.example",
            "https://preview.example.pages.dev/path",
            "https://user@preview.example.pages.dev",
            "https://preview.example.pages.dev?x=1",
            "https://preview.example.pages.dev#x",
            "https://*.pages.dev",
            "http://preview.example.pages.dev",
        ] {
            assert_eq!(
                super::select_app_origin(&cfg, Some(rejected)),
                "https://bm.piggy.link",
                "{rejected} must fail closed to the allowlist default"
            );
        }
        assert_eq!(
            super::normalize_app_origin("https://preview.example.pages.dev/").as_deref(),
            Some("https://preview.example.pages.dev")
        );
        assert_eq!(
            super::normalize_app_origin("https://preview.example.pages.dev//"),
            None
        );
    }

    #[test]
    fn shared_origin_parse_normalizes_dedupes_and_drops_bad_entries() {
        assert_eq!(
            super::parse_app_origins(
                "https://bm.piggy.link/, *, https://Preview.Example.pages.dev, bad url, https://bm.piggy.link, https://preview.example.pages.dev/"
            ),
            vec![
                "https://bm.piggy.link".to_string(),
                "https://preview.example.pages.dev".to_string(),
            ]
        );
        assert!(super::parse_app_origins(" , ").is_empty());
    }

    #[test]
    fn empty_allowlist_keeps_relative_same_origin_return() {
        let mut cfg = config();
        cfg.app_origin = String::new();
        assert_eq!(super::select_app_origin(&cfg, None), "");
        assert_eq!(app_return_url(&cfg, "/menu?x=1#deck"), "/menu?x=1#deck");
        assert_eq!(
            app_return_url_with_session(&cfg, "/menu?x=1", "session-1"),
            "/menu?x=1&session_id=session-1"
        );
    }

    #[test]
    fn return_to_strips_all_reserved_session_id_occurrences() {
        assert_eq!(
            valid_return_to("/menu?session_id=attacker").as_deref(),
            Some("/menu")
        );
        assert_eq!(
            valid_return_to("/menu?session_id=attacker&x=1&session_id=stolen#deck").as_deref(),
            Some("/menu?x=1#deck")
        );
        assert_eq!(
            valid_return_to("/menu?session%5Fid=attacker&x=1").as_deref(),
            Some("/menu?x=1")
        );
        assert_eq!(
            valid_return_to("/menu?session_id=attacker#deck").as_deref(),
            Some("/menu#deck")
        );
        assert_eq!(
            valid_return_to("/menu?x=1&session_id=#deck").as_deref(),
            Some("/menu?x=1#deck")
        );
    }

    #[test]
    fn callback_uses_stored_app_origin_and_keeps_server_session_id_only_once() {
        let mut cfg = config();
        cfg.app_origin = "https://bm.piggy.link, https://preview.example.pages.dev".into();
        assert_eq!(
            app_return_url_for(&cfg, Some("https://preview.example.pages.dev"), "/menu?x=1"),
            "https://preview.example.pages.dev/menu?x=1"
        );
        // Legacy bundle / pre-field transaction still returns to the first origin.
        assert_eq!(
            app_return_url_for(&cfg, None, "/menu?x=1"),
            "https://bm.piggy.link/menu?x=1"
        );
        // A tampered or stale stored origin fails closed to the first allowlisted origin.
        assert_eq!(
            app_return_url_for(&cfg, Some("https://evil.example"), "/menu"),
            "https://bm.piggy.link/menu"
        );
        let handoff = app_return_url_with_session_for(
            &cfg,
            Some("https://preview.example.pages.dev"),
            "/menu?session_id=attacker&x=1&session_id=other#deck",
            "server-session",
        );
        let parsed = url::Url::parse(&handoff).unwrap();
        assert_eq!(
            parsed.origin().ascii_serialization(),
            "https://preview.example.pages.dev"
        );
        assert_eq!(parsed.path(), "/menu");
        assert_eq!(parsed.fragment(), Some("deck"));
        assert_eq!(
            parsed.query_pairs().collect::<Vec<_>>(),
            vec![
                ("x".into(), "1".into()),
                ("session_id".into(), "server-session".into())
            ]
        );
        assert_eq!(handoff.matches("session_id=").count(), 1);
    }

    #[test]
    fn callback_returns_to_app_origin_with_one_time_session_id() {
        let base = config();
        assert_eq!(
            app_return_url(&base, "/menu?x=1"),
            "https://bm.piggy.link/menu?x=1"
        );
        let mut multi = config();
        multi.app_origin = "https://bm.piggy.link, https://preview.example.pages.dev".into();
        assert_eq!(
            app_return_url(&multi, "/menu"),
            "https://bm.piggy.link/menu"
        );
        let handoff = app_return_url_with_session(&base, "/menu?x=1", "session-1");
        let parsed = url::Url::parse(&handoff).unwrap();
        assert_eq!(
            parsed.origin().ascii_serialization(),
            "https://bm.piggy.link"
        );
        assert_eq!(parsed.path(), "/menu");
        assert_eq!(
            parsed.query_pairs().collect::<Vec<_>>(),
            vec![
                ("x".into(), "1".into()),
                ("session_id".into(), "session-1".into())
            ]
        );
    }
}
