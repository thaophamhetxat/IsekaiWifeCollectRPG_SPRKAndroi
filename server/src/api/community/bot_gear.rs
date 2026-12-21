//! SPRK offline bots: equipment (F4.3). Every pool Hero of a bot wears a
//! weapon, armor, accessory and secondary gear for its own class, no higher
//! than its level allows (`ReqLevel`). The tier sets the quality:
//!
//! | Tier   | Gear tier          | Grade | Awakening (star)   | Options        | Weapon        |
//! |--------|--------------------|-------|--------------------|----------------|---------------|
//! | weak   | one below its level| 2     | 0 (1 from day 14)  | rolled         | ordinary      |
//! | medium | its level          | 3 → 4 | 0 → 2 by age       | rolled         | ordinary      |
//! | strong | its level          | 5     | 2 → 4 by age       | max - 1 step   | unique (UW)   |
//! | elite  | its level          | 6     | 5                  | max step       | unique (UW) 5 |
//!
//! Gear follows the Hero's level and the bot's age day by day, so it improves
//! gradually and never jumps. A piece is replaced only by a strictly better
//! one (gear tier, grade, then star), and the old bot-owned row is deleted, so
//! running again never adds pieces. Only bot rows are written.
use super::*;
use super::bots::{Bot, Rng, Tier};
use crate::models::equip::EquipItemInfo;
use std::collections::HashMap;

/// Raise to make every bot re-check its gear on the next start.
pub(super) const GEAR_VERSION: i64 = 2;
/// Ordinary gear tiers (tier 9 is Technomagic, with its own rules).
const MAX_TIER: i64 = 8;
/// Weapon, Armor, Accessory, SecondGear: native HeroPartIndex 1-4.
const PARTS: [i64; 4] = [1, 2, 3, 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Rank { tier: i64, grade: i64, star: i64 }

struct Piece { item: i64, tier: i64, grade: i64, req: i64 }

/// Equipment the bots may wear, from the server's own tables.
pub(super) struct Gear {
    /// (part, class) -> ordinary pieces
    pieces: HashMap<(i64, i64), Vec<Piece>>,
    /// hero -> unique weapon item
    unique: HashMap<i64, i64>,
    /// item -> (tier, grade)
    rank: HashMap<i64, (i64, i64)>,
    /// ordinary item -> the classes that may wear it
    classes: HashMap<i64, Vec<i64>>,
}

impl Gear {
    pub(super) fn load(s: &AppState) -> Gear {
        let mut gear = Gear { pieces: HashMap::new(), unique: HashMap::new(), rank: HashMap::new(), classes: HashMap::new() };
        for r in s.tables.extensions.rows("EquipItem") {
            let item = n(r, "ItemIndex");
            let part = n(r, "PartType");
            let tier = n(r, "Tier");
            if !PARTS.contains(&part) || item <= 0 { continue; }
            // Only pieces the server can grant and the client can show.
            if !s.tables.inventory.equipment.contains_key(&(item as i32))
                || crate::models::item::disabled_reward(item as i32)
                || !s.tables.items.reward_item(item as i32).is_some_and(|m| m.kind == "Equip") {
                continue;
            }
            let grade = s.tables.inventory.items.get(&(item as i32)).map(|v| n(v, "Grade")).unwrap_or(0);
            let creatures: Vec<i64> = r["CreatureIndex"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            if !creatures.is_empty() {
                if part == 1 && r["IsOpenSoulWeapon"] == true {
                    for hero in creatures { gear.unique.entry(hero).or_insert(item); }
                    gear.rank.insert(item, (10, 0));
                }
                continue;
            }
            if n(r, "EquipType") != 0 || !(1..=MAX_TIER).contains(&tier) { continue; }
            gear.rank.insert(item, (tier, grade));
            for class in r["TagType"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
                gear.pieces.entry((part, class)).or_default().push(Piece { item, tier, grade, req: n(r, "ReqLevel") });
                gear.classes.entry(item).or_default().push(class);
            }
        }
        for list in gear.pieces.values_mut() { list.sort_by_key(|p| (p.tier, p.grade, p.item)); }
        gear
    }

    /// An ordinary piece (not a unique weapon, whose level follows its Hero).
    pub(super) fn is_ordinary(&self, item: i64) -> bool { self.rank.get(&item).is_some_and(|(tier, _)| (1..=MAX_TIER).contains(tier)) }

    /// Gear tier of a piece (10 for a unique weapon, 0 when unknown).
    pub(super) fn tier_of(&self, item: i64) -> i64 { self.rank.get(&item).map_or(0, |r| r.0) }

    /// Gear strength of one piece, for bot-versus-bot matches.
    pub(super) fn score(&self, item: i64, star: i64) -> f64 {
        let (tier, grade) = self.rank.get(&item).copied().unwrap_or((0, 0));
        let tier = if tier == 10 { MAX_TIER + 2 } else { tier };
        (tier as f64) * (1.0 + grade as f64 / 6.0) * (1.0 + star as f64 / 5.0)
    }
}

/// Highest ordinary gear tier a Hero of `level` may wear.
fn level_tier(level: i64) -> i64 {
    (1..=MAX_TIER).rev().find(|t| if *t == 1 { true } else { level >= t * 10 + 1 }).unwrap_or(1)
}

/// What a bot of `tier` and `age` days aims for: gear tier, grade, star, and
/// whether options are raised (0 rolled, 1 to max-1, 2 to max).
fn target(tier: Tier, level: i64, age: i64) -> (i64, i64, i64, i64) {
    let top = level_tier(level);
    match tier {
        Tier::Weak => ((top - 1).max(1), 2, if age >= 14 { 1 } else { 0 }, 0),
        Tier::Medium => (top, if age >= 10 { 4 } else { 3 }, (age / 5).min(2), 0),
        Tier::Strong => (top, 5, (2 + age / 7).min(4), 1),
        Tier::Elite => (top, 6, 5, 2),
    }
}

/// A piece a bot put on: Hero, item, awakening star, gear tier and grade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Worn { pub hero: i64, pub item: i64, pub star: i64, pub tier: i64, pub grade: i64 }

/// Dress every pool Hero of `bot`. Returns the pieces put on.
pub(super) async fn equip(db: &mut DbConn, s: &AppState, gear: &Gear, bot: &Bot, day: i64) -> Result<Vec<Worn>> {
    let age = (day - bot.born).max(0);
    let mut changed = vec![];
    for &hero in &bot.pool {
        let row = crate::db::query("SELECT level,equip_item_slot_index_1,equip_item_slot_index_2,equip_item_slot_index_3,equip_item_slot_index_4 FROM heroes WHERE account_id=$1 AND hero_index=$2")
            .bind(bot.account).bind(hero).fetch_optional(&mut *db).await?;
        let Some(row) = row else { continue };
        let level: i64 = row.get("level");
        let class = s.tables.hero_shop.heroes.get(&(hero as i32)).map(|h| n(h, "TagType")).unwrap_or(0);
        let (want_tier, want_grade, star, options) = target(bot.tier, level, age);
        for part in PARTS {
            let column = format!("equip_item_slot_index_{part}");
            let current_slot: i64 = row.get(column.as_str());
            let current: Option<(i64, i64, i64)> = if current_slot > 0 {
                crate::db::query_as("SELECT item_index,star,level FROM equip_items WHERE account_id=$1 AND slot_index=$2")
                    .bind(bot.account).bind(current_slot).fetch_optional(&mut *db).await?
            } else { None };
            // Strong and elite bots fight with the Hero's unique weapon.
            let unique = (part == 1 && matches!(bot.tier, Tier::Strong | Tier::Elite)).then(|| gear.unique.get(&hero).copied()).flatten();
            let choice = match unique {
                Some(item) => Some(item),
                None => {
                    let Some(list) = gear.pieces.get(&(part, class)) else { continue };
                    let fits: Vec<&Piece> = list.iter().filter(|p| p.req <= level && p.tier <= want_tier).collect();
                    // Wanted tier first, best grade not above the wanted one.
                    let best = fits.iter().filter(|p| p.grade <= want_grade).map(|p| (p.tier, p.grade)).max()
                        .or_else(|| fits.iter().map(|p| (p.tier, p.grade)).min());
                    match best {
                        Some(best) => {
                            let same: Vec<&&Piece> = fits.iter().filter(|p| (p.tier, p.grade) == best).collect();
                            // Stable per bot, Hero and part, so a rerun picks the same piece.
                            let mut rng = Rng::new(bot.account, hero * 16 + part, 0x6EA2);
                            Some(same[rng.below(same.len())].item)
                        }
                        None => None,
                    }
                }
            };
            let Some(item) = choice else { continue };
            let (tier, grade) = gear.rank.get(&item).copied().unwrap_or((0, 0));
            let wanted = Rank { tier, grade, star };
            if let Some((have, have_star, have_level)) = current {
                let (t, g) = gear.rank.get(&have).copied().unwrap_or((0, 0));
                // A piece of another class is replaced whatever its quality.
                let suits = gear.classes.get(&have).is_none_or(|c| c.contains(&class));
                if suits && (Rank { tier: t, grade: g, star: have_star }) >= wanted {
                    // A unique weapon's level is the Hero's level.
                    if t == 10 && have_level != level {
                        crate::db::query("UPDATE equip_items SET level=$1 WHERE account_id=$2 AND slot_index=$3")
                            .bind(level).bind(bot.account).bind(current_slot).execute(&mut *db).await?;
                    }
                    continue;
                }
            }
            let mut piece = EquipItemInfo { item_index: item as i32, star: star as i32, created_time: s.server_time_str(), ..Default::default() };
            if tier == 10 { piece.level = level as i32; }
            if n(&s.tables.inventory.equipment[&(item as i32)], "OptionCount") > 0
                && crate::api::inventory::item::make_options(s, item as i32, &mut piece, &[]).is_ok() && options > 0 {
                raise(s, &mut piece, options);
            }
            let mut rewards = Rewards::default();
            crate::api::tutorial::equipment(db, bot.account, piece, &mut rewards).await?;
            let slot = rewards.equipment.last().map(|e| e.slot_index as i64).ok_or_else(|| rule("Fail"))?;
            crate::db::query(sqlx::AssertSqlSafe(format!("UPDATE heroes SET {column}=$1 WHERE account_id=$2 AND hero_index=$3")))
                .bind(slot).bind(bot.account).bind(hero).execute(&mut *db).await?;
            if current_slot > 0 {
                // The replaced piece belonged to this bot only.
                crate::db::query("DELETE FROM equip_items WHERE account_id=$1 AND slot_index=$2 AND account_id IN (SELECT account_id FROM bot_accounts)")
                    .bind(bot.account).bind(current_slot).execute(&mut *db).await?;
            }
            changed.push(Worn { hero, item, star, tier, grade });
        }
    }
    Ok(changed)
}

/// What `hero_score` counts for one worn piece, for the bot's chat line:
/// (item, star, gear tier, grade).
pub(super) fn describe(gear: &Gear, item: i64, star: i64) -> (i64, i64, i64, i64) {
    let (tier, grade) = gear.rank.get(&item).copied().unwrap_or((0, 0));
    (item, star, tier, grade)
}

/// Raise rolled option steps: 1 to one below the maximum, 2 to the maximum.
fn raise(s: &AppState, piece: &mut EquipItemInfo, mode: i64) {
    let opts = &s.tables.inventory.options;
    for (index, step) in [
        (piece.option_index_1, &mut piece.option_step_1),
        (piece.option_index_2, &mut piece.option_step_2),
        (piece.option_index_3, &mut piece.option_step_3),
        (piece.option_index_4, &mut piece.option_step_4),
    ] {
        let Some(option) = opts.get(&index) else { continue };
        let max = n(option, "Steps").max(0) as i32;
        let goal = if mode >= 2 { max } else { (max - 1).max(0) };
        *step = (*step).max(goal);
    }
}

/// Gear strength of a bot Hero's four pieces (0 when bare).
pub(super) async fn hero_score(db: &mut DbConn, gear: &Gear, a: i64, hero: i64) -> Result<f64> {
    let rows: Vec<(i64, i64)> = crate::db::query_as("SELECT e.item_index,e.star FROM equip_items e JOIN heroes h ON h.account_id=e.account_id AND e.slot_index IN (h.equip_item_slot_index_1,h.equip_item_slot_index_2,h.equip_item_slot_index_3,h.equip_item_slot_index_4) WHERE h.account_id=$1 AND h.hero_index=$2")
        .bind(a).bind(hero).fetch_all(&mut *db).await?;
    Ok(rows.iter().map(|(item, star)| gear.score(*item, *star)).sum())
}

#[cfg(test)]
mod unit {
    use super::*;
    #[test]
    fn level_tiers_follow_required_levels() {
        assert_eq!(level_tier(1), 1);
        assert_eq!(level_tier(20), 1);
        assert_eq!(level_tier(30), 2);
        assert_eq!(level_tier(31), 3);
        assert_eq!(level_tier(80), 7);
        assert_eq!(level_tier(81), 8);
        assert_eq!(level_tier(100), 8);
    }
    #[test]
    fn tiers_aim_higher_in_order() {
        for level in [15, 40, 70, 95] {
            for age in [0, 6, 20] {
                let t: Vec<_> = [Tier::Weak, Tier::Medium, Tier::Strong, Tier::Elite].iter()
                    .map(|t| { let (a, b, c, _) = target(*t, level, age); (a, b, c) }).collect();
                assert!(t.windows(2).all(|w| w[0] < w[1]), "{level} {age}: {t:?}");
            }
        }
    }
}
