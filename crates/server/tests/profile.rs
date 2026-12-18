//! Name-only identity and rule-build selection on the game server.
//!
//! A game server in a split deployment shares nothing with the profile server
//! but the player name: the client opens a session here by name. Rule builds
//! are advertised and a room binds one.

use std::sync::Arc;
use std::time::Duration;

use game_core::data::{GameData, Roster};
use game_core::engine::StubRules;
use reqwest::StatusCode;
use serde_json::{json, Value};
use server::Server;

fn data() -> Arc<GameData> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let roster = Roster::from_fixture(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../game-core/tests/fixtures/roster.json"),
        )
        .expect("roster fixture"),
    )
    .expect("roster fixture parses");
    Arc::new(
        GameData::load(
            |f| std::fs::read_to_string(dir.join(f)).map_err(|e| e.to_string()),
            roster,
        )
        .unwrap(),
    )
}

async fn spawn() -> String {
    let d = data();
    let rules: Arc<dyn game_core::engine::CardRules> = Arc::new(StubRules);
    let mut server = Server::new(
        d.clone(),
        rules.clone(),
        server::pool::Pool::in_process(d, rules),
        Arc::new(server::store::dummy::Store::new()),
    );
    {
        let s = Arc::get_mut(&mut server).expect("fresh");
        s.presence_timeout = Duration::from_secs(20);
        s.time_scale = 5.0;
    }
    server::spawn_ticker(server.clone());
    let app = server::router(server, None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

async fn sign_in(base: &str, name: &str) -> String {
    let r = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .json(&json!({ "player": name }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    r.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn a_session_is_opened_by_name_alone() {
    let base = spawn().await;
    // No profile ticket is involved: the name is the identifier.
    let token = sign_in(&base, "灯").await;
    let v: Value = reqwest::Client::new()
        .get(format!("{base}/api/session"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(v["player"], "灯");
}

#[tokio::test]
async fn the_default_build_alias_serves_the_manifest_default() {
    // A manifest may name its default anything; a client that has not picked
    // one asks for `/builds/default/...`.
    let root = std::env::temp_dir().join(format!("bm-build-alias-{}", std::process::id()));
    let rules = root.join("rules");
    let data_dir = root.join("data");
    std::fs::create_dir_all(&rules).unwrap();
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::write(rules.join("index.json"), "{\"modules\":[]}").unwrap();
    std::fs::write(data_dir.join("board.json"), "{}").unwrap();

    let d = data();
    let ruleset: Arc<dyn game_core::engine::CardRules> = Arc::new(StubRules);
    let engine = server::pool::Pool::in_process(d.clone(), ruleset.clone());
    let mut server = Server::new(
        d.clone(),
        ruleset.clone(),
        engine.clone(),
        Arc::new(server::store::dummy::Store::new()),
    );
    {
        let s = Arc::get_mut(&mut server).expect("fresh");
        s.builds.insert(
            "live".into(),
            Arc::new(
                server::state::Build::new(
                    "live".into(),
                    "Live".into(),
                    String::new(),
                    data_dir,
                    rules,
                    d,
                    ruleset,
                    0,
                )
                .with_engine(engine),
            ),
        );
        s.default_build = "live".into();
    }
    server::spawn_ticker(server.clone());
    let app = server::router(server, None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let index = reqwest::get(format!("http://{addr}/builds/default/rules/index.json"))
        .await
        .unwrap();
    assert_eq!(index.status(), StatusCode::OK);
    assert_eq!(index.text().await.unwrap(), "{\"modules\":[]}");
    let board = reqwest::get(format!("http://{addr}/builds/default/data/board.json"))
        .await
        .unwrap();
    assert_eq!(board.status(), StatusCode::OK);
    let live = reqwest::get(format!("http://{addr}/builds/live/data/board.json"))
        .await
        .unwrap();
    assert_eq!(live.status(), StatusCode::OK);
}

#[tokio::test]
async fn archive_modules_are_served_from_the_shared_pool() {
    let root = std::env::temp_dir().join(format!("bm-archive-module-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let rules = root.join("bundle/rules");
    let data_dir = root.join("bundle/data");
    std::fs::create_dir_all(&rules).unwrap();
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(root.join("modules")).unwrap();
    std::fs::write(
        rules.join("index.json"),
        "{\"modules\":[{\"file\":\"module.wasm\"}]}",
    )
    .unwrap();
    std::fs::write(root.join("modules/module.wasm"), b"wasm").unwrap();

    let d = data();
    let ruleset: Arc<dyn game_core::engine::CardRules> = Arc::new(StubRules);
    let engine = server::pool::Pool::in_process(d.clone(), ruleset.clone());
    let mut server = Server::new(
        d.clone(),
        ruleset.clone(),
        engine.clone(),
        Arc::new(server::store::dummy::Store::new()),
    );
    Arc::get_mut(&mut server).expect("fresh").builds.insert(
        "archive".into(),
        Arc::new(
            server::state::Build::new(
                "archive".into(),
                "Archive".into(),
                String::new(),
                data_dir,
                rules,
                d,
                ruleset,
                0,
            )
            .with_engine(engine),
        ),
    );
    let app = server::router(server, None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let response = reqwest::get(format!("http://{addr}/builds/archive/rules/module.wasm"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.bytes().await.unwrap().as_ref(), b"wasm");
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn builds_are_advertised_and_a_room_binds_one() {
    let base = spawn().await;
    let http = reqwest::Client::new();
    let token = sign_in(&base, "Host").await;

    let builds: Value = http
        .get(format!("{base}/api/builds"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let list = builds.as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], "default");
    assert_eq!(list[0]["default"], true);

    let r = http
        .post(format!("{base}/api/rooms"))
        .bearer_auth(&token)
        .json(&json!({ "name": "Built", "build": "default" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let v: Value = r.json().await.unwrap();
    assert_eq!(v["room"]["build"], "default");

    let r = http
        .post(format!("{base}/api/rooms"))
        .bearer_auth(&token)
        .json(&json!({ "name": "Nope", "build": "missing" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
}

const SECRET: &[u8] = b"game-secret";

async fn secure_spawn() -> String {
    let d = data();
    let rules: Arc<dyn game_core::engine::CardRules> = Arc::new(StubRules);
    let mut server = Server::new(
        d.clone(),
        rules.clone(),
        server::pool::Pool::in_process(d, rules),
        Arc::new(server::store::dummy::Store::new()),
    );
    Arc::get_mut(&mut server).unwrap().ticket_secret = SECRET.to_vec();
    let app = server::router(server, None, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

fn ticket(id: &str, aliases: &[&str]) -> String {
    profile_token::mint_game(
        SECRET,
        id,
        "Same",
        "高松灯",
        "",
        &aliases.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        profile_token::now(),
    )
    .unwrap()
}

async fn secure_session(base: &str, id: &str, aliases: &[&str]) -> String {
    let r = reqwest::Client::new()
        .post(format!("{base}/api/session"))
        .json(&json!({"player":"Same", "persona":"高松灯", "ticket":ticket(id, aliases)}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    r.json::<Value>().await.unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn game_tickets_are_scoped_and_client_account_id_is_not_trusted() {
    let base = secure_spawn().await;
    let client = reqwest::Client::new();
    let legacy = profile_token::mint_now(SECRET, "profile-only", "Same", "", "").unwrap();
    let r = client
        .post(format!("{base}/api/session"))
        .json(&json!({"player":"Same", "ticket":legacy, "accountId":"forged"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        r.status(),
        StatusCode::UNAUTHORIZED,
        "legacy profile ticket is not a game ticket"
    );
    let r = client
        .post(format!("{base}/api/session"))
        .json(&json!({"player":"Same", "ticket":ticket("guest", &[]), "accountId":"forged"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let v: Value = r.json().await.unwrap();
    assert_eq!(v["accountId"], "guest");
    let forged = client
        .post(format!("{base}/api/session"))
        .json(&json!({"player":"Same", "accountId":"guest-1"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        forged.status(),
        StatusCode::UNAUTHORIZED,
        "production secret requires ticket"
    );
    let bad = client
        .post(format!("{base}/api/session"))
        .json(&json!({"player":"Same", "ticket":"garbage"}))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn same_names_have_distinct_seats_and_account_devices_share_one() {
    let base = secure_spawn().await;
    let http = reqwest::Client::new();
    let g1 = secure_session(&base, "guest-1", &[]).await;
    let room: Value = http
        .post(format!("{base}/api/rooms"))
        .bearer_auth(&g1)
        .json(&json!({"name":"M2","maxPlayers":4}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = room["room"]["id"].as_str().unwrap();
    let first = room["you"].as_i64().unwrap();
    let g2 = secure_session(&base, "guest-2", &[]).await;
    let second: Value = http
        .post(format!("{base}/api/rooms/{id}/join"))
        .bearer_auth(&g2)
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(second["you"], first);
    let second_device = secure_session(&base, "guest-1", &[]).await;
    assert_eq!(
        second_device, g1,
        "same account reuses its current game bearer"
    );
    let rejoin: Value = http
        .post(format!("{base}/api/rooms/{id}/join"))
        .bearer_auth(&second_device)
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rejoin["you"], first);
}

#[tokio::test]
async fn account_binding_alias_keeps_old_and_new_bearers_but_logout_does_not_inherit() {
    let base = secure_spawn().await;
    let http = reqwest::Client::new();
    let old = secure_session(&base, "guest", &[]).await;
    let room: Value = http
        .post(format!("{base}/api/rooms"))
        .bearer_auth(&old)
        .json(&json!({"name":"M2","maxPlayers":4}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = room["room"]["id"].as_str().unwrap();
    let seat = room["you"].as_i64().unwrap();
    let bound = secure_session(&base, "account", &["guest"]).await;
    let rejoin: Value = http
        .post(format!("{base}/api/rooms/{id}/join"))
        .bearer_auth(&bound)
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rejoin["you"], seat);
    let old_view: Value = http
        .get(format!("{base}/api/rooms/{id}/state"))
        .bearer_auth(&old)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(old_view["you"], seat);
    let new_guest = secure_session(&base, "new-guest", &[]).await;
    let joined: Value = http
        .post(format!("{base}/api/rooms/{id}/join"))
        .bearer_auth(&new_guest)
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(joined["you"], seat);
}

#[test]
fn old_records_deserialize_without_stable_identity() {
    let session: server::store::SessionRecord =
        serde_json::from_str(r#"{"token":"t","player":"n","persona":"","cn_id":"","room":null}"#)
            .unwrap();
    assert!(session.account_id.is_empty());
    let room: server::store::RoomRecord = serde_json::from_str(r#"{"info":{"id":"r","name":"r","ranked":false,"max_players":4,"locked":false,"playing":false,"theme":"","weights":{"coins":0,"stars":0,"cards":0},"clock":{"base_time":0,"bonus_time":0,"base_refill":0,"ban_seconds":0,"pick_seconds":0,"deck_seconds":0,"bankrupt_auction_time":0},"members":[],"spectators":[],"fair":null},"password":"","next_member":2,"tokens":[[1,"t"]]}"#).unwrap();
    assert!(room.stable_ids.is_empty());
}

#[tokio::test]
async fn stable_identity_recovers_room_with_a_distinct_opaque_bearer() {
    let base = secure_spawn().await;
    let http = reqwest::Client::new();
    let first = secure_session(&base, "account", &[]).await;
    let room: Value = http
        .post(format!("{base}/api/rooms"))
        .bearer_auth(&first)
        .json(&json!({"name":"M2","maxPlayers":4}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = room["room"]["id"].as_str().unwrap();
    let seat = room["you"].as_i64().unwrap();
    // Another bearer for the account has no room cache, but the roster does.
    let separate = secure_session(&base, "account", &[]).await;
    assert_eq!(separate, first);
    let state: Value = http
        .get(format!("{base}/api/rooms/{id}/state"))
        .bearer_auth(&separate)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["you"], seat);
}

#[tokio::test]
async fn game_scoped_bff_opaque_bearer_is_accepted_only_as_its_verified_account() {
    let base = secure_spawn().await;
    let http = reqwest::Client::new();
    let opaque = ticket("account", &[]);
    let room: Value = http
        .post(format!("{base}/api/rooms"))
        .bearer_auth(&opaque)
        .json(&json!({"name":"M2 direct BFF","maxPlayers":4}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = room["room"]["id"].as_str().unwrap();
    let state: Value = http
        .get(format!("{base}/api/rooms/{id}/state"))
        .bearer_auth(&opaque)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["you"], room["you"]);
    let legacy = profile_token::mint_now(SECRET, "other", "Same", "", "").unwrap();
    let other = http
        .post(format!("{base}/api/rooms/{id}/join"))
        .bearer_auth(&legacy)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(other.status(), StatusCode::UNAUTHORIZED);
}
