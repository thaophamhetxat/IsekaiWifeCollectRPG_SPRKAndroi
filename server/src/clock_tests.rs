use super::*;
use crate::api::community::tests::{login, setup};

/// SQL, column defaults, Rust and the login reply read one clock. Run the
/// suite with SPRK_TEST_UTC_OFFSET_HOURS to check it on a shifted one.
#[tokio::test]
async fn sql_rust_and_clients_share_the_game_clock() {
    // Wide enough for a slow machine, far below the smallest offset (an hour).
    let close = |text: &str| {
        let expected = Utc::now() + chrono::Duration::milliseconds(offset_ms());
        let at = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").unwrap().and_utc();
        assert!((at - expected).num_seconds().abs() < 1800, "{text} is not the game clock ({expected})");
    };
    let s = setup().await;
    let u = login(&s, "clock").await;
    let (now, today, created): (String, String, String) =
        crate::db::query_as("SELECT datetime('now'),date('now'),(SELECT created_at FROM accounts LIMIT 1)").fetch_one(&s.db).await.unwrap();
    close(&now);
    close(&created);
    close(&s.server_time_str());
    close(u["ServerLocalTime"].as_str().unwrap());
    assert_eq!(u["ServerUTCOffsetHour"], 0, "clients must take the game clock as UTC");
    assert_eq!(today, now[..10]);
    assert_eq!(today, s.server_date());
}

#[test]
fn offline_config_sets_the_clock_and_other_servers_stay_on_utc() {
    let dir = std::env::temp_dir().join(format!("sprk-clock-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let read = |json: &str| {
        std::fs::write(dir.join("server-offline.json"), json).unwrap();
        crate::ServerConfig::from_ffi("x.db", dir.to_str().unwrap()).unwrap().utc_offset_hours
    };
    assert_eq!(read("{}"), 0);
    assert_eq!(read(r#"{"utc_offset_hours":7}"#), 7);
    // The shipped configuration puts the reset at midnight in Vietnam.
    assert_eq!(read(include_str!("../../config/server-offline.json")), 7);
    let _ = std::fs::remove_dir_all(&dir);
}
