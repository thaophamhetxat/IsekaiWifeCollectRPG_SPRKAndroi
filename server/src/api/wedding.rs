//! SPRK Lễ đường: proposing to and marrying the Heroes of the Nhà room.
//!
//! `/sprk/wedding/get` returns who can be proposed to, who waits for the
//! wedding and who is married; `propose` and `marry` are the two buttons.
//! `ring_info` and `ring_level_up` are the ring's awakening screen: its level is
//! raised with Linh hồn tình yêu kết tinh and gold. The wife's Điểm tình nghĩa
//! (home.rs) is still earned and kept, but no longer spent on the ring.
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
        // Her ring is given below in this same transaction (or she holds it already).
        f.state[RING_GIVEN] = json!(true);
        f.save(&mut *db, a).await?;
        set_fiancee(&mut *db, a, 0).await?;
        let index = wedding_rings::index(hero);
        if held(&mut *db, a, index).await? == 0 {
            item::give(&mut *db, s, a, ItemGrant { index, count: 1, star: 0, custom: 0 }, &mut rewards).await?;
            for ring in rewards.equipment.iter_mut().filter(|e| e.item_index == index) {
                roll_ring(&mut *db, a, i64::from(ring.slot_index)).await?;
                *ring = extensions::equip(&mut *db, a, i64::from(ring.slot_index)).await?;
            }
        }
    }
    let mut out = view(db, a, day).await?;
    out["Reason"] = json!(reason);
    out["Items"] = json!(rewards.items);
    out["EquipItems"] = json!(rewards.equipment);
    Ok(out)
}

/// The wife's record says her own ring was given (`do_marry`, `backfill_rings`).
pub(crate) const RING_GIVEN: &str = "RingGiven";

/// How many of this ring the account holds. The items row is where rings
/// lived before they were equipment.
async fn held(db: &mut DbConn, a: i64, index: i32) -> Result<i64> {
    Ok(crate::db::query_scalar("SELECT (SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index=$2)+(SELECT COALESCE(SUM(count),0) FROM items WHERE account_id=$1 AND item_index=$2)")
        .bind(a).bind(index).fetch_one(db).await?)
}

/// Prompt 7: every wife gets her own ring exactly once. A wife married without
/// `RingGiven` in her record gets one ring (level 1, rolled stats) if she has
/// none, and the mark either way, so running again gives nothing; a wife who
/// already holds her ring (Seria's 9910055) keeps it untouched. The ring goes
/// to the bag without a reward popup. Runs at every start, after `adopt_rings`.
pub(crate) async fn backfill_rings(db: &DbPool) -> anyhow::Result<()> {
    let mut tx = db.begin().await?;
    let records: Vec<(i64, i64, String)> = crate::db::query_as("SELECT account_id,idx,data FROM extension_state WHERE kind=$1 AND idx>0")
        .bind(KIND).fetch_all(&mut *tx).await?;
    let (mut given, mut marked) = (0, 0);
    for (a, hero, data) in records {
        let Ok(mut state) = serde_json::from_str::<Value>(&data) else { continue };
        let index = wedding_rings::index(hero);
        if state["Married"] != true || state[RING_GIVEN] == true || !wedding_rings::is(index) {
            continue;
        }
        if held(&mut tx, a, index).await? == 0 {
            let slot: i64 = crate::db::query_scalar("INSERT INTO equip_items(account_id,item_index,created_time) VALUES($1,$2,datetime('now')) RETURNING slot_index")
                .bind(a).bind(index).fetch_one(&mut *tx).await?;
            roll_ring(&mut tx, a, slot).await?;
            given += 1;
        }
        state[RING_GIVEN] = json!(true);
        extensions::put(&mut tx, a, KIND, hero, &state).await?;
        marked += 1;
    }
    tx.commit().await?;
    if marked > 0 {
        tracing::info!(given, marked, "Wedding rings given to wives married without one");
    }
    Ok(())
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
    // Rings from before they had stats (Seria's) get theirs once.
    let unrolled: Vec<(i64, i64)> = crate::db::query_as("SELECT account_id,slot_index FROM equip_items WHERE item_index BETWEEN $1 AND $2 AND enchant_option_index_1=0")
        .bind(first).bind(last).fetch_all(&mut *tx).await?;
    for (a, slot) in &unrolled {
        roll_ring(&mut tx, *a, *slot).await?;
    }
    tx.commit().await?;
    if moved > 0 || !unrolled.is_empty() {
        tracing::info!(moved, rolled = unrolled.len(), "Wedding rings moved to equipment / given stats");
    }
    Ok(())
}

/// Gives a ring its main stat and sub line (wedding_rings::roll) and level 1.
/// Only a ring without them is touched: running again never rerolls.
pub(crate) async fn roll_ring(db: &mut DbConn, a: i64, slot: i64) -> Result<bool> {
    let [main, main_value, sub, sub_value] = wedding_rings::roll(&mut rand::rng());
    let done = crate::db::query("UPDATE equip_items SET level=CASE WHEN level<1 THEN 1 ELSE level END,enchant_option_index_1=$1,enchant_option_step_1=$2,enchant_option_index_2=$3,enchant_option_step_2=$4 WHERE account_id=$5 AND slot_index=$6 AND item_index BETWEEN $7 AND $8 AND enchant_option_index_1=0")
        .bind(main).bind(main_value).bind(sub).bind(sub_value).bind(a).bind(slot)
        .bind(*wedding_rings::RANGE.start()).bind(*wedding_rings::RANGE.end())
        .execute(db).await?;
    Ok(done.rows_affected() == 1)
}

/// A ring the account holds (worn or in the bag): its row and the wife who gave it.
async fn ring(db: &mut DbConn, a: i64, slot: i64) -> Result<(crate::models::equip::EquipItemInfo, i64)> {
    let row = crate::db::query("SELECT * FROM equip_items WHERE account_id=$1 AND slot_index=$2")
        .bind(a).bind(slot).fetch_optional(&mut *db).await?
        .ok_or_else(|| ServerError::InvalidRequest("EquipItemNotFound".into()))?;
    let eq = crate::models::equip::EquipItemInfo::from_row(&row);
    if !wedding_rings::is(eq.item_index) {
        return Err(ServerError::InvalidRequest("NotRing".into()));
    }
    let hero = i64::from(eq.item_index) - (*wedding_rings::RANGE.start() - 1);
    Ok((eq, hero))
}

async fn material_count(db: &mut DbConn, a: i64) -> Result<i64> {
    let held: i64 = crate::db::query_scalar("SELECT COALESCE(SUM(count),0) FROM items WHERE account_id=$1 AND item_index=$2")
        .bind(a).bind(wedding_rings::MATERIAL).fetch_one(&mut *db).await?;
    Ok(held)
}

/// The ring panel: level, the material and gold held and what the next level
/// costs (0 at the top). `Bond` is the wife's Điểm tình nghĩa, shown only.
async fn ring_view(db: &mut DbConn, a: i64, slot: i64, day: i64) -> Result<Value> {
    let (eq, hero) = ring(&mut *db, a, slot).await?;
    let f = Friendship::load(&mut *db, a, hero, day).await?;
    let level = i64::from(eq.level).max(1);
    let (stones, gold) = wedding_rings::cost(level).unwrap_or((0, 0));
    Ok(json!({"BaseResult": "Success", "Result": "Success", "SprkRing": 1, "HeroIndex": hero, "Level": level,
        "MaxLevel": wedding_rings::MAX_LEVEL, "Bond": f.bond(), "Material": material_count(db, a).await?,
        "MaterialItemIndex": wedding_rings::MATERIAL, "CostMaterial": stones, "CostGold": gold,
        "Gold": spendable_gold(db, a).await?, "EquipItem": eq, "Reason": ""}))
}

/// Gold not held back for a battle's entry cost (the same rule as home.rs gifts).
async fn spendable_gold(db: &mut DbConn, a: i64) -> Result<i64> {
    let held = crate::api::battle::entry_costs::held(&mut *db, a, "Currency", 3).await?;
    let gold: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *db).await?;
    Ok((gold - held).max(0))
}

/// One level up: the material and the gold are taken in the caller's
/// transaction with the level, or nothing changes and `Reason` says why.
async fn do_level_up(db: &mut DbConn, a: i64, slot: i64, day: i64) -> Result<Value> {
    let view = ring_view(&mut *db, a, slot, day).await?;
    let (level, gold, stones) = (n(&view, "Level"), n(&view, "CostGold"), n(&view, "CostMaterial"));
    let reason = if wedding_rings::cost(level).is_none() {
        "MaxLevel"
    } else if n(&view, "Gold") < gold {
        "NotEnoughGold"
    } else if n(&view, "Material") < stones {
        "NotEnoughMaterial"
    } else {
        ""
    };
    if !reason.is_empty() {
        let mut out = view;
        out["Reason"] = json!(reason);
        return Ok(out);
    }
    let held = crate::api::battle::entry_costs::held(&mut *db, a, "Currency", 3).await?;
    let paid = crate::db::query("UPDATE user_info SET gold=gold-$1 WHERE account_id=$2 AND gold-$3>=$1")
        .bind(gold).bind(a).bind(held).execute(&mut *db).await?;
    if paid.rows_affected() != 1 {
        return Err(ServerError::InvalidRequest("NotEnoughGold".into()));
    }
    let used = item::consume(&mut *db, a, wedding_rings::MATERIAL, stones as i32).await?;
    crate::db::query("UPDATE equip_items SET level=$1 WHERE account_id=$2 AND slot_index=$3")
        .bind(level + 1).bind(a).bind(slot).execute(&mut *db).await?;
    let mut out = ring_view(db, a, slot, day).await?;
    let new_gold: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *db).await?;
    out["ItemResults"] = json!([used]);
    out["GoldResult"] = json!({"AddValue": -gold, "AddBoosterValue": 0, "NewValue": new_gold});
    out["LevelUp"] = json!(true);
    Ok(out)
}

/// A won PvE battle with a married Hero in the party gives one Linh hồn tình
/// yêu kết tinh, however many wives fought. `campaign::end_inner` calls this
/// once per run (its `completed` flag stops a second ending from paying again).
pub(crate) async fn battle_reward(db: &mut DbConn, s: &AppState, a: i64, party: &[i64], out: &mut Value) -> Result<()> {
    let mut married = false;
    for hero in party {
        if crate::api::extensions::get(&mut *db, a, KIND, *hero).await?["Married"] == true {
            married = true;
            break;
        }
    }
    if !married {
        return Ok(());
    }
    let mut rewards = Rewards { mail_overflow: true, ..Rewards::default() };
    item::give(&mut *db, s, a, ItemGrant { index: wedding_rings::MATERIAL, count: 1, star: 0, custom: 0 }, &mut rewards).await?;
    let granted = item::reward_response(db, s, a, rewards).await?;
    let added = granted["ItemResults"].as_array().cloned().unwrap_or_default();
    if !out["ItemResults"].is_array() {
        out["ItemResults"] = json!([]);
    }
    if let Some(list) = out["ItemResults"].as_array_mut() {
        list.extend(added);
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

fn slot(req: &Request) -> Result<i64> {
    req.text("EquipItemSlotIndex").parse().map_err(|_| ServerError::InvalidRequest("BadSlot".into()))
}

pub async fn ring_info(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let mut db = s.db.acquire().await?;
    Ok(Json(ring_view(&mut db, a, slot(&req)?, today()).await?))
}

pub async fn ring_level_up(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let out = do_level_up(&mut tx, a, slot(&req)?, today()).await?;
    tx.commit().await?;
    Ok(Json(out))
}

#[cfg(test)]
#[path = "wedding_tests.rs"]
mod tests;
