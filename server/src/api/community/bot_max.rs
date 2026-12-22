//! SPRK offline bots: everything that is maxed in every tier. Every pool Hero
//! of a bot is 5 stars, transcendence 5 with 95 perk points, has its skills at
//! the highest level its own level allows with all three enhancements, a
//! 5-star artifact, its four 5-star Unique Treasures (the main one, position 7,
//! chosen per Hero in `BotMaxBuild.json`) and a fully raised Soul Weapon on its
//! unique weapon. Tiers still differ by level, pool and ordinary gear
//! (`bot_gear`). Ascension (transcendence 6-9) is not given.
//!
//! Only missing or lower values are written, so running again adds nothing. A
//! piece that is already the wanted one keeps its row and its options. Only bot
//! rows are written.
use super::*;
use super::bot_gear::{self, Gear, MAX_STAR};
use super::bot_mind::{self, Role};
use super::bots::{Bot, Rng};
use crate::models::equip::EquipItemInfo;
use std::collections::HashMap;

pub(super) const STAR: i64 = 5;
pub(super) const TRANSCEND: i64 = 5;
/// The highest level of a skill (also never above its Hero's level).
const MAX_SKILL_LEVEL: i64 = 91;
const MAX_SKILL_EXTEND: i64 = 3;
/// Bonus perk points on top of those of transcendence 1-5 (the game's maximum).
const BONUS_POINTS: i64 = 15;
const ARTIFACT_PART: i64 = 5;
/// The main Unique Treasure position; the next three only count their options.
const TREASURE_PART: i64 = 7;

const BUILD: &str = include_str!("../../../tables/BotMaxBuild.json");

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Build { pub(super) ut: i64, pub(super) artifact: i64, pub(super) perks: Vec<i64> }

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Builds { pub(super) no_soul_weapon: Vec<i64>, pub(super) heroes: HashMap<i64, Build> }

pub(super) fn builds() -> &'static Builds {
    static BUILDS: std::sync::OnceLock<Builds> = std::sync::OnceLock::new();
    BUILDS.get_or_init(|| serde_json::from_str(BUILD).expect("BotMaxBuild.json"))
}

/// The Unique Treasure of `hero` for skill 1-4.
pub(super) fn treasure(hero: i64, skill: i64) -> i64 {
    hero + if skill == 4 { 104_000 } else { 104_000 - skill * 1000 }
}

/// Positions 7-10: the main treasure first, then the other three by skill.
pub(super) fn treasures(hero: i64, main: i64) -> [i64; 4] {
    let mut order = [main; 4];
    for (place, skill) in order.iter_mut().skip(1).zip((1..=4).filter(|s| *s != main)) { *place = skill; }
    order.map(|skill| treasure(hero, skill))
}

/// The two option lines of a Unique Treasure, by the Hero's role.
fn treasure_options(role: Role) -> [i32; 2] {
    match role {
        Role::Tank => [9002, 9027],   // HP, DEF
        Role::Healer => [9026, 9002], // MP over time, HP
        Role::SubDps => [9001, 9002], // ATK, HP
        Role::Dps => [9001, 9008],    // ATK, Crit DMG
    }
}

/// ATK share of a Soul Weapon's stat split, in 1/1000.
fn soul_attack(role: Role) -> i64 {
    match role { Role::Tank => 300, Role::Healer => 500, Role::Dps | Role::SubDps => 700 }
}

/// Raise every pool Hero of `bot`. Returns whether anything changed.
pub(super) async fn apply(db: &mut DbConn, s: &AppState, gear: &Gear, bot: &Bot) -> Result<bool> {
    let mut changed = false;
    for &hero in &bot.pool {
        let row = crate::db::query("SELECT level,star,transcend,skill_level_1,skill_level_2,skill_level_3,skill_level_4,equip_item_slot_index_1,equip_item_slot_index_5,equip_item_slot_index_7,equip_item_slot_index_8,equip_item_slot_index_9,equip_item_slot_index_10 FROM heroes WHERE account_id=$1 AND hero_index=$2")
            .bind(bot.account).bind(hero).fetch_optional(&mut *db).await?;
        let (Some(row), Some(build)) = (row, builds().heroes.get(&hero)) else { continue };
        let level: i64 = row.get("level");
        let role = bot_mind::metas().get(&hero).map_or(Role::Dps, |m| m.role);

        let skill = level.min(MAX_SKILL_LEVEL);
        let behind = row.get::<i64, _>("star") < STAR || row.get::<i64, _>("transcend") < TRANSCEND
            || (1..=4).any(|i| row.get::<i64, _>(format!("skill_level_{i}").as_str()) < skill);
        if behind {
            crate::db::query("UPDATE heroes SET star=MAX(star,$1),transcend=MAX(transcend,$2),skill_level_1=MAX(skill_level_1,$3),skill_level_2=MAX(skill_level_2,$4),skill_level_3=MAX(skill_level_3,$5),skill_level_4=MAX(skill_level_4,$6) WHERE account_id=$7 AND hero_index=$8")
                .bind(STAR).bind(TRANSCEND).bind(skill).bind(skill).bind(skill).bind(skill).bind(bot.account).bind(hero).execute(&mut *db).await?;
            changed = true;
        }
        changed |= perks(db, bot.account, hero, build).await?;

        let mut wanted = vec![(ARTIFACT_PART, build.artifact, [0, 0])];
        for (i, item) in treasures(hero, build.ut).into_iter().enumerate() {
            wanted.push((TREASURE_PART + i as i64, item, treasure_options(role)));
        }
        for (part, item, options) in wanted {
            let current: i64 = row.get(format!("equip_item_slot_index_{part}").as_str());
            // The artifact table has the level 0 rows only; the treasures follow the Hero's level.
            changed |= wear(db, s, bot, hero, part, current, item, options, if part == ARTIFACT_PART { 0 } else { level }).await?;
        }

        changed |= soul(db, s, gear, bot.account, hero, row.get("equip_item_slot_index_1"), role).await?;
    }
    Ok(changed)
}

/// The three enhancements of every skill and the perk page.
async fn perks(db: &mut DbConn, account: i64, hero: i64, build: &Build) -> Result<bool> {
    let mut details = crate::api::heroes::details(db, account, hero as i32).await?;
    let before = details.clone();
    for slot in 1..=4 { details[format!("SkillExtend{slot}")] = json!(MAX_SKILL_EXTEND); }
    details["TranscendPoint"] = json!(BONUS_POINTS);
    details["TranscendSkillPage1"] = json!(json!(build.perks).to_string());
    details["ApplySkillPage"] = json!(1);
    if details == before { return Ok(false); }
    crate::api::heroes::save_details(db, account, hero as i32, &details).await?;
    Ok(true)
}

/// Keep `item` at 5 stars and the Hero's level in position `part`.
#[allow(clippy::too_many_arguments)]
async fn wear(db: &mut DbConn, s: &AppState, bot: &Bot, hero: i64, part: i64, current: i64, item: i64, options: [i32; 2], level: i64) -> Result<bool> {
    let have: Option<(i64, i64, i64)> = if current > 0 {
        crate::db::query_as("SELECT item_index,star,level FROM equip_items WHERE account_id=$1 AND slot_index=$2")
            .bind(bot.account).bind(current).fetch_optional(&mut *db).await?
    } else { None };
    if let Some((have, star, have_level)) = have {
        if have == item {
            if star >= MAX_STAR && have_level == level { return Ok(false); }
            crate::db::query("UPDATE equip_items SET star=$1,level=$2 WHERE account_id=$3 AND slot_index=$4")
                .bind(MAX_STAR).bind(level).bind(bot.account).bind(current).execute(&mut *db).await?;
            return Ok(true);
        }
    }
    let data = s.tables.inventory.equipment.get(&(item as i32)).ok_or_else(|| rule("EquipItemDataNotFound"))?;
    let mut piece = EquipItemInfo { item_index: item as i32, star: MAX_STAR as i32, level: level as i32, created_time: s.server_time_str(), ..Default::default() };
    let count = n(data, "OptionCount");
    if count > 0 {
        let chosen: &[i32] = if count >= 2 { &options } else { &options[..1] };
        // The same options every time for this bot, Hero and position.
        let mut rng = Rng::new(bot.account, hero * 16 + part, 0x07);
        let chosen = if chosen.iter().all(|o| *o > 0) { chosen.to_vec() } else { vec![[9001, 9002][rng.below(2)]] };
        crate::api::inventory::item::make_options(s, item as i32, &mut piece, &chosen)?;
        bot_gear::raise(s, &mut piece, 2);
    }
    let mut rewards = Rewards::default();
    crate::api::tutorial::equipment(db, bot.account, piece, &mut rewards).await?;
    let slot = rewards.equipment.last().map(|e| e.slot_index as i64).ok_or_else(|| rule("Fail"))?;
    crate::db::query(sqlx::AssertSqlSafe(format!("UPDATE heroes SET equip_item_slot_index_{part}=$1 WHERE account_id=$2 AND hero_index=$3")))
        .bind(slot).bind(bot.account).bind(hero).execute(&mut *db).await?;
    if current > 0 {
        // The replaced piece belonged to this bot only.
        crate::db::query("DELETE FROM equip_items WHERE account_id=$1 AND slot_index=$2 AND account_id IN (SELECT account_id FROM bot_accounts)")
            .bind(bot.account).bind(current).execute(&mut *db).await?;
    }
    Ok(true)
}

/// The Soul Weapon on the Hero's unique weapon (none for a listed Hero).
async fn soul(db: &mut DbConn, s: &AppState, gear: &Gear, account: i64, hero: i64, slot: i64, role: Role) -> Result<bool> {
    if slot <= 0 || builds().no_soul_weapon.contains(&hero) { return Ok(false); }
    let item: Option<i64> = crate::db::query_scalar("SELECT item_index FROM equip_items WHERE account_id=$1 AND slot_index=$2")
        .bind(account).bind(slot).fetch_optional(&mut *db).await?;
    let Some(item) = item.filter(|i| Some(*i) == gear.unique_of(hero)) else { return Ok(false) };
    let want = crate::api::extensions::maxed_soul_weapon(s, slot, item as i32, soul_attack(role))?;
    let have = crate::api::extensions::get(db, account, "soul", slot).await?;
    if ["ItemIndex", "Grade", "ReinforceLevel", "OptionRatio1", "OptionBonusRatio1", "OptionBonusRatio2"]
        .iter().all(|k| have[*k] == want[*k]) { return Ok(false); }
    crate::api::extensions::put(db, account, "soul", slot, &want).await?;
    Ok(true)
}
