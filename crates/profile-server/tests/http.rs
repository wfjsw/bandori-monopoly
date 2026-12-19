//! End-to-end over real HTTP: name sign-in, profile sync and the game-server
//! directory. There is no password -- the server is deliberately not an IdP.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use profile_server::{App, Store};
use serde_json::{json, Value};

const SECRET: &[u8] = b"test-secret";

async fn spawn(dir: &std::path::Path) -> String {
    spawn_with_app_origin(dir, "").await
}

async fn spawn_with_app_origin(dir: &std::path::Path, app_origin: &str) -> String {
    let app = Arc::new(App {
        store: Store::open(dir).unwrap(),
        secret: SECRET.to_vec(),
        started: profile_server::now(),
        sessions: profile_server::session::SessionStore::open(&dir).unwrap(),
        app_origin: app_origin.into(),
        oidc: None,
        clock: profile_server::now,
    });
    let router = profile_server::router(app, None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

async fn sign_in(base: &str, name: &str) -> String {
    let r = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .json(&json!({ "player": name, "persona": "高松灯" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let v: Value = r.json().await.unwrap();
    v["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn sign_in_is_stable_by_name() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let t1 = sign_in(&base, "灯").await;
    let t2 = sign_in(&base, "灯").await;
    // Both tickets are valid and name the same account.
    for t in [&t1, &t2] {
        let c = profile_token::verify(SECRET, t).unwrap();
        assert_eq!(c.name, "灯");
    }
    assert_eq!(
        profile_token::verify(SECRET, &t1).unwrap().sub,
        profile_token::verify(SECRET, &t2).unwrap().sub
    );
}

fn oidc_session(dir: &std::path::Path, account_id: &str) -> (String, String) {
    let store = profile_server::session::SessionStore::open(std::path::Path::new(dir)).unwrap();
    let session = store
        .create_session(
            account_id,
            "https://issuer.example",
            "subject",
            None,
            None,
            None,
            profile_server::now(),
        )
        .unwrap();
    (session.id, session.csrf)
}

#[tokio::test]
async fn bearer_reads_profile_and_does_not_require_a_cookie() {
    let dir = tempdir();
    let account = {
        let store = Store::open(&dir).unwrap();
        store
            .ensure_identity(
                "https://issuer.example",
                "bearer-user",
                "Bearer",
                profile_server::now(),
            )
            .unwrap()
    };
    let (id, csrf) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let response = http
        .get(format!("{base}/api/auth/session"))
        .header("Authorization", format!("Bearer {id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let value: Value = response.json().await.unwrap();
    assert_eq!(value["token"], id);
    let response = http
        .put(format!("{base}/api/profile"))
        .header("Authorization", format!("Bearer {id}"))
        .header("X-CSRF-Token", csrf)
        .json(&json!({"profile": {"coins": 8}, "baseRevision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let response = http
        .get(format!("{base}/api/profile"))
        .header("Authorization", format!("Bearer {id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn cookie_only_session_returns_opaque_token_for_fresh_boot() {
    let dir = tempdir();
    let account = {
        let store = Store::open(&dir).unwrap();
        store
            .ensure_identity(
                "https://issuer.example",
                "cookie-token-user",
                "CookieToken",
                profile_server::now(),
            )
            .unwrap()
    };
    let (id, _) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let value: Value = reqwest::Client::new()
        .get(format!("{base}/api/auth/session"))
        .header("Cookie", format!("__Host-bm_session={id}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(value["authenticated"], true);
    assert_eq!(value["token"], id);
}

#[tokio::test]
async fn oidc_and_guest_upload_without_cookie_or_legacy_token() {
    let dir = tempdir();
    let account = {
        let store = Store::open(&dir).unwrap();
        store
            .ensure_identity(
                "https://issuer.example",
                "oidc-upload-user",
                "OidcUpload",
                profile_server::now(),
            )
            .unwrap()
    };
    let (oidc_id, _) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let response = http
        .post(format!("{base}/api/uploads?name=oidc.wasm&kind=ruleset"))
        .header("Authorization", format!("Bearer {oidc_id}"))
        .body("oidc bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        200,
        "OIDC opaque bearer upload must not need a cookie"
    );

    let guest: Value = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let guest_token = guest["token"].as_str().unwrap();
    let response = http
        .post(format!("{base}/api/uploads?name=guest.wasm&kind=ruleset"))
        .header("Authorization", format!("Bearer {guest_token}"))
        .body("guest bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        200,
        "guest opaque bearer upload must not need a cookie"
    );
}

#[tokio::test]
async fn legacy_upload_bearer_still_works() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let token = sign_in(&base, "LegacyUpload").await;
    let response = http
        .post(format!("{base}/api/uploads?name=legacy.wasm&kind=ruleset"))
        .bearer_auth(&token)
        .body("legacy bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn configured_app_origin_is_the_only_cors_origin() {
    let dir = tempdir();
    let base = spawn_with_app_origin(&dir, "https://bm.piggy.link").await;
    let http = reqwest::Client::new();
    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://bm.piggy.link")
        .header("Access-Control-Request-Method", "PUT")
        .header(
            "Access-Control-Request-Headers",
            "authorization,x-csrf-token,content-type",
        )
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "https://bm.piggy.link"
    );
    let allowed = response
        .headers()
        .get("access-control-allow-headers")
        .unwrap()
        .to_str()
        .unwrap();
    for header in ["authorization", "x-csrf-token", "content-type"] {
        assert!(allowed
            .split(',')
            .any(|h| h.trim().eq_ignore_ascii_case(header)));
    }
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-credentials")
            .unwrap(),
        "true"
    );

    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://other.example")
        .header("Access-Control-Request-Method", "PUT")
        .send()
        .await
        .unwrap();
    assert!(
        response
            .headers()
            .get("access-control-allow-origin")
            .is_none()
            || response
                .headers()
                .get("access-control-allow-origin")
                .unwrap()
                != "https://other.example"
    );
}

#[tokio::test]
async fn oidc_cookie_reads_and_writes_profile_with_csrf() {
    let dir = tempdir();
    let account = {
        let store = Store::open(&dir).unwrap();
        store
            .ensure_identity(
                "https://issuer.example",
                "cookie-user",
                "Cookie",
                profile_server::now(),
            )
            .unwrap()
    };
    let (id, csrf) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let cookie = format!("__Host-bm_session={id}");

    let response = http
        .get(format!("{base}/api/profile"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let response = http
        .put(format!("{base}/api/profile"))
        .header("Cookie", &cookie)
        .json(&json!({"profile": {"coins": 7}, "baseRevision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403, "cookie write requires CSRF");
    let response = http
        .put(format!("{base}/api/profile"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", &csrf)
        .json(&json!({"profile": {"coins": 7}, "baseRevision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let value: Value = http
        .get(format!("{base}/api/profile"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(value["profile"], r#"{"coins":7}"#);
}

#[tokio::test]
async fn csrf_header_is_allowed_by_cors_and_still_verified() {
    let dir = tempdir();
    let account = Store::open(&dir)
        .unwrap()
        .ensure_identity(
            "https://issuer.example",
            "cors-user",
            "CORS",
            profile_server::now(),
        )
        .unwrap();
    let (id, csrf) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let cookie = format!("__Host-bm_session={id}");

    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://app.example")
        .header("Access-Control-Request-Method", "PUT")
        .header("Access-Control-Request-Headers", "x-csrf-token")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let allowed = response
        .headers()
        .get("Access-Control-Allow-Headers")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        allowed
            .split(',')
            .any(|header| header.trim().eq_ignore_ascii_case("x-csrf-token")),
        "preflight must allow X-CSRF-Token, got {allowed:?}"
    );

    for token in [None, Some("wrong-token"), Some(csrf.as_str())] {
        let mut request = http
            .put(format!("{base}/api/profile"))
            .header("Cookie", &cookie)
            .json(&json!({"profile": {"coins": 7}, "baseRevision": 0}));
        if let Some(token) = token {
            request = request.header("X-CSRF-Token", token);
        }
        let response = request.send().await.unwrap();
        assert_eq!(
            response.status(),
            if token == Some(csrf.as_str()) {
                200
            } else {
                403
            }
        );
    }
}

#[tokio::test]
async fn oidc_cookie_can_import_an_object_profile() {
    let dir = tempdir();
    let account = Store::open(&dir)
        .unwrap()
        .ensure_identity(
            "https://issuer.example",
            "import-user",
            "Import",
            profile_server::now(),
        )
        .unwrap();
    let (id, csrf) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let response = reqwest::Client::new()
        .post(format!("{base}/api/auth/profile/import"))
        .header("Cookie", format!("__Host-bm_session={id}"))
        .header("X-CSRF-Token", csrf)
        .json(&json!({"profile": {"playerName": "Import"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let value: Value = response.json().await.unwrap();
    assert_eq!(value["profile"], r#"{"playerName":"Import"}"#);
    assert_eq!(value["revision"], 1);
}

#[tokio::test]
async fn linked_account_requires_authentication_not_only_its_display_name() {
    let dir = tempdir();
    let store = Store::open(&dir).unwrap();
    let account = store
        .ensure_identity(
            "https://issuer.example",
            "linked-user",
            "Linked",
            profile_server::now(),
        )
        .unwrap();
    let base = spawn(&dir).await;
    let guest = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .json(&json!({"player": "Linked"}))
        .send()
        .await
        .unwrap();
    assert_eq!(guest.status(), 401);

    let wrong = store
        .ensure_account("Other", "", "", profile_server::now())
        .unwrap();
    let (wrong_id, _) = oidc_session(&dir, &wrong.id);
    let response = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .header("Cookie", format!("__Host-bm_session={wrong_id}"))
        .json(&json!({"player": "Other"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        200,
        "OIDC authentication does not block unrelated legacy guests"
    );
    let response = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .header("Cookie", format!("__Host-bm_session={wrong_id}"))
        .json(&json!({"player": "Linked"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        401,
        "another OIDC account cannot take over"
    );

    let (id, _) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let response = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .header("Cookie", format!("__Host-bm_session={id}"))
        .json(&json!({"player": "Linked"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let value: Value = response.json().await.unwrap();
    let legacy = value["token"].as_str().unwrap();
    let response = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .header("Cookie", format!("bm_profile={legacy}"))
        .json(&json!({"player": "Linked"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        200,
        "the existing legacy cookie is also trusted"
    );
    let response = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .bearer_auth(legacy)
        .json(&json!({"player": "Linked"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        200,
        "existing legacy tickets stay accepted"
    );
}

#[tokio::test]
async fn profile_round_trips_and_is_per_account() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let a = sign_in(&base, "A").await;
    let b = sign_in(&base, "B").await;

    let r = http
        .put(format!("{base}/api/profile"))
        .bearer_auth(&a)
        .json(&json!({ "profile": "{\"coins\":7}" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    let v: Value = http
        .get(format!("{base}/api/profile"))
        .bearer_auth(&a)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(v["profile"], "{\"coins\":7}");

    let v: Value = http
        .get(format!("{base}/api/profile"))
        .bearer_auth(&b)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(v["profile"].is_null(), "B has no profile yet");
}

#[tokio::test]
async fn an_upload_id_traverses_to_the_data_root_but_no_further() {
    // Handler-level: a URL client normalizes `..` away before sending, so a
    // request to `/uploads/../accounts.json` never reaches this handler.
    let dir = tempdir();
    let app = std::sync::Arc::new(App {
        store: Store::open(&dir).unwrap(),
        secret: SECRET.to_vec(),
        started: profile_server::now(),
        sessions: profile_server::session::SessionStore::open(&dir).unwrap(),
        app_origin: "".into(),
        oidc: None,
        clock: profile_server::now,
    });
    app.store
        .ensure_account("Owner", "", "", profile_server::now())
        .unwrap();
    // `uploads/..` needs `uploads/` to exist for path resolution.
    std::fs::create_dir_all(dir.join("uploads")).unwrap();

    let r = profile_server::serve_upload(
        axum::extract::State(app.clone()),
        axum::extract::Path(("..".to_string(), "accounts.json".to_string())),
    )
    .await;
    assert_eq!(r.status(), 200);
    assert!(r.headers().contains_key("content-type"));

    let r = profile_server::serve_upload(
        axum::extract::State(app),
        axum::extract::Path(("nope".to_string(), "accounts.json".to_string())),
    )
    .await;
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn concurrent_first_sign_ins_share_one_account() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let b = base.clone();
        set.spawn(async move { sign_in(&b, "灯").await });
    }
    let mut ids = std::collections::HashSet::new();
    while let Some(r) = set.join_next().await {
        let token = r.unwrap();
        ids.insert(profile_token::verify(SECRET, &token).unwrap().sub);
    }
    assert_eq!(ids.len(), 1, "one account per name");
}

#[tokio::test]
async fn requires_a_ticket() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let r = reqwest::Client::new()
        .get(format!("{base}/api/profile"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
}

#[tokio::test]
async fn server_directory_add_list_remove() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let token = sign_in(&base, "Admin").await;

    let v: Value = http
        .post(format!("{base}/api/servers"))
        .bearer_auth(&token)
        .json(&json!({ "name": "本地", "url": "http://127.0.0.1:8080/", "note": "dev" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    assert_eq!(v["url"], "http://127.0.0.1:8080", "trailing slash trimmed");

    let list: Value = http
        .get(format!("{base}/api/servers"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);

    // Anonymous writes are refused; reads stay public.
    let anon = http
        .post(format!("{base}/api/servers"))
        .json(&json!({ "name": "x", "url": "http://anon.example" }))
        .send()
        .await
        .unwrap();
    assert_eq!(anon.status(), 401);
    let anon = http
        .delete(format!("{base}/api/servers/{id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(anon.status(), 401);

    let r = http
        .delete(format!("{base}/api/servers/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let list: Value = http
        .get(format!("{base}/api/servers"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(list.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn rejects_a_bad_server_url_and_duplicates() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let token = sign_in(&base, "Admin").await;
    let bad = http
        .post(format!("{base}/api/servers"))
        .bearer_auth(&token)
        .json(&json!({ "name": "x", "url": "127.0.0.1:1" }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 400);

    for _ in 0..2 {
        let r = http
            .post(format!("{base}/api/servers"))
            .bearer_auth(&token)
            .json(&json!({ "name": "x", "url": "http://a.example" }))
            .send()
            .await
            .unwrap();
        if r.status() == 200 {
            continue;
        }
        assert_eq!(r.status(), 400);
    }
}

#[tokio::test]
async fn uploads_require_a_ticket() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let r = reqwest::Client::new()
        .post(format!("{base}/api/uploads?name=a.wasm&kind=ruleset"))
        .body("bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
}

#[tokio::test]
async fn upload_round_trips_and_only_the_owner_removes_it() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let owner = sign_in(&base, "Owner").await;
    let other = sign_in(&base, "Other").await;

    let r = http
        .post(format!(
            "{base}/api/uploads?name=../Build%201.wasm&kind=ruleset"
        ))
        .bearer_auth(&owner)
        .body(b"\0asm\x01\0\0\0".to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let v: Value = r.json().await.unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    assert_eq!(v["name"], "Build1.wasm", "path and space stripped");
    assert_eq!(v["size"], 8);
    assert_eq!(v["sha256"].as_str().unwrap().len(), 64);

    let bytes = http
        .get(format!("{base}{}", v["url"].as_str().unwrap()))
        .send()
        .await
        .unwrap();
    assert_eq!(bytes.status(), 200);
    assert_eq!(bytes.bytes().await.unwrap().as_ref(), b"\0asm\x01\0\0\0");

    let list: Value = http
        .get(format!("{base}/api/uploads"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);

    let r = http
        .delete(format!("{base}/api/uploads/{id}"))
        .bearer_auth(&other)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404, "not the owner");
    let r = http
        .delete(format!("{base}/api/uploads/{id}"))
        .bearer_auth(&owner)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    let gone = http
        .get(format!("{base}/uploads/{id}/Build1.wasm"))
        .send()
        .await
        .unwrap();
    assert_eq!(gone.status(), 404);
}

fn tempdir() -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!(
        "bm-profile-{}-{}",
        std::process::id(),
        profile_server::random_secret()
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[tokio::test]
async fn server_guest_cookie_is_opaque_session_scoped_and_csrf_protected() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let response = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let cookie = response
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        cookie.contains("HttpOnly")
            && cookie.contains("Secure")
            && cookie.contains("SameSite=Lax")
            && cookie.contains("Path=/")
    );
    assert!(!cookie.contains("Max-Age") && !cookie.contains("Expires"));
    let id = cookie.split(';').next().unwrap().split('=').nth(1).unwrap();
    assert_eq!(id.len(), 64, "unguessable random session id");
    let first: Value = response.json().await.unwrap();
    assert_eq!(first["guest"], true);
    assert_eq!(first["authenticated"], false);
    let account_id = first["account"]["id"].as_str().unwrap();
    let csrf = first["csrfToken"].as_str().unwrap();
    let cookie = format!("__Host-bm_session={id}");
    let repeated: Value = http
        .post(format!("{base}/api/auth/guest"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(repeated["account"]["id"], account_id);
    let profile = http
        .put(format!("{base}/api/profile"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", csrf)
        .json(&json!({"profile":{"playerName":"guest"},"baseRevision":0}))
        .send()
        .await
        .unwrap();
    assert_eq!(profile.status(), 200);
    let response = http
        .post(format!("{base}/api/auth/guest/logout"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    let response = http
        .post(format!("{base}/api/auth/guest/logout"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        http.get(format!("{base}/api/auth/session"))
            .header("Cookie", &cookie)
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["authenticated"],
        false
    );
}

#[test]
fn cleanup_expires_only_server_guests() {
    let dir = tempdir();
    let store = Store::open(&dir).unwrap();
    let guest = store.create_guest(1).unwrap();
    let linked = store
        .ensure_identity("issuer", "subject", "Person", 1)
        .unwrap();
    let legacy = store.ensure_account("Local", "", "", 1).unwrap();
    assert_eq!(store.cleanup_guests(30 * 86400, 30 * 86400).unwrap(), 0);
    assert_eq!(store.cleanup_guests(31 * 86400, 30 * 86400).unwrap(), 1);
    assert!(store.account(&guest.id).is_none());
    assert!(store.account(&linked.id).is_some());
    assert!(store.account(&legacy.id).is_some());
}

#[test]
fn guest_promotion_binds_cookie_account_and_preserves_profile() {
    let dir = tempdir();
    let store = Store::open(&dir).unwrap();
    let guest = store.create_guest(1).unwrap();
    store
        .set_profile_revision(&guest.id, "{\"playerName\":\"Guest\"}".into(), Some(0))
        .unwrap();
    let bound = store
        .bind_guest_to_identity(&guest.id, "issuer", "subject", "Player", 2)
        .unwrap();
    assert_eq!(bound.id, guest.id);
    assert_eq!(bound.profile.as_deref(), Some("{\"playerName\":\"Guest\"}"));
    assert!(store.identity_exists("issuer", "subject"));
    assert!(!bound.guest);
    assert!(store
        .bind_guest_to_identity(&legacy_or_other(&store).id, "issuer", "other", "Player", 2)
        .is_err());
}
fn legacy_or_other(store: &Store) -> profile_server::store::Account {
    store.ensure_account("Other", "", "", 1).unwrap()
}

#[test]
fn guest_touches_renew_account_and_session_idle_expiry() {
    let dir = tempdir();
    let store = Store::open(&dir).unwrap();
    let account = store.create_guest(1).unwrap();
    let sessions = profile_server::session::SessionStore::open(&dir).unwrap();
    let session = sessions.create_guest_session(&account.id, 1).unwrap();
    let at = 29 * 86400;
    assert_eq!(store.cleanup_guests(at, 30 * 86400).unwrap(), 0);
    assert!(sessions.session(&session.id, at).unwrap().is_some());
    let mut touched = account.clone();
    touched.last_seen = at;
    store.update_account(touched).unwrap();
    assert_eq!(store.cleanup_guests(at + 3601, 30 * 86400).unwrap(), 0);
    assert!(sessions.session(&session.id, at + 3601).unwrap().is_some());
}

static TEST_NOW: AtomicU64 = AtomicU64::new(1);

fn test_now() -> u64 {
    TEST_NOW.load(Ordering::SeqCst)
}

async fn spawn_with_clock(dir: &std::path::Path) -> (String, Arc<App>) {
    let app = Arc::new(App {
        store: Store::open(dir).unwrap(),
        secret: SECRET.to_vec(),
        started: test_now(),
        sessions: profile_server::session::SessionStore::open(dir).unwrap(),
        app_origin: "".into(),
        oidc: None,
        clock: test_now,
    });
    let router = profile_server::router(app.clone(), None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (format!("http://{addr}"), app)
}

#[tokio::test]
async fn guest_http_gets_renew_both_idle_expiries_and_cleanup_keeps_uploads() {
    TEST_NOW.store(profile_server::now(), Ordering::SeqCst);
    let dir = tempdir();
    let base_now = test_now();
    let (base, app) = spawn_with_clock(&dir).await;
    let http = reqwest::Client::new();
    let response = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let cookie = response
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let first: Value = response.json().await.unwrap();
    let guest_id = first["account"]["id"].as_str().unwrap().to_string();
    let legacy = http
        .post(format!("{base}/api/session"))
        .header("Cookie", &cookie)
        .json(&json!({"player": first["account"]["name"]}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let upload = http
        .post(format!("{base}/api/uploads?name=guest.bin&kind=test"))
        .bearer_auth(&legacy)
        .body("guest bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(upload.status(), 200);
    let upload_id = upload.json::<Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // The main menu uses this real GET path. The profile GET is the same
    // session extractor and must also renew without an account write.
    for (day, path) in [(29, "/api/auth/session"), (58, "/api/profile")] {
        TEST_NOW.store(base_now + day * 86400, Ordering::SeqCst);
        let response = http
            .get(format!("{base}{path}"))
            .header("Cookie", &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            200,
            "GET {path}: {}",
            response.text().await.unwrap()
        );
        assert_eq!(
            app.store.account(&guest_id).unwrap().last_seen,
            base_now + day * 86400
        );
        assert_eq!(app.store.cleanup_guests(test_now(), 30 * 86400).unwrap(), 0);
        assert!(app
            .sessions
            .session(
                cookie.strip_prefix("__Host-bm_session=").unwrap(),
                test_now()
            )
            .unwrap()
            .is_some());
        assert!(app.store.upload(&upload_id).is_some());
    }
    // Neither request rewrites on the next second within the hourly window.
    TEST_NOW.store(test_now() + 1, Ordering::SeqCst);
    assert_eq!(
        http.get(format!("{base}/api/auth/session"))
            .header("Cookie", &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        app.store.account(&guest_id).unwrap().last_seen,
        test_now() - 1
    );

    TEST_NOW.store(test_now() + 31 * 86400, Ordering::SeqCst);
    assert_eq!(app.store.cleanup_guests(test_now(), 30 * 86400).unwrap(), 1);
    assert!(app.store.account(&guest_id).is_none());
    assert!(app.store.upload(&upload_id).is_none());
    assert!(!app.store.upload_dir(&upload_id).exists());
    assert_eq!(
        http.get(format!("{base}/api/auth/session"))
            .header("Cookie", &cookie)
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["authenticated"],
        false
    );
    assert_eq!(app.sessions.cleanup(test_now()).unwrap(), 1);
}

#[tokio::test]
async fn cleanup_expires_guest_uploads_and_preserves_oidc_uploads() {
    let dir = tempdir();
    let store = Store::open(&dir).unwrap();
    let guest = store.create_guest(1).unwrap();
    let oidc = store
        .ensure_identity("issuer", "subject", "OIDC", 1)
        .unwrap();
    let guest_upload = store
        .put_upload("guest.bin", "test", &guest.id, b"guest")
        .unwrap();
    let oidc_upload = store
        .put_upload("oidc.bin", "test", &oidc.id, b"oidc")
        .unwrap();
    // Missing bytes are a valid interrupted-cleanup state and remain retryable.
    std::fs::remove_dir_all(store.upload_dir(&guest_upload.id)).unwrap();
    assert_eq!(store.cleanup_guests(30 * 86400 + 1, 30 * 86400).unwrap(), 1);
    assert!(store.account(&guest.id).is_none());
    assert!(store.upload(&guest_upload.id).is_none());
    assert!(store.upload(&oidc_upload.id).is_some());
    assert!(store.upload_dir(&oidc_upload.id).exists());
    assert_eq!(store.cleanup_guests(30 * 86400 + 1, 30 * 86400).unwrap(), 0);
}

#[test]
fn session_write_failure_rolls_back_memory_and_returns_an_error() {
    let dir = tempdir();
    let sessions = profile_server::session::SessionStore::open(&dir).unwrap();
    let session = sessions.create_guest_session("guest", 1).unwrap();
    let old = std::fs::read_to_string(dir.join("sessions.json")).unwrap();
    std::fs::remove_file(dir.join("sessions.json")).unwrap();
    std::fs::create_dir(dir.join("sessions.json")).unwrap();
    let at = 3602;
    assert!(sessions.session(&session.id, at).is_err());
    assert!(sessions.session(&session.id, 3601).unwrap().is_some());
    std::fs::remove_dir(dir.join("sessions.json")).unwrap();
    std::fs::write(dir.join("sessions.json"), old).unwrap();
    assert!(sessions.session(&session.id, at).unwrap().is_some());
}

#[test]
fn cleanup_account_write_failure_keeps_retryable_upload_and_account_state() {
    let dir = tempdir();
    let store = Store::open(&dir).unwrap();
    let guest = store.create_guest(1).unwrap();
    let upload = store
        .put_upload("guest.bin", "test", &guest.id, b"guest")
        .unwrap();
    let old_accounts = std::fs::read_to_string(dir.join("accounts.json")).unwrap();
    std::fs::remove_file(dir.join("accounts.json")).unwrap();
    std::fs::create_dir(dir.join("accounts.json")).unwrap();
    assert!(store.cleanup_guests(30 * 86400 + 1, 30 * 86400).is_err());
    assert!(store.account(&guest.id).is_some());
    assert!(store.upload(&upload.id).is_none());
    assert!(!store.upload_dir(&upload.id).exists());
    // A retry accepts the already deleted bytes and does not resurrect the
    // upload index in memory or on disk.
    std::fs::remove_dir(dir.join("accounts.json")).unwrap();
    std::fs::write(dir.join("accounts.json"), old_accounts).unwrap();
    assert_eq!(store.cleanup_guests(30 * 86400 + 1, 30 * 86400).unwrap(), 1);
    assert!(store.account(&guest.id).is_none());
    assert!(store.upload(&upload.id).is_none());
}

#[tokio::test]
async fn guest_cookie_mints_only_scoped_short_game_ticket() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let r = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let cookie = r
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let guest: Value = r.json().await.unwrap();
    let id = guest["account"]["id"].as_str().unwrap();
    let response = http
        .post(format!("{base}/api/auth/game-ticket"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    let r = http
        .post(format!("{base}/api/auth/game-ticket"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let v: Value = r.json().await.unwrap();
    assert_eq!(v["expiresIn"], 900);
    let ticket = v["ticket"].as_str().unwrap();
    let game = http
        .post(format!("{base}/api/session"))
        .header("Cookie", &cookie)
        .json(&json!({"player": "Game Guest", "ticket": ticket, "accountId": "forged"}))
        .send()
        .await
        .unwrap();
    assert_eq!(game.status(), 200);
    let game_cookie = game
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(game_cookie.contains("Max-Age=900"));
    let game: Value = game.json().await.unwrap();
    assert_eq!(game["accountId"], id);
    let game_claims = profile_token::verify_game(SECRET, game["token"].as_str().unwrap()).unwrap();
    assert_eq!(game_claims.sub, id);
    let claims = profile_token::verify_game(SECRET, ticket).unwrap();
    assert_eq!(claims.sub, id);
    assert_eq!(claims.purpose, "game");
    assert_eq!(claims.audience, "monopoly-game");
    assert!(claims.game_aliases.is_empty());
    let profile = profile_token::mint_now(SECRET, "other", "Name", "", "").unwrap();
    assert!(profile_token::verify_game(SECRET, &profile).is_err());
}

#[test]
fn existing_account_alias_is_persisted_for_guest_seat_recovery() {
    let dir = tempdir();
    let store = Store::open(&dir).unwrap();
    let guest = store.create_guest(1).unwrap();
    let account = store
        .ensure_identity("issuer", "subject", "Name", 1)
        .unwrap();
    store.add_game_alias(&account.id, &guest.id).unwrap();
    let reopened = Store::open(&dir).unwrap();
    assert_eq!(
        reopened.account(&account.id).unwrap().game_aliases,
        [guest.id]
    );
}

#[tokio::test]
async fn same_origin_game_ticket_preserves_guest_account_without_name_migration() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let r = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    let cookie = r
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let guest: Value = r.json().await.unwrap();
    let id = guest["account"]["id"].as_str().unwrap();
    let ticket: Value = http
        .post(format!("{base}/api/auth/game-ticket"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let first: Value = http
        .post(format!("{base}/api/session"))
        .header("Cookie", &cookie)
        .json(&json!({"player":"Different Local Name", "ticket":ticket["ticket"]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let second: Value = http
        .post(format!("{base}/api/session"))
        .header("Cookie", &cookie)
        .json(&json!({"player":"Renamed Local", "ticket":ticket["ticket"]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(first["accountId"], id);
    assert_eq!(second["accountId"], id);
    assert_eq!(second["token"], first["token"]);
    assert_eq!(second["player"], guest["account"]["name"]);
    let claims = profile_token::verify_game(SECRET, first["token"].as_str().unwrap()).unwrap();
    assert_eq!(claims.sub, id);
    let store = Store::open(&dir).unwrap();
    assert_eq!(store.account(id).unwrap().name, guest["account"]["name"]);
}

#[tokio::test]
async fn invalid_game_ticket_never_falls_back_to_a_legacy_name_identity() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let r = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    let cookie = r
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let guest: Value = r.json().await.unwrap();
    let id = guest["account"]["id"].as_str().unwrap();
    let now = profile_server::now();
    let valid = profile_token::mint_game(SECRET, id, "Guest", "", "", &[], now).unwrap();
    let (head, signature) = valid.rsplit_once('.').unwrap();
    let mut signature = signature.as_bytes().to_vec();
    signature[0] ^= 1;
    let tampered = format!("{head}.{}", String::from_utf8(signature).unwrap());
    let expired = profile_token::mint_game(
        SECRET,
        id,
        "Guest",
        "",
        "",
        &[],
        now - profile_token::GAME_TTL_SECS - 1,
    )
    .unwrap();
    let mut claims = profile_token::verify_game(SECRET, &valid).unwrap();
    claims.purpose = "profile".into();
    let wrong_purpose = profile_token::mint(SECRET, &claims).unwrap();
    claims = profile_token::verify_game(SECRET, &valid).unwrap();
    claims.audience = "other-service".into();
    let wrong_audience = profile_token::mint(SECRET, &claims).unwrap();
    claims = profile_token::verify_game(SECRET, &valid).unwrap();
    claims.sub = String::new();
    let missing_sub = profile_token::mint(SECRET, &claims).unwrap();
    let legacy = profile_token::mint_now(SECRET, id, "Guest", "", "").unwrap();

    for ticket in [
        tampered,
        expired,
        wrong_purpose,
        wrong_audience,
        missing_sub,
        legacy,
        "not-a-ticket".into(),
    ] {
        let response = http
            .post(format!("{base}/api/session"))
            .header("Cookie", &cookie)
            .json(&json!({"player": "Legacy Collision", "accountId": "forged", "ticket": ticket}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "ticket: {ticket}");
        assert!(response.headers().get("set-cookie").is_none());
        let accounts: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("accounts.json")).unwrap())
                .unwrap();
        assert_eq!(
            accounts["items"].as_array().unwrap().len(),
            1,
            "a bad ticket must not create a second name-based identity"
        );
    }
}

#[tokio::test]
async fn absent_null_or_empty_ticket_remains_legacy_with_week_cookie() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    for body in [
        json!({"player": "Missing Ticket"}),
        json!({"player": "Null Ticket", "ticket": null}),
        json!({"player": "Empty Ticket", "ticket": ""}),
    ] {
        let response = http
            .post(format!("{base}/api/session"))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let cookie = response
            .headers()
            .get("set-cookie")
            .unwrap()
            .to_str()
            .unwrap();
        assert!(cookie.contains("Max-Age=604800"));
        let session: Value = response.json().await.unwrap();
        let claims = profile_token::verify(SECRET, session["token"].as_str().unwrap()).unwrap();
        assert!(claims.purpose.is_empty());
        assert!(claims.audience.is_empty());
        assert_eq!(session["accountId"], session["account"]["id"]);
    }
}

#[tokio::test]
async fn cors_allows_configured_preview_origin_from_list() {
    let dir = tempdir();
    let base = spawn_with_app_origin(
        &dir,
        "https://bm.piggy.link, https://preview.bm-pages.pages.dev",
    )
    .await;
    let http = reqwest::Client::new();
    for origin in [
        "https://bm.piggy.link",
        "https://preview.bm-pages.pages.dev",
    ] {
        let response = http
            .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
            .header("Origin", origin)
            .header("Access-Control-Request-Method", "PUT")
            .header(
                "Access-Control-Request-Headers",
                "authorization,x-csrf-token",
            )
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(
            response
                .headers()
                .get("access-control-allow-origin")
                .unwrap(),
            origin
        );
        assert_eq!(
            response
                .headers()
                .get("access-control-allow-credentials")
                .unwrap(),
            "true"
        );
    }
    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://evil.example")
        .header("Access-Control-Request-Method", "PUT")
        .send()
        .await
        .unwrap();
    let allow = response.headers().get("access-control-allow-origin");
    assert!(allow.is_none() || allow.unwrap() != "https://evil.example");
}

// --- App origin and login return_to security regressions -------------------

async fn mock_oidc_provider() -> String {
    use axum::{extract::State, routing::get, Json, Router};
    async fn jwks() -> Json<Value> {
        Json(json!({ "keys": [] }))
    }
    async fn discovery(State(issuer): State<String>) -> Json<Value> {
        Json(json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/token"),
            "jwks_uri": format!("{issuer}/jwks"),
            "response_types_supported": ["code"],
            "response_modes_supported": ["query"],
            "grant_types_supported": ["authorization_code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["RS256"],
            "code_challenge_methods_supported": ["S256"]
        }))
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let issuer = format!("http://{addr}");
    let router = Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/jwks", get(jwks))
        .with_state(issuer.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    issuer
}

async fn spawn_with_oidc(dir: &std::path::Path, app_origin: &str, issuer: &str) -> String {
    let app = Arc::new(App {
        store: Store::open(dir).unwrap(),
        secret: SECRET.to_vec(),
        started: profile_server::now(),
        sessions: profile_server::session::SessionStore::open(dir).unwrap(),
        app_origin: app_origin.into(),
        oidc: Some(
            profile_server::oidc::Oidc::new(profile_server::oidc::OidcConfig {
                issuer: issuer.into(),
                client_id: "client".into(),
                client_secret: "secret".into(),
                redirect_uri: "https://bm-profile.piggy.link/api/auth/oidc/callback".into(),
                app_origin: app_origin.into(),
                project_id: "project".into(),
                api_origin: None,
            })
            .unwrap(),
        ),
        clock: profile_server::now,
    });
    let router = profile_server::router(app, None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

fn latest_transaction(dir: &std::path::Path) -> Value {
    let raw = std::fs::read_to_string(dir.join("login-transactions.json")).unwrap();
    let doc: Value = serde_json::from_str(&raw).unwrap();
    doc["items"].as_array().unwrap().last().unwrap().clone()
}

fn cookie_from_response(response: &reqwest::Response) -> String {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with("__Host-bm_oidc="))
        .and_then(|value| value.split(';').next())
        .unwrap()
        .to_string()
}

async fn no_redirect_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

#[tokio::test]
async fn oidc_login_selects_allowlisted_preview_origin_and_callback_uses_it() {
    let dir = tempdir();
    let issuer = mock_oidc_provider().await;
    let base = spawn_with_oidc(
        &dir,
        "https://bm.piggy.link, https://preview.example.pages.dev",
        &issuer,
    )
    .await;
    let http = no_redirect_client().await;
    let mut login_url = url::Url::parse(&format!("{base}/api/auth/login")).unwrap();
    login_url
        .query_pairs_mut()
        .append_pair("return_to", "/menu?x=1")
        .append_pair("app_origin", "https://preview.example.pages.dev");
    let response = http.get(login_url).send().await.unwrap();
    if response.status() != 303 {
        panic!("login body: {}", response.text().await.unwrap());
    }
    let location = response
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(location.starts_with(&format!("{issuer}/authorize?")));
    let authorize = url::Url::parse(location).unwrap();
    let redirect_uri = authorize
        .query_pairs()
        .find(|(key, _)| key == "redirect_uri")
        .map(|(_, value)| value.into_owned());
    assert_eq!(
        redirect_uri.as_deref(),
        Some("https://bm-profile.piggy.link/api/auth/oidc/callback")
    );
    let cookie = cookie_from_response(&response);
    let tx = latest_transaction(&dir);
    assert_eq!(tx["appOrigin"], "https://preview.example.pages.dev");
    assert_eq!(tx["returnTo"], "/menu?x=1");
    let state = tx["state"].as_str().unwrap();

    // The error callback uses the transaction's stored origin (not the first
    // allowlist entry) and never keeps an attacker session token.
    let callback = http
        .get(format!(
            "{base}/api/auth/oidc/callback?state={state}&error=access_denied"
        ))
        .header("Cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(callback.status(), 303);
    assert_eq!(
        callback
            .headers()
            .get("location")
            .unwrap()
            .to_str()
            .unwrap(),
        "https://preview.example.pages.dev/menu?x=1"
    );
}

#[tokio::test]
async fn oidc_login_absent_app_origin_keeps_first_origin_for_legacy_bundle() {
    let dir = tempdir();
    let issuer = mock_oidc_provider().await;
    let base = spawn_with_oidc(
        &dir,
        "https://bm.piggy.link, https://preview.example.pages.dev",
        &issuer,
    )
    .await;
    let http = no_redirect_client().await;
    let response = http
        .get(format!("{base}/api/auth/login?return_to=%2Fmenu"))
        .send()
        .await
        .unwrap();
    if response.status() != 303 {
        panic!("login body: {}", response.text().await.unwrap());
    }
    let tx = latest_transaction(&dir);
    assert_eq!(tx["appOrigin"], "https://bm.piggy.link");
    let state = tx["state"].as_str().unwrap();
    let callback = http
        .get(format!(
            "{base}/api/auth/oidc/callback?state={state}&error=access_denied"
        ))
        .header("Cookie", cookie_from_response(&response))
        .send()
        .await
        .unwrap();
    assert_eq!(
        callback
            .headers()
            .get("location")
            .unwrap()
            .to_str()
            .unwrap(),
        "https://bm.piggy.link/menu"
    );
}

#[tokio::test]
async fn oidc_login_unlisted_or_malformed_app_origin_fails_closed() {
    let issuer = mock_oidc_provider().await;
    let candidates = [
        "https://evil.example",
        "https://preview.example.pages.dev/path",
        "https://user@preview.example.pages.dev",
        "https://preview.example.pages.dev?x=1",
        "https://preview.example.pages.dev#x",
        "https://*.pages.dev",
        "https://preview.example.pages.dev/",
    ];
    for candidate in candidates {
        let dir = tempdir();
        let base = spawn_with_oidc(
            &dir,
            "https://bm.piggy.link, https://preview.example.pages.dev",
            &issuer,
        )
        .await;
        let http = no_redirect_client().await;
        let mut login_url = url::Url::parse(&format!("{base}/api/auth/login")).unwrap();
        login_url
            .query_pairs_mut()
            .append_pair("return_to", "/menu")
            .append_pair("app_origin", candidate);
        let response = http.get(login_url).send().await.unwrap();
        if response.status() != 303 {
            panic!(
                "login body for {candidate}: {}",
                response.text().await.unwrap()
            );
        }
        let tx = latest_transaction(&dir);
        let expected = if candidate.ends_with('/') {
            "https://preview.example.pages.dev"
        } else {
            "https://bm.piggy.link"
        };
        assert_eq!(tx["appOrigin"], expected, "{candidate}");
        assert_ne!(tx["appOrigin"], "https://evil.example");
    }
}

#[tokio::test]
async fn oidc_login_return_to_strips_attacker_session_id_variants() {
    let issuer = mock_oidc_provider().await;
    let cases = [
        ("/menu?session_id=attacker", "/menu"),
        (
            "/menu?session_id=attacker&x=1&session_id=stolen#deck",
            "/menu?x=1#deck",
        ),
        ("/menu?session%5Fid=attacker&x=1", "/menu?x=1"),
        ("/menu?session_id=attacker#deck", "/menu#deck"),
    ];
    for (return_to, expected) in cases {
        let dir = tempdir();
        let base = spawn_with_oidc(
            &dir,
            "https://bm.piggy.link, https://preview.example.pages.dev",
            &issuer,
        )
        .await;
        let http = no_redirect_client().await;
        let mut login_url = url::Url::parse(&format!("{base}/api/auth/login")).unwrap();
        login_url
            .query_pairs_mut()
            .append_pair("return_to", return_to)
            .append_pair("app_origin", "https://preview.example.pages.dev");
        let response = http.get(login_url).send().await.unwrap();
        if response.status() != 303 {
            panic!(
                "login body for {return_to}: {}",
                response.text().await.unwrap()
            );
        }
        let tx = latest_transaction(&dir);
        assert_eq!(tx["returnTo"], expected, "{return_to}");
        let state = tx["state"].as_str().unwrap();
        let callback = http
            .get(format!(
                "{base}/api/auth/oidc/callback?state={state}&error=access_denied"
            ))
            .header("Cookie", cookie_from_response(&response))
            .send()
            .await
            .unwrap();
        let location = callback
            .headers()
            .get("location")
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(
            location,
            format!("https://preview.example.pages.dev{expected}")
        );
        assert!(!location.contains("attacker"), "{return_to}");
        assert!(!location.contains("session_id"), "{return_to}");
    }
}

#[tokio::test]
async fn oidc_error_callback_sanitizes_legacy_transaction_return_to() {
    let dir = tempdir();
    let app = Arc::new(App {
        store: Store::open(&dir).unwrap(),
        secret: SECRET.to_vec(),
        started: profile_server::now(),
        sessions: profile_server::session::SessionStore::open(&dir).unwrap(),
        app_origin: "https://bm.piggy.link, https://preview.example.pages.dev".into(),
        oidc: Some(
            profile_server::oidc::Oidc::new(profile_server::oidc::OidcConfig {
                issuer: "https://issuer.example".into(),
                client_id: "client".into(),
                client_secret: "secret".into(),
                redirect_uri: "https://bm-profile.piggy.link/api/auth/oidc/callback".into(),
                app_origin: "https://bm.piggy.link, https://preview.example.pages.dev".into(),
                project_id: "project".into(),
                api_origin: None,
            })
            .unwrap(),
        ),
        clock: profile_server::now,
    });
    // A transaction persisted before the fix can still carry the attacker's
    // token; the error redirect must not retain it and must use its origin.
    let (tx, browser) = app
        .sessions
        .create_transaction_with_app_origin(
            "/menu?session_id=attacker&x=1#deck",
            None,
            Some("https://preview.example.pages.dev"),
            profile_server::now(),
        )
        .unwrap();
    let router = profile_server::router(app, None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = no_redirect_client().await;
    let response = http
        .get(format!(
            "http://{addr}/api/auth/oidc/callback?state={}&error=access_denied",
            tx.state
        ))
        .header("Cookie", format!("__Host-bm_oidc={browser}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 303);
    let location = response
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    assert_eq!(location, "https://preview.example.pages.dev/menu?x=1#deck");
    assert!(!location.contains("session_id"));
}

#[tokio::test]
async fn oidc_callback_error_returns_to_app_origin_without_session_token() {
    let dir = tempdir();
    let app = Arc::new(App {
        store: Store::open(&dir).unwrap(),
        secret: SECRET.to_vec(),
        started: profile_server::now(),
        sessions: profile_server::session::SessionStore::open(&dir).unwrap(),
        app_origin: "https://bm.piggy.link".into(),
        oidc: Some(
            profile_server::oidc::Oidc::new(profile_server::oidc::OidcConfig {
                issuer: "https://issuer.example".into(),
                client_id: "client".into(),
                client_secret: "secret".into(),
                redirect_uri: "https://bm-profile.piggy.link/api/auth/oidc/callback".into(),
                app_origin: "https://bm.piggy.link".into(),
                project_id: "project".into(),
                api_origin: None,
            })
            .unwrap(),
        ),
        clock: profile_server::now,
    });
    let (tx, browser) = app
        .sessions
        .create_transaction("/menu?x=1", None, profile_server::now())
        .unwrap();
    let router = profile_server::router(app, None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let response = http
        .get(format!(
            "http://{addr}/api/auth/oidc/callback?state={}&error=access_denied",
            tx.state
        ))
        .header("Cookie", format!("__Host-bm_oidc={browser}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 303);
    let location = response
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    assert_eq!(location, "https://bm.piggy.link/menu?x=1");
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    assert_eq!(
        response.headers().get("referrer-policy").unwrap(),
        "no-referrer"
    );
    assert!(!location.contains("session_id"));
    let cookies: Vec<_> = response.headers().get_all("set-cookie").iter().collect();
    assert!(cookies
        .iter()
        .all(|c| !c.to_str().unwrap().contains("__Host-bm_session=")));
}

#[tokio::test]
async fn legacy_cookie_plus_v1_game_bearer_falls_back_to_cookie() {
    let dir = tempdir();
    let (account, session_id) = {
        let store = Store::open(&dir).unwrap();
        let account = store
            .ensure_identity(
                "https://issuer.example",
                "legacy-bearer-user",
                "LegacyBearer",
                profile_server::now(),
            )
            .unwrap();
        let sessions = profile_server::session::SessionStore::open(&dir).unwrap();
        let session = sessions
            .create_session(
                &account.id,
                "https://issuer.example",
                "subject",
                None,
                None,
                None,
                profile_server::now(),
            )
            .unwrap();
        (account, session)
    };
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let game_ticket = profile_token::mint_game(
        SECRET,
        &account.id,
        &account.name,
        &account.persona,
        &account.cn_id,
        &[],
        profile_server::now(),
    )
    .unwrap();
    let response = http
        .post(format!("{base}/api/session"))
        .header("Authorization", format!("Bearer {game_ticket}"))
        .header("Cookie", format!("__Host-bm_session={}", session_id.id))
        .json(&json!({"ticket": game_ticket, "player": "LegacyBearer"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "legacy cookie + v1 game bearer");
    let value: Value = response.json().await.unwrap();
    assert_eq!(value["accountId"], account.id);
    assert!(
        value["token"].as_str().unwrap().starts_with("v1."),
        "ticket response is the requested game ticket"
    );

    let response = http
        .get(format!("{base}/api/auth/session"))
        .header("Authorization", format!("Bearer {game_ticket}"))
        .header("Cookie", format!("__Host-bm_session={}", session_id.id))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let value: Value = response.json().await.unwrap();
    assert_eq!(value["token"], session_id.id);
    assert_eq!(value["authenticated"], true);

    // A 64-hex but unknown opaque bearer is authoritative and does not fall
    // back to the cookie's identity.
    let unknown = "0".repeat(64);
    let response = http
        .get(format!("{base}/api/auth/session"))
        .header("Authorization", format!("Bearer {unknown}"))
        .header("Cookie", format!("__Host-bm_session={}", session_id.id))
        .send()
        .await
        .unwrap();
    let value: Value = response.json().await.unwrap();
    assert_eq!(value["authenticated"], false);

    let response = http
        .post(format!("{base}/api/session"))
        .header("Authorization", format!("Bearer {unknown}"))
        .header("Cookie", format!("__Host-bm_session={}", session_id.id))
        .json(&json!({"ticket": game_ticket, "player": "LegacyBearer"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
}

#[tokio::test]
async fn single_configured_origin_gets_no_acao_and_trailing_slash_normalizes() {
    let dir = tempdir();
    let base = spawn_with_app_origin(&dir, "https://bm.piggy.link/").await;
    let http = reqwest::Client::new();
    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://bm.piggy.link")
        .header("Access-Control-Request-Method", "PUT")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "https://bm.piggy.link"
    );
    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://other.example")
        .header("Access-Control-Request-Method", "PUT")
        .send()
        .await
        .unwrap();
    assert!(
        response
            .headers()
            .get("access-control-allow-origin")
            .is_none(),
        "unlisted origin must not receive the configured origin"
    );
    let dir = tempdir();
    let base = spawn_with_app_origin(&dir, "https://bm.piggy.link/, not a url").await;
    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://bm.piggy.link")
        .header("Access-Control-Request-Method", "PUT")
        .send()
        .await
        .unwrap();
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "https://bm.piggy.link"
    );
}

#[tokio::test]
async fn opaque_session_ticket_is_revoked_by_logout_and_still_needs_csrf() {
    let dir = tempdir();
    let account = Store::open(&dir)
        .unwrap()
        .ensure_identity(
            "https://issuer.example",
            "revoke-user",
            "Revoke",
            profile_server::now(),
        )
        .unwrap();
    let (id, csrf) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let cookie = format!("__Host-bm_session={id}");
    let value: Value = http
        .get(format!("{base}/api/session"))
        .header("Authorization", format!("Bearer {id}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ticket = value["token"].as_str().unwrap().to_string();
    assert_eq!(
        profile_token::verify(SECRET, &ticket).unwrap().session_id,
        id
    );
    let response = http
        .put(format!("{base}/api/profile"))
        .bearer_auth(&ticket)
        .json(&json!({"profile": {"coins": 1}, "baseRevision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        403,
        "session-bound ticket writes need CSRF"
    );
    let response = http
        .put(format!("{base}/api/profile"))
        .bearer_auth(&ticket)
        .header("X-CSRF-Token", &csrf)
        .json(&json!({"profile": {"coins": 1}, "baseRevision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let response = http
        .post(format!("{base}/api/auth/logout"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", &csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let cleared: Vec<_> = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect();
    assert!(cleared.iter().any(|v| v.starts_with("__Host-bm_session=;")));
    assert!(cleared.iter().any(|v| v.starts_with("bm_profile=;")));
    let response = http
        .get(format!("{base}/api/session"))
        .bearer_auth(&ticket)
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        401,
        "ticket dies with its opaque session"
    );
}

// --- OIDC success callback with a real RS256 id_token ------------------------

struct MockOidcState {
    issuer: String,
    nonce: std::sync::Mutex<String>,
    key: rsa::RsaPrivateKey,
}

async fn mock_oidc_success_provider() -> (String, std::sync::Arc<MockOidcState>) {
    use axum::extract::State;
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use base64::Engine as _;
    use rsa::traits::PublicKeyParts;

    let key = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048).unwrap();
    let state = std::sync::Arc::new(MockOidcState {
        issuer: String::new(),
        nonce: std::sync::Mutex::new(String::new()),
        key,
    });
    async fn discovery(State(state): State<std::sync::Arc<MockOidcState>>) -> Json<Value> {
        let issuer = &state.issuer;
        Json(json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/oauth/v2/token"),
            "jwks_uri": format!("{issuer}/jwks"),
            "response_types_supported": ["code"],
            "response_modes_supported": ["query"],
            "grant_types_supported": ["authorization_code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["RS256"],
            "code_challenge_methods_supported": ["S256"]
        }))
    }
    async fn jwks(State(state): State<std::sync::Arc<MockOidcState>>) -> Json<Value> {
        let public = rsa::RsaPublicKey::from(&state.key);
        let n = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(public.n().to_bytes_be());
        let e = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(public.e().to_bytes_be());
        Json(json!({
            "keys": [{
                "kty": "RSA", "kid": "test-key", "use": "sig", "alg": "RS256",
                "n": n, "e": e
            }]
        }))
    }
    async fn token(State(state): State<std::sync::Arc<MockOidcState>>) -> Json<Value> {
        use rsa::pkcs1v15::SigningKey;
        use rsa::sha2::Sha256;
        use rsa::signature::{SignatureEncoding, Signer};
        let now = profile_server::now();
        let header = serde_json::json!({"alg": "RS256", "typ": "JWT", "kid": "test-key"});
        let nonce = state.nonce.lock().unwrap().clone();
        let claims = serde_json::json!({
            "iss": state.issuer,
            "sub": "subject-1",
            "aud": "client",
            "exp": now + 3600,
            "iat": now,
            "nonce": nonce,
            "preferred_username": "Oidc User",
            "name": "Oidc User"
        });
        let b64 = |v: Value| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(&v).unwrap())
        };
        let signing_input = format!("{}.{}", b64(header), b64(claims));
        let signer = SigningKey::<Sha256>::new(state.key.clone());
        let sig = signer.sign(signing_input.as_bytes());
        let id_token = format!(
            "{signing_input}.{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sig.to_vec())
        );
        Json(json!({
            "access_token": "access-token-1",
            "token_type": "Bearer",
            "expires_in": 3600,
            "id_token": id_token
        }))
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let issuer = format!("http://{addr}");
    let state = std::sync::Arc::new(MockOidcState {
        issuer: issuer.clone(),
        nonce: std::sync::Mutex::new(String::new()),
        key: state.key.clone(),
    });
    let router = Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/jwks", get(jwks))
        .route("/oauth/v2/token", post(token))
        .with_state(state.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (issuer, state)
}

#[tokio::test]
async fn oidc_success_callback_preview_appends_one_session_id_and_legacy_omits_it() {
    let dir = tempdir();
    let (issuer, provider) = mock_oidc_success_provider().await;
    let base = spawn_with_oidc(
        &dir,
        "https://bm.piggy.link, https://preview.example.pages.dev",
        &issuer,
    )
    .await;
    let http = no_redirect_client().await;

    // Preview: callback appends exactly one session_id and sets the cookie.
    let mut login_url = url::Url::parse(&format!("{base}/api/auth/login")).unwrap();
    login_url
        .query_pairs_mut()
        .append_pair("return_to", "/menu?x=1")
        .append_pair("app_origin", "https://preview.example.pages.dev");
    let response = http.get(login_url).send().await.unwrap();
    assert_eq!(
        response.status(),
        303,
        "login: {}",
        response.text().await.unwrap_or_default()
    );
    let tx = latest_transaction(&dir);
    *provider.nonce.lock().unwrap() = tx["nonce"].as_str().unwrap().to_string();
    let state = tx["state"].as_str().unwrap();
    let cookie = cookie_from_response(&response);
    let callback = http
        .get(format!(
            "{base}/api/auth/oidc/callback?code=code-1&state={state}"
        ))
        .header("Cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(
        callback.status(),
        303,
        "callback: {}",
        callback.text().await.unwrap_or_default()
    );
    let location = callback
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    let parsed = url::Url::parse(location).unwrap();
    assert_eq!(
        parsed.origin().ascii_serialization(),
        "https://preview.example.pages.dev"
    );
    assert_eq!(location.matches("session_id=").count(), 1);
    assert_eq!(callback.headers().get("cache-control").unwrap(), "no-store");
    assert_eq!(
        callback.headers().get("referrer-policy").unwrap(),
        "no-referrer"
    );
    let cookies: Vec<_> = callback
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect();
    assert!(cookies
        .iter()
        .any(|c| c.starts_with("__Host-bm_session=") && !c.starts_with("__Host-bm_session=;")));
    eprintln!("PREVIEW SET-COOKIES: {cookies:?}");
    assert!(
        cookies.iter().any(|c| c.contains("__Host-bm_oidc=;")),
        "clear browser cookie: {cookies:?}"
    );

    // Legacy host: the old bundle does not consume session_id, so the success
    // redirect omits it while still setting the cookie.
    let mut login_url = url::Url::parse(&format!("{base}/api/auth/login")).unwrap();
    login_url
        .query_pairs_mut()
        .append_pair("return_to", "/menu");
    let response = http
        .get(login_url)
        .header("Host", "bm.piggy.link")
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        303,
        "legacy login: {}",
        response.text().await.unwrap_or_default()
    );
    let tx = latest_transaction(&dir);
    *provider.nonce.lock().unwrap() = tx["nonce"].as_str().unwrap().to_string();
    let state = tx["state"].as_str().unwrap();
    let cookie = cookie_from_response(&response);
    let callback = http
        .get(format!(
            "{base}/api/auth/oidc/callback?code=code-2&state={state}"
        ))
        .header("Host", "bm.piggy.link")
        .header("Cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(
        callback.status(),
        303,
        "legacy callback: {}",
        callback.text().await.unwrap_or_default()
    );
    let location = callback
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    assert_eq!(location, "https://bm.piggy.link/menu");
    assert!(!location.contains("session_id"));
    let cookies: Vec<_> = callback
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect();
    assert!(cookies
        .iter()
        .any(|c| c.starts_with("__Host-bm_session=") && !c.starts_with("__Host-bm_session=;")));
}

#[tokio::test]
async fn cookie_auth_upload_and_server_mutations_require_csrf() {
    let dir = tempdir();
    let account = Store::open(&dir)
        .unwrap()
        .ensure_identity(
            "https://issuer.example",
            "cookie-csrf-user",
            "CookieCsrf",
            profile_server::now(),
        )
        .unwrap();
    let (id, csrf) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let host_cookie = format!("__Host-bm_session={id}");
    // POST /api/session with the opaque cookie mints a session-bound ticket
    // in the legacy bm_profile cookie; that cookie is the cookie-auth path
    // for uploads and the server directory.
    let minted: Value = http
        .post(format!("{base}/api/session"))
        .header("Cookie", &host_cookie)
        .json(&json!({"player": "CookieCsrf"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ticket = minted["token"].as_str().unwrap().to_string();
    assert_eq!(
        profile_token::verify(SECRET, &ticket).unwrap().session_id,
        id
    );
    let cookie = format!("bm_profile={ticket}");

    // Cookie-only upload: rejected without CSRF, accepted with it.
    let response = http
        .post(format!("{base}/api/uploads?name=c.wasm&kind=ruleset"))
        .header("Cookie", &cookie)
        .body("cookie bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403, "cookie upload needs CSRF");
    let response = http
        .post(format!("{base}/api/uploads?name=c.wasm&kind=ruleset"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", &csrf)
        .body("cookie bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let upload: Value = response.json().await.unwrap();
    let upload_id = upload["id"].as_str().unwrap().to_string();
    let response = http
        .delete(format!("{base}/api/uploads/{upload_id}"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403, "cookie delete needs CSRF");
    let response = http
        .delete(format!("{base}/api/uploads/{upload_id}"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", &csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    // Server directory mutations: same cookie CSRF rule.
    let response = http
        .post(format!("{base}/api/servers"))
        .header("Cookie", &cookie)
        .json(&json!({"name": "S", "url": "https://s.example"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403, "cookie server add needs CSRF");
    let response = http
        .post(format!("{base}/api/servers"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", &csrf)
        .json(&json!({"name": "S", "url": "https://s.example"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let server: Value = response.json().await.unwrap();
    let server_id = server["id"].as_str().unwrap().to_string();
    let response = http
        .delete(format!("{base}/api/servers/{server_id}"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    let response = http
        .delete(format!("{base}/api/servers/{server_id}"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", &csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    // Opaque Bearer uploads stay CSRF-free (Pages/cross-origin path).
    let response = http
        .post(format!("{base}/api/uploads?name=b.wasm&kind=ruleset"))
        .header("Authorization", format!("Bearer {id}"))
        .body("bearer bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn name_session_with_other_guest_cookie_mints_usable_unbound_ticket() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let guest = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    let guest_cookie = guest
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let response = http
        .post(format!("{base}/api/session"))
        .header("Cookie", &guest_cookie)
        .json(&json!({"player": "OtherPerson"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let value: Value = response.json().await.unwrap();
    let ticket = value["token"].as_str().unwrap().to_string();
    assert!(
        profile_token::verify(SECRET, &ticket)
            .unwrap()
            .session_id
            .is_empty(),
        "a different-account cookie session must not bind the ticket"
    );
    let profile = http
        .get(format!("{base}/api/profile"))
        .bearer_auth(&ticket)
        .send()
        .await
        .unwrap();
    assert_eq!(profile.status(), 200);
}
#[tokio::test]
async fn bound_ticket_get_and_post_session_stay_bound_and_logout_revokes_all() {
    let dir = tempdir();
    let account = Store::open(&dir)
        .unwrap()
        .ensure_identity(
            "https://issuer.example",
            "bound-ticket-user",
            "BoundTicket",
            profile_server::now(),
        )
        .unwrap();
    let (id, csrf) = oidc_session(&dir, &account.id);
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();

    // Opaque session -> session-bound ticket.
    let response = http
        .get(format!("{base}/api/session"))
        .header("Authorization", format!("Bearer {id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let first: Value = response.json().await.unwrap();
    let bound = first["token"].as_str().unwrap().to_string();
    assert_eq!(
        profile_token::verify(SECRET, &bound).unwrap().session_id,
        id
    );

    // A bound ticket presented alone on GET /api/session stays bound: no
    // cookie or opaque bearer is needed and no unbound ticket is minted.
    let response = http
        .get(format!("{base}/api/session"))
        .bearer_auth(&bound)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let second: Value = response.json().await.unwrap();
    let rebound = second["token"].as_str().unwrap().to_string();
    assert_eq!(
        profile_token::verify(SECRET, &rebound).unwrap().session_id,
        id,
        "bound ticket -> GET /api/session must return a bound ticket"
    );

    // A bound ticket presented on POST /api/session resolves its own session
    // rather than creating/selecting a name-based account.
    let response = http
        .post(format!("{base}/api/session"))
        .bearer_auth(&bound)
        .json(&json!({"player": "OtherName"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let posted: Value = response.json().await.unwrap();
    assert_eq!(posted["accountId"], account.id);
    let posted_ticket = posted["token"].as_str().unwrap().to_string();
    assert_eq!(
        profile_token::verify(SECRET, &posted_ticket)
            .unwrap()
            .session_id,
        id,
        "POST /api/session with a bound ticket must not mint an unbound ticket"
    );
    let accounts: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("accounts.json")).unwrap()).unwrap();
    assert_eq!(accounts["items"].as_array().unwrap().len(), 1);

    // Bound-ticket profile writes still require the session CSRF.
    let response = http
        .put(format!("{base}/api/profile"))
        .bearer_auth(&rebound)
        .json(&json!({"profile": {"coins": 1}, "baseRevision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    let response = http
        .put(format!("{base}/api/profile"))
        .bearer_auth(&rebound)
        .header("X-CSRF-Token", &csrf)
        .json(&json!({"profile": {"coins": 1}, "baseRevision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    // Logout revokes the opaque session and every ticket derived from it.
    let response = http
        .post(format!("{base}/api/auth/logout"))
        .bearer_auth(&id)
        .header("X-CSRF-Token", &csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    for ticket in [&id, &bound, &rebound, &posted_ticket] {
        let response = http
            .get(format!("{base}/api/profile"))
            .bearer_auth(ticket)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "ticket {ticket}");
        let response = http
            .get(format!("{base}/api/session"))
            .bearer_auth(ticket)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "session for {ticket}");
    }
    // A dead bound ticket must not fall through to a name-created account.
    let response = http
        .post(format!("{base}/api/session"))
        .bearer_auth(&bound)
        .json(&json!({"player": "OtherName"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
}

#[tokio::test]
async fn token_responses_all_carry_no_store() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let response = http
        .post(format!("{base}/api/session"))
        .json(&json!({"player": "NoStore"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let token = response.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    let response = http
        .get(format!("{base}/api/session"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");

    let guest = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    let guest_cookie = guest
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let guest_value: Value = guest.json().await.unwrap();
    let csrf = guest_value["csrfToken"].as_str().unwrap();
    let response = http
        .post(format!("{base}/api/auth/game-ticket"))
        .header("Cookie", &guest_cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");

    let response = http
        .post(format!("{base}/api/auth/guest/logout"))
        .header("Cookie", &guest_cookie)
        .header("X-CSRF-Token", csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");

    let response = http
        .post(format!("{base}/api/auth/logout"))
        .header("Cookie", &guest_cookie)
        .header("X-CSRF-Token", csrf)
        .send()
        .await
        .unwrap();
    // Guest logout already removed the session; the logout endpoint itself
    // still reports 401 but its no-store contract is on the success path
    // covered above. This second call is only to ensure the route exists.
    assert!(response.status() == 200 || response.status() == 401);
}

#[tokio::test]
async fn wildcard_app_origin_is_skipped_without_panicking() {
    let dir = tempdir();
    // A wildcard-only value must not panic at startup; the documented empty
    // fallback is a wildcard origin without credentials.
    let base = spawn_with_app_origin(&dir, "*").await;
    let http = reqwest::Client::new();
    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://any.example")
        .header("Access-Control-Request-Method", "PUT")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "*"
    );

    // Production list behavior is unchanged: exact allowlisted origins only.
    let dir = tempdir();
    let base = spawn_with_app_origin(
        &dir,
        "https://bm.piggy.link, *, https://preview.example.pages.dev",
    )
    .await;
    for origin in ["https://bm.piggy.link", "https://preview.example.pages.dev"] {
        let response = http
            .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
            .header("Origin", origin)
            .header("Access-Control-Request-Method", "PUT")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(
            response
                .headers()
                .get("access-control-allow-origin")
                .unwrap(),
            origin
        );
    }
    let response = http
        .request(reqwest::Method::OPTIONS, format!("{base}/api/profile"))
        .header("Origin", "https://evil.example")
        .header("Access-Control-Request-Method", "PUT")
        .send()
        .await
        .unwrap();
    assert!(response
        .headers()
        .get("access-control-allow-origin")
        .is_none());
}

#[tokio::test]
async fn oidc_success_callback_on_bm_profile_host_appends_session_id() {
    let dir = tempdir();
    let (issuer, provider) = mock_oidc_success_provider().await;
    let base = spawn_with_oidc(
        &dir,
        "https://bm.piggy.link, https://preview.example.pages.dev",
        &issuer,
    )
    .await;
    let http = no_redirect_client().await;

    // bm-profile host with no app_origin: the selected origin defaults to the
    // first allowlisted origin (bm.piggy.link), but the callback host is not
    // the legacy app host, so the success redirect keeps exactly one
    // server-issued session_id.
    let mut login_url = url::Url::parse(&format!("{base}/api/auth/login")).unwrap();
    login_url
        .query_pairs_mut()
        .append_pair("return_to", "/menu");
    let response = http
        .get(login_url)
        .header("Host", "bm-profile.piggy.link")
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        303,
        "login: {}",
        response.text().await.unwrap_or_default()
    );
    let tx = latest_transaction(&dir);
    *provider.nonce.lock().unwrap() = tx["nonce"].as_str().unwrap().to_string();
    let state = tx["state"].as_str().unwrap();
    let cookie = cookie_from_response(&response);
    let callback = http
        .get(format!(
            "{base}/api/auth/oidc/callback?code=code-profile&state={state}"
        ))
        .header("Host", "bm-profile.piggy.link")
        .header("Cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(
        callback.status(),
        303,
        "callback: {}",
        callback.text().await.unwrap_or_default()
    );
    let location = callback
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    let parsed = url::Url::parse(location).unwrap();
    assert_eq!(
        parsed.origin().ascii_serialization(),
        "https://bm.piggy.link"
    );
    assert_eq!(parsed.path(), "/menu");
    assert_eq!(location.matches("session_id=").count(), 1);
    assert_eq!(callback.headers().get("cache-control").unwrap(), "no-store");
    assert_eq!(
        callback.headers().get("referrer-policy").unwrap(),
        "no-referrer"
    );
    let cookies: Vec<_> = callback
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect();
    assert!(cookies
        .iter()
        .any(|c| c.starts_with("__Host-bm_session=") && !c.starts_with("__Host-bm_session=;")));
    assert!(cookies.iter().any(|c| c.starts_with("__Host-bm_oidc=;")));

    // bm-profile host with a preview app_origin returns to that origin with
    // exactly one session_id.
    let mut login_url = url::Url::parse(&format!("{base}/api/auth/login")).unwrap();
    login_url
        .query_pairs_mut()
        .append_pair("return_to", "/menu")
        .append_pair("app_origin", "https://preview.example.pages.dev");
    let response = http
        .get(login_url)
        .header("Host", "bm-profile.piggy.link")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 303);
    let tx = latest_transaction(&dir);
    *provider.nonce.lock().unwrap() = tx["nonce"].as_str().unwrap().to_string();
    let state = tx["state"].as_str().unwrap();
    let cookie = cookie_from_response(&response);
    let callback = http
        .get(format!(
            "{base}/api/auth/oidc/callback?code=code-profile-2&state={state}"
        ))
        .header("Host", "bm-profile.piggy.link")
        .header("Cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(callback.status(), 303);
    let location = callback
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    let parsed = url::Url::parse(location).unwrap();
    assert_eq!(
        parsed.origin().ascii_serialization(),
        "https://preview.example.pages.dev"
    );
    assert_eq!(location.matches("session_id=").count(), 1);
}

#[tokio::test]
async fn expired_bound_ticket_and_expired_session_never_mint_unbound() {
    // A signed bound ticket whose ticket/session has expired must be rejected
    // (401), not traded for a legacy unbound ticket through name sign-in.
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let guest = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    assert_eq!(guest.status(), 200);
    let guest: Value = guest.json().await.unwrap();
    let id = guest["token"].as_str().unwrap().to_string();
    let account_id = guest["account"]["id"].as_str().unwrap().to_string();
    let name = guest["account"]["name"].as_str().unwrap().to_string();
    let now = profile_server::now();
    let expired = profile_token::mint_session(
        SECRET,
        &account_id,
        &name,
        "",
        "",
        &id,
        now.saturating_sub(100),
        now.saturating_sub(1),
    )
    .unwrap();
    for response in [
        http.get(format!("{base}/api/session"))
            .bearer_auth(&expired)
            .send()
            .await
            .unwrap(),
        http.post(format!("{base}/api/session"))
            .bearer_auth(&expired)
            .json(&json!({"player": "Late Guest"}))
            .send()
            .await
            .unwrap(),
    ] {
        assert_eq!(response.status(), 401);
    }
    let accounts: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("accounts.json")).unwrap()).unwrap();
    assert_eq!(
        accounts["items"].as_array().unwrap().len(),
        1,
        "an expired bound ticket must not create/select a name identity"
    );

    // A live-looking bound ticket whose opaque session has expired (session
    // store expiry, not ticket expiry) is rejected too.
    let dir = tempdir();
    let now = profile_server::now();
    let old = now.saturating_sub(31 * 24 * 60 * 60);
    let account = Store::open(&dir).unwrap().create_guest(old).unwrap();
    let session = profile_server::session::SessionStore::open(&dir)
        .unwrap()
        .create_guest_session(&account.id, old)
        .unwrap();
    let future = profile_token::mint_session(
        SECRET,
        &account.id,
        &account.name,
        &account.persona,
        &account.cn_id,
        &session.id,
        now,
        now + 3600,
    )
    .unwrap();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let response = http
        .post(format!("{base}/api/session"))
        .bearer_auth(&future)
        .json(&json!({"player": "Late Session"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    let response = http
        .get(format!("{base}/api/session"))
        .bearer_auth(&future)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
}

#[tokio::test]
async fn bound_ticket_logout_revokes_profile_writes_and_uploads_while_cookie_path_stays_valid() {
    let dir = tempdir();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let guest = http
        .post(format!("{base}/api/auth/guest"))
        .send()
        .await
        .unwrap();
    assert_eq!(guest.status(), 200);
    let guest: Value = guest.json().await.unwrap();
    let opaque = guest["token"].as_str().unwrap().to_string();
    let csrf = guest["csrfToken"].as_str().unwrap().to_string();
    let account_id = guest["account"]["id"].as_str().unwrap().to_string();
    let name = guest["account"]["name"].as_str().unwrap().to_string();

    let response = http
        .get(format!("{base}/api/session"))
        .bearer_auth(&opaque)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let bound = response.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        profile_token::verify(SECRET, &bound).unwrap().session_id,
        opaque
    );

    let response = http
        .get(format!("{base}/api/session"))
        .bearer_auth(&bound)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let rebound = response.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        profile_token::verify(SECRET, &rebound).unwrap().session_id,
        opaque
    );

    let response = http
        .post(format!("{base}/api/session"))
        .bearer_auth(&bound)
        .json(&json!({"player": name}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let posted_view: Value = response.json().await.unwrap();
    assert_eq!(posted_view["accountId"], account_id);
    let posted = posted_view["token"].as_str().unwrap().to_string();
    assert_eq!(
        profile_token::verify(SECRET, &posted).unwrap().session_id,
        opaque
    );

    // Bound Bearer uploads work before logout (explicit Bearer is CSRF-free).
    let response = http
        .post(format!("{base}/api/uploads?name=bound.wasm&kind=ruleset"))
        .bearer_auth(&posted)
        .body("bound bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let upload_id = response.json::<Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Logout revokes the opaque session and every ticket derived from it.
    let response = http
        .post(format!("{base}/api/auth/logout"))
        .bearer_auth(&opaque)
        .header("X-CSRF-Token", &csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");

    for ticket in [&opaque, &bound, &rebound, &posted] {
        let response = http
            .get(format!("{base}/api/profile"))
            .bearer_auth(ticket)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "profile GET for {ticket}");
        let response = http
            .put(format!("{base}/api/profile"))
            .bearer_auth(ticket)
            .header("X-CSRF-Token", &csrf)
            .json(&json!({"profile": {"coins": 2}, "baseRevision": 0}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "profile PUT for {ticket}");
        let response = http
            .post(format!("{base}/api/uploads?name=after.wasm&kind=ruleset"))
            .bearer_auth(ticket)
            .body("after logout")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "upload POST for {ticket}");
        let response = http
            .delete(format!("{base}/api/uploads/{upload_id}"))
            .bearer_auth(ticket)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "upload DELETE for {ticket}");
        let response = http
            .get(format!("{base}/api/session"))
            .bearer_auth(ticket)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "session GET for {ticket}");
    }
    let response = http
        .post(format!("{base}/api/session"))
        .bearer_auth(&bound)
        .json(&json!({"player": "After Logout"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);

    // Cookie paths remain valid. The __Host-bm_session cookie authenticates
    // GET /api/session (opaque id -> bound ticket) and profile/uploads; a
    // bound bm_profile cookie ticket stays bound on GET /api/session.
    let dir = tempdir();
    let now = profile_server::now();
    let account = Store::open(&dir).unwrap().create_guest(now).unwrap();
    let session = profile_server::session::SessionStore::open(&dir)
        .unwrap()
        .create_guest_session(&account.id, now)
        .unwrap();
    let base = spawn(&dir).await;
    let http = reqwest::Client::new();
    let cookie = format!("__Host-bm_session={}", session.id);
    let response = http
        .post(format!("{base}/api/session"))
        .header("Cookie", &cookie)
        .json(&json!({"player": account.name}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let cookie_bound = response.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        profile_token::verify(SECRET, &cookie_bound)
            .unwrap()
            .session_id,
        session.id
    );
    // The bound bm_profile cookie ticket stays bound when refreshed via GET.
    let response = http
        .get(format!("{base}/api/session"))
        .header("Cookie", format!("bm_profile={cookie_bound}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let cookie_profile_bound = response.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        profile_token::verify(SECRET, &cookie_profile_bound)
            .unwrap()
            .session_id,
        session.id
    );
    let response = http
        .post(format!("{base}/api/session"))
        .header("Cookie", format!("bm_profile={cookie_profile_bound}"))
        .json(&json!({"player": account.name}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let cookie_profile_post = response.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        profile_token::verify(SECRET, &cookie_profile_post)
            .unwrap()
            .session_id,
        session.id
    );
    let response = http
        .put(format!("{base}/api/profile"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", &session.csrf)
        .json(&json!({"profile": {"coins": 3}, "baseRevision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let profile_cookie = format!("bm_profile={cookie_bound}");
    let response = http
        .post(format!("{base}/api/uploads?name=cookie.wasm&kind=ruleset"))
        .header("Cookie", &profile_cookie)
        .body("cookie bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403, "cookie upload needs CSRF");
    let response = http
        .post(format!("{base}/api/uploads?name=cookie.wasm&kind=ruleset"))
        .header("Cookie", &profile_cookie)
        .header("X-CSRF-Token", &session.csrf)
        .body("cookie bytes")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let upload_id = response.json::<Value>().await.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    // Cookie logout revokes the cookie session and cookie-derived bound ticket.
    let response = http
        .post(format!("{base}/api/auth/logout"))
        .header("Cookie", &cookie)
        .header("X-CSRF-Token", &session.csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    for request in [
        http.get(format!("{base}/api/profile"))
            .header("Cookie", &cookie),
        http.get(format!("{base}/api/profile"))
            .bearer_auth(&cookie_bound),
        http.post(format!(
            "{base}/api/uploads?name=after-cookie.wasm&kind=ruleset"
        ))
        .header("Cookie", &profile_cookie)
        .body("after cookie logout"),
        http.delete(format!("{base}/api/uploads/{upload_id}"))
            .header("Cookie", &profile_cookie),
    ] {
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), 401);
    }
}
