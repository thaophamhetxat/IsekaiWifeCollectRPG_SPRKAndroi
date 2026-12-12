use crate::database::DbPool;
use crate::tables::GameTables;
use dashmap::DashMap;
use std::sync::Arc;

/// Session information stored in memory for quick access
#[derive(Clone, Debug)]
pub struct SessionInfo {
    pub account_id: i64,
    /// Last quest records delivered to this client; reserved quest fields are events.
    pub(crate) delivered_sub_quests: Arc<std::sync::Mutex<std::collections::BTreeMap<i64, serde_json::Value>>>,
    pub(crate) progression_cache: Arc<tokio::sync::Mutex<Option<crate::api::progression::cache::Snapshot>>>,
    pub(crate) equipment_revision: Arc<std::sync::Mutex<Option<(i64, usize)>>>,
    /// Section tokens for snapshots the login reply already delivered. Used
    /// only until the client acknowledges or receives that section again.
    pub(crate) login_sections: Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>,
    /// Achievement lists recently delivered to this client, for sending only
    /// the entries that changed since the one it holds.
    pub(crate) delivered_achievements: Arc<std::sync::Mutex<crate::api::progression::notifications::DeliveredAchievements>>,
    #[allow(dead_code)]
    pub session_key: String,
    /// The DeviceId the game sent at login (empty for sessions made without one).
    pub(crate) device_id: String,
    #[allow(dead_code)]
    pub aes_key: String,
    #[allow(dead_code)]
    pub login_time: chrono::DateTime<chrono::Utc>,
    pub last_activity: chrono::DateTime<chrono::Utc>,
}

/// Application state shared across all handlers
#[derive(Clone)]
pub struct AppState {
    /// The single writer. Anything that may write, or must read inside a
    /// write transaction, uses this pool.
    pub db: DbPool,
    /// Read-only connections for standalone reads that never write. Tests and
    /// tools default this to `db`; production opens a separate reader pool.
    pub(crate) reads: DbPool,
    pub(crate) battle_service_key: Arc<Option<String>>,
    pub chat: Arc<crate::api::community::chat::ChatHub>,
    pub conquest: Arc<crate::api::battle::cooperative::BattleHub>,
    pub sessions: Arc<DashMap<String, SessionInfo>>,
    pub(crate) hero_equipment_lookup: Arc<std::sync::Mutex<crate::api::inventory::hero_level::Lookup>>,
    /// Completed arena runs' formations (community::arena::ranking_deck).
    pub(crate) registered_decks: Arc<std::sync::Mutex<std::collections::HashMap<i64, crate::api::community::RegisteredDeck>>>,
    /// Players' last main-story stages for friend profiles (community::friend::last_stages).
    pub(crate) last_stages: Arc<std::sync::Mutex<crate::api::community::friend::LastStages>>,
    #[allow(dead_code)]
    pub server_start_time: chrono::DateTime<chrono::Utc>,
    pub tables: Arc<GameTables>,
    /// Offline SQLite mode (`SPRK_OFFLINE_MODE`, default `true` in production):
    /// disables online Chat broadcast, Friendly Duel, Co-op rooms / `/ws/battle`,
    /// routes Arena straight to bot fallback, and slows mail notification polling.
    pub offline_mode: bool,
    /// Whether a native battle worker can connect to simulate dispatches. The
    /// embedded phone server has none: its own client simulates them instead.
    pub(crate) battle_worker: bool,
    /// Optional per-instance host/CDN configuration loaded from `server-offline.json`
    /// when running embedded via Android FFI (`start_server`), avoiding process-wide
    /// `setenv` mutation inside the host Unity/Android VM.
    pub(crate) host_overrides: Option<Arc<HostInfoOverrides>>,
}

/// Per-instance host and asset CDN configuration used by `/host.json` and `/user/login`
/// when running embedded via FFI (`start_server`).
#[derive(Clone, Debug)]
pub struct HostInfoOverrides {
    pub server_host: String,
    pub server_https: bool,
    pub server_name: String,
    pub login_server: Option<String>,
    pub assets_cdn_url: Option<String>,
}

impl HostInfoOverrides {
    pub fn sticky_host(&self) -> String {
        let scheme = if self.server_https { "https" } else { "http" };
        format!("{scheme}://{}/", self.server_host)
    }
}

/// Read `SPRK_OFFLINE_MODE` from the environment (defaults to `true` for the
/// SQLite single-player server; set `SPRK_OFFLINE_MODE=0` for online mode).
pub(crate) fn offline_mode_from_env() -> bool {
    match std::env::var("SPRK_OFFLINE_MODE") {
        Ok(raw) => !matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        ),
        Err(_) => true,
    }
}

impl AppState {
    pub fn new(db: DbPool, tables: GameTables) -> Self {
        Self {
            reads: db.clone(),
            db,
            battle_service_key: Arc::new(std::env::var("BATTLE_SERVICE_KEY").ok().or_else(||
                std::fs::read_to_string(std::env::var("BATTLE_SERVICE_KEY_FILE").unwrap_or_else(|_|"conquest-service.key".into())).ok().map(|v|v.trim().to_owned())
            ).filter(|s|s.len()>=32)),
            chat: Arc::new(crate::api::community::chat::ChatHub::default()),
            conquest: Arc::new(crate::api::battle::cooperative::BattleHub::default()),
            sessions: Arc::new(DashMap::new()),
            hero_equipment_lookup: Arc::new(std::sync::Mutex::new(Default::default())),
            registered_decks: Arc::new(std::sync::Mutex::new(Default::default())),
            last_stages: Arc::new(std::sync::Mutex::new(Default::default())),
            server_start_time: crate::clock::now(),
            tables: Arc::new(tables),
            offline_mode: false,
            battle_worker: true,
            host_overrides: None,
        }
    }

    /// Enable or disable Offline mode (`SPRK_OFFLINE_MODE`).
    pub(crate) fn with_offline_mode(mut self, offline_mode: bool) -> Self {
        self.offline_mode = offline_mode;
        self
    }

    /// Without a battle worker the client simulates dispatches.
    pub(crate) fn with_battle_worker(mut self, battle_worker: bool) -> Self {
        self.battle_worker = battle_worker;
        self
    }

    /// Attach explicit host/CDN overrides (used by embedded FFI startup).
    pub(crate) fn with_host_overrides(mut self, overrides: Option<HostInfoOverrides>) -> Self {
        self.host_overrides = overrides.map(Arc::new);
        self
    }

    /// Serve standalone reads from `reads` instead of queuing on the writer.
    pub(crate) fn with_reads(mut self, reads: DbPool) -> Self {
        self.reads = reads;
        self
    }

    /// Get session by session key
    pub fn get_session(&self, session_key: &str) -> Option<SessionInfo> {
        self.sessions.get(session_key).map(|s| s.clone())
    }

    /// Create a session without a device (tests; game logins use create_device_session).
    #[cfg(test)]
    pub fn create_session(&self, session_key: String, account_id: i64, aes_key: String) {
        self.create_device_session(session_key, account_id, aes_key, String::new());
    }

    /// A game login: one device per account. Sessions of the account on other
    /// devices end; their next request gets SessionExpired and their chat and
    /// battle sockets close. A new login on the same device keeps its earlier
    /// session working until it is no longer used.
    pub(crate) fn create_device_session(&self, session_key: String, account_id: i64, aes_key: String, device_id: String) {
        self.sessions.retain(|_, s| s.account_id != account_id || s.device_id == device_id);
        let now = crate::clock::now();
        let session = SessionInfo {
            account_id,
            delivered_sub_quests: Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new())),
            progression_cache: Arc::new(tokio::sync::Mutex::new(None)),
            equipment_revision: Arc::new(std::sync::Mutex::new(None)),
            login_sections: Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new())),
            delivered_achievements: Arc::new(std::sync::Mutex::new(Default::default())),
            session_key: session_key.clone(),
            device_id,
            aes_key,
            login_time: now,
            last_activity: now,
        };
        self.sessions.insert(session_key, session);
    }

    /// Update session activity
    pub fn touch_session(&self, session_key: &str) {
        if let Some(mut session) = self.sessions.get_mut(session_key) {
            session.last_activity = crate::clock::now();
        }
    }

    /// Remove session
    pub fn remove_session(&self, session_key: &str) {
        self.sessions.remove(session_key);
    }

    /// Get current server time as string
    pub fn server_time_str(&self) -> String {
        crate::clock::now().format("%Y-%m-%d %H:%M:%S").to_string()
    }

    /// Get current server time as Unix timestamp (seconds)
    pub fn server_time(&self) -> i64 {
        crate::clock::now().timestamp()
    }

    /// Get current server date as string (YYYY-MM-DD)
    pub fn server_date(&self) -> String {
        crate::clock::now().format("%Y-%m-%d").to_string()
    }

    /// Get current server UTC time as string
    pub fn server_utc_time_str(&self) -> String {
        crate::clock::now().format("%Y-%m-%d %H:%M:%S").to_string()
    }

}
