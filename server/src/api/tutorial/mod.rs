//! Client-driven tutorial completion with atomic, replayable rewards.
use crate::api::battle::campaign_handlers::CurrencyResultInfo3;
use crate::models::item::ItemGrant;
use crate::{
    error::{Result, ServerError},
    models::equip::EquipItemInfo,
    state::AppState,
    tables::{add_exp, parse_item_code, TutorialDefinition},
};
use axum::{
    extract::{Form, State},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use crate::database::DbConn;
use crate::db::RowExt;
use std::collections::BTreeSet;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TutorialRequest {
    pub session_id: Option<String>,
    pub session_key: Option<String>,
    pub tutorial_index: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TutorialInfo {
    pub tutorial_index: i32,
    pub completed_time: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct TutorialResponse {
    pub base_result: &'static str,
    pub result: &'static str,
}

fn account(state: &AppState, req: &TutorialRequest) -> Result<i64> {
    let key = req
        .session_key
        .as_ref()
        .or(req.session_id.as_ref())
        .ok_or(ServerError::SessionExpired)?;
    state
        .get_session(key)
        .map(|session| session.account_id)
        .ok_or(ServerError::SessionExpired)
}

fn definition<'a>(
    state: &'a AppState,
    req: &TutorialRequest,
) -> Result<(i32, &'a TutorialDefinition)> {
    let index = req
        .tutorial_index
        .ok_or_else(|| ServerError::InvalidRequest("TutorialIndex is required".into()))?;
    state
        .tables
        .tutorials
        .get(index)
        .map(|data| (index, data))
        .ok_or_else(|| ServerError::InvalidRequest(format!("Unknown tutorial {index}")))
}

pub async fn begin_tutorial(
    State(state): State<AppState>,
    Form(req): Form<TutorialRequest>,
) -> Result<Json<TutorialResponse>> {
    let account_id = account(&state, &req)?;
    let (index, _) = definition(&state, &req)?;
    // Beginning a sequence is not evidence that its scripted battle has been won.
    crate::db::query("INSERT INTO tutorial_progress (account_id, tutorial_index) VALUES ($1, $2) ON CONFLICT(account_id, tutorial_index) DO NOTHING")
        .bind(account_id).bind(index).execute(&state.db).await?;
    Ok(Json(TutorialResponse {
        base_result: "Success",
        result: "Success",
    }))
}

#[derive(Default)]
pub(crate) struct Rewards {
    pub(crate) mail_overflow: bool,
    /// With `mail_overflow`: the bag reached capacity during this batch. A
    /// batch only adds equipment, so later drops overflow without recounting.
    pub(crate) bag_full: bool,
    /// With `mail_overflow`: the main bag's free slots after the last counted
    /// grant and `equipment.len()` then. A batch only adds equipment, so a
    /// later grant subtracts its own pieces instead of recounting the bag
    /// (recounted when other equipment joined the batch meanwhile).
    pub(crate) bag_free: Option<(i64, usize)>,
    /// With `mail_overflow`: this batch's overflow mail and its equipment, so
    /// further drops join it (up to OVERFLOW_MAIL_EQUIPMENT) instead of one mail each.
    pub(crate) overflow_mail: Option<(i64, Vec<EquipItemInfo>)>,
    pub(crate) pets: Vec<Value>,
    pub(crate) currencies: Vec<Value>,
    pub(crate) items: Vec<Value>,
    pub(crate) equipment: Vec<EquipItemInfo>,
    pub(crate) equipment_boosts: Vec<Value>,
    pub(crate) heroes: BTreeSet<i32>,
    pub(crate) team_exp: Vec<Value>,
    pub(crate) team_exp_to_add: i64,
    pub(crate) dungeons: Vec<Value>,
    /// Set by a package batch (`inventory::PackageRewards`): equipment takes a
    /// reserved slot and its row is inserted later with the batch's others.
    pub(crate) deferred_equipment: Option<DeferredEquipment>,
}

/// Equipment rows a package batch inserts together (`insert_equipment`). Each
/// piece takes a slot index reserved from the identity sequence, so its
/// results (and loot boost entries) are complete before the row exists.
#[derive(Default)]
pub(crate) struct DeferredEquipment {
    /// Reserved, unused slot indices (next last). Unused ones become gaps.
    slots: Vec<i64>,
    pub(crate) pending: Vec<EquipItemInfo>,
}
const RESERVED_SLOTS: i64 = 64;

/// Insert `pieces` (with their reserved slot indices) in one statement, with
/// the columns `equipment` writes, in slot (= roll) order; the row triggers
/// run per piece as before.
pub(crate) async fn insert_equipment(db: &mut DbConn, account_id: i64, pieces: &[EquipItemInfo]) -> Result<()> {
    if pieces.is_empty() { return Ok(()); }
    let rows: Vec<Value> = pieces.iter().map(|e| json!({
        "slot_index": e.slot_index, "item_index": e.item_index, "star": e.star, "level": e.level, "exp": e.exp,
        "option_index_1": e.option_index_1, "option_step_1": e.option_step_1, "option_index_2": e.option_index_2, "option_step_2": e.option_step_2,
        "option_index_3": e.option_index_3, "option_step_3": e.option_step_3, "option_index_4": e.option_index_4, "option_step_4": e.option_step_4,
        "rune_slot_count": e.rune_slot_count, "rune_item_index_1": e.rune_item_index_1, "rune_item_index_2": e.rune_item_index_2,
        "rune_item_index_3": e.rune_item_index_3, "created_time": e.created_time, "identified": e.identified,
        "option_renew_count_1": e.option_renew_count_1, "is_renewed_option_1": e.is_renewed_option_1,
        "option_renew_count_2": e.option_renew_count_2, "is_renewed_option_2": e.is_renewed_option_2,
        "option_renew_count_3": e.option_renew_count_3, "is_renewed_option_3": e.is_renewed_option_3,
        "option_renew_count_4": e.option_renew_count_4, "is_renewed_option_4": e.is_renewed_option_4,
    })).collect();
    crate::db::query("INSERT INTO equip_items (slot_index, account_id, item_index, star, level, exp, option_index_1, option_step_1, option_index_2, option_step_2, option_index_3, option_step_3, option_index_4, option_step_4, rune_slot_count, rune_item_index_1, rune_item_index_2, rune_item_index_3, created_time, identified, option_renew_count_1, is_renewed_option_1, option_renew_count_2, is_renewed_option_2, option_renew_count_3, is_renewed_option_3, option_renew_count_4, is_renewed_option_4) SELECT json_extract(e.value,'$.slot_index'), $1, json_extract(e.value,'$.item_index'), json_extract(e.value,'$.star'), json_extract(e.value,'$.level'), json_extract(e.value,'$.exp'), json_extract(e.value,'$.option_index_1'), json_extract(e.value,'$.option_step_1'), json_extract(e.value,'$.option_index_2'), json_extract(e.value,'$.option_step_2'), json_extract(e.value,'$.option_index_3'), json_extract(e.value,'$.option_step_3'), json_extract(e.value,'$.option_index_4'), json_extract(e.value,'$.option_step_4'), json_extract(e.value,'$.rune_slot_count'), json_extract(e.value,'$.rune_item_index_1'), json_extract(e.value,'$.rune_item_index_2'), json_extract(e.value,'$.rune_item_index_3'), json_extract(e.value,'$.created_time'), json_extract(e.value,'$.identified'), json_extract(e.value,'$.option_renew_count_1'), json_extract(e.value,'$.is_renewed_option_1'), json_extract(e.value,'$.option_renew_count_2'), json_extract(e.value,'$.is_renewed_option_2'), json_extract(e.value,'$.option_renew_count_3'), json_extract(e.value,'$.is_renewed_option_3'), json_extract(e.value,'$.option_renew_count_4'), json_extract(e.value,'$.is_renewed_option_4') FROM json_each($2) e ORDER BY json_extract(e.value,'$.slot_index')")
        .bind(account_id).bind(Value::Array(rows).to_string()).execute(&mut *db).await?;
    Ok(())
}

pub(crate) async fn currency(
    db: &mut DbConn,
    account_id: i64,
    kind: &str,
    amount: i64,
    rewards: &mut Rewards,
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    let info = crate::api::heroes::currency(db, account_id, kind, amount).await?;
    rewards.currencies.push(json!(info));
    Ok(())
}

pub(crate) async fn team_exp(
    db: &mut DbConn,
    state: &AppState,
    account_id: i64,
    amount: i64,
    rewards: &mut Rewards,
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    let levels = &state.tables.tutorials.support.team_levels;
    let cap = levels
        .iter()
        .map(|row| row.level)
        .max()
        .ok_or_else(|| ServerError::Internal("Missing team levels".into()))?;
    // Add the EXP in the statement that reads the level (a capped level keeps
    // 0, as `add_exp` stores it): only a level-up needs a second write.
    let row = crate::db::query("UPDATE user_info SET team_exp = CASE WHEN team_level >= $3 THEN 0 ELSE team_exp + $2 END WHERE account_id = $1 RETURNING team_level, team_exp")
        .bind(account_id)
        .bind(amount)
        .bind(cap)
        .fetch_one(&mut *db)
        .await?;
    let old_level: i32 = row.get("team_level");
    let stored: i64 = row.get("team_exp");
    let (level, exp) = if old_level >= cap { (old_level, 0) } else { add_exp(levels, old_level, stored - amount, amount, cap) };
    if (level, exp) != (old_level, stored) {
        crate::db::query("UPDATE user_info SET team_level = $1, team_exp = $2 WHERE account_id = $3")
            .bind(level)
            .bind(exp)
            .bind(account_id)
            .execute(&mut *db)
            .await?;
    }
    rewards.team_exp.push(
        json!({"AddValue": amount, "NewValue": exp, "OldLevel": old_level, "NewLevel": level}),
    );
    Ok(())
}

pub(crate) async fn equipment(
    db: &mut DbConn,
    account_id: i64,
    mut item: EquipItemInfo,
    rewards: &mut Rewards,
) -> Result<()> {
    if let Some(deferred) = rewards.deferred_equipment.as_mut() {
        if deferred.slots.is_empty() {
            let current_max: i64 = crate::db::query_scalar(
                "SELECT MAX(COALESCE((SELECT seq FROM sqlite_sequence WHERE name='equip_items'), 0), COALESCE((SELECT MAX(slot_index) FROM equip_items), 0))"
            ).fetch_one(&mut *db).await?;
            let new_seq = current_max + RESERVED_SLOTS;
            let updated = crate::db::query("UPDATE sqlite_sequence SET seq=$1 WHERE name='equip_items'")
                .bind(new_seq).execute(&mut *db).await?.rows_affected();
            if updated == 0 {
                crate::db::query("INSERT INTO sqlite_sequence(name, seq) VALUES('equip_items', $1)")
                    .bind(new_seq).execute(&mut *db).await?;
            }
            deferred.slots = ((current_max + 1)..=new_seq).rev().collect();
        }
        item.slot_index = deferred.slots.pop().ok_or_else(|| ServerError::Internal("No reserved equipment slot".into()))? as i32;
        item.uid = item.slot_index.to_string();
        item.identified = 1;
        deferred.pending.push(item.clone());
        rewards.equipment.push(item);
        return Ok(());
    }
    let result = crate::db::query_scalar::<i64>("INSERT INTO equip_items (account_id, item_index, star, level, exp, option_index_1, option_step_1, option_index_2, option_step_2, option_index_3, option_step_3, option_index_4, option_step_4, rune_slot_count, rune_item_index_1, rune_item_index_2, rune_item_index_3, created_time, identified, option_renew_count_1, is_renewed_option_1, option_renew_count_2, is_renewed_option_2, option_renew_count_3, is_renewed_option_3, option_renew_count_4, is_renewed_option_4) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, 1, $19, $20, $21, $22, $23, $24, $25, $26) RETURNING slot_index")
        .bind(account_id).bind(item.item_index).bind(item.star).bind(item.level).bind(item.exp)
        .bind(item.option_index_1).bind(item.option_step_1).bind(item.option_index_2).bind(item.option_step_2)
        .bind(item.option_index_3).bind(item.option_step_3).bind(item.option_index_4).bind(item.option_step_4)
        .bind(item.rune_slot_count).bind(item.rune_item_index_1).bind(item.rune_item_index_2).bind(item.rune_item_index_3)
        .bind(&item.created_time)
        .bind(item.option_renew_count_1).bind(item.is_renewed_option_1)
        .bind(item.option_renew_count_2).bind(item.is_renewed_option_2)
        .bind(item.option_renew_count_3).bind(item.is_renewed_option_3)
        .bind(item.option_renew_count_4).bind(item.is_renewed_option_4)
        .fetch_one(&mut *db).await?;
    item.slot_index = result as i32;
    item.uid = item.slot_index.to_string();
    item.identified = 1;
    rewards.equipment.push(item);
    Ok(())
}

pub(crate) async fn grant_item(
    db: &mut DbConn,
    state: &AppState,
    account_id: i64,
    grant: ItemGrant,
    rewards: &mut Rewards,
) -> Result<()> {
    grant_item_rolled(db, state, account_id, grant, rewards, false, None).await
}

/// `grant_item`; with `roll_options`, non-custom equipment is inserted with
/// freshly rolled options (`inventory::item::make_options`). With `cap`
/// (`inventory::item::give`), an item's new count must stay within it, or
/// nothing is written and the grant fails with InvalidItemCount, and a new
/// row records its first-grant time: one statement per grant.
pub(crate) async fn grant_item_rolled(
    db: &mut DbConn,
    state: &AppState,
    account_id: i64,
    grant: ItemGrant,
    rewards: &mut Rewards,
    roll_options: bool,
    cap: Option<i64>,
) -> Result<()> {
    let ItemGrant {
        index,
        count,
        star,
        custom,
    } = grant;
    if crate::models::item::disabled_reward(index) {
        return Ok(());
    }
    let support = &state.tables.tutorials.support;
    let data = support
        .items
        .get(&index)
        .or_else(|| state.tables.items.reward_item(index))
        .ok_or_else(|| ServerError::Internal(format!("Missing item metadata {index}")))?;
    if data.kind == "Hero" {
        // hero_id is account-local in the existing schema; never overwrite an owned hero.
        let result = crate::db::query("INSERT INTO heroes (account_id, hero_id, hero_index, star, level, transcend) SELECT $1, COALESCE(MAX(hero_id), 0) + 1, $2, $3, $4, $5 FROM heroes WHERE account_id = $6 HAVING NOT EXISTS (SELECT 1 FROM heroes WHERE account_id = $7 AND hero_index = $8)")
            .bind(account_id).bind(data.hero_index).bind(data.star).bind(data.level).bind(data.transcend)
            .bind(account_id).bind(account_id).bind(data.hero_index).execute(&mut *db).await?;
        if result.rows_affected() > 0 {
            rewards.heroes.insert(data.hero_index);
            let star_data = support
                .hero_stars
                .iter()
                .find(|s| s.star == data.star && s.transcended == data.transcend)
                .ok_or_else(|| ServerError::Internal("Missing hero star data".into()))?;
            rewards.team_exp_to_add += star_data.get_hero_team_exp;
        }
    } else if data.kind == "Equip" {
        for _ in 0..count {
            let mut item = if custom != 0 {
                support
                    .custom_equipment
                    .get(&custom)
                    .or_else(|| state.tables.inventory.custom_equipment.get(&custom))
                    .cloned()
                    .ok_or_else(|| {
                        ServerError::Internal(format!("Missing custom equipment {custom}"))
                    })?
            } else {
                EquipItemInfo::default()
            };
            item.item_index = index;
            item.star = star;
            item.created_time = state.server_time_str();
            if roll_options && custom == 0 {
                crate::api::inventory::item::make_options(state, index, &mut item, &[])?;
            }
            equipment(db, account_id, item, rewards).await?;
        }
    } else {
        let row = match cap {
            Some(cap) => {
                if i64::from(count) > cap {
                    return Err(crate::api::inventory::item::rule("InvalidItemCount"));
                }
                crate::db::query("INSERT INTO items (account_id, item_index, count, created_time) VALUES ($1, $2, $3, datetime('now'))                     ON CONFLICT(account_id, item_index) DO UPDATE SET count = items.count + excluded.count, created_time = COALESCE(items.created_time, excluded.created_time)                     WHERE items.count + excluded.count <= $4 RETURNING count, locked")
                    .bind(account_id).bind(index).bind(count).bind(cap).fetch_optional(&mut *db).await?
                    .ok_or_else(|| crate::api::inventory::item::rule("InvalidItemCount"))?
            }
            None => crate::db::query("INSERT INTO items (account_id, item_index, count) VALUES ($1, $2, $3) ON CONFLICT(account_id, item_index) DO UPDATE SET count = items.count + excluded.count RETURNING count, locked")
                .bind(account_id).bind(index).bind(count).fetch_one(&mut *db).await?,
        };
        rewards.items.push(json!({"ItemIndex": index, "AddCount": count, "NewCount": row.get::<i32, _>("count"), "AddBoosterCount": 0, "AddNPCBoosterCount": 0, "AddBonusAssignedItemPercent": 0, "Locked": row.get::<i32,_>("locked"), "IsFirstClearReward": false}));
    }
    Ok(())
}

async fn reward_action(
    db: &mut DbConn,
    state: &AppState,
    account_id: i64,
    action: &[String],
    rewards: &mut Rewards,
) -> Result<()> {
    let values = action[1..]
        .iter()
        .map(|s| {
            s.parse::<i32>()
                .map_err(|_| ServerError::Internal(format!("Invalid tutorial action {action:?}")))
        })
        .collect::<Result<Vec<_>>>()?;
    match (action[0].as_str(), values.as_slice()) {
        ("AddHeroExp", [amount, heroes @ ..]) if *amount >= 0 && !heroes.is_empty() => {
            for index in heroes {
                let row = crate::db::query("SELECT level, exp, star, transcend FROM heroes WHERE account_id = $1 AND hero_index = $2")
                    .bind(account_id).bind(index).fetch_optional(&mut *db).await?;
                // Alternate tutorial routes can run without all four starter heroes.
                let Some(row) = row else {
                    continue;
                };
                let support = &state.tables.tutorials.support;
                let cap = support
                    .hero_stars
                    .iter()
                    .find(|s| {
                        s.star == row.get::<i32, _>("star")
                            && s.transcended == row.get::<i32, _>("transcend")
                    })
                    .ok_or_else(|| ServerError::Internal("Missing hero level cap".into()))?
                    .max_hero_level;
                let (level, exp) = add_exp(
                    &support.hero_levels,
                    row.get("level"),
                    row.get("exp"),
                    *amount as i64,
                    cap,
                );
                crate::db::query(
                    "UPDATE heroes SET level = $1, exp = $2 WHERE account_id = $3 AND hero_index = $4",
                )
                .bind(level)
                .bind(exp)
                .bind(account_id)
                .bind(index)
                .execute(&mut *db)
                .await?;
                rewards.heroes.insert(*index);
            }
        }
        ("SetHeroStar", [index, star]) => {
            crate::db::query(
                "UPDATE heroes SET star = MAX(star, $1) WHERE account_id = $2 AND hero_index = $3",
            )
            .bind(star)
            .bind(account_id)
            .bind(index)
            .execute(&mut *db)
            .await?;
            rewards.heroes.insert(*index);
        }
        ("AddRaidPoint", [amount]) => {
            currency(db, account_id, "RaidPoint", *amount as i64, rewards).await?
        }
        ("AddCustomEquipItem", [index]) => {
            let mut item = state
                .tables
                .tutorials
                .support
                .custom_equipment
                .get(index)
                .cloned()
                .ok_or_else(|| {
                    ServerError::Internal(format!("Missing custom equipment {index}"))
                })?;
            item.created_time = state.server_time_str();
            equipment(db, account_id, item, rewards).await?;
        }
        _ => {
            return Err(ServerError::Internal(format!(
                "Unsupported tutorial action {action:?}"
            )))
        }
    }
    Ok(())
}

pub(crate) async fn hero_info(db: &mut DbConn, account_id: i64, index: i32) -> Result<Value> {
    crate::api::heroes::info(db, account_id, index).await
}

async fn grant_rewards(
    db: &mut DbConn,
    state: &AppState,
    account_id: i64,
    data: &TutorialDefinition,
    rewards: &mut Rewards,
) -> Result<()> {
    let mut gold = data.gold;
    let mut gems = data.gem;
    for index in &data.rewards {
        let reward = state
            .tables
            .get_reward(*index)
            .ok_or_else(|| ServerError::Internal(format!("Missing reward {index}")))?;
        gold += reward.roll_gold();
        gems += reward.roll_gem();
        for drop in reward.roll_items(&state.tables.reward_string_pool) {
            if drop.item_code == "EventDungeonPoint" {
                currency(
                    db,
                    account_id,
                    "EventDungeonPoint",
                    drop.count as i64,
                    rewards,
                )
                .await?;
                continue;
            }
            let (code, filter) = parse_item_code(&drop.item_code);
            let (item_index, count, star) = if let Some(index) = state.tables.get_item_index(&code)
            {
                use rand::RngExt;
                let star =
                    rand::rng().random_range(drop.star_min..=drop.star_max.max(drop.star_min));
                (index, drop.count, star)
            } else if let Some((index, count, star, _)) =
                state.tables.roll_item_from_group_code(&code, &filter)
            {
                (index, count * drop.count, star)
            } else {
                return Err(ServerError::Internal(format!(
                    "Unresolved tutorial reward {}",
                    drop.item_code
                )));
            };
            grant_item(
                db,
                state,
                account_id,
                ItemGrant {
                    index: item_index,
                    count,
                    star,
                    custom: drop.custom_option_index,
                },
                rewards,
            )
            .await?;
        }
    }
    currency(db, account_id, "Gold", gold, rewards).await?;
    currency(db, account_id, "Gem", gems, rewards).await?;
    for action in &data.actions {
        reward_action(db, state, account_id, action, rewards).await?;
    }
    team_exp(db, state, account_id, rewards.team_exp_to_add, rewards).await?;
    for &(chapter, dungeon) in &data.dungeons {
        let now = state.server_time_str();
        crate::db::query("INSERT INTO campaign_progress (account_id, chapter_id, dungeon_id, clear_count, best_star, is_unlocked, completed_time) VALUES ($1, $2, $3, 1, 3, 1, $4) ON CONFLICT(account_id, chapter_id, dungeon_id) DO UPDATE SET clear_count = MAX(campaign_progress.clear_count, 1), best_star = MAX(campaign_progress.best_star, 3), is_unlocked = 1, completed_time = COALESCE(campaign_progress.completed_time, excluded.completed_time)")
            .bind(account_id).bind(chapter).bind(dungeon).bind(&now).execute(&mut *db).await?;
        let row = crate::db::query("SELECT clear_count, best_star, completed_time FROM campaign_progress WHERE account_id = $1 AND chapter_id = $2 AND dungeon_id = $3")
            .bind(account_id).bind(chapter).bind(dungeon).fetch_one(&mut *db).await?;
        let difficulty = state.tables.tutorials.dungeon_difficulty(chapter, dungeon);
        rewards.dungeons.push(json!({"ChapterIndex": chapter, "DungeonIndex": dungeon,
            "MaxStar": difficulty * 10 + row.get::<i32, _>("best_star"), "FirstRewardedDiff": 1 << difficulty, "ScenarioComplete": 1,
            "VisitedTime": row.get::<String, _>("completed_time"), "CompletedTime": row.get::<String, _>("completed_time"),
            "DailyCompletedCount": row.get::<i32, _>("clear_count"), "ResetCount": 0}));
        // Only unlock real successors. The client derives their availability from the cleared node.
        if state
            .tables
            .get_campaign_dungeon(chapter, dungeon + 1)
            .is_some()
        {
            crate::db::query("INSERT INTO campaign_progress (account_id, chapter_id, dungeon_id, is_unlocked) VALUES ($1, $2, $3, 1) ON CONFLICT(account_id, chapter_id, dungeon_id) DO UPDATE SET is_unlocked = 1")
                .bind(account_id).bind(chapter).bind(dungeon + 1).execute(&mut *db).await?;
        }
    }
    Ok(())
}

/// Preserve the reward receipt on retry, but return current totals so an old
/// request cannot undo later purchases, hero upgrades, or equipment changes in the client.
async fn refresh_receipt(
    db: &mut DbConn,
    account_id: i64,
    response: &mut Value,
) -> Result<()> {
    let user = crate::db::query("SELECT * FROM user_info WHERE account_id = $1")
        .bind(account_id)
        .fetch_one(&mut *db)
        .await?;
    if let Some(currencies) = response["CurrencyResults"].as_array_mut() {
        for result in currencies {
            let column = match result["CurrencyType"].as_str() {
                Some("Gold") => "gold",
                Some("Gem") => "gem",
                Some("RaidPoint") => "raid_point",
                Some("EventDungeonPoint") => "event_dungeon_point",
                _ => continue,
            };
            let current: i64 = user.get(column);
            result["NewValue"] = json!(current);
            if column == "gem" {
                *result = json!(CurrencyResultInfo3::gem(
                    result["AddValue"].as_i64().unwrap_or(0),
                    current,
                    user.get("pay_gem")
                ));
            }
        }
    }
    if let Some(items) = response["ItemResults"].as_array_mut() {
        for item in items {
            let count: Option<i64> = crate::db::query_scalar(
                "SELECT count FROM items WHERE account_id = $1 AND item_index = $2",
            )
            .bind(account_id)
            .bind(item["ItemIndex"].as_i64())
            .fetch_optional(&mut *db)
            .await?;
            item["NewCount"] = json!(count.unwrap_or(0));
            let locked:Option<i32>=crate::db::query_scalar("SELECT locked FROM items WHERE account_id=$1 AND item_index=$2").bind(account_id).bind(item["ItemIndex"].as_i64()).fetch_optional(&mut *db).await?;
            item["Locked"]=json!(locked.unwrap_or(0));
        }
    }
    if let Some(heroes) = response["HeroInfos"].as_array_mut() {
        for hero in heroes {
            *hero = hero_info(
                db,
                account_id,
                hero["HeroIndex"].as_i64().unwrap_or(0) as i32,
            )
            .await?;
        }
    }
    if let Some(equipment) = response["EquipItemResults"].as_array_mut() {
        let mut current = Vec::new();
        for item in equipment.iter() {
            if let Some(row) =
                crate::db::query("SELECT * FROM equip_items WHERE account_id = $1 AND slot_index = $2")
                    .bind(account_id)
                    .bind(item["SlotIndex"].as_i64())
                    .fetch_optional(&mut *db)
                    .await?
            {
                current.push(json!(EquipItemInfo::from_row(&row)));
            }
        }
        *equipment = current;
    }
    if let Some(results) = response["TeamExpResultInfos"].as_array_mut() {
        for result in results {
            result["NewLevel"] = json!(user.get::<i32, _>("team_level"));
            result["NewValue"] = json!(user.get::<i64, _>("team_exp"));
        }
    }
    if let Some(dungeons) = response["DungeonInfos"].as_array_mut() {
        for dungeon in dungeons {
            let row = crate::db::query("SELECT clear_count, best_star, completed_time FROM campaign_progress WHERE account_id = $1 AND chapter_id = $2 AND dungeon_id = $3")
                .bind(account_id).bind(dungeon["ChapterIndex"].as_i64()).bind(dungeon["DungeonIndex"].as_i64()).fetch_one(&mut *db).await?;
            let difficulty = dungeon["MaxStar"].as_i64().unwrap_or(0) / 10;
            dungeon["MaxStar"] = json!(difficulty * 10 + row.get::<i64, _>("best_star"));
            dungeon["DailyCompletedCount"] = json!(row.get::<i32, _>("clear_count"));
            dungeon["CompletedTime"] = json!(row.get::<Option<String>, _>("completed_time"));
        }
    }
    Ok(())
}

pub async fn complete_tutorial(
    State(state): State<AppState>,
    Form(req): Form<TutorialRequest>,
) -> Result<Json<Value>> {
    let account_id = account(&state, &req)?;
    let (index, data) = definition(&state, &req)?;
    let mut tx = crate::database::begin(&state.db).await?;
    if matches!(index,20001|20002) && !clause_stage_cleared(&mut tx, account_id).await? {
        return Err(ServerError::InvalidRequest("Clause requires clearing stage 1-20".into()));
    }
    let response = complete_in_transaction(&mut tx, &state, account_id, index, data).await?;
    tx.commit().await?;
    Ok(Json(response))
}

async fn complete_in_transaction(
    tx: &mut DbConn,
    state: &AppState,
    account_id: i64,
    index: i32,
    data: &TutorialDefinition,
) -> Result<Value> {
    let now = state.server_time_str();
    // The conditional upsert claims the row: a concurrent completion waits on it and then changes nothing.
    let claimed = crate::db::query("INSERT INTO tutorial_progress (account_id, tutorial_index, is_completed, completed_time) VALUES ($1, $2, 1, $3) ON CONFLICT(account_id, tutorial_index) DO UPDATE SET is_completed = 1, completed_time = excluded.completed_time WHERE tutorial_progress.is_completed = 0")
        .bind(account_id).bind(index).bind(&now).execute(&mut *tx).await?.rows_affected() > 0;
    if !claimed {
        let row = crate::db::query("SELECT completed_time, completion_response FROM tutorial_progress WHERE account_id = $1 AND tutorial_index = $2")
            .bind(account_id).bind(index).fetch_one(&mut *tx).await?;
        let mut response = match row.get::<Option<String>, _>("completion_response") {
            Some(response) => {
                let mut response = serde_json::from_str(&response)
                    .map_err(|e| ServerError::Internal(e.to_string()))?;
                refresh_receipt(&mut *tx, account_id, &mut response).await?;
                response
            }
            None => {
                json!({"BaseResult": "Success", "Result": "Success", "Info": {"TutorialIndex": index, "CompletedTime": row.get::<Option<String>, _>("completed_time")}})
            }
        };
        response["StaminaResultInfos"] = json!([crate::api::account::stamina::chicken(tx, state, account_id).await?]);
        return Ok(response);
    }
    let mut rewards = Rewards::default();
    grant_rewards(&mut *tx, state, account_id, data, &mut rewards).await?;
    let mut heroes = Vec::new();
    for hero in &rewards.heroes {
        heroes.push(hero_info(&mut *tx, account_id, *hero).await?);
    }
    let stamina = crate::api::account::stamina::chicken(tx, state, account_id).await?;
    let response = json!({"BaseResult": "Success", "Result": "Success", "Info": {"TutorialIndex": index, "CompletedTime": now},
        "CurrencyResults": rewards.currencies, "ItemResults": rewards.items, "EquipItemResults": rewards.equipment,
        "HeroInfos": heroes, "TeamExpResultInfos": rewards.team_exp, "StaminaResultInfos": [stamina], "DungeonInfos": rewards.dungeons});
    crate::db::query("UPDATE tutorial_progress SET completion_response = $1 WHERE account_id = $2 AND tutorial_index = $3")
        .bind(response.to_string()).bind(account_id).bind(index).execute(&mut *tx).await?;
    Ok(response)
}

async fn clause_stage_cleared(db: &mut DbConn, account_id: i64) -> Result<bool> {
    Ok(crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM campaign_progress WHERE account_id=$1 AND chapter_id=1 AND dungeon_id=20 AND clear_count>0)")
        .bind(account_id).fetch_one(db).await?)
}

/// Original event 10034 starts 20001, whose last step invokes 20002 to award Clause.
/// Recover both missed/skipped steps after 1-20, preserving their own receipts.
pub(crate) async fn restore_clause_reward(state: &AppState, account_id: i64) -> Result<()> {
    // Every lobby entry calls this. Once both tutorials are completed (rows
    // never revert) there is nothing to recover: skip the lock and the two
    // receipt rebuilds that were discarded (~14 statements per lobby).
    let pending: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM campaign_progress WHERE account_id=$1 AND chapter_id=1 AND dungeon_id=20 AND clear_count>0) \
        AND (SELECT COUNT(*) FROM tutorial_progress WHERE account_id=$1 AND tutorial_index IN (20001,20002) AND is_completed=1)<2")
        .bind(account_id).fetch_one(&state.reads).await?;
    if !pending {
        return Ok(());
    }
    let mut tx = crate::database::begin(&state.db).await?;
    // Serialize this recovery with native tutorial completion before reading eligibility.
    crate::postgres::lock_account(&mut *tx, account_id).await?;
    if clause_stage_cleared(&mut tx, account_id).await? {
        for index in [20001,20002] {
            let data = state.tables.tutorials.get(index)
                .ok_or_else(|| ServerError::Internal(format!("Missing Clause tutorial {index}")))?;
            complete_in_transaction(&mut tx, state, account_id, index, data).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Tutorial skip suppresses the cave's story sequence, but 7-7 still needs its flag.
/// Recover only after both real cave battles were cleared; never grant battle progress.
pub(crate) async fn restore_skipped_cave_story(state: &AppState, account_id: i64) -> Result<()> {
    crate::db::query("INSERT INTO tutorial_progress (account_id,tutorial_index,is_completed,completed_time) SELECT $1,70001,1,datetime('now') WHERE EXISTS(SELECT 1 FROM tutorial_settings WHERE account_id=$2 AND is_skipped=1) AND (SELECT COUNT(*) FROM campaign_progress WHERE account_id=$3 AND chapter_id=117 AND dungeon_id IN (3,4) AND clear_count>0)=2 ON CONFLICT(account_id,tutorial_index) DO UPDATE SET is_completed=1,completed_time=excluded.completed_time WHERE tutorial_progress.is_completed=0")
        .bind(account_id).bind(account_id).bind(account_id).execute(&state.db).await?;
    Ok(())
}

pub async fn get_tutorial_progress(
    State(state): State<AppState>,
    Form(req): Form<TutorialRequest>,
) -> Result<Json<Value>> {
    let account_id = account(&state, &req)?;
    let rows = crate::db::query("SELECT tutorial_index, completed_time FROM tutorial_progress WHERE account_id = $1 AND is_completed = 1 ORDER BY tutorial_index")
        .bind(account_id).fetch_all(&state.db).await?;
    let tutorials: Vec<_> = rows
        .iter()
        .map(|row| TutorialInfo {
            tutorial_index: row.get("tutorial_index"),
            completed_time: row.get("completed_time"),
        })
        .collect();
    Ok(Json(
        json!({"BaseResult": "Success", "Result": "Success", "Tutorials": tutorials}),
    ))
}

pub async fn skip_tutorial(
    State(state): State<AppState>,
    Form(req): Form<TutorialRequest>,
) -> Result<Json<TutorialResponse>> {
    let account_id = account(&state, &req)?;
    let mut tx = crate::database::begin(&state.db).await?;
    crate::db::query("INSERT INTO tutorial_settings (account_id, is_skipped) VALUES ($1, 1) ON CONFLICT(account_id) DO UPDATE SET is_skipped = 1")
        .bind(account_id).execute(&mut *tx).await?;
    // Skipping suppresses the World Tree story battle, but the path to 1-18
    // still requires its completion flag. Grant no battle clears or rewards.
    crate::db::query("INSERT INTO tutorial_progress (account_id, tutorial_index, is_completed, completed_time) VALUES ($1, 14000, 1, datetime('now')) ON CONFLICT(account_id, tutorial_index) DO UPDATE SET is_completed = 1, completed_time = excluded.completed_time WHERE tutorial_progress.is_completed = 0")
        .bind(account_id).execute(&mut *tx).await?;
    // A skipped introduction still needs the basic party to play campaign battles.
    let mut rewards = Rewards::default();
    for index in 1..=4 {
        grant_item(
            &mut tx,
            &state,
            account_id,
            ItemGrant {
                index,
                count: 1,
                star: 0,
                custom: 0,
            },
            &mut rewards,
        )
        .await?;
    }
    team_exp(
        &mut tx,
        &state,
        account_id,
        rewards.team_exp_to_add,
        &mut rewards,
    )
    .await?;
    crate::db::query("INSERT INTO campaign_progress (account_id, chapter_id, dungeon_id, is_unlocked) VALUES ($1, 1, 1, 1) ON CONFLICT(account_id, chapter_id, dungeon_id) DO UPDATE SET is_unlocked = 1")
        .bind(account_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(TutorialResponse {
        base_result: "Success",
        result: "Success",
    }))
}

/// The scripted opening: the prologue, the guided battles 1-1, 1-2 and 1-3,
/// then the chain 10201 -> 10202 -> 10200 that normally runs when the player
/// walks to node 1-4 and unlocks the Heroes, Inventory and Special Shop buttons
/// (`BottomButtonData.TutorialIndex`). Skipping ends where free play starts.
pub(crate) const OPENING_TUTORIALS: [i32; 9] =
    [1000, 10000, 10001, 10002, 10010, 10110, 10201, 10202, 10200];

/// The opening may be skipped by an account that has not used the global
/// tutorial skip and has no campaign clear beyond the opening's own 1-1 to 1-3.
async fn opening_skippable(db: &mut DbConn, account_id: i64) -> Result<bool> {
    Ok(crate::db::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM tutorial_settings WHERE account_id=$1 AND is_skipped=1) AND NOT EXISTS(SELECT 1 FROM campaign_progress WHERE account_id=$1 AND clear_count>0 AND NOT (chapter_id=1 AND dungeon_id BETWEEN 1 AND 3))")
        .bind(account_id).fetch_one(db).await?)
}

/// Login offers the skip to a new player until the opening is finished.
pub(crate) async fn opening_skip_offered(state: &AppState, account_id: i64) -> Result<bool> {
    let mut db = state.db.acquire().await?;
    if !opening_skippable(&mut db, account_id).await? {
        return Ok(false);
    }
    let finished: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM tutorial_progress WHERE account_id=$1 AND tutorial_index=$2 AND is_completed=1)")
        .bind(account_id).bind(OPENING_TUTORIALS[OPENING_TUTORIALS.len() - 1]).fetch_one(&mut *db).await?;
    Ok(!finished)
}

/// Completes the whole opening as if it had been played: every step grants its
/// own rewards and clears its battle, atomically. Steps already completed
/// return their refreshed receipts, so a retried request changes nothing.
pub async fn skip_opening_tutorial(
    State(state): State<AppState>,
    Form(req): Form<TutorialRequest>,
) -> Result<Json<Value>> {
    let account_id = account(&state, &req)?;
    let mut tx = crate::database::begin(&state.db).await?;
    crate::postgres::lock_account(&mut *tx, account_id).await?;
    if !opening_skippable(&mut tx, account_id).await? {
        return Err(ServerError::InvalidRequest(
            "The opening tutorial can no longer be skipped".into(),
        ));
    }
    let mut responses = Vec::with_capacity(OPENING_TUTORIALS.len());
    for index in OPENING_TUTORIALS {
        let data = state
            .tables
            .tutorials
            .get(index)
            .ok_or_else(|| ServerError::Internal(format!("Missing opening tutorial {index}")))?;
        responses.push(complete_in_transaction(&mut tx, &state, account_id, index, data).await?);
    }
    tx.commit().await?;
    Ok(Json(
        json!({"BaseResult": "Success", "Result": "Success", "Responses": responses}),
    ))
}

pub async fn get_tutorial_reward(
    State(state): State<AppState>,
    Form(req): Form<TutorialRequest>,
) -> Result<Json<Value>> {
    account(&state, &req)?;
    let (index, data) = definition(&state, &req)?;
    let mut gold = data.gold;
    let mut gems = data.gem;
    for reward_index in &data.rewards {
        let reward = state
            .tables
            .get_reward(*reward_index)
            .ok_or_else(|| ServerError::Internal(format!("Missing reward {reward_index}")))?;
        if reward.gold_rate == 1000 {
            gold += reward.gold_min as i64;
        }
        if reward.gem_rate == 1000 {
            gems += reward.gem_min as i64;
        }
    }
    Ok(Json(
        json!({"BaseResult": "Success", "Result": "Success", "TutorialIndex": index, "RewardGold": gold, "RewardGem": gems, "RewardIndices": data.rewards}),
    ))
}

#[cfg(test)]
mod tests;
