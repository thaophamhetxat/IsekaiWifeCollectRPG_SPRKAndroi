mod api;
mod clock;
mod crypto;
mod currency;
mod database;
mod db;
mod error;
mod models;
mod postgres;
mod service_mode;
mod sqlite;
mod state;
mod tables;
mod updates;
mod websocket;

use anyhow::Context;
use axum::{
    Router,
    extract::{Path as AxumPath, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::Response,
    routing::{get, post},
};
use serde::Deserialize;
use std::{
    ffi::{CStr, c_char, c_int},
    future::Future,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use tower_http::{
    compression::{
        CompressionLayer,
        predicate::{DefaultPredicate, Predicate, SizeAbove},
    },
    cors::{Any, CorsLayer},
    services::ServeFile,
    trace::TraceLayer,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::service_mode::ServiceMode;
use crate::state::{AppState, HostInfoOverrides};
use crate::tables::GameTables;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(test)]
mod performance_tests;
#[cfg(test)]
mod database_tests;
#[cfg(test)]
mod request_profile_tests;

/// Cấu hình khởi động dùng chung giữa bản exe PC (`main()`) và bản thư viện
/// nhúng Android (`libkr_server.so` qua FFI `start_server`).
#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub mode: ServiceMode,
    pub bind_ip: IpAddr,
    pub port: u16,
    pub db_path: String,
    pub read_db_path: String,
    pub tables_path: PathBuf,
    pub offline_mode: bool,
    pub ephemeral_battle_port: bool,
    pub allow_external_worker: bool,
    /// Hours the game clock runs ahead of UTC (see `clock`): 7 puts the daily
    /// reset at midnight in Vietnam.
    pub utc_offset_hours: i64,
    pub host_overrides: Option<HostInfoOverrides>,
    pub local_patch_candidates: Vec<PathBuf>,
}

/// Cấu trúc file JSON cấu hình offline nhúng trong `StreamingAssets/config/server-offline.json`.
#[derive(Debug, Default, Deserialize)]
struct OfflineConfigFile {
    bind_host: Option<String>,
    port: Option<u16>,
    server_host: Option<String>,
    server_https: Option<bool>,
    server_name: Option<String>,
    login_server: Option<String>,
    service_mode: Option<String>,
    offline_mode: Option<bool>,
    tables_dir: Option<String>,
    assets_cdn_url: Option<String>,
    local_patch_dir: Option<String>,
    utc_offset_hours: Option<i64>,
}

impl ServerConfig {
    /// Đọc cấu hình từ biến môi trường hệ điều hành (giữ nguyên 100% hành vi exe PC).
    pub fn from_env() -> anyhow::Result<Self> {
        let mode = ServiceMode::from_env()?;
        let port: u16 = std::env::var("PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(8080);
        let db_path = database::database_url();
        let read_db_path = database::read_database_url();
        let tables_path = std::env::var("GAME_TABLES_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                // Unset: the repository layout, from the repository root or from server/.
                if Path::new("server/tables").is_dir() {
                    PathBuf::from("server/tables")
                } else {
                    PathBuf::from("tables")
                }
            });
        let offline_mode = crate::state::offline_mode_from_env();
        let mut local_patch_candidates = Vec::new();
        if let Ok(dir) = std::env::var("SPRK_LOCAL_PATCH_DIR") {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                local_patch_candidates.push(PathBuf::from(trimmed));
            }
        }
        Ok(Self {
            mode,
            bind_ip: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            port,
            db_path,
            read_db_path,
            tables_path,
            offline_mode,
            ephemeral_battle_port: false,
            allow_external_worker: true,
            utc_offset_hours: clock::offset_hours_from_env(),
            host_overrides: None,
            local_patch_candidates,
        })
    }

    /// Tạo cấu hình cho chế độ nhúng FFI trên Android từ `db_path` và `config_dir`.
    /// Đọc `server-offline.json` (nếu có trong `config_dir` hoặc `config_dir/config/`),
    /// tự động định vị thư mục 37 bảng JSON (`tables/`) và thiết lập `CdnProxyUrl`
    /// trỏ về endpoint asset local (tuyệt đối không rơi về `/cdn/` rỗng — bài học F3).
    pub fn from_ffi(db_path: &str, config_dir: &str) -> anyhow::Result<Self> {
        let cfg_root = Path::new(config_dir);
        let cfg_file_candidates = [
            cfg_root.join("server-offline.json"),
            cfg_root.join("config").join("server-offline.json"),
        ];
        let parsed: OfflineConfigFile = if let Some(found) =
            cfg_file_candidates.iter().find(|p| p.is_file())
        {
            let raw = std::fs::read_to_string(found)
                .with_context(|| format!("Failed to read offline config {}", found.display()))?;
            serde_json::from_str(&raw)
                .with_context(|| format!("Invalid JSON in offline config {}", found.display()))?
        } else {
            OfflineConfigFile::default()
        };

        let bind_ip: IpAddr = parsed
            .bind_host
            .as_deref()
            .unwrap_or("127.0.0.1")
            .trim()
            .parse()
            .context("Invalid bind_host in offline config")?;
        let port = parsed.port.unwrap_or(8080);
        let mode = match parsed.service_mode.as_deref() {
            Some(raw) => ServiceMode::parse(raw)?,
            None => ServiceMode::Game,
        };
        let offline_mode = parsed.offline_mode.unwrap_or(true);
        let server_https = parsed.server_https.unwrap_or(false);
        let scheme = if server_https { "https" } else { "http" };
        let server_host = parsed
            .server_host
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("127.0.0.1:{port}"));
        let server_name = parsed
            .server_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Offline".to_string());
        let login_server = parsed
            .login_server
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Some(format!("{scheme}://{server_host}/")));
        // Bài học F3: luôn đặt `assets_cdn_url` trỏ về `/updates/assets/` nội bộ thay vì
        // để trống (tránh rơi về `/cdn/` rỗng làm ghi đè 3 file chỉ mục PatchInfo trên Android).
        let assets_cdn_url = parsed
            .assets_cdn_url
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Some(format!("{scheme}://{server_host}/updates/assets/")));

        let tables_rel = parsed.tables_dir.as_deref().unwrap_or("tables");
        let tables_path = resolve_tables_dir(cfg_root, tables_rel);
        let local_patch_candidates =
            discover_local_patch_candidates(db_path, cfg_root, parsed.local_patch_dir.as_deref());

        Ok(Self {
            mode,
            bind_ip,
            port,
            db_path: db_path.to_owned(),
            read_db_path: db_path.to_owned(),
            tables_path,
            offline_mode,
            ephemeral_battle_port: true,
            allow_external_worker: false,
            utc_offset_hours: parsed.utc_offset_hours.unwrap_or(0),
            host_overrides: Some(HostInfoOverrides {
                server_host,
                server_https,
                server_name,
                login_server,
                assets_cdn_url,
            }),
            local_patch_candidates,
        })
    }
}

fn resolve_tables_dir(cfg_root: &Path, tables_rel: &str) -> PathBuf {
    let mut candidates = vec![cfg_root.join(tables_rel)];
    if let Some(parent) = cfg_root.parent() {
        candidates.push(parent.join(tables_rel));
    }
    candidates.push(cfg_root.to_path_buf());
    for candidate in &candidates {
        if candidate.join("BattleSupport.json").is_file() {
            return candidate.clone();
        }
    }
    candidates.into_iter().next().unwrap_or_else(|| cfg_root.join("tables"))
}

fn discover_local_patch_candidates(
    db_path: &str,
    cfg_root: &Path,
    configured: Option<&str>,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(dir) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        push_unique(PathBuf::from(dir));
    }
    if let Ok(dir) = std::env::var("SPRK_LOCAL_PATCH_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            push_unique(PathBuf::from(trimmed));
        }
    }
    let patch_rel = Path::new("Documents").join("Patch").join("StandaloneWindows");
    if let Some(db_file) = crate::sqlite::sqlite_file_path(db_path) {
        if let Some(db_dir) = db_file.parent() {
            push_unique(db_dir.join(&patch_rel));
            if let Some(db_parent) = db_dir.parent() {
                push_unique(db_parent.join(&patch_rel));
            }
            add_android_external_candidates(db_dir, &patch_rel, &mut push_unique);
        }
    }
    push_unique(cfg_root.join(&patch_rel));
    if let Some(cfg_parent) = cfg_root.parent() {
        push_unique(cfg_parent.join(&patch_rel));
    }
    add_android_external_candidates(cfg_root, &patch_rel, &mut push_unique);
    push_unique(
        PathBuf::from("/storage/emulated/0/Android/data/com.sprk.hybridprobe/files").join(&patch_rel),
    );
    push_unique(
        PathBuf::from("/sdcard/Android/data/com.sprk.hybridprobe/files").join(&patch_rel),
    );
    out
}

fn add_android_external_candidates(
    path: &Path,
    patch_rel: &Path,
    push: &mut impl FnMut(PathBuf),
) {
    // Map `/data/user/<uid>/<pkg>/...` or `/data/data/<pkg>/...` to external files dir.
    let text = path.to_string_lossy().replace('\\', "/");
    let parts: Vec<&str> = text.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() >= 4 && parts[0] == "data" && parts[1] == "user" {
        let uid = parts[2];
        let pkg = parts[3];
        push(
            PathBuf::from(format!("/storage/emulated/{uid}/Android/data/{pkg}/files"))
                .join(patch_rel),
        );
        push(PathBuf::from(format!("/sdcard/Android/data/{pkg}/files")).join(patch_rel));
    } else if parts.len() >= 3 && parts[0] == "data" && parts[1] == "data" {
        let pkg = parts[2];
        push(
            PathBuf::from(format!("/storage/emulated/0/Android/data/{pkg}/files")).join(patch_rel),
        );
        push(PathBuf::from(format!("/sdcard/Android/data/{pkg}/files")).join(patch_rel));
    }
}

/// Log filter of the PC/hosted server when `RUST_LOG` is unset.
const DEFAULT_LOG_FILTER: &str = "info,tower_http=debug";

/// Log filter of the server embedded in the Android APK (`start_server`) when
/// `RUST_LOG` is unset: only warnings and errors, so the phone does not format a
/// line for every request and bot tick that nobody reads.
const EMBEDDED_LOG_FILTER: &str = "warn";

fn log_filter(env: Option<String>, default: &str) -> String {
    env.filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default.to_owned())
}

/// Khởi tạo `tracing_subscriber` an toàn (dùng `try_init` để không panic nếu gọi lại
/// nhiều lần trong cùng tiến trình Android khi `stop_server` → `start_server`).
pub fn init_tracing() {
    init_tracing_with(DEFAULT_LOG_FILTER);
}

fn init_tracing_with(default: &str) {
    let _ = tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(log_filter(
            std::env::var("RUST_LOG").ok(),
            default,
        )))
        .with(tracing_subscriber::fmt::layer())
        .try_init();
}

struct PreparedServer {
    listener: tokio::net::TcpListener,
    app: Router,
    state: Option<AppState>,
}

/// Điểm vào chính cho bản exe PC (`src/main.rs`), giữ nguyên toàn bộ hành vi cũ.
pub async fn run_from_env() -> anyhow::Result<()> {
    init_tracing();
    let config = ServerConfig::from_env()?;
    tracing::info!(mode = ?config.mode, "Starting sprk Private Server...");
    let prepared = prepare_server(config).await?;
    tracing::info!("Server listening on http://{}", prepared.listener.local_addr()?);
    serve_prepared(prepared, shutdown_signal()).await
}

/// Khởi tạo router, database SQLite, nạp 37 bảng JSON và bind cổng lắng nghe
/// (dùng chung cho cả `main()` trên PC và `start_server()` FFI trên Android).
async fn prepare_server(config: ServerConfig) -> anyhow::Result<PreparedServer> {
    // Validate update storage before starting any game services in `all` mode.
    let update_routes = if config.mode.runs_updates() {
        Some(updates::routes_from_env().await?)
    } else if config.offline_mode && !config.local_patch_candidates.is_empty() {
        Some(offline_local_assets_router(
            config.local_patch_candidates.clone(),
        ))
    } else {
        None
    };
    let (game_routes, state) = if config.mode.runs_game() {
        let (router, app_state) = game_router_with_config(&config).await?;
        (Some(router), Some(app_state))
    } else {
        (None, None)
    };
    let app = http_router(service_router(game_routes, update_routes));
    let addr = SocketAddr::new(config.bind_ip, config.port);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    Ok(PreparedServer {
        listener,
        app,
        state,
    })
}

/// Phục vụ HTTP cho tới khi nhận tín hiệu `shutdown`, sau đó đóng sạch các pool SQLite
/// và checkpoint WAL để không thất thoát dữ liệu khi thoát game.
async fn serve_prepared(
    prepared: PreparedServer,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    // Peer addresses let the update bandwidth limit tell clients apart.
    axum::serve(
        prepared.listener,
        prepared
            .app
            .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await?;

    if let Some(state) = prepared.state {
        state.reads.close().await;
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&state.db)
            .await;
        state.db.close().await;
    }
    Ok(())
}

fn http_router(router: Router) -> Router {
    router
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(middleware::from_fn(api::system::performance::measure))
        .layer(
            CompressionLayer::new()
                .compress_when(DefaultPredicate::new().and(SizeAbove::new(1024))),
        )
        .layer(TraceLayer::new_for_http())
}

// Game state and middleware are confined to this router. Update downloads never
// initialize a database, chat/battle listeners, or a native worker.
async fn game_router_with_config(config: &ServerConfig) -> anyhow::Result<(Router, AppState)> {
    websocket::validate_config()?;
    clock::set_offset_hours(config.utc_offset_hours);
    tracing::info!(utc_offset_hours = config.utc_offset_hours, now = %clock::now(), "Game clock");
    // Initialize database
    let db = database::init_database_at(&config.db_path).await?;

    // Load game tables (37 JSON files)
    let tables_display = config.tables_path.display().to_string();
    let tables = match GameTables::load(&config.tables_path) {
        Ok(t) => {
            tracing::info!("Loaded game tables from: {}", tables_display);
            t
        }
        Err(e) => {
            tracing::warn!(
                "Failed to load game tables from {}: {}. Using fallback values.",
                tables_display,
                e
            );
            GameTables::empty()
        }
    };

    api::extensions::schema::migrate_technomagic(&db, &tables).await?;
    api::wedding::adopt_rings(&db).await?;
    api::wedding::backfill_rings(&db).await?;
    let reads = database::open_read_pool_at(&config.read_db_path).await?;
    let offline_mode = config.offline_mode;
    tracing::info!(offline_mode, "Game service mode configured");
    // Create application state
    let state = AppState::new(db, tables)
        .with_reads(reads)
        .with_offline_mode(offline_mode)
        .with_battle_worker(config.allow_external_worker)
        .with_host_overrides(config.host_overrides.clone());
    api::community::mail::start_notifications(state.clone());
    api::battle::adopt_worker_dispatches(&state).await?;
    api::battle::cooperative::start_dispatch_preparation(state.clone());
    api::system::cheat::start_admin(state.clone()).await?;
    api::battle::cooperative::recover_orphaned(&state).await?;
    if !offline_mode {
        let chat_bind = std::env::var("CHAT_BIND").unwrap_or_else(|_| "127.0.0.1".into());
        let chat_listener =
            tokio::net::TcpListener::bind((chat_bind.as_str(), state.chat.port)).await?;
        tracing::info!("Message server listening on {}", chat_listener.local_addr()?);
        let chat_state = state.clone();
        tokio::spawn(async move {
            if let Err(error) = api::community::chat::serve(chat_listener, chat_state).await {
                tracing::error!(%error, "Message server stopped");
            }
        });
    } else {
        tracing::info!("Offline mode: TCP chat server disabled");
        // F4.2: offline players meet bots in Arena, guilds and boss rankings.
        api::community::bots::spawn(state.clone());
    }
    // Keep loopback 127.0.0.1 battle worker listener alive even in offline mode
    // so local PvE Dispatch simulation (`BATTLE_WORKER_EXECUTABLE`) keeps working;
    // player-facing Co-op multiplay rooms and `/ws/battle` are gated off instead.
    let battle_bind = if offline_mode {
        "127.0.0.1".into()
    } else {
        std::env::var("BATTLE_BIND").unwrap_or_else(|_| "127.0.0.1".into())
    };
    let battle_port = if config.ephemeral_battle_port {
        0
    } else {
        state.conquest.port
    };
    let battle_listener =
        tokio::net::TcpListener::bind((battle_bind.as_str(), battle_port)).await?;
    tracing::info!(
        offline_mode,
        "Conquest battle server listening on {}",
        battle_listener.local_addr()?
    );
    let battle_state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = api::battle::cooperative::serve(battle_listener, battle_state).await {
            tracing::error!(%error, "Conquest battle server stopped");
        }
    });
    // Optional local native engine on PC/server hosts.
    if config.allow_external_worker {
        if let Some(executable) =
            std::env::var("BATTLE_WORKER_EXECUTABLE")
                .ok()
                .or_else(|| {
                    let cfg: serde_json::Value =
                        serde_json::from_str(&std::fs::read_to_string("conquest-service.json").ok()?)
                            .ok()?;
                    cfg["Executable"].as_str().map(str::to_owned)
                })
        {
            let key = state
                .battle_service_key
                .as_ref()
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("Conquest worker configured without a service key"))?
                .clone();
            let executable = std::fs::canonicalize(&executable).with_context(|| {
                format!(
                    "Cannot resolve configured battle worker executable '{executable}'. Restore the worker or correct BATTLE_WORKER_EXECUTABLE / conquest-service.json. For local startup, run start_server.bat to prepare the generated worker."
                )
            })?;
            let port = state.conquest.port;
            let worker_host = format!("http://127.0.0.1:{}/host.json", config.port);
            for index in 0..crate::api::battle::cooperative::worker_count() {
                let (key, executable, worker_host) =
                    (key.clone(), executable.clone(), worker_host.clone());
                let log = std::env::current_dir()?.join(if index == 0 {
                    "conquest-worker.log".to_owned()
                } else {
                    format!("conquest-worker-{}.log", index + 1)
                });
                tokio::spawn(async move {
                    loop {
                        let mut command = tokio::process::Command::new(&executable);
                        command
                            .current_dir(executable.parent().unwrap())
                            .args(["-batchmode", "-nographics", "-logFile"])
                            .arg(&log)
                            .env("SPRK_CONQUEST_WORKER_KEY", &key)
                            .env("SPRK_CONQUEST_WORKER_HOST", "127.0.0.1")
                            .env("SPRK_CONQUEST_WORKER_PORT", port.to_string())
                            .kill_on_drop(true);
                        command.env("SPRK_HOST_URL", &worker_host);
                        command.env("SPRK_BATTLE_WORKER", (index + 1).to_string());
                        command
                            .env_remove("SPRK_AUTOMATION_PROFILE")
                            .env_remove("SPRK_AUTOMATION_DIR")
                            .env_remove("SPRK_GM_KEY");
                        if let Some(trace) = std::env::var("SPRK_BATTLE_TRACE_FILE")
                            .ok()
                            .filter(|v| index > 0 && !v.is_empty())
                        {
                            command.env("SPRK_BATTLE_TRACE_FILE", format!("{trace}.{}", index + 1));
                        }
                        #[cfg(windows)]
                        command.creation_flags(0x08000000);
                        match command.spawn() {
                            Ok(mut worker) => {
                                tracing::info!(
                                    pid = ?worker.id(),
                                    worker = index + 1,
                                    "Conquest native worker started"
                                );
                                match worker.wait().await {
                                    Ok(status) => tracing::warn!(
                                        %status,
                                        worker = index + 1,
                                        "Conquest native worker exited"
                                    ),
                                    Err(error) => {
                                        tracing::warn!(%error, "Conquest worker wait failed")
                                    }
                                }
                            }
                            Err(error) => {
                                tracing::error!(%error, "Conquest native worker could not start")
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                });
            }
        }
    }

    let app = game_routes(state.clone());
    let router = app.merge(
        Router::new()
            .route(
                "/health/battle",
                get(|axum::extract::State(s): axum::extract::State<AppState>| async move {
                    s.conquest.readiness().await
                }),
            )
            .with_state(state.clone()),
    );
    Ok((router, state))
}

/// Every game route with its middleware, without listeners or background tasks.
pub(crate) fn game_routes(state: AppState) -> Router {
    Router::new()
        .route("/client/storage_status", post(api::system::storage::report))
        .route("/ws/chat", get(websocket::chat))
        .route("/ws/battle", get(websocket::battle))
        .merge(api::services::routes(&state.tables.services))
        .merge(api::extensions::routes())
        .merge(api::live::routes(&state.tables.live))
        .merge(api::battle::routes(&state.tables.battle))
        .merge(api::community::routes(&state.tables.arena_guild))
        // Initial host query (client fetches this first to get server info).
        .route("/host.json", get(api::system::query::get_host_info_with_state))
        .route(
            "/sprk/live/{version}/{hostfile}",
            get(api::system::query::get_host_info_with_state),
        )
        // Auth endpoints (Masang login server API)
        .route("/api/auth/login/guest", post(api::account::auth::guest_login))
        .route("/api/auth/register", post(api::account::auth::register))
        .route("/api/auth/login", post(api::account::auth::password_login))
        .route("/api/auth/change-password", post(api::account::auth::change_password))
        .route("/api/auth/delete-account", post(api::account::auth::delete_account))
        .route("/api/auth/token/verify", post(api::account::auth::verify_token))
        .route("/api/auth/refresh-token", post(api::account::auth::refresh_token))
        // User authentication endpoints
        .route("/user/login", post(api::account::user::login))
        .route("/user/logout", post(api::account::user::logout))
        .route("/promotion/use_coupon", post(api::account::coupon::use_coupon))
        .route("/user/get_certificate", post(api::account::user::get_certificate))
        // Ping endpoints
        .route("/ping", post(api::system::ping::ping))
        .route("/ping/idle", post(api::system::ping::ping_idle))
        // Server query
        .route("/query/session", post(api::system::query::query_session))
        .route("/query/nick", post(api::account::nickname::query))
        .route("/user/change_nick", post(api::account::nickname::change))
        .route("/user/query_nick", post(api::account::nickname::query))
        // SPRK custom profile pictures
        .route("/sprk/assistant/get", post(api::assistant::get))
        .route("/sprk/assistant/save", post(api::assistant::save))
        .route("/sprk/assistant/run", post(api::assistant::run))
        .route("/sprk/honor/top", post(api::services::records::top))
        .route("/sprk/home/get", post(api::home::get))
        .route("/sprk/home/save", post(api::home::save))
        .route("/sprk/home/greet", post(api::home::greet))
        .route("/sprk/home/talk", post(api::home::talk))
        .route("/sprk/home/gift", post(api::home::gift))
        .route("/sprk/wedding/get", post(api::wedding::get))
        .route("/sprk/wedding/propose", post(api::wedding::propose))
        .route("/sprk/wedding/marry", post(api::wedding::marry))
        .route("/sprk/wedding/ring_info", post(api::wedding::ring_info))
        .route("/sprk/wedding/ring_level_up", post(api::wedding::ring_level_up))
        .route("/sprk/solo/info", post(api::community::solo::info))
        .route("/sprk/solo/match", post(api::community::solo::start))
        .route("/sprk/solo/result", post(api::community::solo::result))
        .route("/sprk/solo/ranking", post(api::community::solo::ranking))
        .route("/sprk/profile_image/get", post(api::account::profile_image::get))
        .route("/sprk/profile_image/list", post(api::account::profile_image::list))
        .route("/sprk/profile_image/set", post(api::account::profile_image::set))
        .route("/sprk/profile_image/remove", post(api::account::profile_image::remove))
        .route("/sprk/name_tag/get", post(api::account::name_tag::get))
        .route("/user/ping", post(api::account::client::ping))
        .route("/user/set_push_notification", post(api::account::client::set_push_notification))
        .route("/push_reward/get_push_reward", post(api::account::client::get_push_reward))
        .route("/user/init_device_id", post(api::account::client::acknowledge_device))
        .route("/user/register_device_token", post(api::account::client::acknowledge_device))
        // First lobby entry
        .route("/first/lobby", post(api::account::lobby::first_lobby))
        .route("/user/first_lobby", post(api::account::lobby::first_lobby))
        // Enter lobby
        .route("/enter/lobby", post(api::account::lobby::enter_lobby_http))
        .route("/lobby/enter_lobby", post(api::account::lobby::enter_lobby_http))
        // Hero management
        .route("/hero/buy", post(api::heroes::buy_hero))
        .route("/hero/bookmark", post(api::heroes::bookmark_hero))
        .route("/avatar/change", post(api::heroes::change_avatar_hero))
        // Hero Inn
        .route("/hero/buy_costume", post(api::heroes::buy_costume))
        .route("/hero/set_costume", post(api::heroes::set_costume))
        .route("/hero/unset_costume", post(api::heroes::unset_costume))
        .route("/hero/bookmark_hero", post(api::heroes::bookmark_hero))
        .route("/hero/set_hide_hero_unique_weapon", post(api::heroes::set_hide_hero_unique_weapon))
        .route("/hero/save_costume_storage_slot", post(api::heroes::save_costume_storage_slot))
        .route("/hero/set_costume_storage_slot", post(api::heroes::set_costume_storage_slot))
        .route("/hero/learn_hero_skill", post(api::heroes::learn_hero_skill))
        .route("/hero/upgrade_hero_skill", post(api::heroes::upgrade_hero_skill))
        .route("/hero/extend_hero_skill", post(api::heroes::extend_hero_skill))
        .route("/hero/purify_hero", post(api::heroes::purify_hero))
        .route("/hero/max_purify_hero", post(api::heroes::max_purify_hero))
        .route("/hero/upgrade_hero_star", post(api::heroes::upgrade_hero_star))
        .route("/hero/transcend_hero", post(api::heroes::transcend_hero))
        .route("/hero/learn_hero_transcend_skill", post(api::heroes::learn_hero_transcend_skill))
        .route("/hero/reset_hero_transcend_skill", post(api::heroes::reset_hero_transcend_skill))
        .route("/hero/buy_hero_transcend_skill_page", post(api::heroes::buy_hero_transcend_skill_page))
        .route("/hero/apply_hero_transcend_skill_page", post(api::heroes::apply_hero_transcend_skill_page))
        .route("/hero/learn_hero_transcend_skill_page", post(api::heroes::learn_hero_transcend_skill_page))
        .route("/hero/reset_hero_transcend_skill_page", post(api::heroes::reset_hero_transcend_skill_page))
        .route("/hero/hero_limit_break_level_up", post(api::heroes::hero_limit_break_level_up))
        .route("/hero/hero_limit_break_exp_up", post(api::heroes::hero_limit_break_exp_up))
        .route("/hero/set_skill_rules", post(api::heroes::set_skill_rules))
        .route("/hero_storage_slot/buy_hero_storage_slot", post(api::heroes::buy_hero_storage_slot))
        .route("/hero_storage_slot/add_hero_storage_slot", post(api::heroes::add_hero_storage_slot))
        .route("/hero_storage_slot/set_hero_storage_slot", post(api::heroes::set_hero_storage_slot))
        .route("/hero_storage_slot/remove_hero_storage_slot", post(api::heroes::remove_hero_storage_slot))
        .route("/hero_storage_slot/change_hero_storage_slot_name", post(api::heroes::change_hero_storage_slot_name))
        .route("/shop/buy_hero", post(api::heroes::buy_hero))
        .route("/user/change_avatar_hero", post(api::heroes::change_avatar_hero))
        .route("/trial_dungeon/get_awake_material_challenge", post(api::heroes::get_awake_material_challenge))
        .route("/hero/request_new_friendly_hero", post(api::heroes::inn::request_new_friendly_hero))
        .route("/hero/do_hero_friendly", post(api::heroes::inn::do_hero_friendly))
        .route("/hero/change_recruit_hero", post(api::heroes::inn::change_recruit_hero))
        .route("/hero/recruit_hero", post(api::heroes::inn::recruit_hero))
        .route("/hero/hero_inn_reset_time", post(api::heroes::inn::hero_inn_reset_time))
        .route("/hero/give_reward_max_closeness_hero", post(api::heroes::inn::give_reward_max_closeness_hero))
        // Hero Inn Roulette
        .route("/hero/request_hero_inn_roulette", post(api::heroes::inn::request_hero_inn_roulette))
        .route("/hero/give_reward_hero_inn_roulette", post(api::heroes::inn::give_reward_hero_inn_roulette))
        // Equipment
        .route("/equip/set_equip", post(api::inventory::equip::set_equip))
        .route("/equip/set_equip_swap", post(api::inventory::equip::set_equip))
        .route("/equip/unset_equip", post(api::inventory::equip::unset_equip))
        // Shop
        .route("/shop/get_shop_list", post(api::inventory::shop::get_shop_list))
        .route("/shop/request_shop_list", post(api::inventory::shop::request_shop_list))
        .route("/shop/get_all_shop_item_purchase_count", post(api::inventory::shop::get_all_shop_item_purchase_count))
        .route("/shop/check_payshop_product", post(api::inventory::shop::unavailable_product))
        .route("/shop/list", post(api::inventory::shop::get_shop_list))
        .route("/shop/buy", post(api::inventory::shop::buy_shop_item))
        .route("/shop/buy_shop_item", post(api::inventory::shop::buy_shop_item))
        // Item
        .route("/item/break_rune", post(api::inventory::item::break_rune))
        .route("/item/use_equip_option_select_item", post(api::inventory::item::use_equip_option_select_item))
        .route("/item/use_booster_item", post(api::inventory::item::use_booster_item))
        .route("/item/use_potion_item", post(api::inventory::item::use_potion_item))
        .route("/item/use_package_item", post(api::inventory::item::use_package_item))
        .route("/item/use_package_select_item", post(api::inventory::item::use_package_select_item))
        .route("/item/use_weapon_unique_select_item", post(api::inventory::item::use_weapon_unique_select_item))
        .route("/item/use_hero_select_item", post(api::inventory::item::use_hero_select_item))
        .route("/item/break_item", post(api::inventory::item::break_item))
        .route("/item/set_lock_rune_item", post(api::inventory::item::set_lock_rune_item))
        .route("/item/craft_item", post(api::inventory::craft::craft_item))
        .route("/item/add_craft_slot", post(api::inventory::craft::add_craft_slot))
        .route("/item/cancel_craft_item", post(api::inventory::craft::cancel_craft_item))
        .route("/item/instant_craft_item", post(api::inventory::craft::instant_craft_item))
        .route("/item/take_craft_item", post(api::inventory::craft::take_craft_item))
        .route("/equip/sell_equip", post(api::inventory::item::sell_equip))
        .route("/equip/set_lock_equip_item", post(api::inventory::item::set_lock_equip_item))
        .route("/equip/extend_equip", post(api::inventory::item::extend_equip))
        .route("/equip/extend_chest", post(api::inventory::item::extend_chest))
        .route("/equip/set_chest", post(api::inventory::item::set_chest))
        .route("/equip/unset_chest", post(api::inventory::item::unset_chest))
        .route("/shop/sell_item", post(api::inventory::item::sell_item))
        .route("/inventory/get_inventory", post(api::inventory::item::get_inventory))
        .route("/item/use_flask_item", post(api::extensions::handle))
        .route("/item/cancel_flask_item", post(api::extensions::handle))
        .route("/item/use_recipe_item", post(api::extensions::handle))
        .route("/item/use_costume_select_item", post(api::heroes::use_costume_select_item))
        .route("/item/use_accessory_select_item", post(api::extensions::handle))
        .route("/item/use_pet_select_item", post(api::extensions::handle))
        .route("/item/use_multiple_hero_select_item", post(api::heroes::use_multiple_hero_select_item))
        .route("/item/use_hero_growth_item", post(api::heroes::use_hero_growth_item))
        .route("/item/use_nick_change_item", post(api::extensions::handle))
        .route("/item/use_guild_name_change_item", post(api::extensions::handle))
        .route("/item/awaken_transition", post(api::extensions::handle))
        .route("/item/soul_weapon_transition_ticket", post(api::extensions::handle))
        .route("/item/soul_weapon_ability_ticket", post(api::extensions::handle))
        // Mail
        .route("/mail/check_new_mail", post(api::community::mail::check_new_mail))
        .route("/mail/get_mail_list", post(api::community::mail::get_mail_list))
        .route("/mail/get_mail_list_by_page", post(api::community::mail::get_mail_list_by_page))
        .route("/mail/get_global_mail_list", post(api::community::mail::get_global_mail_list))
        .route("/mail/receive_mail", post(api::community::mail::receive_mail))
        .route("/mail/receive_all_mail", post(api::community::mail::receive_all_mail))
        .route("/mail/list", post(api::community::mail::get_mail_list))
        .route("/mail/receive", post(api::community::mail::receive_mail))
        .route("/mail/receive/all", post(api::community::mail::receive_all_mail))
        // Friend
        .route("/user/inspect_user", post(api::community::friend::inspect_user))
        .route("/friend/search_friend", post(api::community::friend::search_friend))
        .route("/friend/request_friend", post(api::community::friend::request_friend))
        .route("/friend/reject_friend", post(api::community::friend::reject_friend))
        .route("/friend/send_friendship_point", post(api::community::friend::send_friendship_point))
        .route("/friend/recv_friendship_point", post(api::community::friend::recv_friendship_point))
        .route("/friend/send_recv_friendship_point", post(api::community::friend::send_recv_friendship_point))
        .route("/friend/list", post(api::community::friend::get_friend_list))
        .route("/friend/accept", post(api::community::friend::accept_friend))
        .route("/friend/remove", post(api::community::friend::remove_friend))
        // Chat
        .route("/chat/info", post(api::community::chat::get_chat_info))
        .route("/chat/world", post(api::community::chat::send_world_chat))
        .route("/chat/whisper", post(api::community::chat::send_whisper))
        .route("/chat/guild", post(api::community::chat::send_guild_chat))
        .route("/chat/recent", post(api::community::chat::get_recent_chats))
        // Campaign
        .route("/campaign/info", post(api::battle::campaign_handlers::get_campaign_info))
        .route("/campaign/start", post(api::battle::campaign_handlers::start_campaign_battle))
        .route("/campaign/begin_campaign", post(api::battle::campaign_handlers::begin_campaign))
        .route("/campaign/submit", post(api::battle::campaign_handlers::submit_campaign_battle))
        .route("/campaign/end_campaign", post(api::battle::campaign_handlers::end_campaign))
        .route("/campaign/visit_dungeon", post(api::battle::campaign_handlers::visit_dungeon))
        .route("/campaign/complete_scenario_dungeon", post(api::battle::campaign_handlers::complete_scenario_dungeon))
        // Guild
        .route("/guild/info", post(api::community::handle))
        .route("/guild/create", post(api::community::handle))
        .route("/guild/join", post(api::community::handle))
        .route("/guild/leave", post(api::community::handle))
        .route("/guild/search", post(api::community::handle))
        .route("/attendance/get_attendance_reward", post(api::progression::get_attendance_reward))
        .route("/attendance/get_all_conditional_attendance_reward", post(api::progression::get_all_conditional_attendance_reward))
        .route("/logindaily/get_logindaily_reward", post(api::progression::get_logindaily_reward))
        .route("/achievement/get_achievements", post(api::progression::get_achievements))
        .route("/achievement/check_achievements", post(api::progression::check_achievements))
        .route("/achievement/reward_achievement", post(api::progression::reward_achievement))
        .route("/quest/complete_sub_quest", post(api::progression::complete_sub_quest))
        .route("/monthly_hero/complete_monthly_hero", post(api::progression::complete_monthly_hero))
        .route("/quest/progress_client_main_quest", post(api::progression::progress_client_main_quest))
        .route("/clear_mission/get_clear_mission_reward", post(api::progression::get_clear_mission_reward))
        .route("/mission/sync_seen_categories", post(api::progression::mission_history_sync::sync))
        .route("/sprk/event_ticket", post(api::battle::event_ticket))
        .route("/newbie_mission/get_newbie_mission_reward", post(api::progression::get_newbie_mission_reward))
        .route("/campaign/reward_clear_chapter", post(api::progression::reward_clear_chapter))
        .route("/world_map/receive_completed_reward", post(api::progression::receive_completed_reward))
        // Attendance/Daily rewards
        .route("/attendance/info", post(api::progression::attendance_info))
        .route("/attendance/receive", post(api::progression::get_attendance_reward))
        // Achievements
        .route("/achievement/list", post(api::progression::get_achievements))
        .route("/achievement/receive", post(api::progression::reward_achievement))
        .route("/achievement/update", post(api::progression::check_achievements))
        // Stamina
        .route("/stamina/info", post(api::account::stamina::get_stamina_info))
        .route("/stamina/buy", post(api::account::stamina::buy_stamina))
        .route("/stamina/use", post(api::account::stamina::use_stamina))
        .route("/stamina/restore", post(api::account::stamina::restore_stamina))
        // Tutorial
        .route("/tutorial/begin_tutorial", post(api::tutorial::begin_tutorial))
        .route("/tutorial/complete_tutorial", post(api::tutorial::complete_tutorial))
        .route("/tutorial/progress", post(api::tutorial::get_tutorial_progress))
        .route("/tutorial/skip", post(api::tutorial::skip_tutorial))
        .route("/tutorial/skip_opening", post(api::tutorial::skip_opening_tutorial))
        .route("/tutorial/reward", post(api::tutorial::get_tutorial_reward))
        // Never expose admin commands on the game listener (including its fallback).
        .merge(api::system::cheat::public_routes())
        // CDN endpoints for patch/asset downloads
        .route("/cdn/LastBuildVersion.txt", get(api::system::cdn::get_last_build_version))
        .route("/cdn/{version}/patch.json", get(api::system::cdn::get_patch_json))
        // Catch-all for unimplemented endpoints
        .fallback(api::system::fallback::handle_fallback)
        // Middleware
        .layer(middleware::from_fn_with_state(state.clone(), api::progression::notifications::notify))
        .layer(middleware::from_fn_with_state(state.clone(), api::inventory::hero_level::notify))
        .layer(middleware::from_fn_with_state(state.clone(), api::system::middleware::decrypt_request))
        // Outermost: the progression/equipment notifiers above write too.
        .layer(middleware::from_fn_with_state(state.clone(), api::system::middleware::acting_account))
        .with_state(state.clone())
}

pub(crate) fn service_router(game: Option<Router>, updates: Option<Router>) -> Router {
    let mut app = Router::new().route("/health", get(health_check));
    if let Some(game) = game {
        app = app.merge(game);
    }
    // An explicit fallback prevents the game's compatibility fallback from
    // answering unavailable update URLs with a successful game response.
    app.nest(
        "/updates",
        updates.unwrap_or_else(|| Router::new().fallback(|| async { StatusCode::NOT_FOUND })),
    )
}

/// Router phục vụ chỉ mục & asset từ thư mục `Documents/Patch/StandaloneWindows` có sẵn
/// trên máy khi chạy offline trên Android (`http://127.0.0.1:8080/updates/assets/...`).
/// Tuyệt đối không bao giờ trả `{"Archives":[]}` rỗng để tránh làm hỏng `PatchInfo/` (bài học F3).
fn offline_local_assets_router(candidates: Vec<PathBuf>) -> Router {
    let shared = Arc::new(candidates);
    Router::new()
        .route(
            "/assets/{platform}/LastBuildVersion.txt",
            get(offline_last_build_version),
        )
        .route(
            "/assets/{platform}/{version}/{*archive}",
            get(offline_asset_archive),
        )
        .fallback(|| async { StatusCode::NOT_FOUND })
        .with_state(shared)
}

fn valid_offline_platform(platform: &str) -> bool {
    matches!(platform, "Android" | "StandaloneWindows" | "iOS")
}

fn valid_offline_archive_path(value: &str) -> bool {
    !value.is_empty()
        && value.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.starts_with('.')
                && !part.ends_with(['.', ' '])
                && !part.chars().any(|c| {
                    c.is_control()
                        || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
                })
        })
}

async fn offline_last_build_version(
    State(candidates): State<Arc<Vec<PathBuf>>>,
    AxumPath(platform): AxumPath<String>,
) -> Result<Response, StatusCode> {
    if !valid_offline_platform(&platform) {
        return Err(StatusCode::NOT_FOUND);
    }
    for root in candidates.iter() {
        let ver_file = root.join("PatchInfo").join("LastBuildVersion.txt");
        if let Ok(raw) = tokio::fs::read_to_string(&ver_file).await {
            let trimmed = raw.trim().to_owned();
            if !trimmed.is_empty() {
                let mut resp = axum::response::IntoResponse::into_response(trimmed);
                resp.headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                return Ok(resp);
            }
        }
    }
    Err(StatusCode::NOT_FOUND)
}

async fn offline_asset_archive(
    State(candidates): State<Arc<Vec<PathBuf>>>,
    AxumPath((platform, version, archive)): AxumPath<(String, String, String)>,
    request: Request,
) -> Result<Response, StatusCode> {
    if !valid_offline_platform(&platform)
        || version.is_empty()
        || !version.bytes().all(|b| b.is_ascii_digit())
        || !valid_offline_archive_path(&archive)
    {
        return Err(StatusCode::NOT_FOUND);
    }
    for root in candidates.iter() {
        let Ok(canon_root) = tokio::fs::canonicalize(root).await else {
            continue;
        };
        let target = if archive == "patch.json" {
            let p1 = canon_root.join("PatchInfo").join("patch.json");
            if tokio::fs::metadata(&p1).await.is_ok_and(|m| m.is_file()) {
                p1
            } else {
                canon_root.join("patch.json")
            }
        } else {
            canon_root.join(&archive)
        };
        let Ok(canon_target) = tokio::fs::canonicalize(&target).await else {
            continue;
        };
        if !canon_target.starts_with(&canon_root) {
            return Err(StatusCode::NOT_FOUND);
        }
        if !tokio::fs::metadata(&canon_target)
            .await
            .is_ok_and(|m| m.is_file())
        {
            continue;
        }
        let resp = ServeFile::new(canon_target)
            .try_call(request)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .map(axum::body::Body::new);
        return Ok(resp);
    }
    Err(StatusCode::NOT_FOUND)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

async fn health_check() -> &'static str {
    "sprk Private Server is running!"
}

// ============================================================================
// GIAO DIỆN FFI C-ABI CHO ANDROID (`libkr_server.so`)
// ----------------------------------------------------------------------------
// - Không dùng Android Foreground Service (tránh quyền Service trên HyperOS /
//   Android 14/15).
// - `start_server` tạo một luồng nền OS (`kr-server-tokio`) ngay bên trong tiến
//   trình game Unity, khởi tạo Tokio runtime đa luồng trên luồng đó, dùng chung
//   logic `prepare_server` + `serve_prepared` của `main()` (nạp 37 bảng JSON,
//   mở SQLite WAL, bật `SPRK_OFFLINE_MODE`, lắng nghe `127.0.0.1:8080`).
// - `stop_server` gửi tín hiệu dừng HTTP server, đóng các pool SQLite + dồn dữ
//   liệu WAL (`PRAGMA wal_checkpoint(TRUNCATE)`), tắt Tokio runtime (hủy toàn
//   bộ task nền & đóng socket) và `join()` luồng nền trước khi trả về.
// ============================================================================

struct EmbeddedServerHandle {
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Pool ghi SQLite + Tokio runtime handle để `backup_database` chạy `VACUUM INTO`
    /// trên chính kết nối ghi của server (không mở SQLite song song từ phía Unity).
    db: Option<database::DbPool>,
    runtime: Option<tokio::runtime::Handle>,
}

/// Kết quả khởi tạo gửi từ luồng `kr-server-tokio` về `start_server`.
type EmbeddedReady = Result<(SocketAddr, Option<database::DbPool>, tokio::runtime::Handle), String>;

static EMBEDDED_SERVER: Mutex<Option<EmbeddedServerHandle>> = Mutex::new(None);

fn parse_c_str<'a>(ptr: *const c_char) -> Result<&'a str, c_int> {
    if ptr.is_null() {
        return Err(-1);
    }
    // SAFETY: Caller passes a valid NUL-terminated C string pointer across FFI.
    let cstr = unsafe { CStr::from_ptr(ptr) };
    let text = cstr.to_str().map_err(|_| -1)?.trim();
    if text.is_empty() {
        return Err(-1);
    }
    Ok(text)
}

/// Hàm FFI C-ABI cho Android: khởi động server Rust nội bộ trên luồng nền `kr-server-tokio`,
/// lắng nghe tại `127.0.0.1:8080` (hoặc cổng trong `server-offline.json`).
///
/// Tham số:
/// - `db_path`: đường dẫn file SQLite `.db` dạng chuỗi C UTF-8 kết thúc bằng `\0`.
/// - `config_dir`: đường dẫn thư mục chứa cấu hình offline (`server-offline.json`) và/hoặc `tables/` (37 file JSON).
///
/// Mã trả về (`c_int`):
/// - `0`: khởi động thành công (hoặc server đã đang chạy).
/// - `-1`: tham số `NULL`, rỗng hoặc không phải UTF-8 hợp lệ.
/// - `-2`: lỗi đọc/phân tích cấu hình từ `config_dir`.
/// - `-3`: không khởi tạo được luồng nền hoặc Tokio runtime.
/// - `-4`: lỗi mở/migrate SQLite, nạp bảng hoặc bind cổng TCP.
/// - `-99`: bắt được panic an toàn tại biên FFI (không để unwind sang Unity/IL2CPP).
#[no_mangle]
pub extern "C" fn start_server(db_path: *const c_char, config_dir: *const c_char) -> c_int {
    match std::panic::catch_unwind(|| start_server_inner(db_path, config_dir)) {
        Ok(code) => code,
        Err(_) => -99,
    }
}

fn start_server_inner(db_path: *const c_char, config_dir: *const c_char) -> c_int {
    init_tracing_with(EMBEDDED_LOG_FILTER);

    let db_path = match parse_c_str(db_path) {
        Ok(s) => s.to_owned(),
        Err(code) => return code,
    };
    let config_dir = match parse_c_str(config_dir) {
        Ok(s) => s.to_owned(),
        Err(code) => return code,
    };

    let mut guard = match EMBEDDED_SERVER.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    if guard.is_some() {
        tracing::info!("start_server FFI: embedded server is already running");
        return 0;
    }

    let config = match ServerConfig::from_ffi(&db_path, &config_dir) {
        Ok(cfg) => cfg,
        Err(error) => {
            tracing::error!(%error, "start_server FFI: failed to build config");
            return -2;
        }
    };

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let (ready_tx, ready_rx) = mpsc::sync_channel::<EmbeddedReady>(1);

    // Luồng nền OS nội bộ trong tiến trình game: toàn bộ Tokio runtime và các task
    // bất đồng bộ của server đều chạy gói gọn bên trong luồng này.
    let thread = match std::thread::Builder::new()
        .name("kr-server-tokio".to_owned())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("kr-tokio-worker")
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(error) => {
                    let _ = ready_tx.send(Err(format!("Tokio runtime build failed: {error}")));
                    return;
                }
            };

            runtime.block_on(async move {
                match prepare_server(config).await {
                    Ok(prepared) => {
                        let bound_addr = match prepared.listener.local_addr() {
                            Ok(addr) => addr,
                            Err(error) => {
                                let _ = ready_tx.send(Err(format!("local_addr failed: {error}")));
                                return;
                            }
                        };
                        tracing::info!(%bound_addr, "Embedded Android server listening");
                        let db = prepared.state.as_ref().map(|state| state.db.clone());
                        let _ = ready_tx.send(Ok((bound_addr, db, tokio::runtime::Handle::current())));
                        let shutdown = async move {
                            let _ = shutdown_rx.await;
                        };
                        if let Err(error) = serve_prepared(prepared, shutdown).await {
                            tracing::error!(%error, "Embedded Android server exited with error");
                        }
                    }
                    Err(error) => {
                        tracing::error!(%error, "start_server FFI: startup failed");
                        let _ = ready_tx.send(Err(error.to_string()));
                    }
                }
            });

            // Hủy toàn bộ task nền còn lại (`mail-notifications`, `dispatch-preparation`,
            // `conquest` listener/cleanup) trong tối đa 2 giây để giải phóng hết socket & tài nguyên.
            runtime.shutdown_timeout(Duration::from_secs(2));
            tracing::info!("Embedded Android server Tokio runtime shut down cleanly");
        }) {
        Ok(handle) => handle,
        Err(error) => {
            tracing::error!(%error, "start_server FFI: could not spawn background thread");
            return -3;
        }
    };

    match ready_rx.recv() {
        Ok(Ok((_addr, db, runtime))) => {
            *guard = Some(EmbeddedServerHandle {
                shutdown_tx: Some(shutdown_tx),
                thread: Some(thread),
                db,
                runtime: Some(runtime),
            });
            0
        }
        Ok(Err(message)) => {
            tracing::error!(%message, "start_server FFI: server failed during initialization");
            let _ = thread.join();
            if message.contains("Tokio runtime") {
                -3
            } else {
                -4
            }
        }
        Err(_) => {
            let _ = thread.join();
            -4
        }
    }
}

/// Hàm FFI C-ABI cho Android: dừng sạch server nội bộ và Tokio runtime khi game thoát.
///
/// Những gì `stop_server` dọn dẹp:
/// 1. Bắn tín hiệu qua `shutdown_tx` để `axum::serve` ngừng nhận kết nối mới và kết thúc vòng lặp HTTP.
/// 2. Bên trong `serve_prepared`: đóng pool đọc SQLite (`reads`), chạy `PRAGMA wal_checkpoint(TRUNCATE)`
///    để ghi toàn bộ WAL xuống file `.db` chính, rồi đóng pool ghi (`db`).
/// 3. Gọi `runtime.shutdown_timeout(2s)` để hủy tất cả task nền (`mail-notifications`,
///    `dispatch-preparation`, `conquest` listener/cleanup) và đóng các cổng nội bộ.
/// 4. `join()` luồng nền `kr-server-tokio`, giải phóng `EMBEDDED_SERVER` để có thể khởi động lại nếu cần.
///
/// Mã trả về (`c_int`):
/// - `0`: dừng thành công (hoặc server hiện không chạy).
/// - `-1`: lỗi khóa trạng thái hoặc luồng nền bị panic.
/// - `-99`: bắt được panic an toàn tại biên FFI.
#[no_mangle]
pub extern "C" fn stop_server() -> c_int {
    match std::panic::catch_unwind(stop_server_inner) {
        Ok(code) => code,
        Err(_) => -99,
    }
}

fn stop_server_inner() -> c_int {
    let handle = {
        let mut guard = match EMBEDDED_SERVER.lock() {
            Ok(g) => g,
            Err(_) => return -1,
        };
        guard.take()
    };

    let Some(mut handle) = handle else {
        return 0;
    };

    if let Some(tx) = handle.shutdown_tx.take() {
        let _ = tx.send(());
    }
    if let Some(thread) = handle.thread.take() {
        if thread.join().is_err() {
            return -1;
        }
    }
    0
}

/// Hàm FFI C-ABI cho Android: sao lưu nhất quán DB đang chạy ra `dest_path` bằng
/// `VACUUM INTO` trên pool ghi của server, rồi `PRAGMA quick_check` bản sao.
///
/// Không mở SQLite song song từ phía Unity (hai thư viện SQLite trong cùng tiến trình
/// giữ khóa POSIX trên một file có thể làm hỏng DB). Không đổi schema, không migration.
///
/// Mã trả về (`c_int`):
/// - `0`: đã ghi bản sao lưu hợp lệ tại `dest_path`.
/// - `-1`: tham số `NULL`, rỗng hoặc không phải UTF-8.
/// - `-5`: server nội bộ không chạy (không có pool ghi).
/// - `-6`: `dest_path` đã tồn tại (không bao giờ ghi đè).
/// - `-7`: `VACUUM INTO` thất bại (ví dụ hết dung lượng); bản dở đã bị xóa.
/// - `-8`: bản sao không qua `quick_check`; đã bị xóa.
/// - `-99`: bắt được panic tại biên FFI.
#[no_mangle]
pub extern "C" fn backup_database(dest_path: *const c_char) -> c_int {
    match std::panic::catch_unwind(|| backup_database_inner(dest_path)) {
        Ok(code) => code,
        Err(_) => -99,
    }
}

fn backup_database_inner(dest_path: *const c_char) -> c_int {
    let dest = match parse_c_str(dest_path) {
        Ok(s) => PathBuf::from(s),
        Err(code) => return code,
    };
    let (db, runtime) = {
        let guard = match EMBEDDED_SERVER.lock() {
            Ok(g) => g,
            Err(_) => return -5,
        };
        match guard.as_ref() {
            Some(EmbeddedServerHandle { db: Some(db), runtime: Some(rt), .. }) => (db.clone(), rt.clone()),
            _ => return -5,
        }
    };
    let code = runtime.block_on(backup_pool_to(&db, &dest));
    if code == 0 {
        tracing::info!(dest = %dest.display(), "backup_database FFI: backup written");
    } else {
        tracing::error!(code, dest = %dest.display(), "backup_database FFI: backup failed");
    }
    code
}

/// `VACUUM INTO` từ pool ghi ra `dest` rồi kiểm tra `quick_check`; lỗi thì xóa file dở.
async fn backup_pool_to(db: &database::DbPool, dest: &Path) -> c_int {
    if dest.exists() {
        return -6;
    }
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }
    let Some(dest_str) = dest.to_str() else {
        return -1;
    };
    if let Err(error) = sqlx::query("VACUUM INTO ?").bind(dest_str).execute(db).await {
        tracing::error!(%error, "VACUUM INTO failed");
        remove_backup_leftovers(dest);
        return -7;
    }
    let checked = async {
        use sqlx::Connection;
        let opts = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(dest)
            .read_only(true);
        let mut conn = sqlx::SqliteConnection::connect_with(&opts).await?;
        let result: String = sqlx::query_scalar("PRAGMA quick_check").fetch_one(&mut conn).await?;
        let _ = conn.close().await;
        Ok::<bool, sqlx::Error>(result == "ok")
    }
    .await;
    match checked {
        Ok(true) => 0,
        other => {
            tracing::error!(?other, "backup quick_check failed");
            remove_backup_leftovers(dest);
            -8
        }
    }
}

fn remove_backup_leftovers(dest: &Path) {
    let _ = std::fs::remove_file(dest);
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut side = dest.as_os_str().to_owned();
        side.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(side));
    }
}

#[cfg(test)]
mod log_filter_tests {
    use super::*;

    #[test]
    fn embedded_server_logs_only_warnings_unless_rust_log_says_otherwise() {
        assert_eq!(EMBEDDED_LOG_FILTER, "warn");
        assert_eq!(log_filter(None, EMBEDDED_LOG_FILTER), "warn");
        assert_eq!(log_filter(Some("  ".into()), EMBEDDED_LOG_FILTER), "warn");
        assert_eq!(log_filter(Some("debug".into()), EMBEDDED_LOG_FILTER), "debug");
        // The PC/hosted server keeps its request log.
        assert_eq!(log_filter(None, DEFAULT_LOG_FILTER), "info,tower_http=debug");
    }

    #[test]
    fn ffi_start_server_uses_the_embedded_filter() {
        // start_server_inner must not fall back to the hosted default.
        let source = include_str!("lib.rs").replace("\r\n", "\n");
        let body = &source[source.find("fn start_server_inner(").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        assert!(body.contains("init_tracing_with(EMBEDDED_LOG_FILTER)"), "{body}");
        assert!(!body.contains("init_tracing();"), "{body}");
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;

    #[tokio::test]
    async fn backup_pool_to_writes_consistent_copy_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!("sprk-backup-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("kingsraid.db");
        let pool = crate::sqlite::connect(src.to_str().unwrap()).await.unwrap();
        sqlx::query("CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT)").execute(&pool).await.unwrap();
        // Rows stay in the WAL (no checkpoint): the backup must still contain them.
        for i in 0..50 {
            sqlx::query("INSERT INTO t(v) VALUES (?)").bind(format!("row{i}")).execute(&pool).await.unwrap();
        }

        let dest = root.join("sprk-backups").join("kr-manual-test.db");
        assert_eq!(backup_pool_to(&pool, &dest).await, 0);
        assert!(dest.is_file());

        let copy = crate::sqlite::connect(dest.to_str().unwrap()).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM t").fetch_one(&copy).await.unwrap();
        assert_eq!(n, 50);
        copy.close().await;

        // Never overwrites an existing backup.
        assert_eq!(backup_pool_to(&pool, &dest).await, -6);

        // Source DB unchanged and still writable after the backup.
        sqlx::query("INSERT INTO t(v) VALUES ('after')").execute(&pool).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM t").fetch_one(&pool).await.unwrap();
        assert_eq!(n, 51);
        pool.close().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_database_ffi_rejects_null_and_stopped_server() {
        assert_eq!(backup_database(std::ptr::null()), -1);
    }
}

#[cfg(test)]
mod ffi_tests {
    use super::*;
    use std::ffi::CString;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    fn http_get(port: u16, path: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect embedded server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        buf
    }

    #[test]
    fn ffi_start_and_stop_server_lifecycle_serves_offline_host_and_local_patch() {
        assert_eq!(start_server(std::ptr::null(), std::ptr::null()), -1);

        let root = std::env::temp_dir().join(format!("sprk-ffi-test-{}", uuid::Uuid::new_v4()));
        let cfg_dir = root.join("config");
        let patch_dir = root.join("Documents/Patch/StandaloneWindows");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::create_dir_all(patch_dir.join("PatchInfo")).unwrap();
        std::fs::write(patch_dir.join("PatchInfo/LastBuildVersion.txt"), "2").unwrap();
        std::fs::write(
            patch_dir.join("PatchInfo/patch.json"),
            r#"{"Archives":[{"Name":"Assetbundle/BundlePack.bin"}]}"#,
        )
        .unwrap();

        let reservation = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reservation.local_addr().unwrap().port();
        drop(reservation);

        let offline_json = serde_json::json!({
            "bind_host": "127.0.0.1",
            "port": port,
            "server_host": format!("127.0.0.1:{port}"),
            "server_https": false,
            "server_name": "Offline",
            "service_mode": "game",
            "offline_mode": true,
            "tables_dir": "missing-tables-fast-test",
            "assets_cdn_url": format!("http://127.0.0.1:{port}/updates/assets/")
        });
        std::fs::write(
            cfg_dir.join("server-offline.json"),
            serde_json::to_string_pretty(&offline_json).unwrap(),
        )
        .unwrap();

        let db_file = root.join("kingsraid-ffi.db");
        let c_db = CString::new(db_file.to_str().unwrap()).unwrap();
        let c_cfg = CString::new(cfg_dir.to_str().unwrap()).unwrap();

        assert_eq!(start_server(c_db.as_ptr(), c_cfg.as_ptr()), 0);
        // Idempotent while already running.
        assert_eq!(start_server(c_db.as_ptr(), c_cfg.as_ptr()), 0);

        let health = http_get(port, "/health");
        assert!(health.starts_with("HTTP/1.1 200"), "{health}");

        let host_json = http_get(port, "/host.json");
        assert!(host_json.starts_with("HTTP/1.1 200"), "{host_json}");
        let expected_cdn = format!("http://127.0.0.1:{port}/updates/assets/Android/");
        assert!(
            host_json.contains(&expected_cdn),
            "host.json must use offline CdnProxyUrl ({expected_cdn}), got: {host_json}"
        );
        assert!(
            !host_json.contains("/cdn/"),
            "host.json must never point to empty /cdn/: {host_json}"
        );

        let ver_resp = http_get(port, "/updates/assets/Android/LastBuildVersion.txt");
        assert!(ver_resp.starts_with("HTTP/1.1 200"), "{ver_resp}");
        assert!(ver_resp.ends_with("\r\n\r\n2"), "{ver_resp}");

        let patch_resp = http_get(port, "/updates/assets/Android/2/patch.json");
        assert!(patch_resp.starts_with("HTTP/1.1 200"), "{patch_resp}");
        assert!(patch_resp.contains("Assetbundle/BundlePack.bin"), "{patch_resp}");

        // Manual backup through the running server's writer pool.
        let backup = root.join("sprk-backups").join("kr-manual-ffi.db");
        let c_backup = CString::new(backup.to_str().unwrap()).unwrap();
        assert_eq!(backup_database(c_backup.as_ptr()), 0);
        assert!(backup.is_file(), "backup_database must write the backup file");
        assert_eq!(backup_database(c_backup.as_ptr()), -6, "never overwrite a backup");

        assert_eq!(stop_server(), 0);
        let after_stop = CString::new(root.join("after-stop.db").to_str().unwrap()).unwrap();
        assert_eq!(backup_database(after_stop.as_ptr()), -5, "no backup without a running server");
        assert!(db_file.is_file(), "SQLite DB file must exist after stop_server");
        assert!(
            TcpStream::connect(("127.0.0.1", port)).is_err(),
            "Port must be released after stop_server"
        );
        // Idempotent when already stopped.
        assert_eq!(stop_server(), 0);

        let _ = std::fs::remove_dir_all(&root);
    }
}
