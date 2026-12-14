//! "Vật định tình {Hero}": one wedding ring item per Hero who can be married.
//! The rings exist in code on both sides, because the offline phone's client
//! tables live outside the APK: the client's are in SprkWeddingRing.cs, with the
//! same index and code.
use super::{tutorial::TutorialItem, InventoryTable};
use serde_json::json;
use std::collections::HashMap;

/// A ring's item index is this plus the Hero's index.
const FIRST: i32 = 9_910_000;

pub(crate) fn index(hero: i64) -> i32 {
    FIRST + hero as i32
}

/// The item indices rings may use. A ring is equipment that only goes in the
/// ring slot, hero position 11.
pub(crate) const RANGE: std::ops::RangeInclusive<i64> = FIRST as i64 + 1..=FIRST as i64 + 999;

pub(crate) fn is(item: i32) -> bool {
    RANGE.contains(&i64::from(item))
}

pub(crate) const SLOT: i32 = 11;

/// "Linh hồn tình yêu kết tinh": the ring's level-up material. One drops from a
/// won PvE battle with a married Hero in the party (api/wedding.rs).
pub(crate) const MATERIAL: i32 = 9_900_101;

/// A ring's stats live in its own `equip_items` row: the main stat in
/// `enchant_option_index_1`/`_step_1` (MAIN_* and the value), the one sub line
/// in `_index_2`/`_step_2` (1-based into SUBS, the value in tenths of a percent
/// like EquipOptionTable). The client reads the same codes (SprkWeddingRing.cs),
/// never through EquipOptionTable, whose indices start at 101.
pub(crate) const MAIN_ATK: i32 = 1;
pub(crate) const MAIN_HP: i32 = 2;
pub(crate) const MAIN_RANGE: [(i32, i32); 2] = [(600, 1_200), (9_000, 18_000)];
/// Crit rate, crit damage, attack speed, dodge, penetration, recovery received.
pub(crate) const SUBS: [(i32, i32); 6] = [(60, 120), (120, 240), (60, 120), (60, 120), (60, 120), (60, 120)];

/// Rings start at level 1 and stop at MAX_LEVEL (5 stars, a star every 10).
pub(crate) const MAX_LEVEL: i64 = 50;

/// What raising a ring from `level` to the next costs: material stones and
/// gold, like an ordinary T10 awakening (100 000 gold a star). 1 stone +
/// 100 000 gold per level at 1-9, 2 + 200 000 at 10-19, ... 149 stones and
/// 14 900 000 gold from Lv1 to Lv50. The wife's Điểm tình nghĩa is not spent.
pub(crate) fn cost(level: i64) -> Option<(i32, i64)> {
    if !(1..MAX_LEVEL).contains(&level) {
        return None;
    }
    let tier = level / 10 + 1;
    Some((tier as i32, GOLD_PER_TIER * tier))
}

pub(crate) const GOLD_PER_TIER: i64 = 100_000;

/// [main kind, main value, sub line, sub value], fixed for the ring's life.
pub(crate) fn roll(rng: &mut impl rand::RngExt) -> [i32; 4] {
    let main = if rng.random_bool(0.5) { MAIN_ATK } else { MAIN_HP };
    let (lo, hi) = MAIN_RANGE[(main - 1) as usize];
    let sub = rng.random_range(1..=SUBS.len() as i32);
    let (slo, shi) = SUBS[(sub - 1) as usize];
    [main, rng.random_range(lo..=hi), sub, rng.random_range(slo..=shi)]
}

fn heroes() -> impl Iterator<Item = i64> {
    crate::api::home::allowed().iter().copied()
}

pub(super) fn inventory(table: &mut InventoryTable) -> Result<(), Box<dyn std::error::Error>> {
    // Equipment with no options or runes; not for sale or breakable, like SPRK_XDD.
    let template = table.items.get(&9_900_001).ok_or("Missing item SPRK_XDD")?.clone();
    for hero in heroes() {
        let mut ring = template.clone();
        ring["Index"] = json!(index(hero));
        ring["Code"] = json!(format!("SPRK_RING_{hero}"));
        ring["Type"] = json!(1);
        ring["Grade"] = json!(90);
        ring["ItemMaxCap"] = json!(1);
        ring["ReplaceNameKey"] = json!("");
        ring["ReplaceDesc2Key"] = json!("");
        if table.items.insert(index(hero), ring).is_some() {
            return Err(format!("Wedding ring index already used: {}", index(hero)).into());
        }
        table.equipment.insert(index(hero), json!({
            "OptionCount": 0, "OptionIndex": null, "OptionGroupIndex": null,
            "EnableDuplicationOption": false, "MinRuneCount": 0, "MaxRuneCount": 0,
            "UniqueOptionIndex": null, "UniqueOptionGroupIndex": null
        }));
    }
    let mut material = template.clone();
    material["Index"] = json!(MATERIAL);
    material["Code"] = json!("SPRK_LOVE_CRYSTAL");
    material["Grade"] = json!(6);
    material["ReplaceNameKey"] = json!("");
    material["ReplaceDesc2Key"] = json!("");
    if table.items.insert(MATERIAL, material).is_some() {
        return Err(format!("Ring material index already used: {MATERIAL}").into());
    }
    Ok(())
}

pub(super) fn rewards(items: &mut HashMap<i32, TutorialItem>) -> Result<(), Box<dyn std::error::Error>> {
    for hero in heroes() {
        items.insert(index(hero), serde_json::from_value(json!({"Kind": "Equip"}))?);
    }
    items.insert(MATERIAL, serde_json::from_value(json!({"Kind": "Item"}))?);
    Ok(())
}
