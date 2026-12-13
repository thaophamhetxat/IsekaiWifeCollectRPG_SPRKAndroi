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
    Ok(())
}

pub(super) fn rewards(items: &mut HashMap<i32, TutorialItem>) -> Result<(), Box<dyn std::error::Error>> {
    for hero in heroes() {
        items.insert(index(hero), serde_json::from_value(json!({"Kind": "Equip"}))?);
    }
    Ok(())
}
