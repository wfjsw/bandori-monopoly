//! `server [--port 8080] [--host 127.0.0.1] [--data data] [--static webui/dist] [--rules dist/cards] [--builds DIR] [--workers N] [--redis URL] [--records DIR] [--bot-service PATH] [--bot-threads N] [--bot-search-threads N] [--bot-model PATH] [--bot-model-weight F] [--bot-playbook PATH] [--bot-high-value-only 0|1]`
//!
//! Environment: `PORT`, `BM_DATA`, `BM_STATIC`, `BM_WORKER`, `BM_WORKERS`, `BM_REDIS`,
//! `BM_RECORDS` (durable record archive, default `records` beside `<data>`),
//! `BM_BOT_SERVICE`, `BOT_THREADS`, `BOT_SEARCH_THREADS`, `BM_BOT_MODEL`,
//! `BM_BOT_MODEL_WEIGHT`, `BM_BOT_PLAYBOOK`, `BM_BOT_HIGH_VALUE_ONLY`,
//! `BM_SSE_KEEPALIVE` (seconds, default 30), `BM_PROFILE_SECRET` (shared BFF key
//! for purpose-scoped game tickets).
//!
//! The service receives `deadline_ms` and the public prompt clock. Its effective
//! search budget is the smallest remaining allowance after a 100 ms response
//! margin. A zero prompt clock means the clock is not running.

use std::path::PathBuf;
use std::sync::Arc;

use game_core::data::GameData;
use game_core::engine::{CardRules, StubRules};
use serde::Deserialize;

/// One build from the manifest (see [`read_builds`]).
#[derive(Debug, Clone, Deserialize)]
struct BuildSpec {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    /// Ruleset directory, relative to the manifest unless absolute.
    rules: String,
    /// Game tables directory; absent = the server's `--data`.
    #[serde(default)]
    data: Option<String>,
    #[serde(default)]
    default: bool,
    /// Archive entries must have a usable module set; do not expose StubRules
    /// as a seemingly valid historical build.
    #[serde(default)]
    required: bool,
}

#[derive(Debug, Deserialize)]
struct ArchiveIndex {
    #[serde(default)]
    current: Option<String>,
    bundles: Vec<ArchiveBuild>,
}

#[derive(Debug, Deserialize)]
struct ArchiveBuild {
    id: String,
    #[serde(default)]
    created: String,
}

/// Resolve the build list. No `--builds` = the lone `--rules` set as `default`.
/// A builds directory may also be an engine-archive store: its `index.json`
/// names the archived bundles, and `current` is the default build.
fn read_builds(
    dir: &std::path::Path,
    rules: &std::path::Path,
    data: &std::path::Path,
) -> Vec<BuildSpec> {
    if dir.as_os_str().is_empty() {
        return vec![BuildSpec {
            id: "default".into(),
            name: "默认规则".into(),
            description: String::new(),
            rules: rules.to_string_lossy().into_owned(),
            data: Some(data.to_string_lossy().into_owned()),
            default: true,
            required: false,
        }];
    }
    let manifest = dir.join("builds.json");
    let mut specs: Vec<BuildSpec> = if manifest.is_file() {
        let text = std::fs::read_to_string(&manifest)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", manifest.display()));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad builds.json: {e}"))
    } else {
        let index = dir.join("index.json");
        let text = std::fs::read_to_string(&index).unwrap_or_else(|e| {
            panic!(
                "cannot read {} or {}: {e}",
                manifest.display(),
                index.display()
            )
        });
        let archive: ArchiveIndex =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad archive index: {e}"));
        let current = archive.current;
        archive
            .bundles
            .into_iter()
            .filter(|b| {
                let bundle = dir.join(&b.id);
                bundle.join("rules/index.json").is_file()
                    && bundle.join("data/board.json").is_file()
                    && bundle.join("data/match_rules.json").is_file()
            })
            .map(|b| {
                let id = b.id;
                let default = current.as_deref() == Some(id.as_str());
                let name = if b.created.is_empty() {
                    id.clone()
                } else {
                    b.created
                };
                BuildSpec {
                    rules: format!("{id}/rules"),
                    data: Some(format!("{id}/data")),
                    id,
                    name,
                    description: String::new(),
                    default,
                    required: true,
                }
            })
            .collect()
    };
    let mut seen = std::collections::HashSet::new();
    for s in &mut specs {
        if s.id.is_empty()
            || !s
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            panic!("bad build id {:?} (ASCII letters/digits/-/_ only)", s.id);
        }
        if !seen.insert(s.id.clone()) {
            panic!("duplicate build id {:?}", s.id);
        }
        if s.name.is_empty() {
            s.name = s.id.clone();
        }
        if !std::path::Path::new(&s.rules).is_absolute() {
            s.rules = dir.join(&s.rules).to_string_lossy().into_owned();
        }
        s.data = Some(match &s.data {
            Some(d) if !std::path::Path::new(d).is_absolute() => {
                dir.join(d).to_string_lossy().into_owned()
            }
            Some(d) => d.clone(),
            None => data.to_string_lossy().into_owned(),
        });
    }
    // Archive stores grow over time; worker pools still start lazily.
    if specs.len() > 256 {
        panic!("more than 256 builds");
    }
    specs
}

fn load_build(spec: BuildSpec, workers: usize) -> Option<(server::state::Build, usize)> {
    let rules_path = PathBuf::from(&spec.rules);
    let data_path = PathBuf::from(spec.data.clone().expect("resolved"));
    let ruleset = match game_rules::Ruleset::load_dir(&rules_path) {
        Ok(Some(set)) => Some(set),
        Ok(None) => {
            eprintln!(
                "no card modules in {} -- cards have no effect",
                rules_path.display()
            );
            None
        }
        Err(e) => {
            eprintln!(
                "card modules in {} failed to load: {e:?} -- falling back to no effects",
                rules_path.display()
            );
            None
        }
    };
    if spec.required && ruleset.is_none() {
        return None;
    }
    let modules = ruleset.as_ref().map(|s| s.module_count()).unwrap_or(0);
    let roster = ruleset.as_ref().map(|s| s.roster()).unwrap_or_default();
    let data = Arc::new(
        GameData::load(
            |f| std::fs::read_to_string(data_path.join(f)).map_err(|e| e.to_string()),
            roster,
        )
        .unwrap_or_else(|e| panic!("cannot load game data from {}: {e}", data_path.display())),
    );
    let rules: Arc<dyn CardRules> = match ruleset {
        Some(set) => Arc::new(game_rules::WasmRules::new(set, data.clone())),
        None => Arc::new(StubRules),
    };
    // Start the default build's pool now (the stamp check below wants it);
    // other builds start theirs on their first room.
    let engine = server::pool::Pool::start(
        workers,
        server::pool::Pool::default_exe(),
        data_path.clone(),
        rules_path.clone(),
    );
    Some((
        server::state::Build::new(
            spec.id,
            spec.name,
            spec.description,
            data_path,
            rules_path,
            data,
            rules,
            workers,
        )
        .with_engine(engine),
        modules,
    ))
}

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
    let port: u16 = arg("--port", "PORT", "8080")
        .parse()
        .expect("port must be a number");
    // Loopback by default: the dev server proxies /api and /data here, so the
    // backend need not be reachable from outside. `--host ::` / `0.0.0.0` (or
    // `BM_HOST`) exposes it, e.g. for a deploy that serves `--static` directly.
    let host = arg("--host", "BM_HOST", "127.0.0.1");
    let data_dir = PathBuf::from(arg("--data", "BM_DATA", "data"));
    let static_dir = PathBuf::from(arg("--static", "BM_STATIC", "webui/dist"));

    let rules_dir = PathBuf::from(arg("--rules", "BM_RULES", "dist/cards"));
    let builds_dir = PathBuf::from(arg("--builds", "BM_BUILDS", ""));
    let workers: usize = arg("--workers", "BM_WORKERS", "4")
        .parse()
        .expect("workers must be a number");
    // Selectable rule builds (`docs/SERVER.md` §Rule builds). A builds directory
    // holds either `builds.json` or an engine archive's `index.json`; without
    // one, the single `--rules` set is the default build. Each build loads its
    // own roster and tables and gets its own worker pool, so matches on
    // different builds never share engine identity.
    let specs = read_builds(&builds_dir, &rules_dir, &data_dir);
    let mut builds = std::collections::HashMap::new();
    let mut default_id = specs.first().map(|s| s.id.clone()).unwrap_or_default();
    for spec in &specs {
        if spec.default {
            default_id = spec.id.clone();
        }
        let Some((b, modules)) = load_build(spec.clone(), workers) else {
            continue;
        };
        eprintln!(
            "build {}: {modules} card modules, {} cards (rules {}){}",
            b.id,
            b.data.cards.len(),
            b.rules_path.display(),
            if b.id == default_id { " [default]" } else { "" }
        );
        builds.insert(b.id.clone(), Arc::new(b));
    }
    if builds.is_empty() {
        panic!("no rule builds (pass --rules or --builds)");
    }
    let default = builds
        .get(&default_id)
        .or_else(|| builds.values().next())
        .cloned()
        .expect("a build");
    let default_id = default.id.clone();
    let (data, rules, engine) = (
        default.data.clone(),
        default.rules.clone(),
        default.engine(),
    );
    // Card modules for the bot service and the in-process fallback load from
    // the default build.
    let rules_dir = default.rules_path.clone();
    // Durable archive of finished matches (`docs/REPLAY.md` §1): the copy the
    // 24 h store cache does not keep. Every process of a deployment must name
    // the same shared directory.
    let records_dir = {
        let r = arg("--records", "BM_RECORDS", "");
        if r.is_empty() {
            // Beside `<data>`, not inside it: `/data` is served unauthenticated,
            // and a record reveals every hand.
            data_dir
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("records")
        } else {
            PathBuf::from(r)
        }
    };
    eprintln!("record archive: {}", records_dir.display());
    // Cross-endpoint state: Redis to share/retain it across processes, the
    // in-memory store otherwise (one process, lost on restart).
    let redis_url = arg("--redis", "BM_REDIS", "");
    let store: Arc<dyn server::store::CrossState> = if redis_url.is_empty() {
        eprintln!("cross-endpoint state: in-memory (pass --redis URL to share or retain it)");
        Arc::new(server::store::dummy::Store::new().with_archive(records_dir))
    } else {
        eprintln!("cross-endpoint state: redis at {redis_url}");
        Arc::new(
            server::store::redis::Store::connect(&redis_url)
                .expect("redis store")
                .with_archive(records_dir),
        )
    };
    let mut server = server::Server::new(data, rules, engine, store);
    {
        let s = Arc::get_mut(&mut server).expect("fresh server handle");
        s.builds = builds;
        s.default_build = default_id;
    }
    let ticket_secret = arg("--ticket-secret", "BM_PROFILE_SECRET", "").into_bytes();
    {
        let s = Arc::get_mut(&mut server).expect("fresh server handle");
        s.ticket_secret = ticket_secret;
    }
    // Advanced-bot decisions (`docs/BOT.md` B5): optional. Absent (no
    // `--bot-service` / `BM_BOT_SERVICE`) means advanced bots play as standard
    // -- logged once, here.
    let bot_exe = arg("--bot-service", "BM_BOT_SERVICE", "");
    let bots = if bot_exe.is_empty() {
        eprintln!(
            "bot-service: not configured -- advanced bots play as standard \
             (pass --bot-service PATH or BM_BOT_SERVICE)"
        );
        None
    } else {
        let threads: usize = arg("--bot-threads", "BOT_THREADS", "4")
            .parse()
            .unwrap_or(4);
        // Root-parallel searches per decision. Default = the request-worker
        // count; the outer deadline (`budget + 1.5 s`, `docs/BOT.md` §5 B7)
        // leaves room for one iteration overrun at this fan-out.
        let search_threads: usize = arg(
            "--bot-search-threads",
            "BOT_SEARCH_THREADS",
            &threads.to_string(),
        )
        .parse()
        .unwrap_or(threads);
        let model = arg(
            "--bot-model",
            "BM_BOT_MODEL",
            &data_dir
                .join("bot-models/hybrid-linear.json")
                .to_string_lossy(),
        );
        let playbook = arg(
            "--bot-playbook",
            "BM_BOT_PLAYBOOK",
            &data_dir.join("playbooks.json").to_string_lossy(),
        );
        let high_value_only = arg("--bot-high-value-only", "BM_BOT_HIGH_VALUE_ONLY", "1");
        let options = server::botsvc::BotServiceOptions {
            model: (!model.is_empty()).then(|| PathBuf::from(model)),
            model_weight: arg("--bot-model-weight", "BM_BOT_MODEL_WEIGHT", "0.5")
                .parse()
                .unwrap_or(0.5),
            playbook: (!playbook.is_empty()).then(|| PathBuf::from(playbook)),
            high_value_only: high_value_only == "1" || high_value_only.eq_ignore_ascii_case("true"),
        };
        match server::botsvc::BotService::start_with_options(
            PathBuf::from(&bot_exe),
            data_dir.clone(),
            rules_dir.clone(),
            threads,
            search_threads,
            options,
        ) {
            Ok(b) => Some(b),
            Err(e) => {
                eprintln!("bot-service failed to start ({e}) -- advanced bots play as standard");
                None
            }
        }
    };
    {
        let s = Arc::get_mut(&mut server).expect("fresh server handle");
        s.bots = bots;
        let secs: u64 = arg("--sse-keepalive", "BM_SSE_KEEPALIVE", "30")
            .parse()
            .expect("sse-keepalive must be a number of seconds");
        s.sse_keepalive = std::time::Duration::from_secs(secs.max(1));
    }
    // Bring back anything the store still knows about, so a restart is silent.
    server.restore_rooms();
    server::spawn_ticker(server.clone());
    let statics = static_dir.is_dir().then_some(static_dir);
    let app = server::router(server, Some(data_dir), statics);

    let listener = tokio::net::TcpListener::bind((host.as_str(), port))
        .await
        .expect("bind");
    eprintln!(
        "listening on {}",
        listener.local_addr().expect("local addr")
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_store_uses_current_and_skips_unstored_bundles() {
        let root = std::env::temp_dir().join(format!("bm-archive-builds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bundle = root.join("old");
        std::fs::create_dir_all(bundle.join("rules")).unwrap();
        std::fs::create_dir_all(bundle.join("data")).unwrap();
        std::fs::write(
            root.join("index.json"),
            r#"{"current":"old","bundles":[{"id":"old","created":"2026-01-01"},{"id":"not-stored"}]}"#,
        )
        .unwrap();
        std::fs::write(bundle.join("rules/index.json"), "{\"modules\":[]}").unwrap();
        std::fs::write(bundle.join("data/board.json"), "{}").unwrap();
        std::fs::write(bundle.join("data/match_rules.json"), "{}").unwrap();

        let specs = read_builds(
            &root,
            std::path::Path::new("unused"),
            std::path::Path::new("unused"),
        );
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].id, "old");
        assert!(specs[0].default);
        assert!(specs[0].required);
        assert_eq!(specs[0].rules, root.join("old/rules").to_string_lossy());
        assert_eq!(
            specs[0].data.as_deref(),
            Some(root.join("old/data").to_string_lossy().as_ref())
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
