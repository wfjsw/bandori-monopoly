//! `profile-server [--port 8081] [--host 127.0.0.1] [--data data/profile]
//! [--static webui/dist] [--gamedata data] [--secret HEX]`
//!
//! Environment: `PORT`, `BM_HOST`, `BM_PROFILE_DATA`, `BM_STATIC`,
//! `BM_GAME_DATA`, `BM_PROFILE_SECRET`, optional `BM_OIDC_API_ORIGIN`.
//!
//! The secret signs this service's own session tickets. Game servers never see
//! it -- they identify players by name -- so it only has to be stable here.
//! With no secret one is generated for the life of the process and printed;
//! that logs everyone out on restart, so a real deploy passes `--secret`.

use std::path::PathBuf;
use std::sync::Arc;

use profile_server::store::Store;
use profile_server::{
    oidc::{Oidc, OidcConfig},
    random_secret, App,
};

fn arg(name: &str, env: &str, default: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
        .or_else(|| std::env::var(env).ok())
        .unwrap_or_else(|| default.to_string())
}

#[tokio::main]
async fn main() {
    let port: u16 = arg("--port", "PORT", "8081")
        .parse()
        .expect("port must be a number");
    let host = arg("--host", "BM_HOST", "127.0.0.1");
    let data_dir = PathBuf::from(arg("--data", "BM_PROFILE_DATA", "data/profile"));
    let static_dir = PathBuf::from(arg("--static", "BM_STATIC", "webui/dist"));
    // Read-only game tables for the SPA's first paint (the menu renders before
    // a game server is picked). Not used for matches.
    let game_data = PathBuf::from(arg("--gamedata", "BM_GAME_DATA", "data"));
    let mut secret = arg("--secret", "BM_PROFILE_SECRET", "");
    if secret.is_empty() {
        secret = random_secret();
        eprintln!("no --secret; generated one for this process:");
        eprintln!("BM_PROFILE_SECRET={secret}");
    }

    let store = Store::open(&data_dir)
        .unwrap_or_else(|e| panic!("cannot open {}: {e}", data_dir.display()));
    eprintln!("profile data: {}", data_dir.display());
    // Validate and normalize BM_APP_ORIGIN once; CORS and OIDC share the list.
    let raw_app_origin = std::env::var("BM_APP_ORIGIN").unwrap_or_default();
    let app_origin = profile_server::oidc::parse_app_origins(&raw_app_origin).join(",");
    if app_origin.is_empty() {
        eprintln!("BM_APP_ORIGIN is empty or has no valid origins; CORS falls back to wildcard");
    }
    let oidc = if let Ok(issuer) = std::env::var("BM_OIDC_ISSUER") {
        Some(
            Oidc::new(OidcConfig {
                issuer,
                client_id: std::env::var("BM_OIDC_CLIENT_ID").expect("BM_OIDC_CLIENT_ID"),
                client_secret: std::env::var("BM_OIDC_CLIENT_SECRET")
                    .expect("BM_OIDC_CLIENT_SECRET"),
                redirect_uri: std::env::var("BM_OIDC_REDIRECT_URI").expect("BM_OIDC_REDIRECT_URI"),
                app_origin: app_origin.clone(),
                project_id: std::env::var("BM_OIDC_PROJECT_ID").expect("BM_OIDC_PROJECT_ID"),
                api_origin: std::env::var("BM_OIDC_API_ORIGIN").ok(),
            })
            .expect("OIDC client"),
        )
    } else {
        None
    };
    let sessions = profile_server::session::SessionStore::open(&data_dir).expect("session store");
    let app = Arc::new(App {
        sessions,
        oidc,
        store,
        app_origin,
        secret: secret.into_bytes(),
        started: profile_server::now(),
        clock: profile_server::now,
    });
    app.store
        .cleanup_guests(profile_server::now(), profile_server::session::GUEST_TTL)
        .expect("guest cleanup");
    app.sessions
        .cleanup(profile_server::now())
        .expect("session cleanup");
    let cleaner = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
        interval.tick().await;
        loop {
            interval.tick().await;
            let at = profile_server::now();
            if let Err(e) = cleaner
                .store
                .cleanup_guests(at, profile_server::session::GUEST_TTL)
            {
                eprintln!("guest cleanup: {e:?}");
            }
            if let Err(e) = cleaner.sessions.cleanup(at) {
                eprintln!("session cleanup: {e:?}");
            }
        }
    });
    let statics = static_dir.is_dir().then_some(static_dir);
    let data = game_data.is_dir().then_some(game_data);
    let router = profile_server::router(app, statics, data);

    let listener = tokio::net::TcpListener::bind((host.as_str(), port))
        .await
        .expect("bind");
    eprintln!(
        "profile server listening on {}",
        listener.local_addr().expect("local addr")
    );
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("profile server");
}
