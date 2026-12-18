//! Profile-BFF OIDC flow. Discovery/JWKS and all standard claim checks are
//! provided by `openidconnect`; browser cookies never contain IdP tokens.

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
    pub fn new(config: OidcConfig) -> ApiResult<Self> {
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
            RedirectUrl::new(self.config.redirect_uri.clone())
                .map_err(|e| ApiError::internal(e.to_string()))?,
        );
        Ok(client)
    }
}

fn oidc(app: &App) -> ApiResult<&Oidc> {
    app.oidc
        .as_ref()
        .ok_or_else(|| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "err.auth.unavailable"))
}

pub(crate) fn local_session(app: &App, headers: &HeaderMap) -> ApiResult<Option<LocalSession>> {
    let Some(id) = cookie_value(headers, SESSION_COOKIE) else {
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

fn valid_return_to(path: &str) -> Option<String> {
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains('\\')
        || path.contains(['\r', '\n'])
    {
        return None;
    }
    let url = url::Url::parse(&format!("https://local.invalid{path}")).ok()?;
    if url.host_str() != Some("local.invalid") || !url.username().is_empty() {
        return None;
    }
    Some(format!(
        "{}{}{}",
        url.path(),
        url.query().map(|q| format!("?{q}")).unwrap_or_default(),
        url.fragment().map(|q| format!("#{q}")).unwrap_or_default()
    ))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LoginQuery {
    pub return_to: String,
}

pub async fn login(
    State(app): State<Arc<App>>,
    Query(q): Query<LoginQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let return_to = valid_return_to(&q.return_to).unwrap_or_else(|| "/menu".into());
    let guest = local_session(&app, &headers)?.filter(|s| s.issuer.is_empty());
    let (tx, browser) = app.sessions.create_transaction(
        &return_to,
        guest.as_ref().map(|s| s.account_id.as_str()),
        crate::now(),
    )?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let tx = app.sessions.update_verifier(&tx, verifier.secret()).await?;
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
    if let Some(_error) = q.error {
        return Ok((
            [(header::SET_COOKIE, clear_browser_cookie())],
            axum::response::Redirect::to(&tx.return_to),
        )
            .into_response());
    }
    let code = q.code.ok_or_else(|| ApiError::bad("err.auth.code"))?;
    let config = oidc(&app)?.config.clone();
    let oidc_client = oidc(&app)?.http.clone();
    let token = oidc(&app)?
        .client()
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
    Ok((
        [
            (header::SET_COOKIE, clear_browser_cookie()),
            (header::SET_COOKIE, session_cookie(&session.id)),
        ],
        axum::response::Redirect::to(&tx.return_to),
    )
        .into_response())
}

pub async fn auth_session(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    let Some(session) = local_session(&app, &headers)? else {
        return Ok(Json(serde_json::json!({"authenticated": false})));
    };
    let account = app
        .store
        .account(&session.account_id)
        .ok_or_else(ApiError::unauthorized)?;
    Ok(Json(serde_json::json!({
        "authenticated": !session.issuer.is_empty(), "guest": session.issuer.is_empty(), "csrfToken": session.csrf,
        "account": AccountView::from(&account),
        "profile": account.profile,
    })))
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
    Ok((
        [(header::SET_COOKIE, clear_session_cookie())],
        Json(serde_json::json!({"ok": true})),
    )
        .into_response())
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

pub async fn refresh(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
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
    Ok(Json(
        serde_json::json!({"ok": true, "rotated": token.refresh_token().is_some()}),
    ))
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
    use super::validate_authorized_party;

    #[test]
    fn multiple_audiences_require_the_client_as_authorized_party() {
        assert!(validate_authorized_party(1, None, "app").is_ok());
        assert!(validate_authorized_party(2, None, "app").is_err());
        assert!(validate_authorized_party(2, Some("other"), "app").is_err());
        assert!(validate_authorized_party(2, Some("app"), "app").is_ok());
    }
}
