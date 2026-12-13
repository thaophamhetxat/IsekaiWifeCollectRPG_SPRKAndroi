//! SPRK Lễ đường: proposing to and marrying the Heroes of the Nhà room.
//!
//! `/sprk/wedding/get` returns who can be proposed to, who waits for the
//! wedding and who is married; `propose` and `marry` are the two buttons.
//!
//! The records are the room's (`home.rs`, `extension_state` kind `sprk_home`):
//! `Fiancee` in idx 0, `Married` and `MarriedDay` (the game clock's day) in the
//! Hero's own. A married Hero is level 20 there, and `heroes/mod.rs` marks her
//! hero JSON with `SprkMarried`, from which the client adds `BUFF` to her stats.
use super::home::{residents, today, Friendship, KIND, MAX_POINT};
use crate::api::{extensions, inventory::item::{self, n}, system::request::Request, tutorial::Rewards};
use crate::database::{DbConn, DbPool};
use crate::error::{Result, ServerError};
use crate::models::item::ItemGrant;
use crate::state::AppState;
use crate::tables::wedding_rings;
use axum::{body::Bytes, extract::State, Json};
use serde_json::{json, Value};

/// ATK, HP, DEF. The client's StatCalculator adds the same numbers
/// (SprkMarriage.cs); a test compares them.
const BUFF: [i64; 3] = [1_000, 10_000, 500];

/// Full friendship and not married yet. `residents` are women and adults only.
fn may_marry(f: &Friendship) -> bool {
    f.point() >= MAX_POINT && !f.married()
}

async fn fiancee(db: &mut DbConn, a: i64) -> Result<i64> {
    Ok(n(&extensions::get(db, a, KIND, 0).await?, "Fiancee"))
}

async fn set_fiancee(db: &mut DbConn, a: i64, hero: i64) -> Result<()> {
    let mut state = extensions::get(&mut *db, a, KIND, 0).await?;
    if !state.is_object() {
        state = json!({});
    }
    state["Fiancee"] = json!(hero);
    extensions::put(db, a, KIND, 0, &state).await
}

async fn view(db: &mut DbConn, a: i64, day: i64) -> Result<Value> {
    let (mut eligible, mut spouses) = (vec![], vec![]);
    for hero in residents(&mut *db, a).await? {
        let f = Friendship::load(&mut *db, a, hero, day).await?;
        if f.married() {
            let since = n(&f.state, "MarriedDay");
            let date = chrono::DateTime::from_timestamp(since * 86400, 0).map(|d| d.format("%d/%m/%Y").to_string());
            spouses.push(json!({"HeroIndex": hero, "Title": f.level_text(), "Date": date, "Days": (day - since).max(0)}));
        } else if may_marry(&f) {
            eligible.push(json!({"HeroIndex": hero, "Title": f.level_text()}));
        }
    }
    let waiting = fiancee(db, a).await?;
    let waiting = if eligible.iter().any(|h| n(h, "HeroIndex") == waiting) { waiting } else { 0 };
    Ok(json!({"BaseResult": "Success", "Result": "Success", "SprkWedding": 1, "Eligible": eligible, "Spouses": spouses,
        "Fiancee": waiting, "Point": MAX_POINT, "Buff": BUFF, "Reason": "", "Items": []}))
}

/// Why this Hero cannot be proposed to or married ("" when she can).
async fn refusal(db: &mut DbConn, a: i64, hero: i64, day: i64) -> Result<&'static str> {
    if !residents(&mut *db, a).await?.contains(&hero) {
        return Ok("NotAllowed");
    }
    let f = Friendship::load(db, a, hero, day).await?;
    Ok(if f.married() { "Married" } else if !may_marry(&f) { "NotEnoughPoint" } else { "" })
}

async fn do_propose(db: &mut DbConn, a: i64, hero: i64, day: i64) -> Result<Value> {
    let reason = refusal(&mut *db, a, hero, day).await?;
    if reason.is_empty() {
        set_fiancee(&mut *db, a, hero).await?;
    }
    let mut out = view(db, a, day).await?;
    out["Reason"] = json!(reason);
    Ok(out)
}

/// The wedding: only with the Hero who was proposed to, and once. A refusal
/// changes nothing.
async fn do_marry(db: &mut DbConn, s: &AppState, a: i64, hero: i64, day: i64) -> Result<Value> {
    let mut reason = refusal(&mut *db, a, hero, day).await?;
    if reason.is_empty() && fiancee(&mut *db, a).await? != hero {
        reason = "NotProposed";
    }
    let mut rewards = Rewards::default();
    if reason.is_empty() {
        let mut f = Friendship::load(&mut *db, a, hero, day).await?;
        f.state["Married"] = json!(true);
        f.state["MarriedDay"] = json!(day);
        f.save(&mut *db, a).await?;
        set_fiancee(&mut *db, a, 0).await?;
        let index = wedding_rings::index(hero);
        // The items row is where rings lived before they were equipment.
        let held: i64 = crate::db::query_scalar("SELECT (SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index=$2)+(SELECT COALESCE(SUM(count),0) FROM items WHERE account_id=$1 AND item_index=$2)")
            .bind(a).bind(index).fetch_one(&mut *db).await?;
        if held == 0 {
            item::give(&mut *db, s, a, ItemGrant { index, count: 1, star: 0, custom: 0 }, &mut rewards).await?;
        }
    }
    let mut out = view(db, a, day).await?;
    out["Reason"] = json!(reason);
    out["Items"] = json!(rewards.items);
    out["EquipItems"] = json!(rewards.equipment);
    Ok(out)
}

/// Rings given before they were equipment sit in `items`, where nothing can
/// wear them: move each to `equip_items`, keeping its item index, lock and
/// time. Runs at every start; once moved there is nothing left to do.
pub(crate) async fn adopt_rings(db: &DbPool) -> anyhow::Result<()> {
    let (first, last) = (*wedding_rings::RANGE.start(), *wedding_rings::RANGE.end());
    let mut tx = db.begin().await?;
    let moved = crate::db::query("INSERT INTO equip_items(account_id,item_index,locked,created_time) SELECT account_id,item_index,locked,COALESCE(created_time,datetime('now')) FROM items WHERE item_index BETWEEN $1 AND $2 AND count>0 AND NOT EXISTS(SELECT 1 FROM equip_items e WHERE e.account_id=items.account_id AND e.item_index=items.item_index)")
        .bind(first).bind(last).execute(&mut *tx).await?.rows_affected();
    crate::db::query("DELETE FROM items WHERE item_index BETWEEN $1 AND $2")
        .bind(first).bind(last).execute(&mut *tx).await?;
    tx.commit().await?;
    if moved > 0 {
        tracing::info!(moved, "Wedding rings moved to equipment");
    }
    Ok(())
}

fn hero(req: &Request) -> Result<i64> {
    req.text("HeroIndex").parse().map_err(|_| ServerError::InvalidRequest("BadHero".into()))
}

pub async fn get(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let a = Request::parse(&body)?.account(&s)?;
    let mut db = s.db.acquire().await?;
    Ok(Json(view(&mut db, a, today()).await?))
}

pub async fn propose(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let out = do_propose(&mut tx, a, hero(&req)?, today()).await?;
    tx.commit().await?;
    Ok(Json(out))
}

pub async fn marry(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let out = do_marry(&mut tx, &s, a, hero(&req)?, today()).await?;
    tx.commit().await?;
    Ok(Json(out))
}

#[cfg(test)]
#[path = "wedding_tests.rs"]
mod tests;
