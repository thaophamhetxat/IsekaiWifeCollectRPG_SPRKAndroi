//! The game clock. Every date, reset and timer of the server reads it: Rust
//! code through `now`, SQL through SQLite's own `'now'` (queries, triggers and
//! column defaults alike).
//!
//! It is UTC unless an offset is configured (`utc_offset_hours` in
//! `server-offline.json`, or `SPRK_UTC_OFFSET_HOURS`). With +7 the whole server
//! runs seven hours ahead, so its "UTC midnight" is midnight in Vietnam and
//! days, weeks, seasons and stored timestamps keep agreeing with each other.
//! Clients are told this clock is UTC (login's time fields) and follow it.
//!
//! Turning the offset on moves the clock forward once: the current day ends
//! that many hours early and running timers gain them. Turning it off again
//! moves it back, and timers wait those hours.
use chrono::{DateTime, Utc};
use libsqlite3_sys as ffi;
#[cfg(not(test))]
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::OnceLock;

const HOUR_MS: i64 = 3_600_000;
/// Unix epoch as SQLite's Julian day number, in milliseconds.
const JULIAN_EPOCH_MS: i64 = 210_866_760_000_000;
const VFS_NAME: &std::ffi::CStr = c"sprk-game-clock";

#[cfg(not(test))]
static OFFSET_MS: AtomicI64 = AtomicI64::new(0);

#[cfg(test)]
thread_local! {
    /// SPRK_TEST_UTC_OFFSET_HOURS runs the whole suite on a shifted clock
    /// (pick one that puts the game on another date than UTC: code that still
    /// reads the real time then disagrees with the rest).
    static TEST_OFFSET_MS: std::cell::Cell<i64> = std::cell::Cell::new(
        std::env::var("SPRK_TEST_UTC_OFFSET_HOURS").ok().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) * HOUR_MS);
}

fn offset_ms() -> i64 {
    #[cfg(test)]
    return TEST_OFFSET_MS.with(|o| o.get());
    #[cfg(not(test))]
    OFFSET_MS.load(Ordering::Relaxed)
}

/// Set the offset before the database is opened.
#[cfg_attr(test, allow(unused_variables))]
pub(crate) fn set_offset_hours(hours: i64) {
    let ms = hours.clamp(-12, 14) * HOUR_MS;
    // Tests share one process: their offset is the suite's.
    #[cfg(not(test))]
    OFFSET_MS.store(ms, Ordering::Relaxed);
}

pub(crate) fn offset_hours_from_env() -> i64 {
    std::env::var("SPRK_UTC_OFFSET_HOURS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// The game's current time. Use this instead of `Utc::now()`.
pub(crate) fn now() -> DateTime<Utc> {
    Utc::now() + chrono::Duration::milliseconds(offset_ms())
}

/// The SQLite VFS whose clock is the game clock; None while that is UTC.
/// It is the platform's default VFS with only its two clock functions replaced.
pub(crate) fn sqlite_vfs() -> Option<&'static str> {
    static SHIFT_MS: OnceLock<i64> = OnceLock::new();

    unsafe extern "C" fn time_ms(_: *mut ffi::sqlite3_vfs, out: *mut ffi::sqlite3_int64) -> std::ffi::c_int {
        *out = Utc::now().timestamp_millis() + JULIAN_EPOCH_MS + SHIFT_MS.get().copied().unwrap_or(0);
        ffi::SQLITE_OK
    }
    unsafe extern "C" fn time_days(vfs: *mut ffi::sqlite3_vfs, out: *mut f64) -> std::ffi::c_int {
        let mut ms = 0;
        let code = time_ms(vfs, &mut ms);
        *out = ms as f64 / 86_400_000.0;
        code
    }

    let offset = offset_ms();
    if offset == 0 {
        return None;
    }
    let registered = *SHIFT_MS.get_or_init(|| {
        // SAFETY: the default VFS is valid for the process lifetime; the copy
        // is leaked, so SQLite may keep it, and shares the original's methods
        // and static lock state.
        unsafe {
            assert_eq!(ffi::sqlite3_initialize(), ffi::SQLITE_OK, "SQLite did not initialize");
            let base = ffi::sqlite3_vfs_find(std::ptr::null());
            assert!(!base.is_null(), "SQLite has no default VFS");
            let mut vfs = std::ptr::read(base);
            vfs.pNext = std::ptr::null_mut();
            vfs.zName = VFS_NAME.as_ptr();
            vfs.xCurrentTime = Some(time_days);
            vfs.xCurrentTimeInt64 = Some(time_ms);
            assert_eq!(ffi::sqlite3_vfs_register(Box::leak(Box::new(vfs)), 0), ffi::SQLITE_OK, "game clock VFS");
        }
        offset
    });
    assert_eq!(registered, offset, "the game clock offset changed after the database was opened");
    VFS_NAME.to_str().ok()
}

#[cfg(test)]
#[path = "clock_tests.rs"]
mod tests;
