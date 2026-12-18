//! Durable account and game-server tables.
//!
//! Both are small JSON documents under the data directory, rewritten
//! atomically (write `*.tmp`, then rename) under one mutex. Accounts are
//! looked up by cleaned display name; the id -- not the name -- is the stable
//! identity a ticket carries.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub persona: String,
    #[serde(default)]
    pub cn_id: String,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub profile_revision: u64,
    pub created: u64,
    pub last_seen: u64,
    /// Only unlinked accounts created through the guest endpoint are guests.
    #[serde(default)]
    pub guest: bool,
    /// Guest ids whose online seats this account may recover. Set only by
    /// the OIDC callback when an existing account wins over the device guest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub game_aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameServer {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub note: String,
}

/// One uploaded game-data blob (a rule build, a ruleset archive, tables).
/// Bytes live at `uploads/{id}/{name}`; the record is the index.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub owner: String,
    pub created: u64,
}

pub type Doc<T> = read_doc::Doc<T>;

impl<T> Default for Doc<T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityLink {
    pub issuer: String,
    pub subject: String,
    pub account_id: String,
    pub created: u64,
    pub last_login: u64,
}

pub struct Store {
    dir: PathBuf,
    accounts: Mutex<Doc<Account>>,
    links: Mutex<Doc<IdentityLink>>,
    servers: Mutex<Doc<GameServer>>,
    uploads: Mutex<Doc<Upload>>,
}

fn write_doc<T: Serialize, D: std::ops::Deref<Target = read_doc::Doc<T>>>(
    path: &Path,
    doc: &D,
) -> Result<(), String> {
    let parent = path.parent().ok_or("no parent directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(&**doc).map_err(|e| e.to_string())?;
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

impl Store {
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, String> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let accounts = read_doc::read(&dir.join("accounts.json"))?;
        let links = read_doc::read(&dir.join("identity-links.json"))?;
        let servers = read_doc::read(&dir.join("servers.json"))?;
        let uploads = read_doc::read(&dir.join("uploads.json"))?;
        Ok(Self {
            dir,
            accounts: Mutex::new(accounts),
            links: Mutex::new(links),
            servers: Mutex::new(servers),
            uploads: Mutex::new(uploads),
        })
    }

    fn account_path(&self) -> PathBuf {
        self.dir.join("accounts.json")
    }

    fn server_path(&self) -> PathBuf {
        self.dir.join("servers.json")
    }

    fn upload_path(&self) -> PathBuf {
        self.dir.join("uploads.json")
    }

    /// Directory holding upload `id`'s bytes.
    pub fn upload_dir(&self, id: &str) -> PathBuf {
        self.dir.join("uploads").join(id)
    }

    pub fn account(&self, id: &str) -> Option<Account> {
        self.accounts
            .lock()
            .unwrap()
            .items
            .iter()
            .find(|a| a.id == id)
            .cloned()
    }

    /// Extend a guest's account idle TTL at most once per hour. The HTTP
    /// auth path pairs this with the session store's hourly touch.
    pub fn touch_guest(&self, id: &str, now: u64) -> ApiResult<()> {
        let mut doc = self.accounts.lock().unwrap();
        let Some(account) = doc.items.iter_mut().find(|a| {
            a.id == id
                && a.guest
                && a.last_seen
                    .saturating_add(crate::session::GUEST_RENEW_INTERVAL)
                    <= now
        }) else {
            return Ok(());
        };
        let previous = account.last_seen;
        account.last_seen = now;
        if let Err(e) = write_doc(&self.account_path(), &doc) {
            if let Some(account) = doc.items.iter_mut().find(|a| a.id == id) {
                account.last_seen = previous;
            }
            return Err(ApiError::internal(e));
        }
        Ok(())
    }

    pub fn identity_exists(&self, issuer: &str, subject: &str) -> bool {
        self.links
            .lock()
            .unwrap()
            .items
            .iter()
            .any(|l| l.issuer == issuer && l.subject == subject)
    }

    pub fn remove_guest(&self, id: &str) -> ApiResult<()> {
        let mut doc = self.accounts.lock().unwrap();
        doc.items.retain(|a| a.id != id || !a.guest);
        write_doc(&self.account_path(), &doc).map_err(ApiError::internal)
    }

    pub fn account_is_linked(&self, id: &str) -> bool {
        self.links
            .lock()
            .unwrap()
            .items
            .iter()
            .any(|link| link.account_id == id)
    }

    /// A server guest never relies on a browser-chosen account id. The cookie
    /// session is bound to this account by the caller.
    pub fn create_guest(&self, now: u64) -> ApiResult<Account> {
        let mut doc = self.accounts.lock().unwrap();
        let suffix = random_hex(4);
        let a = Account {
            id: random_hex(12),
            name: format!("Guest {suffix}"),
            persona: String::new(),
            cn_id: String::new(),
            profile: None,
            profile_revision: 0,
            created: now,
            last_seen: now,
            guest: true,
            game_aliases: Vec::new(),
        };
        doc.items.push(a.clone());
        write_doc(&self.account_path(), &doc).map_err(ApiError::internal)?;
        Ok(a)
    }

    pub fn add_game_alias(&self, account_id: &str, guest_id: &str) -> ApiResult<()> {
        if account_id == guest_id {
            return Ok(());
        }
        let mut doc = self.accounts.lock().unwrap();
        let account = doc
            .items
            .iter_mut()
            .find(|a| a.id == account_id)
            .ok_or_else(ApiError::unauthorized)?;
        if !account.game_aliases.iter().any(|id| id == guest_id) {
            account.game_aliases.push(guest_id.to_string());
            write_doc(&self.account_path(), &doc).map_err(ApiError::internal)?;
        }
        Ok(())
    }

    /// Promote only a still-unlinked server guest. Never move or merge another
    /// account: the authenticated cookie, not a request body, proves the guest.
    pub fn bind_guest_to_identity(
        &self,
        guest_id: &str,
        issuer: &str,
        subject: &str,
        display_name: &str,
        now: u64,
    ) -> ApiResult<Account> {
        let mut links = self.links.lock().unwrap();
        let mut accounts = self.accounts.lock().unwrap();
        let Some(account) = accounts.items.iter_mut().find(|a| {
            a.id == guest_id && a.guest && !links.items.iter().any(|l| l.account_id == a.id)
        }) else {
            return Err(ApiError::bad("err.guest.not_found"));
        };
        if !display_name.is_empty() {
            account.name = game_core::net::clean_name(display_name);
        }
        account.guest = false;
        account.last_seen = now;
        links.items.push(IdentityLink {
            issuer: issuer.into(),
            subject: subject.into(),
            account_id: guest_id.into(),
            created: now,
            last_login: now,
        });
        let a = account.clone();
        write_doc(&self.account_path(), &accounts).map_err(ApiError::internal)?;
        write_doc(&self.dir.join("identity-links.json"), &links).map_err(ApiError::internal)?;
        Ok(a)
    }

    /// Expire only unused server-guest accounts. Login accounts and local
    /// IndexedDB data are deliberately outside this cleanup.
    pub fn cleanup_guests(&self, now: u64, ttl: u64) -> ApiResult<usize> {
        let mut accounts = self.accounts.lock().unwrap();
        let mut uploads = self.uploads.lock().unwrap();
        let expired: Vec<Upload> = uploads
            .items
            .iter()
            .filter(|u| {
                accounts
                    .items
                    .iter()
                    .any(|a| a.id == u.owner && a.guest && a.last_seen.saturating_add(ttl) <= now)
            })
            .cloned()
            .collect();
        for upload in &expired {
            match std::fs::remove_dir_all(self.upload_dir(&upload.id)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(ApiError::internal(e.to_string())),
            }
        }
        // Delete bytes first, then indexes. A crash after the bytes or upload
        // index can be retried; the account is never deleted before its bytes.
        let previous_uploads = uploads.items.clone();
        let expired_ids: std::collections::HashSet<&str> =
            expired.iter().map(|u| u.id.as_str()).collect();
        uploads
            .items
            .retain(|u| !expired_ids.contains(u.id.as_str()));
        if !expired.is_empty() {
            if let Err(e) = write_doc(&self.upload_path(), &uploads) {
                uploads.items = previous_uploads;
                return Err(ApiError::internal(e));
            }
        }
        let previous_accounts = accounts.items.clone();
        let before = accounts.items.len();
        accounts
            .items
            .retain(|a| !a.guest || a.last_seen.saturating_add(ttl) > now);
        let removed = before - accounts.items.len();
        if removed > 0 {
            if let Err(e) = write_doc(&self.account_path(), &accounts) {
                accounts.items = previous_accounts;
                return Err(ApiError::internal(e));
            }
        }
        Ok(removed)
    }

    /// Find the account named `name`, or create it. Returns the account.
    pub fn ensure_account(
        &self,
        name: &str,
        persona: &str,
        cn_id: &str,
        now: u64,
    ) -> ApiResult<Account> {
        // Find and insert under one lock: two simultaneous first sign-ins for
        // the same name must not create two accounts (later sign-ins resolve by
        // name and would strand the loser's profile).
        let mut doc = self.accounts.lock().unwrap();
        if let Some(slot) = doc.items.iter_mut().find(|a| a.name == name) {
            slot.last_seen = now;
            if !persona.is_empty() {
                slot.persona = persona.to_string();
            }
            if !cn_id.is_empty() {
                slot.cn_id = cn_id.to_string();
            }
            let a = slot.clone();
            write_doc(&self.account_path(), &doc).map_err(ApiError::internal)?;
            return Ok(a);
        }
        let a = Account {
            id: random_hex(12),
            name: name.to_string(),
            persona: persona.to_string(),
            cn_id: cn_id.to_string(),
            profile: None,
            profile_revision: 0,
            created: now,
            last_seen: now,
            guest: false,
            game_aliases: Vec::new(),
        };
        doc.items.push(a.clone());
        write_doc(&self.account_path(), &doc).map_err(ApiError::internal)?;
        Ok(a)
    }

    pub fn update_account(&self, a: Account) -> ApiResult<Account> {
        let mut doc = self.accounts.lock().unwrap();
        let Some(slot) = doc.items.iter_mut().find(|x| x.id == a.id) else {
            return Err(ApiError::unauthorized());
        };
        *slot = a.clone();
        write_doc(&self.account_path(), &doc).map_err(ApiError::internal)?;
        Ok(a)
    }

    pub fn set_profile(&self, id: &str, profile: String) -> ApiResult<u64> {
        self.set_profile_revision(id, profile, None).map(|(_, r)| r)
    }

    pub fn set_profile_revision(
        &self,
        id: &str,
        profile: String,
        expected: Option<u64>,
    ) -> ApiResult<(Account, u64)> {
        let mut doc = self.accounts.lock().unwrap();
        let a = doc
            .items
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(ApiError::unauthorized)?;
        if expected.is_some_and(|r| r != a.profile_revision) {
            return Err(ApiError::new(
                axum::http::StatusCode::CONFLICT,
                "err.profile.conflict",
            ));
        }
        a.profile = Some(profile);
        a.profile_revision += 1;
        a.last_seen = crate::now();
        let a = a.clone();
        write_doc(&self.account_path(), &doc).map_err(ApiError::internal)?;
        Ok((a.clone(), a.profile_revision))
    }

    pub fn ensure_identity(
        &self,
        issuer: &str,
        subject: &str,
        display_name: &str,
        now: u64,
    ) -> ApiResult<Account> {
        let mut links = self.links.lock().unwrap();
        let mut accounts = self.accounts.lock().unwrap();
        if let Some(link) = links
            .items
            .iter_mut()
            .find(|l| l.issuer == issuer && l.subject == subject)
        {
            link.last_login = now;
            let account = accounts
                .items
                .iter_mut()
                .find(|a| a.id == link.account_id)
                .ok_or_else(|| ApiError::internal("missing linked account"))?;
            account.last_seen = now;
            let a = account.clone();
            write_doc(&self.account_path(), &accounts).map_err(ApiError::internal)?;
            write_doc(&self.dir.join("identity-links.json"), &links).map_err(ApiError::internal)?;
            return Ok(a);
        }
        let a = Account {
            id: random_hex(12),
            name: game_core::net::clean_name(display_name),
            persona: String::new(),
            cn_id: String::new(),
            profile: None,
            profile_revision: 0,
            created: now,
            last_seen: now,
            guest: false,
            game_aliases: Vec::new(),
        };
        if a.name.is_empty() {
            return Err(ApiError::bad("err.name_required"));
        }
        accounts.items.push(a.clone());
        links.items.push(IdentityLink {
            issuer: issuer.into(),
            subject: subject.into(),
            account_id: a.id.clone(),
            created: now,
            last_login: now,
        });
        write_doc(&self.account_path(), &accounts).map_err(ApiError::internal)?;
        write_doc(&self.dir.join("identity-links.json"), &links).map_err(ApiError::internal)?;
        Ok(a)
    }

    pub fn servers(&self) -> Vec<GameServer> {
        self.servers.lock().unwrap().items.clone()
    }

    pub fn add_server(&self, name: &str, url: &str, note: &str) -> ApiResult<GameServer> {
        let url = url.trim().trim_end_matches('/').to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(ApiError::bad("err.server.url"));
        }
        let mut doc = self.servers.lock().unwrap();
        if doc.items.iter().any(|s| s.url == url) {
            return Err(ApiError::bad("err.server.duplicate"));
        }
        let s = GameServer {
            id: random_hex(6),
            name: name.trim().chars().take(32).collect(),
            url,
            note: note.trim().chars().take(120).collect(),
        };
        doc.items.push(s.clone());
        write_doc(&self.server_path(), &doc).map_err(ApiError::internal)?;
        Ok(s)
    }

    pub fn remove_server(&self, id: &str) -> ApiResult<bool> {
        let mut doc = self.servers.lock().unwrap();
        let before = doc.items.len();
        doc.items.retain(|s| s.id != id);
        let removed = doc.items.len() != before;
        if removed {
            write_doc(&self.server_path(), &doc).map_err(ApiError::internal)?;
        }
        Ok(removed)
    }

    pub fn uploads(&self) -> Vec<Upload> {
        self.uploads.lock().unwrap().items.clone()
    }

    pub fn upload(&self, id: &str) -> Option<Upload> {
        self.uploads
            .lock()
            .unwrap()
            .items
            .iter()
            .find(|u| u.id == id)
            .cloned()
    }

    /// Store one uploaded blob. The bytes land under `uploads/{id}/` before
    /// the index entry is written; a failed index write removes them again.
    pub fn put_upload(
        &self,
        name: &str,
        kind: &str,
        owner: &str,
        bytes: &[u8],
    ) -> ApiResult<Upload> {
        let id = random_hex(12);
        let name = safe_filename(name);
        let dir = self.upload_dir(&id);
        std::fs::create_dir_all(&dir).map_err(|e| ApiError::internal(e.to_string()))?;
        let file = dir.join(&name);
        let tmp = dir.join(".upload.tmp");
        std::fs::write(&tmp, bytes)
            .and_then(|_| std::fs::rename(&tmp, &file))
            .map_err(|e| ApiError::internal(e.to_string()))?;

        let digest = sha2::Sha256::digest(bytes);
        let sha256: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let u = Upload {
            id,
            name,
            kind: kind.trim().chars().take(32).collect(),
            size: bytes.len() as u64,
            sha256,
            owner: owner.to_string(),
            created: crate::now(),
        };
        let mut doc = self.uploads.lock().unwrap();
        doc.items.push(u.clone());
        if let Err(e) = write_doc(&self.upload_path(), &doc) {
            doc.items.pop();
            let _ = std::fs::remove_dir_all(&dir);
            return Err(ApiError::internal(e));
        }
        Ok(u)
    }

    /// Remove an upload and its bytes. `owner` `""` matches anyone.
    pub fn remove_upload(&self, id: &str, owner: &str) -> ApiResult<bool> {
        let mut doc = self.uploads.lock().unwrap();
        let Some(pos) = doc
            .items
            .iter()
            .position(|u| u.id == id && (owner.is_empty() || u.owner == owner))
        else {
            return Ok(false);
        };
        let u = doc.items.remove(pos);
        write_doc(&self.upload_path(), &doc).map_err(ApiError::internal)?;
        let _ = std::fs::remove_dir_all(self.upload_dir(&u.id));
        Ok(true)
    }
}

/// A display name reduced to something safe as a single path component.
fn safe_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(96)
        .collect();
    let cleaned = cleaned.trim_start_matches('.').to_string();
    if cleaned.is_empty() {
        "upload.bin".to_string()
    } else {
        cleaned
    }
}

/// `n` random bytes as hex.
pub mod read_doc {
    use super::*;
    #[derive(Serialize, Deserialize)]
    pub struct Doc<T> {
        #[serde(default = "Vec::new")]
        pub items: Vec<T>,
    }
    pub fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Doc<T>, String> {
        match std::fs::read_to_string(path) {
            Ok(s) => {
                serde_json::from_str(&s).map_err(|e| format!("{}: bad JSON: {e}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Doc { items: Vec::new() }),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }
}
pub mod write_doc {
    use super::*;
    pub fn write<T: Serialize>(path: &Path, doc: &read_doc::Doc<T>) -> Result<(), String> {
        write_doc(path, &doc)
    }
}

pub fn random_hex(n: usize) -> String {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).expect("system randomness");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}
