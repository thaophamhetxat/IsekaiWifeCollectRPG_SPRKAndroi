//! Game database: SQLite (WAL mode, single writer + concurrent readers).
//! Schema lives in `migrations_sqlite/`; connection settings, migrations, lock
//! shims and retry wrapper live in `crate::sqlite`.

use std::sync::Arc;

pub type DbPool = sqlx::SqlitePool;
pub type DbConn = sqlx::SqliteConnection;
pub type DbRow = sqlx::sqlite::SqliteRow;
#[allow(dead_code)]
pub type DbQueryResult = sqlx::sqlite::SqliteQueryResult;
pub type DbTransaction = sqlx::Transaction<'static, sqlx::Sqlite>;

tokio::task_local! {
    /// HTTP path of the request running in this task, for slow-request logs.
    pub(crate) static REQUEST_PATH: Arc<str>;
    /// The player this request acts for (set by the acting_account middleware).
    pub(crate) static ACTING_ACCOUNT: i64;
}

/// Begin an immediate write transaction on the single-writer SQLite pool.
pub(crate) async fn begin(pool: &DbPool) -> Result<DbTransaction, sqlx::Error> {
    match ACTING_ACCOUNT.try_with(|a| *a) {
        Ok(account) => crate::sqlite::begin_locked(pool, account).await,
        Err(_) => pool.begin_with("BEGIN IMMEDIATE").await,
    }
}

/// Spawn background work labelled `label` in logs rather than "background"
/// (task-locals do not cross spawns).
pub(crate) fn spawn_labelled<F>(label: &'static str, work: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio::spawn(REQUEST_PATH.scope(Arc::from(label), work))
}

pub(crate) fn database_url() -> String {
    if let Ok(path) = std::env::var("SPRK_DB_PATH") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    if let Ok(url) = std::env::var("DATABASE_URL") {
        let trimmed = url.trim();
        if !trimmed.is_empty()
            && !trimmed.starts_with("postgres://")
            && !trimmed.starts_with("postgresql://")
        {
            return trimmed.to_owned();
        }
    }
    "kingsraid.db".to_owned()
}

pub(crate) fn read_database_url() -> String {
    std::env::var("DATABASE_READ_URL")
        .ok()
        .filter(|u| {
            let t = u.trim();
            !t.is_empty() && !t.starts_with("postgres://") && !t.starts_with("postgresql://")
        })
        .unwrap_or_else(database_url)
}

/// Open the SQLite database, run pending SQLite migrations, and return the
/// single-writer pool (`max_connections = 1`).
#[allow(dead_code)]
pub async fn init_database() -> anyhow::Result<DbPool> {
    let url = database_url();
    init_database_at(&url).await
}

/// Open the SQLite database at an explicit path/URL and run pending migrations.
pub async fn init_database_at(url: &str) -> anyhow::Result<DbPool> {
    let pool = crate::sqlite::connect(url).await?;
    crate::sqlite::migrate(&pool).await?;
    tracing::info!(db = %url, "Database initialized successfully (SQLite)");
    Ok(pool)
}

/// Read-only pool for `AppState.reads` (`max_connections = 4`, WAL concurrent reads).
#[allow(dead_code)]
pub(crate) async fn open_read_pool() -> anyhow::Result<DbPool> {
    let url = read_database_url();
    open_read_pool_at(&url).await
}

/// Read-only pool opened on an explicit SQLite file path/URL.
pub(crate) async fn open_read_pool_at(url: &str) -> anyhow::Result<DbPool> {
    Ok(crate::sqlite::connect_read(url).await?)
}

/// Connections per test writer pool (SQLite single-writer).
#[cfg(test)]
pub(crate) const TEST_POOL_SIZE: u32 = 1;

/// Fresh, migrated SQLite database (temp file in WAL mode with `foreign_keys = ON`)
/// cloned from a schema-hashed template file.
#[cfg(test)]
pub(crate) async fn test_pool() -> DbPool {
    test_support::database(false).await
}

/// Make writes fail, to test rollback paths: `timing` is e.g.
/// "BEFORE INSERT ON mails", `when` an optional row condition.
#[cfg(test)]
pub(crate) async fn fail_trigger(db: &DbPool, name: &str, timing: &str, when: Option<&str>, message: &str) {
    let when = when.map(|w| format!("WHEN ({w})")).unwrap_or_default();
    let escaped = message.replace('\'', "''");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE TRIGGER {name} {timing} FOR EACH ROW {when} BEGIN SELECT RAISE(ABORT, '{escaped}'); END;"
    )))
    .execute(db)
    .await
    .unwrap();
}

/// Rows written so far in this test database (inserts, updates and deletes).
/// The first call installs a counting table and triggers on every table.
#[cfg(test)]
pub(crate) async fn row_changes(db: &DbPool) -> i64 {
    let exists: i64 = crate::db::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='sprk_test_writes'",
    )
    .fetch_one(db)
    .await
    .unwrap();
    if exists == 0 {
        sqlx::raw_sql("CREATE TABLE sprk_test_writes (id INTEGER PRIMARY KEY CHECK (id = 1), count INTEGER NOT NULL DEFAULT 0); INSERT INTO sprk_test_writes(id, count) VALUES (1, 0);")
            .execute(db)
            .await
            .unwrap();
        let tables: Vec<String> = crate::db::query_scalar(
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx%' AND name <> 'sprk_test_writes'",
        )
        .fetch_all(db)
        .await
        .unwrap();
        for t in tables {
            let q = t.replace('"', "\"\"");
            for (sfx, ev) in [("i", "INSERT"), ("u", "UPDATE"), ("d", "DELETE")] {
                let trig = format!("sprk_test_cw_{t}_{sfx}");
                let sql = format!(
                    "CREATE TRIGGER IF NOT EXISTS \"{trig}\" AFTER {ev} ON \"{q}\" FOR EACH ROW \
                     BEGIN UPDATE sprk_test_writes SET count = count + 1 WHERE id = 1; END;"
                );
                sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(db).await.unwrap();
            }
        }
    }
    crate::db::query_scalar("SELECT count FROM sprk_test_writes WHERE id = 1")
        .fetch_one(db)
        .await
        .unwrap()
}

/// The query plan of `sql` with every `$n` bound to 1 (`EXPLAIN QUERY PLAN`).
#[cfg(test)]
pub(crate) async fn explain(db: &DbPool, sql: &str) -> String {
    let params = sql
        .match_indices('$')
        .filter_map(|(i, _)| sql[i + 1..].split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    let mut query = crate::db::query(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")));
    for _ in 0..params {
        query = query.bind(1_i64);
    }
    let rows = query.fetch_all(db).await.unwrap();
    use crate::db::RowExt;
    rows.iter()
        .map(|r| r.try_get::<String, _>("detail").unwrap_or_else(|_| r.get::<String, _>(3usize)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Remove a trigger made by `fail_trigger`.
#[cfg(test)]
pub(crate) async fn drop_fail_trigger(db: &DbPool, name: &str, _table: &str) {
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP TRIGGER IF EXISTS {name}")))
        .execute(db)
        .await
        .unwrap();
}

/// Close `db` and open a new pool on the same SQLite database file ("server restart").
#[cfg(test)]
pub(crate) async fn reconnect(db: DbPool) -> DbPool {
    let path = db.connect_options().get_filename().to_path_buf();
    db.close().await;
    crate::sqlite::connect(path.to_str().unwrap()).await.unwrap()
}

/// Read-only pool on the same test SQLite file as `db`.
#[cfg(test)]
pub(crate) async fn test_read_pool(db: &DbPool) -> DbPool {
    let path = db.connect_options().get_filename().to_path_buf();
    crate::sqlite::connect_read(path.to_str().unwrap()).await.unwrap()
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    use tokio::sync::OnceCell;

    static TEMPLATE: OnceCell<PathBuf> = OnceCell::const_new();
    static NEXT: AtomicU64 = AtomicU64::new(0);
    static RUN: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| uuid::Uuid::new_v4().simple().to_string()[..12].to_owned());

    fn template_path() -> PathBuf {
        let mut hash: u64 = 0xcbf29ce484222325;
        for m in crate::sqlite::MIGRATOR.iter() {
            for b in m.version.to_le_bytes().iter().chain(m.checksum.iter()) {
                hash = (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3);
            }
        }
        std::env::temp_dir().join(format!("sprk_sqlite_tpl_{hash:016x}.db"))
    }

    async fn template() -> &'static PathBuf {
        TEMPLATE
            .get_or_init(|| async {
                let final_path = template_path();
                if !final_path.exists() {
                    let build_path = std::env::temp_dir().join(format!(
                        "sprk_sqlite_tpl_build_{}.db",
                        uuid::Uuid::new_v4().simple()
                    ));
                    let pool = crate::sqlite::connect(build_path.to_str().unwrap())
                        .await
                        .expect("open temp template sqlite");
                    crate::sqlite::migrate(&pool)
                        .await
                        .expect("sqlite migrations apply to an empty database");
                    // Flush WAL back into the single .db file so file-copy cloning is self-contained.
                    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                        .execute(&pool)
                        .await
                        .unwrap();
                    sqlx::query("PRAGMA journal_mode = DELETE")
                        .execute(&pool)
                        .await
                        .unwrap();
                    pool.close().await;
                    if std::fs::rename(&build_path, &final_path).is_err() {
                        let _ = std::fs::remove_file(&build_path);
                    }
                    for sfx in ["-wal", "-shm"] {
                        let _ = std::fs::remove_file(format!("{}{sfx}", build_path.display()));
                    }
                }
                final_path
            })
            .await
    }

    pub(crate) async fn database(read_only: bool) -> crate::database::DbPool {
        let tpl = template().await;
        let path = std::env::temp_dir().join(format!(
            "sprk_sqlite_t_{}_{}.db",
            *RUN,
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::copy(tpl, &path).expect("copy sqlite test template");
        if read_only {
            crate::sqlite::connect_read(path.to_str().unwrap()).await.unwrap()
        } else {
            crate::sqlite::connect(path.to_str().unwrap()).await.unwrap()
        }
    }
}
