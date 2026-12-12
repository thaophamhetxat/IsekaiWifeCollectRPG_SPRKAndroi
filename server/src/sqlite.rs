//! SQLite connection settings, migrations, lock shims and the retry wrapper.
//!
//! Replaces PostgreSQL's multi-writer pool + advisory locks with SQLite WAL
//! mode: a single-connection writer pool (`max_connections = 1`) using
//! `BEGIN IMMEDIATE` serializes every write transaction in-process without
//! `SQLITE_BUSY` upgrade deadlocks, while a separate read-only pool
//! (`max_connections = 4`) serves concurrent reads.

use crate::database::{DbConn, DbPool, DbTransaction};
use futures_util::future::BoxFuture;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use std::{
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

/// Schema migrations in `migrations_sqlite/`, embedded at compile time.
pub(crate) static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations_sqlite");

/// Default read-only pool size. Writer pool is always 1 connection.
const DEFAULT_READ_CONNECTIONS: u32 = 4;

/// A lock/acquire wait this long delays the request noticeably.
const SLOW_LOCK_WAIT: Duration = Duration::from_millis(250);

/// Resolve a file path or `sqlite://...` URL into `SqliteConnectOptions`.
pub(crate) fn connect_options(url: &str, read_only: bool) -> Result<SqliteConnectOptions, sqlx::Error> {
    let trimmed = url.trim();
    let opts = if trimmed == ":memory:" || trimmed == "sqlite::memory:" {
        SqliteConnectOptions::from_str("sqlite::memory:")?
    } else if let Some(rest) = trimmed.strip_prefix("sqlite://").or_else(|| trimmed.strip_prefix("sqlite:")) {
        let path_part = rest.split('?').next().unwrap_or(rest);
        if path_part == ":memory:" {
            SqliteConnectOptions::from_str("sqlite::memory:")?
        } else {
            SqliteConnectOptions::new().filename(Path::new(path_part))
        }
    } else {
        SqliteConnectOptions::new().filename(Path::new(trimmed))
    };

    let opts = if read_only {
        opts.read_only(true)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true)
            .pragma("cache_size", "-32000")
            .pragma("temp_store", "MEMORY")
    } else {
        opts.create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(10))
            .foreign_keys(true)
            .pragma("cache_size", "-32000")
            .pragma("temp_store", "MEMORY")
    };
    // SQL's 'now' must be the game clock too.
    let opts = match crate::clock::sqlite_vfs() {
        Some(vfs) => opts.vfs(vfs),
        None => opts,
    };
    Ok(opts)
}

/// Extract the filesystem path from a SQLite URL/path (None for `:memory:`).
pub(crate) fn sqlite_file_path(url: &str) -> Option<PathBuf> {
    let trimmed = url.trim();
    if trimmed == ":memory:" || trimmed == "sqlite::memory:" {
        return None;
    }
    let path_part = trimmed
        .strip_prefix("sqlite://")
        .or_else(|| trimmed.strip_prefix("sqlite:"))
        .map(|rest| rest.split('?').next().unwrap_or(rest))
        .unwrap_or(trimmed);
    if path_part.is_empty() || path_part == ":memory:" {
        None
    } else {
        Some(PathBuf::from(path_part))
    }
}

fn read_connections() -> u32 {
    std::env::var("SPRK_DB_READ_CONNECTIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_READ_CONNECTIONS)
}

/// Open the single-writer pool (`max_connections = 1`).
pub(crate) async fn connect(url: &str) -> Result<DbPool, sqlx::Error> {
    if let Some(path) = sqlite_file_path(url) {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    SqlitePoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(30))
        .connect_with(connect_options(url, false)?)
        .await
}

/// Open the read-only pool used for `AppState.reads` (`max_connections = 4`).
pub(crate) async fn connect_read(url: &str) -> Result<DbPool, sqlx::Error> {
    SqlitePoolOptions::new()
        .max_connections(read_connections())
        .acquire_timeout(Duration::from_secs(30))
        .connect_with(connect_options(url, true)?)
        .await
}

/// One-connection pool for startup work such as migrations.
#[allow(dead_code)]
pub(crate) async fn connect_single(url: &str) -> Result<DbPool, sqlx::Error> {
    connect(url).await
}

/// Apply pending SQLite migrations.
pub(crate) async fn migrate(pool: &DbPool) -> Result<(), sqlx::migrate::MigrateError> {
    MIGRATOR.run(pool).await
}

/// Begin an immediate write transaction on the single-writer SQLite pool.
pub(crate) async fn begin_locked(pool: &DbPool, account_id: i64) -> Result<DbTransaction, sqlx::Error> {
    let start = std::time::Instant::now();
    let tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    warn_slow_wait("account", account_id, start);
    Ok(tx)
}

fn warn_slow_wait(lock: &'static str, key: i64, start: std::time::Instant) {
    let waited = start.elapsed();
    if waited >= SLOW_LOCK_WAIT {
        let path = crate::database::REQUEST_PATH
            .try_with(|p| p.to_string())
            .unwrap_or_else(|_| "background".into());
        tracing::warn!(lock, key, path, waited_ms = waited.as_millis() as u64, "Waited long for a lock");
    }
}

/// No-op on SQLite: the single-writer pool (`max_connections = 1`) with
/// `BEGIN IMMEDIATE` already serializes all write transactions in-process.
pub(crate) async fn lock_account(_conn: &mut DbConn, _account_id: i64) -> Result<(), sqlx::Error> {
    Ok(())
}

/// No-op on SQLite (single-writer pool already serializes cross-account writes).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) async fn lock_accounts(_conn: &mut DbConn, _accounts: &[i64]) -> Result<(), sqlx::Error> {
    Ok(())
}

/// No-op on SQLite (single-writer pool already serializes arena queue writes).
pub(crate) async fn lock_arena_queue(_conn: &mut DbConn) -> Result<(), sqlx::Error> {
    Ok(())
}

/// No-op on SQLite (single-writer pool already serializes guild writes).
pub(crate) async fn lock_guild(_conn: &mut DbConn, _guild_id: i64) -> Result<(), sqlx::Error> {
    Ok(())
}

/// Always succeeds on SQLite (single-writer pool holds exclusive write access).
pub(crate) async fn try_lock_guild(_conn: &mut DbConn, _guild_id: i64) -> Result<bool, sqlx::Error> {
    Ok(true)
}

/// SQLite transient lock/busy error codes (`SQLITE_BUSY` = 5, `SQLITE_LOCKED` = 6,
/// `SQLITE_BUSY_SNAPSHOT` = 517, `SQLITE_BUSY_RECOVERY` = 261).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn is_retryable(error: &sqlx::Error) -> bool {
    if let Some(db_err) = error.as_database_error() {
        if matches!(db_err.code().as_deref(), Some("5" | "6" | "261" | "517" | "40001" | "40P01")) {
            return true;
        }
        let msg = db_err.message();
        return msg.contains("database is locked") || msg.contains("database table is locked");
    }
    false
}

/// Errors that may carry a database error, so the retry wrapper can see it.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) trait DatabaseFailure {
    fn database_error(&self) -> Option<&sqlx::Error>;
}

impl DatabaseFailure for sqlx::Error {
    fn database_error(&self) -> Option<&sqlx::Error> {
        Some(self)
    }
}

impl DatabaseFailure for crate::error::ServerError {
    fn database_error(&self) -> Option<&sqlx::Error> {
        match self {
            crate::error::ServerError::Database(e) => Some(e),
            _ => None,
        }
    }
}

impl DatabaseFailure for anyhow::Error {
    fn database_error(&self) -> Option<&sqlx::Error> {
        self.downcast_ref()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum Isolation {
    ReadCommitted,
    Serializable,
}

#[cfg_attr(not(test), allow(dead_code))]
const MAX_ATTEMPTS: u32 = 5;

/// Run `work` in an immediate SQLite transaction and commit it, retrying on
/// transient lock contention with short jittered backoff.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) async fn transaction<T, E, F>(pool: &DbPool, _isolation: Isolation, mut work: F) -> Result<T, E>
where
    F: for<'c> FnMut(&'c mut DbConn) -> BoxFuture<'c, Result<T, E>>,
    E: From<sqlx::Error> + DatabaseFailure,
{
    let mut attempt = 1;
    loop {
        let result = async {
            let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
            let value = work(&mut *tx).await?;
            tx.commit().await?;
            Ok::<T, E>(value)
        }
        .await;
        match result {
            Err(error) if attempt < MAX_ATTEMPTS && error.database_error().is_some_and(is_retryable) => {
                let base = 5u64 << (attempt - 1);
                let jitter = rand::random::<u64>() % (base + 1);
                tracing::debug!(attempt, "Retrying SQLite transaction after busy/locked error");
                tokio::time::sleep(Duration::from_millis(base + jitter)).await;
                attempt += 1;
            }
            result => return result,
        }
    }
}
