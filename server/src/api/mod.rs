//! API services grouped by feature. HTTP route registration lives in `main.rs`
//! and the feature modules that provide their own `routes()` function.
pub mod account;
pub mod assistant;
pub mod battle;
pub mod community;
pub mod extensions;
pub(crate) mod episodes;
pub(crate) mod festivals;
pub mod heroes;
pub mod home;
pub mod wedding;
pub mod inventory;
pub mod progression;
pub mod system;
pub mod tutorial;
pub mod live;

pub mod services;
