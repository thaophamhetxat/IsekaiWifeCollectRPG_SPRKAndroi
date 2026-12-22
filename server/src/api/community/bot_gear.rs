//! SPRK offline bots: equipment (F4.3). Every pool Hero of a bot wears a
//! weapon, armor, accessory and secondary gear for its own class, no higher
//! than its level allows (`ReqLevel`). The weapon is the Hero's unique weapon
//! at 5 stars in every tier (artifact, Unique Treasures and Soul Weapon are in
//! `bot_max`). The tier sets the quality of the rest:
//!
//! | Tier   | Gear tier          | Grade | Awakening (star)   | Options        |
//! |--------|--------------------|-------|--------------------|----------------|
//! | weak   | one below its level| 2     | 0 (1 from day 14)  | rolled         |
//! | medium | its level          | 3 → 4 | 0 → 2 by age       | rolled         |
//! | strong | its level          | 5     | 2 → 4 by age       | max - 1 step   |
//! | elite  | its level          | 6     | 5                  | max step       |
//!
//! From medium up, a Hero of level 91 or more that has a PvP build
//! (`BotPvpBuild.json`) also wears the four Technomagic pieces of the build's
//! set (armor, secondary, accessory, orb; the weapon stays), at the tier's
//! star above. Each piece holds one Technomagic line: medium gets 2 of the 4
//! the build names, strong 3 or 4 of its first or second option, elite all 4 of
//! the first. Which lines are right is fixed per bot and Hero.
//!
//! Gear follows the Hero's level and the bot's age day by day, so it improves
//! gradually and never jumps. A piece is replaced only by a strictly better
//! one (gear tier, grade, then star), and the old bot-owned row is deleted, so
//! running again never adds pieces. A Technomagic piece and a unique weapon
//! gain their stars in place (the weapon's Soul Weapon stays with its row);
//! the hourly awakening never touches them. Only bot rows are written.
use super::*;
use super::bots::{Bot, Rng, Tier};
use super::bot_mind::{self, Class, Role};
use crate::models::equip::EquipItemInfo;
use std::collections::HashMap;

/// Raise to make every bot re-check its gear on the next start.
pub(super) const GEAR_VERSION: i64 = 4;
/// Ordinary gear tiers (tier 9 is Technomagic, with its own rules).
const MAX_TIER: i64 = 8;
const TM_TIER: i64 = 9;
/// The rank tier of a unique weapon.
const UW_TIER: i64 = 10;
pub(super) const MAX_STAR: i64 = 5;
/// Weapon, Armor, Accessory, SecondGear (native HeroPartIndex 1-4) and Orb (6).
const PARTS: [i64; 5] = [1, 2, 3, 4, 6];
/// The Technomagic parts in the order of a build's lines, with the base of
/// their line option IDs (8100 + line on armor, and so on).
const TM_PARTS: [(i64, i64); 4] = [(2, 8100), (4, 8200), (3, 8300), (6, 8400)];

const PVP_BUILD: &str = include_str!("../../../tables/BotPvpBuild.json");

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Build { pub(super) set: i64, pub(super) weak_pvp: bool, pub(super) options: Vec<[i64; 4]> }

pub(super) fn builds() -> &'static HashMap<i64, Build> {
    static BUILDS: std::sync::OnceLock<HashMap<i64, Build>> = std::sync::OnceLock::new();
    BUILDS.get_or_init(|| {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct File { heroes: HashMap<i64, Build> }
        serde_json::from_str::<File>(PVP_BUILD).expect("BotPvpBuild.json").heroes
    })
}

/// A Hero the PvP guide gives up on.
pub(super) fn weak_pvp(hero: i64) -> bool { builds().get(&hero).is_some_and(|b| b.weak_pvp) }

/// Whether a bot of `tier` keeps `hero` out of its PvP teams when it can.
pub(super) fn avoids(tier: Tier, hero: i64) -> bool { matches!(tier, Tier::Strong | Tier::Elite) && weak_pvp(hero) }

/// The four lines most builds of `class` name first: what a Hero the guide
/// gives no options for carries (the weak-in-PvP ones, for PvE).
fn class_lines(class: Class) -> Option<[i64; 4]> {
    let mut count: std::collections::BTreeMap<[i64; 4], usize> = Default::default();
    for (hero, build) in builds() {
        if bot_mind::metas().get(hero).map(|m| m.class) == Some(class) {
            if let Some(first) = build.options.first() { *count.entry(*first).or_default() += 1; }
        }
    }
    // The most frequent; the smallest of equals.
    count.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|(lines, _)| lines)
}

/// The Technomagic a bot's Hero aims for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TmPlan { pub(super) set: i64, pub(super) lines: [i64; 4], pub(super) wanted: [i64; 4] }

/// None for weak bots and for Heroes without a build (they keep ordinary gear).
pub(super) fn tm_plan(tier: Tier, account: i64, hero: i64) -> Option<TmPlan> {
    if tier == Tier::Weak { return None; }
    let build = builds().get(&hero)?;
    let class = bot_mind::metas().get(&hero)?.class;
    let mut rng = Rng::new(account, hero, 0x7E57);
    let wanted = if build.options.is_empty() {
        if !build.weak_pvp { return None; }
        class_lines(class)?
    } else if tier == Tier::Strong {
        build.options[rng.below(build.options.len().min(2))]
    } else {
        build.options[0]
    };
    let right = match tier { Tier::Medium => 2, Tier::Strong => 3 + rng.below(2), _ => 4 };
    // Wrong lines are ones other builds of the class use, never one of this
    // option, so the count of right lines is exact.
    let pool = |same_class: bool| {
        let mut v: Vec<i64> = builds().iter()
            .filter(|(h, _)| !same_class || bot_mind::metas().get(*h).map(|m| m.class) == Some(class))
            .flat_map(|(_, b)| b.options.iter().flatten().copied())
            .filter(|l| !wanted.contains(l)).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let mut wrong = pool(true);
    if wrong.is_empty() { wrong = pool(false); }
    let mut places = [0usize, 1, 2, 3];
    rng.shuffle(&mut places);
    let mut lines = wanted;
    for &place in places.iter().take(4 - right) { lines[place] = wrong[rng.below(wrong.len())]; }
    Some(TmPlan { set: build.set, lines, wanted })
}

/// The two ordinary options of a Technomagic piece, by the Hero's role.
fn tm_options(role: Role, rng: &mut Rng) -> [i32; 2] {
    match role {
        // P.Block, M.Block, HP, P.DEF, M.DEF
        Role::Tank => two(&[8009, 8018, 8002, 8003, 8004], rng),
        // MP per attack, and one of HP, P.DEF, M.DEF
        Role::Healer => [8016, [8002, 8003, 8004][rng.below(3)]],
        // Crit, Crit DMG, ATK, Penetration
        _ => two(&[8005, 8008, 8001, 8007], rng),
    }
}

fn two(from: &[i32], rng: &mut Rng) -> [i32; 2] {
    let mut v = from.to_vec();
    rng.shuffle(&mut v);
    [v[0], v[1]]
}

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
    /// ordinary or Technomagic item -> the classes that may wear it
    classes: HashMap<i64, Vec<i64>>,
    /// (part, class, set) -> Technomagic pieces
    technomagic: HashMap<(i64, i64, i64), Vec<i64>>,
}

impl Gear {
    pub(super) fn load(s: &AppState) -> Gear {
        let mut gear = Gear { pieces: HashMap::new(), unique: HashMap::new(), rank: HashMap::new(), classes: HashMap::new(), technomagic: HashMap::new() };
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
                    gear.rank.insert(item, (UW_TIER, 0));
                }
                continue;
            }
            // Technomagic (not the restored variant).
            if n(r, "EquipType") == 1 && n(r, "EquipGrade") == 0 && tier == TM_TIER {
                gear.rank.insert(item, (tier, grade));
                for class in r["TagType"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
                    gear.technomagic.entry((part, class, n(r, "SetGroupType"))).or_default().push(item);
                    gear.classes.entry(item).or_default().push(class);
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
        for list in gear.technomagic.values_mut() { list.sort_unstable(); }
        gear
    }

    /// The Hero's unique weapon (the one a Soul Weapon is made from).
    pub(super) fn unique_of(&self, hero: i64) -> Option<i64> { self.unique.get(&hero).copied() }

    /// An ordinary piece (not a unique weapon, whose level follows its Hero).
    pub(super) fn is_ordinary(&self, item: i64) -> bool { self.rank.get(&item).is_some_and(|(tier, _)| (1..=MAX_TIER).contains(tier)) }

    /// Gear tier of a piece (10 for a unique weapon, 0 when unknown).
    pub(super) fn tier_of(&self, item: i64) -> i64 { self.rank.get(&item).map_or(0, |r| r.0) }

    /// Gear strength of one piece, for bot-versus-bot matches.
    pub(super) fn score(&self, item: i64, star: i64) -> f64 {
        let (tier, grade) = self.rank.get(&item).copied().unwrap_or((0, 0));
        let tier = if tier == UW_TIER { MAX_TIER + 2 } else { tier };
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
        let row = crate::db::query("SELECT level,equip_item_slot_index_1,equip_item_slot_index_2,equip_item_slot_index_3,equip_item_slot_index_4,equip_item_slot_index_6 FROM heroes WHERE account_id=$1 AND hero_index=$2")
            .bind(bot.account).bind(hero).fetch_optional(&mut *db).await?;
        let Some(row) = row else { continue };
        let level: i64 = row.get("level");
        let class = s.tables.hero_shop.heroes.get(&(hero as i32)).map(|h| n(h, "TagType")).unwrap_or(0);
        let (want_tier, want_grade, star, options) = target(bot.tier, level, age);
        let plan = tm_plan(bot.tier, bot.account, hero);
        let role = bot_mind::metas().get(&hero).map_or(Role::Dps, |m| m.role);
        for part in PARTS {
            let column = format!("equip_item_slot_index_{part}");
            let current_slot: i64 = row.get(column.as_str());
            let current: Option<(i64, i64, i64)> = if current_slot > 0 {
                crate::db::query_as("SELECT item_index,star,level FROM equip_items WHERE account_id=$1 AND slot_index=$2")
                    .bind(bot.account).bind(current_slot).fetch_optional(&mut *db).await?
            } else { None };
            // Every bot fights with the Hero's unique weapon.
            let unique = (part == 1).then(|| gear.unique_of(hero)).flatten();
            // The build's Technomagic piece and line for this part.
            let technomagic = plan.as_ref().and_then(|p| {
                let index = TM_PARTS.iter().position(|(q, _)| *q == part)?;
                let list = gear.technomagic.get(&(part, class, p.set))?;
                let mut rng = Rng::new(bot.account, hero * 16 + part, 0x7E);
                let item = list[rng.below(list.len())];
                let req = s.tables.extensions.rows("EquipItem").iter().find(|r| n(r, "ItemIndex") == item).map_or(0, |r| n(r, "ReqLevel"));
                (level >= req).then(|| (item, TM_PARTS[index].1 + p.lines[index]))
            });
            // The orb position holds Technomagic only.
            if part == 6 && technomagic.is_none() { continue; }
            let choice = match unique.or(technomagic.map(|t| t.0)) {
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
            let star = if tier == UW_TIER { MAX_STAR } else { star };
            let wanted = Rank { tier, grade, star };
            if let Some((have, have_star, have_level)) = current {
                let (t, g) = gear.rank.get(&have).copied().unwrap_or((0, 0));
                // A piece of another class is replaced whatever its quality.
                let suits = gear.classes.get(&have).is_none_or(|c| c.contains(&class));
                // The same Technomagic piece or unique weapon gains stars in
                // place: it keeps its lines and its Soul Weapon.
                if have == item && (tier == TM_TIER || tier == UW_TIER) && have_star < star {
                    crate::db::query("UPDATE equip_items SET star=$1,level=CASE WHEN $2>0 THEN $2 ELSE level END WHERE account_id=$3 AND slot_index=$4")
                        .bind(star).bind(if tier == UW_TIER { level } else { 0 }).bind(bot.account).bind(current_slot).execute(&mut *db).await?;
                    changed.push(Worn { hero, item, star, tier, grade });
                    continue;
                }
                if suits && (Rank { tier: t, grade: g, star: have_star }) >= wanted {
                    // A unique weapon's level is the Hero's level.
                    if t == UW_TIER && have_level != level {
                        crate::db::query("UPDATE equip_items SET level=$1 WHERE account_id=$2 AND slot_index=$3")
                            .bind(level).bind(bot.account).bind(current_slot).execute(&mut *db).await?;
                    }
                    continue;
                }
            }
            let mut piece = EquipItemInfo { item_index: item as i32, star: star as i32, created_time: s.server_time_str(), ..Default::default() };
            if tier == UW_TIER { piece.level = level as i32; }
            let line = technomagic.filter(|t| t.0 == item).map(|t| t.1);
            let chosen: &[i32] = &match line {
                Some(_) => tm_options(role, &mut Rng::new(bot.account, hero * 16 + part, 0x0B7)),
                None => [0, 0],
            };
            let chosen = if line.is_some() { chosen } else { &[] };
            if n(&s.tables.inventory.equipment[&(item as i32)], "OptionCount") > 0
                && crate::api::inventory::item::make_options(s, item as i32, &mut piece, chosen).is_ok() && options > 0 {
                raise(s, &mut piece, options);
            }
            let mut rewards = Rewards::default();
            crate::api::tutorial::equipment(db, bot.account, piece, &mut rewards).await?;
            let slot = rewards.equipment.last().map(|e| e.slot_index as i64).ok_or_else(|| rule("Fail"))?;
            if let Some(line) = line {
                crate::db::query("UPDATE equip_items SET extra_option_index_1=$1,extra_option_step_1=1 WHERE account_id=$2 AND slot_index=$3")
                    .bind(line).bind(bot.account).bind(slot).execute(&mut *db).await?;
            }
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
pub(super) fn raise(s: &AppState, piece: &mut EquipItemInfo, mode: i64) {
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

/// Gear strength of a Hero's worn weapon, armor, accessory, secondary and orb
/// (0 when bare). Technomagic lines and set bonuses are not counted.
pub(super) async fn hero_score(db: &mut DbConn, gear: &Gear, a: i64, hero: i64) -> Result<f64> {
    let rows: Vec<(i64, i64)> = crate::db::query_as("SELECT e.item_index,e.star FROM equip_items e JOIN heroes h ON h.account_id=e.account_id AND e.slot_index IN (h.equip_item_slot_index_1,h.equip_item_slot_index_2,h.equip_item_slot_index_3,h.equip_item_slot_index_4,h.equip_item_slot_index_6) WHERE h.account_id=$1 AND h.hero_index=$2")
        .bind(a).bind(hero).fetch_all(&mut *db).await?;
    Ok(rows.iter().map(|(item, star)| gear.score(*item, *star)).sum())
}

/// The gear multiplier of every bot's simulated PvE results (World Boss,
/// Challenge Raid, Guild Raid, Conquest):
/// `(1 + its gear / 60) / (1 + its tier's average gear / 60)`.
///
/// A bot's gear is the `hero_score` of worn pieces averaged over its pool (a
/// bare Hero counts 0), so it does not move with the day's team; the tier's
/// average is the mean of its bots. A tier's multipliers average 1: gear moves
/// bots within their tier, the tier factors stay what they were. Results built
/// on team power already count gear and must not take it again.
pub(super) async fn pve_factors(db: &mut DbConn, gear: &Gear) -> Result<HashMap<i64, f64>> {
    let bots: Vec<(i64, String, String)> = crate::db::query_as("SELECT account_id,tier,pool FROM bot_accounts")
        .fetch_all(&mut *db).await?;
    let worn: Vec<(i64, i64, i64)> = crate::db::query_as("SELECT b.account_id,e.item_index,e.star FROM bot_accounts b JOIN heroes h ON h.account_id=b.account_id AND h.hero_index IN (SELECT value FROM json_each(b.pool)) JOIN equip_items e ON e.account_id=h.account_id AND e.slot_index IN (h.equip_item_slot_index_1,h.equip_item_slot_index_2,h.equip_item_slot_index_3,h.equip_item_slot_index_4,h.equip_item_slot_index_6)")
        .fetch_all(&mut *db).await?;
    let mut total: HashMap<i64, f64> = HashMap::new();
    for (account, item, star) in worn { *total.entry(account).or_default() += gear.score(item, star); }
    let mut own = vec![];
    for (account, tier, pool) in bots {
        let heroes = parse::<Vec<i64>>(&pool)?.len();
        if heroes > 0 { own.push((account, tier, total.get(&account).copied().unwrap_or(0.0) / heroes as f64)); }
    }
    let mut tiers: HashMap<&str, (f64, usize)> = HashMap::new();
    for (_, tier, score) in &own {
        let e = tiers.entry(tier.as_str()).or_default();
        e.0 += score;
        e.1 += 1;
    }
    Ok(own.iter().map(|(account, tier, score)| {
        let (sum, count) = tiers[tier.as_str()];
        (*account, (1.0 + score / 60.0) / (1.0 + sum / count as f64 / 60.0))
    }).collect())
}

/// A bot's multiplier from `pve_factors` (1 for one not listed).
pub(super) fn pve_factor(factors: &HashMap<i64, f64>, account: i64) -> f64 { factors.get(&account).copied().unwrap_or(1.0) }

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
