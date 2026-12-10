//! Compatibility shim: re-exports the SQLite backend from `crate::sqlite`
//! under the existing `crate::postgres` module path so callers keep working.

pub(crate) use crate::sqlite::*;

#[cfg(test)]
#[path = "postgres_tests.rs"]
mod tests;
