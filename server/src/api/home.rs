//! SPRK Nhà room: which owned Hero stays at home.
//!
//! `/sprk/home/get` returns the saved Hero, `/sprk/home/save` stores it.
//! The record is `extension_state` kind `sprk_home`, idx 0 = `{"HeroIndex": n}`
//! (no schema change). Per-Hero friendship will use idx = the Hero's index.
use crate::api::{inventory::item::n, system::request::Request};
use crate::database::DbConn;
use crate::error::{Result, ServerError};
use crate::state::AppState;
use axum::{body::Bytes, extract::State, Json};
use serde_json::{json, Value};

const KIND: &str = "sprk_home";

async fn owns(db: &mut DbConn, a: i64, hero: i64) -> Result<bool> {
    let found: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM heroes WHERE account_id=$1 AND hero_index=$2")
        .bind(a).bind(hero).fetch_one(db).await?;
    Ok(found > 0)
}

/// HeroIndex 0: nothing saved yet, the client shows the player's lobby Hero.
async fn view(db: &mut DbConn, a: i64) -> Result<Value> {
    let hero = n(&crate::api::extensions::get(&mut *db, a, KIND, 0).await?, "HeroIndex");
    let hero = if hero > 0 && owns(db, a, hero).await? { hero } else { 0 };
    Ok(json!({"BaseResult": "Success", "Result": "Success", "SprkHome": 1, "HeroIndex": hero}))
}

async fn store(db: &mut DbConn, a: i64, hero: i64) -> Result<()> {
    if hero <= 0 || !owns(&mut *db, a, hero).await? {
        return Err(ServerError::InvalidRequest("HeroNotOwned".into()));
    }
    let mut state = crate::api::extensions::get(&mut *db, a, KIND, 0).await?;
    if !state.is_object() {
        state = json!({});
    }
    state["HeroIndex"] = json!(hero);
    crate::api::extensions::put(db, a, KIND, 0, &state).await
}

pub async fn get(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let a = Request::parse(&body)?.account(&s)?;
    let mut db = s.db.acquire().await?;
    Ok(Json(view(&mut db, a).await?))
}

pub async fn save(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let hero = req.text("HeroIndex").parse().unwrap_or(0);
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    store(&mut tx, a, hero).await?;
    let out = view(&mut tx, a).await?;
    tx.commit().await?;
    Ok(Json(out))
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
