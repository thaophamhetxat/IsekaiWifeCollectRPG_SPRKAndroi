//! Native hero ownership, appearance, and progression operations.
use crate::models::item::ItemGrant;
pub mod inn;
pub mod presets;
pub mod skill_rules;

#[cfg(test)]
mod tests;

use crate::api::{
    inventory::item::{self, n, rule},
    system::request::Request,
    tutorial::{self, Rewards},
};
use crate::{
    error::{Result, ServerError},
    models::hero::HeroInfo,
    state::AppState,
};
use axum::{body::Bytes, extract::State, Json};
use serde_json::{json, Value};
use crate::database::DbConn;
use crate::db::RowExt;
use std::collections::{BTreeMap, BTreeSet};

macro_rules! endpoints {($($name:ident),*)=>{$(pub async fn $name(State(state):State<AppState>,body:Bytes)->Result<Json<Value>> {handle(state,body,stringify!($name)).await})*};}
endpoints!(
    buy_hero_storage_slot,
    add_hero_storage_slot,
    set_hero_storage_slot,
    remove_hero_storage_slot,
    change_hero_storage_slot_name,
    use_costume_select_item,
    use_hero_growth_item,
    use_multiple_hero_select_item,
    buy_hero,
    buy_costume,
    set_costume,
    unset_costume,
    bookmark_hero,
    change_avatar_hero,
    set_hide_hero_unique_weapon,
    save_costume_storage_slot,
    set_costume_storage_slot,
    learn_hero_skill,
    upgrade_hero_skill,
    extend_hero_skill,
    get_awake_material_challenge,
    purify_hero,
    max_purify_hero,
    upgrade_hero_star,
    transcend_hero,
    learn_hero_transcend_skill,
    reset_hero_transcend_skill,
    buy_hero_transcend_skill_page,
    apply_hero_transcend_skill_page,
    learn_hero_transcend_skill_page,
    reset_hero_transcend_skill_page,
    hero_limit_break_level_up,
    hero_limit_break_exp_up,
    set_skill_rules
);

pub(crate) async fn details(db: &mut DbConn, account: i64, index: i32) -> Result<Value> {
    let s: Option<String> =
        crate::db::query_scalar("SELECT data FROM hero_details WHERE account_id=$1 AND hero_index=$2")
            .bind(account)
            .bind(index)
            .fetch_optional(db)
            .await?;
    Ok(s.map(|s| serde_json::from_str(&s))
        .transpose()
        .map_err(|e| ServerError::Internal(e.to_string()))?
        .unwrap_or(json!({})))
}
pub(crate) async fn save_details(
    db: &mut DbConn,
    account: i64,
    index: i32,
    data: &Value,
) -> Result<()> {
    crate::db::query("INSERT INTO hero_details(account_id,hero_index,data) VALUES ($1,$2,$3) ON CONFLICT(account_id,hero_index) DO UPDATE SET data=excluded.data").bind(account).bind(index).bind(data.to_string()).execute(db).await?;
    Ok(())
}
/// `save_details` for several Heroes in one statement (a battle's party).
/// Each Hero once: one statement cannot update a row twice.
pub(crate) async fn save_details_many(
    db: &mut DbConn,
    account: i64,
    details: &std::collections::BTreeMap<i32, &Value>,
) -> Result<()> {
    if details.is_empty() {
        return Ok(());
    }
    let rows: Vec<Value> = details.iter().map(|(index, data)| json!({"h":index,"d":data.to_string()})).collect();
    crate::db::query("INSERT INTO hero_details(account_id,hero_index,data) SELECT $1,CAST(json_extract(e.value,'$.h') AS INTEGER),json_extract(e.value,'$.d') FROM json_each($2) e WHERE 1 ON CONFLICT(account_id,hero_index) DO UPDATE SET data=excluded.data")
        .bind(account).bind(Value::Array(rows).to_string()).execute(db).await?;
    Ok(())
}
/// `sprk_married` of a `heroes h` row: the wedding is the Hero's `sprk_home`
/// record (api/wedding.rs). `hero_from_row` passes it on as `SprkMarried`, and
/// the client's StatCalculator adds the marriage buff to such a Hero, so every
/// hero JSON (login, battle and opponent snapshots) has to come from that row.
macro_rules! married {
    () => {
        "EXISTS(SELECT 1 FROM extension_state m WHERE m.account_id=h.account_id AND m.kind='sprk_home' AND m.idx=h.hero_index AND json_extract(m.data,'$.Married')=1) AS sprk_married"
    };
}

pub(crate) async fn info(db: &mut DbConn, account: i64, index: i32) -> Result<Value> {
    let row = crate::db::query(concat!("SELECT h.*, ", married!(), " FROM heroes h WHERE h.account_id=$1 AND h.hero_index=$2"))
        .bind(account)
        .bind(index)
        .fetch_optional(&mut *db)
        .await?
        .ok_or_else(|| rule("NoHero"))?;
    hero_from_row(&row, details(&mut *db, account, index).await?)
}

/// `info` for several heroes in one statement, in `indices` order (a missing
/// hero fails with NoHero, as `info` does).
pub(crate) async fn infos(db: &mut DbConn, account: i64, indices: &[i64]) -> Result<Vec<Value>> {
    Ok(infos_with_details(db, account, indices).await?.into_iter().map(|(info, _)| info).collect())
}

/// `infos` paired with each hero's stored details (`details`), in one
/// statement.
pub(crate) async fn infos_with_details(db: &mut DbConn, account: i64, indices: &[i64]) -> Result<Vec<(Value, Value)>> {
    let mut owned = owned_details(db, account, indices).await?;
    indices.iter().map(|index| owned.remove(index).ok_or_else(|| rule("NoHero"))).collect()
}

/// Owned heroes among `indices` with (`info`, stored `details`); heroes the
/// account does not own are absent.
pub(crate) async fn owned_details(db: &mut DbConn, account: i64, indices: &[i64]) -> Result<std::collections::HashMap<i64, (Value, Value)>> {
    let list = serde_json::to_string(indices).map_err(|e| ServerError::Internal(e.to_string()))?;
    let rows = crate::db::query(concat!("SELECT h.*, d.data AS detail_data, ", married!(), " FROM heroes h LEFT JOIN hero_details d ON d.account_id=h.account_id AND d.hero_index=h.hero_index WHERE h.account_id=$1 AND h.hero_index IN (SELECT value FROM json_each($2))"))
        .bind(account).bind(list).fetch_all(&mut *db).await?;
    rows.iter().map(|row| {
        let details: Option<String> = row.get("detail_data");
        let details = details.map(|s| serde_json::from_str(&s)).transpose()
            .map_err(|e| ServerError::Internal(e.to_string()))?.unwrap_or(json!({}));
        Ok((row.get::<i64, _>("hero_index"), (hero_from_row(row, details.clone())?, details)))
    }).collect()
}

fn hero_from_row(row: &crate::database::DbRow, details: Value) -> Result<Value> {
    let mut out = json!(HeroInfo::new(row.get("hero_id"), row.get("hero_index"), row.get("star")));
    for (wire, col) in [
        ("Level", "level"),
        ("Exp", "exp"),
        ("Transcended", "transcend"),
        ("Awakened", "awakened"),
        ("ClosenessPoint", "closeness"),
        ("UniqueWeaponId", "unique_weapon_id"),
    ] {
        out[wire] = json!(row.get::<i64, _>(col));
    }
    out["IsBookmarked"] = json!(row.get::<i64, _>("is_bookmarked") != 0);
    for i in 1..=4 {
        out[format!("SkillLevel{i}")] =
            json!(row.get::<i64, _>(format!("skill_level_{i}").as_str()));
    }
    for i in 1..=crate::models::hero::EQUIP_PARTS {
        out[format!("EquipItemSlotIndex{i}")] =
            json!(row.get::<i64, _>(format!("equip_item_slot_index_{i}").as_str()));
    }
    for (k, v) in details
        .as_object()
        .into_iter()
        .flatten()
    {
        out[k] = v.clone();
    }
    if row.get::<i64, _>("sprk_married") != 0 {
        out["SprkMarried"] = json!(1);
    }
    // Transcendence 6-9, sent with every hero JSON like SprkMarried.
    let ascend = row.get::<i64, _>("ascend");
    if ascend > 0 {
        out["SprkAscend"] = json!(ascend);
    }
    if out["TranscendSkillPage1"].is_null() {
        out["TranscendSkillPage1"] = json!("[]");
    }
    if out["ApplySkillPage"].is_null() {
        out["ApplySkillPage"] = json!(1);
    }
    Ok(out)
}
pub(crate) async fn snapshot(db: &mut DbConn, account: i64) -> Result<Vec<HeroInfo>> {
    let rows =
        crate::db::query(concat!("SELECT h.*, d.data AS detail_data, ", married!(), " FROM heroes h LEFT JOIN hero_details d ON d.account_id=h.account_id AND d.hero_index=h.hero_index WHERE h.account_id=$1 ORDER BY h.hero_id"))
            .bind(account)
            .fetch_all(&mut *db)
            .await?;
    let mut result = vec![];
    for row in rows {
        let details: Option<String> = row.get("detail_data");
        let details = details.map(|s| serde_json::from_str(&s)).transpose()
            .map_err(|e| ServerError::Internal(e.to_string()))?.unwrap_or(json!({}));
        result.push(
            serde_json::from_value(hero_from_row(&row, details)?)
                .map_err(|e| ServerError::Internal(e.to_string()))?,
        );
    }
    Ok(result)
}
pub(crate) async fn costumes(db: &mut DbConn, account: i64) -> Result<Vec<Value>> {
    Ok(crate::db::query("SELECT costume_index,created_time FROM costumes WHERE account_id=$1 ORDER BY costume_index").bind(account).fetch_all(db).await?.iter().map(|r|json!({"CostumeIndex":r.get::<i32,_>("costume_index"),"CreatedTime":r.get::<String,_>("created_time"),"ColorCostumeIndices":[]})).collect())
}
pub(crate) async fn presets(db: &mut DbConn, account: i64) -> Result<Vec<Value>> {
    let rows: Vec<String> = crate::db::query_scalar(
        "SELECT data FROM costume_presets WHERE account_id=$1 ORDER BY hero_index,slot_index",
    )
    .bind(account)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|s| serde_json::from_str(s).map_err(|e| ServerError::Internal(e.to_string())))
        .collect()
}
pub(crate) async fn currency(
    db: &mut DbConn,
    account: i64,
    kind: &str,
    amount: i64,
) -> Result<Value> {
    if matches!(kind, "Gold" | "Gem" | "PayGem") {
        return item::money(db, account, kind, amount).await;
    }
    if matches!(kind, "WorldBossPoint" | "ShakmehMiddleBossPoint" | "GuildPoint" | "GuildArenaPoint" | "EventDungeonPoint2" | "GloryPoint" | "EventGiftPoint" | "LuaPoint" | "GuildActivityPoint" | "GuildSuppressPoint" | "GuildWood" | "GuildStone" | "GuildMetal" | "RankingPoint" | "EventDungeonPoint3" | "EclipsePoint" | "ShopEventPoint" | "LimitedShopEventPoint" | "OrdealArenaPoint" | "TreasureHousePoint" | "EventOrvelPoint" | "ChallengeRaidPoint" | "CraftEventPoint" | "GrowWorldTreePoint") {
        let held=if kind=="ShakmehMiddleBossPoint" && amount<0 {crate::api::battle::entry_costs::held(db,account,"ShakmehGauge",0).await?} else {0};
        let minimum = if amount < 0 { amount.checked_neg().and_then(|v|v.checked_add(held)).ok_or_else(||rule("NotEnoughCurrency"))? } else {0};
        let maximum = i64::MAX - amount.max(0);
        // Change the stored balance when it is in range; a missing row holds 0,
        // so create it with the change when 0 is in range.
        let mut value: Option<i64> = crate::db::query_scalar("UPDATE battle_currencies SET value=value+$1 WHERE account=$2 AND kind=$3 AND value BETWEEN $4 AND $5 RETURNING value")
            .bind(amount).bind(account).bind(kind).bind(minimum).bind(maximum).fetch_optional(&mut *db).await?;
        if value.is_none() && (minimum..=maximum).contains(&0) {
            value = crate::db::query_scalar("INSERT INTO battle_currencies(account,kind,value) VALUES($1,$2,$3) ON CONFLICT DO NOTHING RETURNING value")
                .bind(account).bind(kind).bind(amount).fetch_optional(db).await?;
        }
        let value = value.ok_or_else(|| rule(&format!("NotEnough{kind}")))?;
        return Ok(json!({"CurrencyType":kind,"AddValue":amount,"NewValue":value,"AddDailyAccValue":0,"NewDailyAccValue":0}));
    }
    let col = match kind {
        "EventDungeonPoint" => "event_dungeon_point",
        "Mileage" => "mileage",
        "FriendshipPoint" => "friendship_point",
        "PvpCoin" => "pvp_coin",
        "RoyalPoint" => "royal_point",
        "RaidPoint" => "raid_point",
        _ => return Err(rule("InvalidCost")),
    };
    let held=if kind=="Mileage" && amount<0 {crate::api::battle::entry_costs::held(db,account,"Currency",7).await?} else {0};
    let value = crate::currency::user(db, account, col, amount, held).await?;
    let daily: i64 = if kind == "FriendshipPoint" {
        crate::db::query_scalar(
            "SELECT points FROM friend_daily WHERE account_id=$1 AND day=date('now')",
        )
        .bind(account)
        .fetch_optional(db)
        .await?
        .unwrap_or(0)
    } else {
        0
    };
    Ok(
        json!({"CurrencyType":kind,"AddValue":amount,"NewValue":value,"AddDailyAccValue":0,"NewDailyAccValue":daily}),
    )
}
async fn handle(state: AppState, body: Bytes, action: &str) -> Result<Json<Value>> {
    let arrays: &[&str] = match action {
        "bookmark_hero" => &["HeroIndex"],
        "learn_hero_transcend_skill_page" => &["TranscendSkills"],
        "upgrade_hero_skill" => &["SkillIndices"],
        _ => &[],
    };
    let req = Request::parse_with_integer_arrays(&body, arrays)?;
    let account = req.account(&state)?;
    let mut tx = crate::database::begin(&state.db).await?;
    item::init(&mut tx, &state, account).await?;
    match execute(&mut tx, &state, account, &req, action).await {
        Ok(v) => {
            tx.commit().await?;
            Ok(Json(v))
        }
        Err(ServerError::InvalidRequest(code)) => {
            tx.rollback().await?;
            tracing::warn!(action, account, reason = %code, "Hero request rejected");
            Ok(Json(
                json!({"BaseResult":"Success","Result":state.tables.hero_shop.result(action,&code)}),
            ))
        }
        Err(e) => Err(e),
    }
}
pub(crate) fn appearance(hero: &Value) -> Value {
    let mut r = json!({});
    for k in [
        "HeroIndex",
        "CostumeIndex",
        "HideUniqueWeapon",
        "WeaponCostumeIndex",
        "HairCostumeIndex",
        "AccessoryCostumeIndex1",
        "AccessoryCostumeIndex2",
        "AccessoryCostumeIndex3",
        "AccessoryCostumeIndex4",
        "AccessoryCostumeIndex5",
        "AccessoryCostumeIndex6",
    ] {
        r[k] = json!(n(hero, k));
    }
    if let Some(accessories) = hero.get("SprkAccessories") {
        r["SprkAccessories"] = accessories.clone();
    }
    r
}
/// Legend costumes carry their own weapon and hair. The native Dressing Room
/// previews them with Basic Weapon and basic hair (`CheckBasicHairWeaponCostume`)
/// but sends the hero's previous `HideUniqueWeapon` on Apply, so a hero that
/// showed its Unique Weapon kept rendering it (e.g. Jane's coffin over her
/// Legend spear) and both weapon rows read "Equipped". Force the Legend look
/// whenever `look` (stored details, an appearance or a preset) wears one.
pub(crate) fn apply_legend_look(state: &AppState, look: &mut Value) -> bool {
    const LEGEND: i64 = 2;
    let id = n(look, "CostumeIndex");
    let legend = i32::try_from(id).ok()
        .and_then(|id| state.tables.hero_shop.costumes.get(&id))
        .is_some_and(|c| n(c, "CostumeType") == LEGEND);
    if legend {
        look["HideUniqueWeapon"] = json!(1);
        look["WeaponCostumeIndex"] = json!(0);
        look["HairCostumeIndex"] = json!(0);
    }
    legend
}
/// Wear body costume `id` on the live hero `h` and its stored `extra` details.
fn equip_body(state: &AppState, h: &mut Value, extra: &mut Value, id: i32) {
    extra["CostumeIndex"] = json!(id);
    h["CostumeIndex"] = json!(id);
    if apply_legend_look(state, h) {
        for key in ["HideUniqueWeapon", "WeaponCostumeIndex", "HairCostumeIndex"] {
            extra[key] = h[key].clone();
        }
    }
}
fn star(state: &AppState, s: i64, t: i64) -> Result<&Value> {
    state
        .tables
        .hero_shop
        .stars
        .iter()
        .find(|v| n(v, "Star") == s && n(v, "Transcended") == t)
        .ok_or_else(|| rule("CannotTranscendMore"))
}
/// Costs of transcendence 6-9 (ascend steps 1-4).
const ASCEND_ESSENCE: i64 = 250;
const ASCEND_STONE_ITEM: i64 = 43090;
const ASCEND_STONES: [i64; 4] = [10, 15, 20, 25];
const ASCEND_PURIFY_GOLD: [i64; 4] = [1_000_000, 1_200_000, 1_400_000, 1_600_000];
/// Trial dungeons of steps 1-4 in the hero's trial chapter (10-14 are T1-T5).
const ASCEND_FIRST_DUNGEON: i64 = 15;

fn is_ascending(h: &Value) -> bool {
    n(h, "Star") == 5 && n(h, "Transcended") == 5
}

/// The next star-table row. Above T5 it is the T5 row with that step's costs, so
/// one challenge/purify/awaken flow serves every stage.
fn next_stage(state: &AppState, h: &Value) -> Result<Value> {
    if !is_ascending(h) {
        return next_star(state, h).cloned();
    }
    let step = usize::try_from(n(h, "SprkAscend")).unwrap_or(usize::MAX);
    let (&stones, &gold) = ASCEND_STONES
        .get(step)
        .zip(ASCEND_PURIFY_GOLD.get(step))
        .ok_or_else(|| rule("CannotTranscendMore"))?;
    let mut row = star(state, 5, 5)?.clone();
    row["HeroAwakeItemCount"] = json!(ASCEND_ESSENCE);
    row["HeroTranscendItemIndex"] = json!(ASCEND_STONE_ITEM);
    row["HeroTranscendItemCount"] = json!(stones);
    row["Gold"] = json!(gold);
    Ok(row)
}

/// Step n needs the previous step's level cap: 100, 120, 140 then 160.
fn ascend_ready(state: &AppState, h: &Value) -> bool {
    crate::tables::hero_level_cap(
        &state.tables.tutorials.support.hero_stars,
        5,
        5,
        n(h, "SprkAscend") as i32,
    )
    .is_some_and(|cap| n(h, "Level") >= i64::from(cap))
}

fn next_star<'a>(state: &'a AppState, h: &Value) -> Result<&'a Value> {
    let s = n(h, "Star");
    let t = n(h, "Transcended");
    star(
        state,
        if s < 5 { s + 1 } else { s },
        if s == 5 { t + 1 } else { t },
    )
}
pub(crate) async fn check_costume(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    h: &Value,
    id: i32,
) -> Result<()> {
    if id == 0 {
        return Ok(());
    }
    let c = state
        .tables
        .hero_shop
        .costumes
        .get(&id)
        .ok_or_else(|| rule("CostumeDataNotFound"))?;
    if n(c, "HeroIndex") != n(h, "HeroIndex") {
        return Err(rule("NotCorrectHero"));
    }
    if c["IsDefault"] == true {
        if n(h, "Star") < n(c, "HeroStar") || n(h, "Transcended") < n(c, "HeroTranscended") {
            return Err(rule("CannotSetCostume"));
        }
    } else {
        let owned: bool = crate::db::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM costumes WHERE account_id=$1 AND costume_index=$2)",
        )
        .bind(account)
        .bind(id)
        .fetch_one(db)
        .await?;
        if !owned {
            return Err(rule("CostumeNotOwned"));
        }
    }
    Ok(())
}
pub(crate) async fn execute(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    let table = &state.tables.hero_shop;
    let mut out = item::success();
    if action == "bookmark_hero" {
        // WWWForm omits a zero-length array entirely when clearing bookmarks.
        // Repeated fields (normalized by handle) retain the player's ordering.
        let indices: Vec<i32> = if req.text("HeroIndex").is_empty() {
            vec![]
        } else {
            serde_json::from_str(req.text("HeroIndex")).map_err(|_| rule("InvalidHeroIndex"))?
        };
        if indices.len() > 103 || indices.iter().collect::<BTreeSet<_>>().len() != indices.len() {
            return Err(rule("InvalidHeroIndex"));
        }
        for i in &indices {
            info(db, account, *i)
                .await
                .map_err(|_| rule("InvalidHeroIndex"))?;
        }
        crate::db::query("UPDATE heroes SET is_bookmarked=0 WHERE account_id=$1")
            .bind(account)
            .execute(&mut *db)
            .await?;
        let len = indices.len();
        for (pos, i) in indices.into_iter().enumerate() {
            crate::db::query("UPDATE heroes SET is_bookmarked=$1 WHERE account_id=$2 AND hero_index=$3")
                .bind((len - pos) as i32)
                .bind(account)
                .bind(i)
                .execute(&mut *db)
                .await?;
        }
        return Ok(out);
    }
    if action == "set_skill_rules" {
        return skill_rules::set(db, account, req).await;
    }
    if action.ends_with("hero_storage_slot") || action == "change_hero_storage_slot_name" {
        return crate::api::heroes::presets::execute(db, state, account, req, action).await;
    }
    if action.starts_with("use_") {
        return collection_item(db, state, account, req, action).await;
    }
    let index = item::item_index(req, "HeroIndex")?;
    let creature = table
        .heroes
        .get(&index)
        .ok_or_else(|| rule("CreatureDataNotFound"))?;
    if action == "buy_hero" {
        let id = item::item_index(req, "ItemIndex")?;
        let meta = state
            .tables
            .items
            .reward_item(id)
            .ok_or_else(|| rule("InvalidItemIndex"))?;
        // PayShopManagement selects the first native item by HeroIndex,
        // regardless of StartHeroLevel. Xerah's first item is level 40;
        // she and the fallen heroes also have level-50/T5 recruitment items.
        let native_progression = match (index, id) {
            (77, 776) => Some((40, 0)),
            (77, 1007710) | (83, 1008310) | (84, 1008410) | (85, 1008510) => Some((50, 5)),
            _ => None,
        };
        let special_recruit = native_progression.is_some();
        let (start_level, start_transcend) = native_progression
            .unwrap_or((n(creature, "StartHeroLevel").max(1), 0));
        if meta.kind != "Hero"
            || meta.hero_index != index
            || meta.star as i64 != n(creature, "StartHeroStar")
            || meta.transcend != start_transcend
            || meta.level as i64 != start_level
        {
            return Err(rule("InvalidItemIndex"));
        }
        if creature["Buyable"] != true && !(n(creature,"OpenType")==1 && special_recruit) {
            return Err(rule("InvalidItemData"));
        }
        let exists: bool = crate::db::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND hero_index=$2)",
        )
        .bind(account)
        .bind(index)
        .fetch_one(&mut *db)
        .await?;
        if exists {
            return Err(rule("HeroAlreadyExist"));
        }
        let price = table
            .prices
            .iter()
            .find(|v| {
                n(v, "Star") == n(creature, "StartHeroStar")
                    && n(v, "OpenStatus") == n(creature, "OpenStatus")
            })
            .ok_or_else(|| rule("InvalidItemData"))?;
        let gem = n(price, "BuyGem");
        if gem <= 0 || req.number("BuyGem", -1)? != gem {
            return Err(rule("InvalidPrice"));
        }
        let mut currencies = vec![currency(db, account, "Gem", -gem).await?];
        if n(price, "Mileage") > 0 {
            currencies.push(currency(db, account, "Mileage", n(price, "Mileage")).await?);
        }
        let mut rewards = Rewards::default();
        if special_recruit {
            // Shop policy: accept the native item, but recruit at ordinary
            // starting progression. Other ways of granting that item keep its stats.
            crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,star,level,transcend) SELECT $1,COALESCE(MAX(hero_id),0)+1,$2,$3,$4,0 FROM heroes WHERE account_id=$5")
                .bind(account).bind(index).bind(meta.star)
                .bind(n(creature, "StartHeroLevel").max(1)).bind(account)
                .execute(&mut *db).await?;
            rewards.team_exp_to_add = state.tables.tutorials.support.hero_stars.iter()
                .find(|v| v.star == meta.star && v.transcended == 0)
                .ok_or_else(|| rule("InvalidItemData"))?.get_hero_team_exp;
        } else {
            item::give(
                db,
                state,
                account,
                ItemGrant {
                    index: id,
                    count: 1,
                    star: 0,
                    custom: 0,
                },
                &mut rewards,
            )
            .await?;
        }
        tutorial::team_exp(db, state, account, rewards.team_exp_to_add, &mut rewards).await?;
        let mut extra = details(db, account, index).await?;
        extra["CreatedTime"] = json!(crate::clock::now().format("%Y-%m-%d %H:%M:%S").to_string());
        save_details(db, account, index, &extra).await?;
        out["CurrencyResults"] = json!(currencies);
        out["HeroResult"] = json!({"HeroInfo":info(db,account,index).await?,"TeamExpResult":rewards.team_exp.first(),"StaminaResult":null,"HeroFriendlyInfo":null});
        return Ok(out);
    }
    let mut h = info(db, account, index).await?;
    let mut extra = details(db, account, index).await?;
    match action {
        "buy_costume" => {
            let id = item::item_index(req, "CostumeIndex")?;
            let c = table
                .costumes
                .get(&id)
                .ok_or_else(|| rule("CostumeDataNotFound"))?;
            if n(c, "HeroIndex") != index as i64 {
                return Err(rule("NotCorrectHero"));
            }
            if c["Buyable"] != true {
                return Err(rule("NotForSale"));
            }
            let owned: bool = crate::db::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM costumes WHERE account_id=$1 AND costume_index=$2)",
            )
            .bind(account)
            .bind(id)
            .fetch_one(&mut *db)
            .await?;
            if owned {
                return Err(rule("AlreadyHaveCostume"));
            }
            let mut currencies = vec![];
            for kind in ["Gem", "Gold", "Mileage"] {
                let cost = n(c, &format!("ReqBuy{kind}"));
                if cost > 0 {
                    // CostumeRequesterBase copies ReqValue into all three Buy*
                    // fields. Only currencies priced by the table are payable.
                    if req.number(&format!("Buy{kind}"), 0)? != cost {
                        return Err(rule("InvalidPrice"));
                    }
                    currencies.push(currency(db, account, kind, -cost).await?);
                }
            }
            if n(c, "Mileage") > 0 {
                currencies.push(currency(db, account, "Mileage", n(c, "Mileage")).await?);
            }
            let mut ids = vec![id];
            for bonus in c["BonusCostumeIndices"].as_array().into_iter().flatten() {
                let b = bonus.as_i64().unwrap_or(0) as i32;
                if !table.costumes.contains_key(&b) {
                    return Err(rule("CostumeDataNotFound"));
                }
                ids.push(b);
            }
            for id in &ids {
                crate::db::query(
                    "INSERT INTO costumes(account_id,costume_index) VALUES ($1,$2) ON CONFLICT DO NOTHING",
                )
                .bind(account)
                .bind(id)
                .execute(&mut *db)
                .await?;
            }
            equip_body(state, &mut h, &mut extra, id);
            out["CurrencyResults"] = json!(currencies);
            out["HeroCostumeResult"] = appearance(&h);
            out["CostumeResults"] = json!(costumes(db, account)
                .await?
                .into_iter()
                .filter(|v| ids.contains(&(n(v, "CostumeIndex") as i32)))
                .collect::<Vec<_>>());
        }
        "set_costume" | "unset_costume" => {
            let id = if action == "unset_costume" {
                0
            } else {
                item::item_index(req, "CostumeIndex")?
            };
            check_costume(db, state, account, &h, id).await?;
            equip_body(state, &mut h, &mut extra, id);
            out["HeroCostumeResult"] = appearance(&h);
        }
        "change_avatar_hero" => {
            let avatar_index = req.number("AvatarHeroIndex", index as i64 * 10 + n(&h, "Star"))?;
            let avatar_costume = if avatar_index >= 10000 {
                let id =
                    i32::try_from(avatar_index - 10000).map_err(|_| rule("InvalidAvatarHeroIndex"))?;
                check_costume(db, state, account, &h, id).await?;
                id
            } else {
                if avatar_index / 10 != index as i64 || avatar_index % 10 < 1 || avatar_index % 10 > n(&h, "Star") {
                    return Err(rule("InvalidAvatarHeroIndex"));
                }
                0
            };
            crate::db::query("UPDATE user_info SET avatar_hero_index=$1 WHERE account_id=$2")
                .bind(avatar_index)
                .bind(account)
                .execute(&mut *db)
                .await?;
            let mut avatar = avatar_appearance(db, account, &h).await?;
            avatar["CostumeIndex"] = json!(avatar_costume);
            avatar["AccountId"] = json!(account);
            save_avatar_appearance(db, account, avatar_index, &avatar).await?;
            out["PlayerAvatarHeroInfo"] = avatar;
        }
        "set_hide_hero_unique_weapon" => {
            let value = req.number("HideUniqueWeapon", 0)?;
            if !(0..=1).contains(&value)
                || req.number("WeaponCpstumeIndex", 0)? != n(&h, "WeaponCostumeIndex")
            {
                return Err(rule("InvalidValue"));
            }
            extra["HideUniqueWeapon"] = json!(value);
            h["HideUniqueWeapon"] = json!(value);
            if apply_legend_look(state, &mut h) {
                extra["HideUniqueWeapon"] = json!(1);
            }
        }
        "save_costume_storage_slot" | "set_costume_storage_slot" => {
            let slot = req.number("CostumeStorageSlotIndex", 0)?;
            if !(1..=table.constant("CostumeSorageSlotMaxCount", 5)).contains(&slot) {
                return Err(rule("InvalidValue"));
            }
            let preset = if action == "save_costume_storage_slot" {
                let mut p = appearance(&h);
                p["CostumeStorageSlotIndex"] = json!(slot);
                p["Name"] = json!("");
                crate::db::query("INSERT INTO costume_presets(account_id,hero_index,slot_index,data) VALUES ($1,$2,$3,$4) ON CONFLICT(account_id,hero_index,slot_index) DO UPDATE SET data=excluded.data").bind(account).bind(index).bind(slot).bind(p.to_string()).execute(&mut *db).await?;
                p
            } else {
                let s:Option<String>=crate::db::query_scalar("SELECT data FROM costume_presets WHERE account_id=$1 AND hero_index=$2 AND slot_index=$3").bind(account).bind(index).bind(slot).fetch_optional(&mut *db).await?;
                let mut p: Value = serde_json::from_str(&s.ok_or_else(|| rule("EmptySorageSlot"))?)
                    .map_err(|_| rule("InvalidValue"))?;
                check_costume(db, state, account, &h, n(&p, "CostumeIndex") as i32).await?;
                // Presets saved before the Legend look was enforced.
                let legend = apply_legend_look(state, &mut p);
                for key in ["CostumeIndex", "HideUniqueWeapon"] {
                    extra[key] = p[key].clone();
                }
                if legend {
                    for key in ["WeaponCostumeIndex", "HairCostumeIndex"] {
                        extra[key] = p[key].clone();
                    }
                }
                p
            };
            out["CostumeStorageSlotInfo"] = preset;
        }
        "learn_hero_skill" | "upgrade_hero_skill" | "extend_hero_skill" => {
            skills(
                db,
                state,
                account,
                req,
                action,
                HeroUpdate {
                    creature,
                    hero: &h,
                    extra: &mut extra,
                    out: &mut out,
                },
            )
            .await?;
        }
        "get_awake_material_challenge"
        | "purify_hero"
        | "max_purify_hero"
        | "upgrade_hero_star"
        | "transcend_hero" => {
            progress(
                db,
                state,
                account,
                index,
                action,
                HeroUpdate {
                    creature,
                    hero: &h,
                    extra: &mut extra,
                    out: &mut out,
                },
            )
            .await?;
        }
        "hero_limit_break_level_up" | "hero_limit_break_exp_up" => {
            // Pre-Doomsday hero growth ends at level 100. Reject stale clients
            // before spending materials or changing levels/skill points.
            return Err(rule("InvalidValue"));
        }
        _ => {
            transcend_skills(
                db,
                state,
                account,
                req,
                action,
                HeroUpdate {
                    creature,
                    hero: &h,
                    extra: &mut extra,
                    out: &mut out,
                },
            )
            .await?;
        }
    }
    save_details(db, account, index, &extra).await?;
    if action.contains("transcend_skill") {
        out["Hero"] = info(db, account, index).await?;
    }
    Ok(out)
}

fn array(req: &Request, key: &str) -> Result<Vec<i64>> {
    let v: Vec<i64> = serde_json::from_str(req.text(key)).map_err(|_| rule("InvalidValue"))?;
    if v.is_empty() || v.len() > 100 {
        return Err(rule("InvalidValue"));
    }
    Ok(v)
}
struct HeroUpdate<'a> {
    creature: &'a Value,
    hero: &'a Value,
    extra: &'a mut Value,
    out: &'a mut Value,
}

async fn skills(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
    update: HeroUpdate<'_>,
) -> Result<()> {
    let HeroUpdate {
        creature: c,
        hero: h,
        extra,
        out,
    } = update;
    let table = &state.tables.hero_shop;
    if action == "extend_hero_skill" && req.number("ExtendAll", 0)? == 1 {
        return extend_all_skills(db, state, account, c, h, extra, out).await;
    }
    let ids = if action == "upgrade_hero_skill" {
        array(req, "SkillIndices")?
    } else {
        vec![req.number("SkillIndex", 0)?]
    };
    let targets = if action == "upgrade_hero_skill" {
        array(req, "TargetLevels")?
    } else {
        vec![0]
    };
    if ids.len() != targets.len() || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(rule("SkillNotFound"));
    }
    let mut gold = 0;
    let mut book: Option<i32> = None;
    let mut count = 0;
    let mut changed = false;
    for (id, target) in ids.into_iter().zip(targets) {
        let slot = (1..=5)
            .find(|i| n(c, &format!("SkillIndex{i}")) == id && id > 0)
            .ok_or_else(|| rule("SkillNotFound"))?;
        let key = format!("SkillLevel{slot}");
        let level = n(h, &key);
        if action != "upgrade_hero_skill"
            && n(h, "Level") < table.constant(&format!("ReqHeroLevelSkillSlot{slot}"), 1)
        {
            return Err(rule("TeamLevelLimit"));
        }
        let mut required = 0;
        changed |= action != "upgrade_hero_skill" || target > level;
        match action {
            "learn_hero_skill" => {
                if level > 0 {
                    return Err(rule("SkillAlreadyLearned"));
                }
                required = table.constant("ReqItemCountSkill", 10);
                extra[&key] = json!(1);
            }
            "extend_hero_skill" => {
                if level <= 0 {
                    return Err(rule("SkillNotLearned"));
                }
                let key = format!("SkillExtend{slot}");
                let next = req.number("SkillExtend", 0)?;
                if next != n(h, &key) + 1 || next > table.constant("MaxSkillExtend", 3) {
                    return Err(rule("InvalidSkillExtend"));
                }
                required = table.constant(&format!("ReqItemCountSkillExtend{next}"), 0);
                extra[&key] = json!(next);
            }
            _ => {
                if level <= 0 || target < level || target > n(h, "Level").min(91) {
                    return Err(rule("CannotUpgradeMore"));
                }
                for lev in level..target {
                    let price = table
                        .skill_prices
                        .iter()
                        .find(|v| n(v, "SlotIndex") == slot && n(v, "Level") == lev)
                        .ok_or_else(|| rule("SkillPriceNotFound"))?;
                    gold += n(price, "ReqGold");
                    required += n(price, "ReqItemCount");
                }
                extra[&key] = json!(target);
            }
        }
        if required > 0 {
            let b = table
                .books
                .iter()
                .find(|v| n(v, "TagType") == n(c, "TagType") && n(v, "Grade") == slot)
                .ok_or_else(|| rule("BookItemDataNotFound"))?;
            let id = n(b, "ItemIndex") as i32;
            if book.is_some_and(|b| b != id) {
                return Err(rule("UpgradeBookDataNotFound"));
            }
            book = Some(id);
            count += required;
        }
        if slot <= 4 {
            crate::db::query(sqlx::AssertSqlSafe(format!(
                "UPDATE heroes SET skill_level_{slot}=$1 WHERE account_id=$2 AND hero_index=$3"
            )))
            .bind(n(extra, &key).max(level))
            .bind(account)
            .bind(n(h, "HeroIndex"))
            .execute(&mut *db)
            .await?;
            extra.as_object_mut().unwrap().remove(&key);
        }
    }
    if !changed {
        return Err(rule("CannotUpgradeMore"));
    }
    if gold > 0 {
        out["CurrencyResult"] = currency(db, account, "Gold", -gold).await?;
    }
    if let Some(book) = book {
        out["ItemResult"] = item::consume(db, account, book, count as i32).await?;
    }
    Ok(())
}

/// Patched clients send `ExtendAll=1` with the native extend request to raise
/// every learned skill's tier (II-IV) as far as its own slot book allows. Each
/// slot uses a different book, so skills never compete for materials.
async fn extend_all_skills(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    c: &Value,
    h: &Value,
    extra: &mut Value,
    out: &mut Value,
) -> Result<()> {
    let table = &state.tables.hero_shop;
    let max = table.constant("MaxSkillExtend", 3);
    let mut available: BTreeMap<i32, i64> = BTreeMap::new();
    let mut spend: BTreeMap<i32, i64> = BTreeMap::new();
    let mut extends = vec![];
    for slot in 1..=4 {
        let skill = n(c, &format!("SkillIndex{slot}"));
        let key = format!("SkillExtend{slot}");
        let current = n(h, &key);
        if skill <= 0 || n(h, &format!("SkillLevel{slot}")) <= 0 || current >= max {
            continue;
        }
        let Some(book) = table
            .books
            .iter()
            .find(|v| n(v, "TagType") == n(c, "TagType") && n(v, "Grade") == slot)
        else {
            continue;
        };
        let id = n(book, "ItemIndex") as i32;
        if !available.contains_key(&id) {
            let row: Option<(i64, i64)> =
                crate::db::query_as("SELECT count, locked FROM items WHERE account_id=$1 AND item_index=$2")
                    .bind(account)
                    .bind(id)
                    .fetch_optional(&mut *db)
                    .await?;
            let held = crate::api::battle::entry_costs::held(db, account, "Item", id as i64).await?;
            available.insert(id, match row { Some((count, 0)) => (count - held).max(0), _ => 0 });
        }
        let left = available.get_mut(&id).unwrap();
        let mut next = current;
        while next < max {
            let need = table.constant(&format!("ReqItemCountSkillExtend{}", next + 1), 0);
            if need <= 0 || need > *left {
                break;
            }
            *left -= need;
            *spend.entry(id).or_default() += need;
            next += 1;
        }
        if next > current {
            extra[&key] = json!(next);
            extends.push(json!({"SkillSlotIndex": slot, "SkillIndex": skill, "SkillExtend": next}));
        }
    }
    if extends.is_empty() {
        return Err(rule("NotEnoughItem"));
    }
    let mut results = vec![];
    for (id, count) in spend {
        results.push(item::consume(db, account, id, i32::try_from(count).map_err(|_| rule("NotEnoughItem"))?).await?);
    }
    // ItemResult keeps the native single-result field populated.
    out["ItemResult"] = results[0].clone();
    out["ItemResults"] = json!(results);
    out["SkillExtends"] = json!(extends);
    Ok(())
}

async fn progress(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    index: i32,
    action: &str,
    update: HeroUpdate<'_>,
) -> Result<()> {
    let HeroUpdate {
        creature: c,
        hero: h,
        extra,
        out,
    } = update;
    let table = &state.tables.hero_shop;
    let ascending = is_ascending(h);
    let next = &next_stage(state, h)?;
    let awake = table
        .awake
        .iter()
        .find(|v| n(v, "HeroIndex") == index as i64)
        .ok_or_else(|| rule("AwakeDataNotFound"))?;
    let trans = n(h, "Star") == 5;
    let material = n(
        awake,
        &if trans {
            format!("TranscendMaterialItemIndex{}", n(h, "Transcended").min(4))
        } else {
            format!("AwakeMaterialItemIndex{}", n(h, "Star"))
        },
    ) as i32;
    match action {
        "get_awake_material_challenge" => {
            if n(h, "EnterDungeon") != 0 {
                return Err(rule("AlreadyInDungeon"));
            }
            if ascending && !ascend_ready(state, h) {
                return Err(rule("NotEnoughItem"));
            }
            let challenges = table
                .challenges
                .iter()
                .find(|v| n(v, "TagType") == n(c, "TagType"))
                .ok_or_else(|| rule("AwakeChallengeDataError"))?;
            let mut items = vec![];
            for i in 1..=3 {
                let id = n(
                    challenges,
                    &if trans {
                        format!("TranscendItemIndex{i}")
                    } else {
                        format!("ItemIndex{i}")
                    },
                );
                items.push(
                    item::consume(db, account, id as i32, n(next, "HeroAwakeItemCount") as i32)
                        .await?,
                );
            }
            if trans && n(next, "HeroTranscendItemCount") > 0 {
                items.push(
                    item::consume(
                        db,
                        account,
                        n(next, "HeroTranscendItemIndex") as i32,
                        n(next, "HeroTranscendItemCount") as i32,
                    )
                    .await?,
                );
            }
            extra["EnterDungeon"] = json!(1);
            extra["Purified"] = json!(0);
            out["ItemResults"] = json!(items);
        }
        "purify_hero" | "max_purify_hero" => {
            if n(h, "EnterDungeon") != 2 {
                return Err(rule("NotEnoughAwakeItem"));
            }
            let old = n(h, "Purified");
            let max = n(next, "MaxPurified");
            if old >= max {
                return Err(rule("AlreadyMaxPurified"));
            }
            let mut value = old;
            let mut gold = 0;
            let available: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1")
                .bind(account).fetch_one(&mut *db).await?;
            while value < max {
                // MaxPurifyPopup quotes ordinary successes only, capped by the
                // wallet. Great-success rolls apply to single purification.
                if action == "max_purify_hero" {
                    let amount = n(next, "PurifyAmount1");
                    let cost = n(next, "Gold");
                    if amount <= 0 || cost < 0 {
                        return Err(rule("AwakeDataNotFound"));
                    }
                    if gold + cost >= available {
                        break;
                    }
                    value = (value + amount).min(max);
                    gold += cost;
                    continue;
                }
                let roll = rand::random::<u32>() % 100;
                let mut weight = 0;
                let mut amount = 0;
                for i in 1..=3 {
                    weight += n(next, &format!("Rate{i}"));
                    if (roll as i64) < weight {
                        amount = n(next, &format!("PurifyAmount{i}"));
                        break;
                    }
                }
                if amount <= 0 {
                    return Err(rule("AwakeDataNotFound"));
                }
                value = (value + amount).min(max);
                gold += n(next, "Gold");
                if action == "purify_hero" {
                    break;
                }
            }
            if value == old {
                return Err(rule("NotEnoughGold"));
            }
            out["CurrencyResult"] = currency(db, account, "Gold", -gold).await?;
            let owned: i64 = crate::db::query_scalar(
                "SELECT COALESCE((SELECT count FROM items WHERE account_id=$1 AND item_index=$2),0)",
            )
            .bind(account)
            .bind(material)
            .fetch_one(&mut *db)
            .await?;
            if owned < 1 {
                return Err(rule("NotEnoughAwakeItem"));
            }
            extra["Purified"] = json!(value);
            out["PurifyResult"] = json!({"HeroIndex":index,"AddValue":value-old,"NewValue":value});
        }
        _ => {
            if (action == "transcend_hero") != trans {
                return Err(rule("NotMaxHeroStar"));
            }
            if n(h, "Purified") < n(next, "MaxPurified") || n(h, "EnterDungeon") != 2 {
                return Err(rule("NotEnoughPurified"));
            }
            out["ItemResult"] = item::consume(db, account, material, 1).await?;
            let ascend = n(h, "SprkAscend") + i64::from(ascending);
            crate::db::query("UPDATE heroes SET star=$1,transcend=$2,ascend=$3 WHERE account_id=$4 AND hero_index=$5")
                .bind(n(next, "Star"))
                .bind(n(next, "Transcended"))
                .bind(ascend)
                .bind(account)
                .bind(index)
                .execute(&mut *db)
                .await?;
            extra["Purified"] = json!(0);
            extra["EnterDungeon"] = json!(0);
            let mut r = Rewards::default();
            tutorial::team_exp(db, state, account, n(next, "AwakeHeroTeamExp"), &mut r).await?;
            out["TeamExpResult"] = json!(r.team_exp.first());
            out[if trans {
                "NewTranscended"
            } else {
                "NewHeroStar"
            }] = json!(n(next, if trans { "Transcended" } else { "Star" }));
            if ascending {
                out["SprkAscend"] = json!(ascend);
            }
        }
    }
    Ok(())
}

async fn transcend_skills(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
    update: HeroUpdate<'_>,
) -> Result<()> {
    let HeroUpdate {
        creature: c,
        hero: h,
        extra,
        out,
    } = update;
    let t = n(h, "Transcended");
    if t < 1 {
        return Err(rule("NotHeroTanscended"));
    }
    let table = &state.tables.hero_shop;
    let page = req.number("PageIndex", n(h, "ApplySkillPage").max(1))?;
    if !(1..=table.constant("MaxTranscendHeroSkillPage", 6)).contains(&page) {
        return Err(rule("PageNotFound"));
    }
    let key = format!("TranscendSkillPage{page}");
    let text = h[&key].as_str().unwrap_or("");
    if action == "buy_hero_transcend_skill_page" {
        if page == 1 || !text.is_empty() {
            return Err(rule("AlreadyHavePage"));
        }
        let cost = table.constant(&format!("AddTranscendSkillPageGem{page}"), 0);
        if cost <= 0 || req.number("BuyGem", -1)? != cost {
            return Err(rule("InvalidPrice"));
        }
        out["CurrencyResult"] = currency(db, account, "Gem", -cost).await?;
        extra[&key] = json!("[]");
        return Ok(());
    }
    if text.is_empty() && page != 1 {
        return Err(rule("NotOpenPage"));
    }
    if action == "apply_hero_transcend_skill_page" {
        extra["ApplySkillPage"] = json!(page);
        return Ok(());
    }
    let old: Vec<i64> = serde_json::from_str(if text.is_empty() { "[]" } else { text })
        .map_err(|_| rule("InvalidAction"))?;
    if action.starts_with("reset_") {
        if old.is_empty() {
            return Err(rule("SkillNotLearned"));
        }
        out["CurrencyResult"] = currency(
            db,
            account,
            "Gold",
            -table.constant("ResetTranscendSkillGold", 500000),
        )
        .await?;
        extra[&key] = json!("[]");
        return Ok(());
    }
    let choices = if action == "learn_hero_transcend_skill" {
        let code = req.number("TranscendSkill", 0)?;
        let mut v = old.clone();
        let tier = code / 10;
        let pos = code % 10;
        if c[format!("TranscendSkill{tier}")]
            .get(pos as usize)
            .and_then(Value::as_i64)
            != Some(req.number("SkillIndex", 0)?)
        {
            return Err(rule("SkillNotFound"));
        }
        v.push(code);
        v
    } else {
        let raw = array(req, "TranscendSkills")?;
        if raw.len() % 2 != 0 {
            return Err(rule("InvalidAction"));
        }
        let mut v = old.clone();
        let mut seen = BTreeSet::new();
        for pair in raw.chunks_exact(2) {
            if pair[1] != 1 || !seen.insert(pair[0]) {
                return Err(rule("InvalidAction"));
            }
            if !v.contains(&pair[0]) {
                v.push(pair[0]);
            }
        }
        v
    };
    if choices.iter().collect::<BTreeSet<_>>().len() != choices.len() {
        return Err(rule("SkillAlreadyLearned"));
    }
    // Learning only adds skills. Removing an existing choice uses the paid reset endpoint.
    if old.iter().any(|v| !choices.contains(v)) {
        return Err(rule("InvalidAction"));
    }
    let mut spent = 0;
    let mut groups = BTreeSet::new();
    for code in &choices {
        let tier = code / 10;
        let pos = code % 10;
        if tier < 1 || tier > t {
            return Err(rule("NotEnoughTranscend"));
        }
        let skills = c[format!("TranscendSkill{tier}")]
            .as_array()
            .ok_or_else(|| rule("SkillNotFound"))?;
        if pos < 0 || pos as usize >= skills.len() {
            return Err(rule("SkillNotFound"));
        }
        if tier == 3 && !groups.insert(pos / 2) {
            return Err(rule("SkillTypeAlreadyLearned"));
        }
        spent += c[format!("ReqSkillPoint{tier}")][pos as usize]
            .as_i64()
            .ok_or_else(|| rule("SkillNotFound"))?;
    }
    let total: i64 = c["GetTranscendSkillPoint"]
        .as_array()
        .into_iter()
        .flatten()
        .take(t as usize)
        .map(|v| v.as_i64().unwrap_or(0))
        .sum();
    if spent > total + n(h, "TranscendPoint") {
        return Err(rule("NotEnoughSkillPoint"));
    }
    extra[&key] = json!(json!(choices).to_string());
    Ok(())
}
/// Trial battles have no normal campaign rewards. The challenge grants one purification essence.
pub(crate) async fn trial(
    state: &AppState,
    account: i64,
    chapter: i32,
    dungeon: i32,
    end: Option<bool>,
) -> Result<Option<Value>> {
    let Some(awake) = state
        .tables
        .hero_shop
        .awake
        .iter()
        .find(|v| n(v, "AwakeChapter") == chapter as i64)
    else {
        return Ok(None);
    };
    let index = n(awake, "HeroIndex") as i32;
    let mut tx = crate::database::begin(&state.db).await?;
    item::init(&mut tx, state, account).await?;
    let h = info(&mut tx, account, index).await?;
    let mut extra = details(&mut tx, account, index).await?;
    let stage_dungeon = if is_ascending(&h) {
        let step = n(&h, "SprkAscend");
        if step >= ASCEND_STONES.len() as i64 {
            return Err(rule("InvalidDungeon"));
        }
        ASCEND_FIRST_DUNGEON + step
    } else if n(&h, "Star") == 5 {
        n(awake, &format!("TranscendDungeon{}", n(&h, "Transcended")))
    } else {
        n(awake, &format!("AwakeDungeon{}", n(&h, "Star")))
    };
    // The native boss window permits re-entry while this stage is open,
    // including after a victory. Preserve any existing purification progress.
    if stage_dungeon != dungeon as i64 || !matches!(n(&h, "EnterDungeon"),1|2) {
        return Err(rule("InvalidDungeon"));
    }
    let mut result = item::success();
    if let Some(won) = end {
        if extra["TrialStarted"] != true {
            return Err(rule("InvalidDungeon"));
        }
        extra["TrialStarted"] = json!(false);
        if won {
            let suffix = if n(&h, "Star") == 5 {
                format!("TranscendMaterialItemIndex{}", n(&h, "Transcended").min(4))
            } else {
                format!("AwakeMaterialItemIndex{}", n(&h, "Star"))
            };
            let mut rewards = Rewards::default();
            item::give(
                &mut tx,
                state,
                account,
                ItemGrant {
                    index: n(awake, &suffix) as i32,
                    count: 1,
                    star: 0,
                    custom: 0,
                },
                &mut rewards,
            )
            .await?;
            extra["EnterDungeon"] = json!(2);
            result["ItemResults"] = json!(rewards.items);
        }
    } else {
        extra["TrialStarted"] = json!(true);
    }
    save_details(&mut tx, account, index, &extra).await?;
    // EndCampaign.HeroInfos means acquired heroes, not an existing hero's trial state.
    // The client enables purification from the awarded material in ItemResults.
    tx.commit().await?;
    Ok(Some(result))
}

async fn avatar_appearance(db: &mut DbConn, account: i64, h: &Value) -> Result<Value> {
    let mut out = appearance(h);
    out["SprkAccessories"] = json!(crate::api::extensions::cosmetics::equipped_accessories(db, account, h).await?);
    // RenderFacadeBuilder also uses awakening rank and equipped weapon/soul
    // effects. Save item values, not inventory IDs that can later be changed.
    let slots: Vec<i64> = (1..=10).map(|slot| n(h, &format!("EquipItemSlotIndex{slot}"))).collect();
    let rows = crate::db::query("SELECT * FROM equip_items WHERE account_id=$1 ORDER BY slot_index")
        .bind(account).fetch_all(&mut *db).await?;
    let mut equipment = Vec::new();
    for slot in slots.into_iter().filter(|slot| *slot > 0) {
        if let Some(row) = rows.iter().find(|row| row.get::<i64, _>("slot_index") == slot) {
            let mut item = json!(crate::models::equip::EquipItemInfo::from_row(row));
            item["SoulWeaponInfo"] = crate::api::extensions::get(db, account, "soul", slot).await?;
            equipment.push(item);
        }
    }
    out["SprkLobbyRenderInfo"] = json!({"Star":n(h,"Star"),"Equipment":equipment});
    let accessories = crate::api::extensions::list(db, account, "accessory").await?;
    // The native PlayerAvatarHeroInfo carries four slots and serialized transforms.
    for slot in 1..=4 {
        let id = n(h, &format!("AccessoryCostumeIndex{slot}"));
        out[format!("PositionInfo{slot}")] = accessories
            .iter()
            .find(|v| id > 0 && n(v, "HeroIndex") == n(h, "HeroIndex") && n(v, "AccessoryCostumeIndex") == id)
            .and_then(|v| v["PositionInfo"].as_str())
            .map_or_else(|| json!(""), |v| json!(v));
    }
    Ok(out)
}

async fn save_avatar_appearance(
    db: &mut DbConn,
    account: i64,
    avatar_index: i64,
    appearance: &Value,
) -> Result<()> {
    // Zero is an explicit normal cosmetic, not a fallback to equipped gear.
    // Store the complete wire appearance, including empty accessory slots and
    // serialized transforms. Later equipment/position edits never rebuild it.
    crate::db::query("INSERT INTO lobby_appearance(account_id,avatar_hero_index,costume_index,hair_costume_index,weapon_costume_index,hide_unique_weapon,snapshot) VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT(account_id) DO UPDATE SET avatar_hero_index=excluded.avatar_hero_index,costume_index=excluded.costume_index,hair_costume_index=excluded.hair_costume_index,weapon_costume_index=excluded.weapon_costume_index,hide_unique_weapon=excluded.hide_unique_weapon,snapshot=excluded.snapshot")
        .bind(account).bind(avatar_index).bind(n(appearance, "CostumeIndex"))
        .bind(n(appearance, "HairCostumeIndex")).bind(n(appearance, "WeaponCostumeIndex"))
        .bind(n(appearance, "HideUniqueWeapon")).bind(appearance.to_string()).execute(db).await?;
    Ok(())
}

pub(crate) async fn avatar_info(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
) -> Result<Value> {
    let avatar: i64 =
        crate::db::query_scalar("SELECT avatar_hero_index FROM user_info WHERE account_id=$1")
            .bind(account)
            .fetch_one(&mut *db)
            .await?;
    let saved = crate::db::query("SELECT * FROM lobby_appearance WHERE account_id=$1 AND avatar_hero_index=$2")
        .bind(account).bind(avatar).fetch_optional(&mut *db).await?;
    let previous: Option<Value> = saved.as_ref().and_then(|row| row.get::<Option<String>, _>("snapshot"))
        .map(|snapshot| serde_json::from_str(&snapshot)).transpose()
        .map_err(|e| ServerError::Internal(e.to_string()))?;
    if let Some(snapshot) = &previous {
        if snapshot.get("SprkLobbyRenderInfo").is_some() {
            return Ok(snapshot.clone());
        }
    }
    // Modern avatar IDs encode hero/star, or 10000 + costume index.
    let index = if avatar >= 10000 {
        state
            .tables
            .hero_shop
            .costumes
            .get(&((avatar - 10000) as i32))
            .map(|c| n(c, "HeroIndex") as i32)
            .unwrap_or(1)
    } else if avatar >= 10 {
        (avatar / 10) as i32
    } else {
        avatar.max(1) as i32
    };
    let h = info(db, account, index).await?;
    let mut out = avatar_appearance(db, account, &h).await?;
    if let Some(previous) = previous {
        let render_info = out["SprkLobbyRenderInfo"].take();
        out = previous;
        out["SprkLobbyRenderInfo"] = render_info;
    }
    out["AccountId"] = json!(account);
    out["CostumeIndex"] = json!(if avatar >= 10000 { avatar - 10000 } else { 0 });
    if let Some(saved) = saved {
        for (key, column) in [
            ("CostumeIndex", "costume_index"), ("HairCostumeIndex", "hair_costume_index"),
            ("WeaponCostumeIndex", "weapon_costume_index"), ("HideUniqueWeapon", "hide_unique_weapon"),
        ] {
            out[key] = json!(saved.get::<i64, _>(column));
        }
    }
    // Freeze first-login accessories for older snapshots while preserving any
    // previously saved body/hair/weapon values. Earlier accessories are unknown.
    save_avatar_appearance(db, account, avatar, &out).await?;
    Ok(out)
}
pub(crate) async fn bookmarks(db: &mut DbConn, account: i64) -> Result<Value> {
    let ids:Vec<i32>=crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1 AND is_bookmarked>0 ORDER BY is_bookmarked DESC,hero_id").bind(account).fetch_all(db).await?;
    Ok(
        json!({"AccountId":account,"BookMarkHeroIndices":ids.iter().map(|i|i.to_string()).collect::<Vec<_>>().join(",")}),
    )
}

pub(crate) async fn recruit_at(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    index: i32,
    s: i64,
    level: i64,
    t: i64,
) -> Result<Value> {
    let c = state
        .tables
        .hero_shop
        .heroes
        .get(&index)
        .ok_or_else(|| rule("HeroDataNotFound"))?;
    let s = if s > 0 { s } else { n(c, "StartHeroStar") };
    let level = level.max(1);
    star(state, s, t)?;
    let result=crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,star,level,transcend) SELECT $1,COALESCE(MAX(hero_id),0)+1,$2,$3,$4,$5 FROM heroes WHERE account_id=$6 HAVING NOT EXISTS(SELECT 1 FROM heroes WHERE account_id=$7 AND hero_index=$8)").bind(account).bind(index).bind(s).bind(level).bind(t).bind(account).bind(account).bind(index).execute(&mut *db).await?;
    if result.rows_affected() != 1 {
        return Err(rule("HeroAlreadyExist"));
    }
    let mut r = Rewards::default();
    tutorial::team_exp(
        db,
        state,
        account,
        n(star(state, s, t)?, "GetHeroTeamExp"),
        &mut r,
    )
    .await?;
    Ok(json!({"HeroInfo":info(db,account,index).await?,"TeamExpResult":r.team_exp.first()}))
}
async fn collection_item(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    let id = item::item_index(req, "ItemIndex")?;
    let table = &state.tables.hero_shop;
    let mut out = item::success();
    let mut rewards = Rewards::default();
    let mut heroes = vec![];
    let consumed = item::consume(db, account, id, 1).await?;
    if action == "use_costume_select_item" {
        let selector = table
            .costume_selectors
            .iter()
            .find(|v| n(v, "ItemIndex") == id as i64)
            .ok_or_else(|| rule("ItemDataNotFound"))?;
        if n(selector, "CostumeSelectItemType") != 0 {
            return Err(rule("ItemTypeMismatch"));
        }
        let choices: Vec<i32> = table
            .costumes
            .iter()
            .filter(|(_, c)| {
                selector["CostumeIndices"]
                    .as_array()
                    .is_some_and(|v| v.contains(&c["CostumeIndex"]))
                    || selector["CostumeCategories"].as_array().is_some_and(|v| {
                        // Native GetDataByGroup uses the exact group ID (Preppy,
                        // Preppy2, ...), not its shared display category (PREPPY).
                        v.contains(&c["Group"])
                            && !(c["BonusCostumeIndices"].as_array().is_some_and(|b| !b.is_empty())
                                && c["MainIndex"] != c["CostumeIndex"])
                    })
            })
            .map(|(id, _)| *id)
            .collect();
        if choices.is_empty() {
            return Err(rule("CostumeDataNotFound"));
        }
        let owned = costumes(db, account).await?;
        if req.text("GetOtherReward").eq_ignore_ascii_case("true") {
            if choices
                .iter()
                .any(|i| !owned.iter().any(|v| n(v, "CostumeIndex") == *i as i64))
            {
                return Err(rule("AllCostumeNotOwned"));
            }
            item::reward(
                db,
                state,
                account,
                n(selector, "AllOwnedRewardIndex") as i32,
                &mut rewards,
            )
            .await?;
        } else {
            let selected = item::item_index(req, "CostumeIndex")?;
            if !choices.contains(&selected) {
                return Err(rule("CostumeDataNotFound"));
            }
            if owned
                .iter()
                .any(|v| n(v, "CostumeIndex") == selected as i64)
            {
                return Err(rule("AlreadyHaveCostume"));
            }
            if matches!(id, 600035 | 600100) {
                let hero_index=n(&table.costumes[&selected],"HeroIndex") as i32;
                info(db,account,hero_index).await?;
            }
            crate::db::query("INSERT INTO costumes(account_id,costume_index) VALUES ($1,$2)")
                .bind(account)
                .bind(selected)
                .execute(&mut *db)
                .await?;
            out["CostumeResults"] = json!(costumes(db, account)
                .await?
                .into_iter()
                .filter(|v| n(v, "CostumeIndex") == selected as i64)
                .collect::<Vec<_>>());
        }
        out["ItemResult"] = consumed;
    } else if action == "use_hero_growth_item" {
        let row = table
            .growth_items
            .iter()
            .find(|v| n(v, "ItemIndex") == id as i64)
            .ok_or_else(|| rule("HeroGrowthDataNotFound"))?;
        let selected = item::item_index(req, "HeroIndex")?;
        let choices = row["HeroIndices"]
            .as_array()
            .ok_or_else(|| rule("HeroGrowthDataNotFound"))?;
        if req.text("GetOtherReward").eq_ignore_ascii_case("true") {
            for i in choices {
                let h = info(db, account, i.as_i64().unwrap_or(0) as i32).await?;
                if n(&h, "Star") < n(row, "HeroStar")
                    || n(&h, "Level") < n(row, "HeroLevel")
                    || n(&h, "Transcended") < n(row, "HeroTranscend")
                {
                    return Err(rule("AllHeroNotOwned"));
                }
            }
            item::reward(
                db,
                state,
                account,
                n(row, "AllGrowthRewardIndex") as i32,
                &mut rewards,
            )
            .await?;
        } else {
            if !choices.contains(&json!(selected)) {
                return Err(rule("HeroNotSelectable"));
            }
            let h = info(db, account, selected).await?;
            let s = n(&h, "Star").max(n(row, "HeroStar"));
            let t = n(&h, "Transcended").max(n(row, "HeroTranscend"));
            let level = n(&h, "Level").max(n(row, "HeroLevel"));
            if s == n(&h, "Star") && t == n(&h, "Transcended") && level == n(&h, "Level") {
                return Err(rule("HeroNotSelectable"));
            }
            let mut exp = 0;
            for v in &table.stars {
                let stage = (n(v, "Star"), n(v, "Transcended"));
                if stage > (n(&h, "Star"), n(&h, "Transcended")) && stage <= (s, t) {
                    exp += n(v, "AwakeHeroTeamExp");
                }
            }
            crate::db::query("UPDATE heroes SET star=$1,transcend=$2,level=$3,exp=CASE WHEN level<$4 THEN 0 ELSE exp END WHERE account_id=$5 AND hero_index=$6").bind(s).bind(t).bind(level).bind(level).bind(account).bind(selected).execute(&mut *db).await?;
            let mut d = details(db, account, selected).await?;
            d["EnterDungeon"] = json!(0);
            d["Purified"] = json!(0);
            save_details(db, account, selected, &d).await?;
            tutorial::team_exp(db, state, account, exp, &mut rewards).await?;
            out["HeroResult"] = info(db, account, selected).await?;
            out["TeamExpResult"] = json!(rewards.team_exp.first());
        }
        rewards.items.push(consumed);
    } else {
        let row = table
            .multi_hero_items
            .iter()
            .find(|v| n(v, "ItemIndex") == id as i64)
            .ok_or_else(|| rule("ItemDataNotFound"))?;
        let mut selected_all = BTreeSet::new();
        for (side, no) in [("Left", 1), ("Right", 2)] {
            let choices = row[format!("HeroIndices{no}")]
                .as_array()
                .ok_or_else(|| rule("ItemDataNotFound"))?;
            if req
                .text(&format!("{side}AllOwnedReward"))
                .eq_ignore_ascii_case("true")
            {
                for i in choices {
                    info(db, account, i.as_i64().unwrap_or(0) as i32).await?;
                }
                item::reward(
                    db,
                    state,
                    account,
                    n(row, &format!("AllOwnedRewardIndex{no}")) as i32,
                    &mut rewards,
                )
                .await?;
            } else {
                let ids = array(req, &format!("{side}HeroIndices"))?;
                if ids.len() != 1
                    || !choices.contains(&json!(ids[0]))
                    || !selected_all.insert(ids[0])
                {
                    return Err(rule("HeroNotSelectable"));
                }
                heroes.push(
                    recruit_at(
                        db,
                        state,
                        account,
                        ids[0] as i32,
                        n(row, "HeroStar"),
                        n(row, "HeroLevel"),
                        n(row, "HeroTranscend"),
                    )
                    .await?,
                );
            }
        }
        rewards.items.push(consumed);
        out["HeroResults"] = json!(heroes);
    }
    out["CurrencyResults"] = json!(rewards.currencies);
    out["ItemResults"] = json!(rewards.items);
    out["EquipItemResults"] = json!(rewards.equipment);
    out["ItemUseResults"] = json!([]);
    Ok(out)
}
