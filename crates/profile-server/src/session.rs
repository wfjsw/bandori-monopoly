//! Durable, opaque local application sessions and login transactions.
//!
//! Cookies contain only random identifiers. The server-side JSON document is
//! atomically replaced under one mutex; the OIDC refresh token is never sent
//! to the browser or written into URLs. This is deliberately a single-process
//! store: the production profile unit owns its data directory.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::ApiError;
use crate::error::ApiResult;
use crate::store::{random_hex, read_doc as docs, write_doc as writes};

pub const SESSION_COOKIE: &str = "__Host-bm_session";
pub const SESSION_TTL: u64 = 7 * 24 * 60 * 60;
pub const GUEST_TTL: u64 = 30 * 24 * 60 * 60;
pub const GUEST_RENEW_INTERVAL: u64 = 60 * 60;
pub const TRANSACTION_TTL: u64 = 10 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub state: String,
    pub nonce: String,
    pub verifier: String,
    pub browser: String,
    pub return_to: String,
    /// Allowlisted app origin selected when login began. The callback and its
    /// error redirect return to this origin; missing on pre-fix transactions.
    #[serde(default)]
    pub app_origin: Option<String>,
    /// Guest authenticated by the browser cookie when login began.
    #[serde(default)]
    pub guest_account_id: Option<String>,
    pub expires: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalSession {
    pub id: String,
    pub account_id: String,
    pub csrf: String,
    pub issuer: String,
    pub subject: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub idp_session_id: Option<String>,
    pub expires: u64,
    pub created: u64,
}

#[derive(Default)]
struct State {
    transactions: Vec<Transaction>,
    sessions: Vec<LocalSession>,
}

pub struct SessionStore {
    dir: std::path::PathBuf,
    state: Mutex<State>,
}

impl SessionStore {
    pub fn open(dir: &std::path::Path) -> Result<Self, String> {
        let transactions: docs::Doc<Transaction> =
            docs::read(&dir.join("login-transactions.json"))?;
        let sessions: docs::Doc<LocalSession> = docs::read(&dir.join("sessions.json"))?;
        Ok(Self {
            dir: dir.into(),
            state: Mutex::new(State {
                transactions: transactions.items,
                sessions: sessions.items,
            }),
        })
    }

    pub fn create_transaction(
        &self,
        return_to: &str,
        guest_account_id: Option<&str>,
        now: u64,
    ) -> ApiResult<(Transaction, String)> {
        self.create_transaction_with_app_origin(return_to, guest_account_id, None, now)
    }

    /// Create a login transaction bound to an allowlisted initiating app
    /// origin, so the callback returns to the origin the login began on.
    pub fn create_transaction_with_app_origin(
        &self,
        return_to: &str,
        guest_account_id: Option<&str>,
        app_origin: Option<&str>,
        now: u64,
    ) -> ApiResult<(Transaction, String)> {
        let tx = Transaction {
            state: random_hex(24),
            nonce: random_hex(24),
            verifier: random_hex(32),
            browser: random_hex(24),
            return_to: return_to.into(),
            app_origin: app_origin.map(str::to_string),
            guest_account_id: guest_account_id.map(str::to_string),
            expires: now + TRANSACTION_TTL,
        };
        let mut s = self.state.lock().unwrap();
        s.transactions.retain(|t| t.expires > now);
        s.transactions.push(tx.clone());
        writes::write(
            &self.dir.join("login-transactions.json"),
            &docs::Doc {
                items: s.transactions.clone(),
            },
        )
        .map_err(ApiError::internal)?;
        Ok((tx.clone(), tx.browser.clone()))
    }

    pub async fn update_verifier(
        &self,
        tx: &Transaction,
        verifier: &str,
    ) -> ApiResult<Transaction> {
        let mut s = self.state.lock().unwrap();
        let slot = s
            .transactions
            .iter_mut()
            .find(|t| t.state == tx.state)
            .ok_or_else(|| ApiError::bad("err.auth.transaction"))?;
        slot.verifier = verifier.to_string();
        let tx = slot.clone();
        writes::write(
            &self.dir.join("login-transactions.json"),
            &docs::Doc {
                items: s.transactions.clone(),
            },
        )
        .map_err(ApiError::internal)?;
        Ok(tx)
    }

    /// Atomically consume a state. A replay cannot create a second account.
    pub fn consume_transaction(
        &self,
        state: &str,
        browser: &str,
        now: u64,
    ) -> ApiResult<Transaction> {
        let mut s = self.state.lock().unwrap();
        let Some(pos) = s
            .transactions
            .iter()
            .position(|t| t.state == state && t.browser == browser && t.expires > now)
        else {
            return Err(ApiError::bad("err.auth.transaction"));
        };
        let tx = s.transactions.remove(pos);
        writes::write(
            &self.dir.join("login-transactions.json"),
            &docs::Doc {
                items: s.transactions.clone(),
            },
        )
        .map_err(ApiError::internal)?;
        Ok(tx)
    }

    pub fn create_guest_session(&self, account_id: &str, now: u64) -> ApiResult<LocalSession> {
        self.create_session_with_ttl(account_id, "", "", None, None, None, now, GUEST_TTL)
    }

    pub fn create_session(
        &self,
        account_id: &str,
        issuer: &str,
        subject: &str,
        access_token: Option<String>,
        refresh_token: Option<String>,
        idp_session_id: Option<String>,
        now: u64,
    ) -> ApiResult<LocalSession> {
        self.create_session_with_ttl(
            account_id,
            issuer,
            subject,
            access_token,
            refresh_token,
            idp_session_id,
            now,
            SESSION_TTL,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_session_with_ttl(
        &self,
        account_id: &str,
        issuer: &str,
        subject: &str,
        access_token: Option<String>,
        refresh_token: Option<String>,
        idp_session_id: Option<String>,
        now: u64,
        ttl: u64,
    ) -> ApiResult<LocalSession> {
        let session = LocalSession {
            id: random_hex(32),
            account_id: account_id.into(),
            csrf: random_hex(24),
            issuer: issuer.into(),
            subject: subject.into(),
            access_token,
            refresh_token,
            idp_session_id,
            expires: now + ttl,
            created: now,
        };
        let mut s = self.state.lock().unwrap();
        s.sessions.retain(|x| x.expires > now);
        s.sessions.push(session.clone());
        writes::write(
            &self.dir.join("sessions.json"),
            &docs::Doc {
                items: s.sessions.clone(),
            },
        )
        .map_err(ApiError::internal)?;
        Ok(session)
    }

    pub fn session(&self, id: &str, now: u64) -> ApiResult<Option<LocalSession>> {
        let mut s = self.state.lock().unwrap();
        let mut renew = false;
        let mut previous_expires = 0;
        let touched = if let Some(session) = s
            .sessions
            .iter_mut()
            .find(|x| x.id == id && x.expires > now)
        {
            // Guest touches extend the idle TTL. Writes are hourly rather
            // than on every asset/API request; login sessions retain 7 days.
            if session.expires.saturating_sub(now) < GUEST_TTL.saturating_sub(GUEST_RENEW_INTERVAL)
                && session.issuer.is_empty()
            {
                previous_expires = session.expires;
                session.expires = now + GUEST_TTL;
                renew = true;
            }
            Some(session.clone())
        } else {
            None
        };
        if renew {
            if let Err(e) = writes::write(
                &self.dir.join("sessions.json"),
                &docs::Doc {
                    items: s.sessions.clone(),
                },
            ) {
                // Keep memory and disk aligned on failure so the next request
                // observes the same expiry and can retry the touch.
                if let Some(session) = s.sessions.iter_mut().find(|x| x.id == id) {
                    session.expires = previous_expires;
                }
                return Err(ApiError::internal(e));
            }
        }
        Ok(touched)
    }

    pub fn cleanup(&self, now: u64) -> ApiResult<usize> {
        let mut s = self.state.lock().unwrap();
        let before = s.sessions.len();
        s.sessions.retain(|x| x.expires > now);
        let removed = before - s.sessions.len();
        if removed > 0 {
            writes::write(
                &self.dir.join("sessions.json"),
                &docs::Doc {
                    items: s.sessions.clone(),
                },
            )
            .map_err(ApiError::internal)?;
        }
        Ok(removed)
    }

    pub fn remove_session(&self, id: &str) -> ApiResult<Option<LocalSession>> {
        let mut s = self.state.lock().unwrap();
        let Some(pos) = s.sessions.iter().position(|x| x.id == id) else {
            return Ok(None);
        };
        let session = s.sessions.remove(pos);
        writes::write(
            &self.dir.join("sessions.json"),
            &docs::Doc {
                items: s.sessions.clone(),
            },
        )
        .map_err(ApiError::internal)?;
        Ok(Some(session))
    }

    pub fn replace_refresh(
        &self,
        id: &str,
        access_token: Option<String>,
        refresh_token: Option<String>,
    ) -> ApiResult<()> {
        let mut s = self.state.lock().unwrap();
        let Some(session) = s.sessions.iter_mut().find(|x| x.id == id) else {
            return Ok(());
        };
        session.access_token = access_token;
        if let Some(token) = refresh_token {
            session.refresh_token = Some(token);
        }
        writes::write(
            &self.dir.join("sessions.json"),
            &docs::Doc {
                items: s.sessions.clone(),
            },
        )
        .map_err(ApiError::internal)
    }
}

pub fn cookie_value(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(axum::http::header::COOKIE) {
        let Ok(value) = value.to_str() else {
            continue;
        };
        for part in value.split(';') {
            let Some((key, value)) = part.trim().split_once('=') else {
                continue;
            };
            if key == name {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Bind the browser to a login transaction without putting the verifier in the cookie.
pub fn browser_cookie(browser: &str) -> String {
    format!("__Host-bm_oidc={browser}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=600")
}

/// A browser-session cookie: no Expires/Max-Age. The 30-day idle expiry is
/// enforced server-side, so sessionStorage is never treated as identity.
pub fn guest_cookie(id: &str) -> String {
    format!("{SESSION_COOKIE}={id}; HttpOnly; Secure; SameSite=Lax; Path=/")
}

pub fn session_cookie(id: &str) -> String {
    format!("{SESSION_COOKIE}={id}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age={SESSION_TTL}")
}

pub fn clear_session_cookie() -> String {
    format!("{SESSION_COOKIE}=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0")
}

pub fn clear_browser_cookie() -> String {
    "__Host-bm_oidc=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0".into()
}

/// Store a digest of the raw token in a separate diagnostic, never the secret.
pub fn token_digest(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transactions_are_single_use_and_browser_bound() {
        let dir = std::env::temp_dir().join(format!("bm-sessions-{}", random_hex(8)));
        std::fs::create_dir_all(&dir).unwrap();
        let s = SessionStore::open(&dir).unwrap();
        let (tx, browser) = s.create_transaction("/menu", None, 10).unwrap();
        assert!(tx.app_origin.is_none());
        let (tx_origin, browser_origin) = s
            .create_transaction_with_app_origin(
                "/menu",
                None,
                Some("https://preview.example.pages.dev"),
                10,
            )
            .unwrap();
        assert_eq!(
            tx_origin.app_origin.as_deref(),
            Some("https://preview.example.pages.dev")
        );
        assert_eq!(
            s.consume_transaction(&tx_origin.state, &browser_origin, 10)
                .unwrap()
                .app_origin
                .as_deref(),
            Some("https://preview.example.pages.dev")
        );
        assert!(s.consume_transaction(&tx.state, "wrong", 10).is_err());
        assert_eq!(
            s.consume_transaction(&tx.state, &browser, 10)
                .unwrap()
                .return_to,
            "/menu"
        );
        assert!(s.consume_transaction(&tx.state, &browser, 10).is_err());
        assert_eq!(
            s.create_session("a", "i", "s", None, None, None, 10)
                .unwrap()
                .account_id,
            "a"
        );
        let reopened = SessionStore::open(&dir).unwrap();
        assert!(reopened
            .consume_transaction(&tx.state, &browser, 10)
            .is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
