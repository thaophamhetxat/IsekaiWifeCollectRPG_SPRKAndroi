use super::*;

// EquipPresetInfo.SaveEquipParts: armor, secondary gear, accessory, orb, artifact.
// Weapons and treasures are hero-specific and are not changed by Gear Custom.
const SAVE_PARTS: [i64; 5] = [2, 4, 3, 6, 5];

fn blank(index: i64) -> Value {
    let mut v = json!({"EquipStorageSlotIndex":index,"Name":"","LinkInfo":"[]"});
    for i in 1..=10 {
        v[format!("EquipItemSlotIndex{i}")] = json!(0);
    }
    v
}
pub(super) async fn initialize(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
) -> Result<()> {
    let count = state
        .tables
        .extensions
        .rows("StorageSlotExtend")
        .iter()
        .filter(|r| r["IsDefaultOpen"] == true)
        .map(|r| n(r, "SlotCount"))
        .max()
        .unwrap_or(0);
    for i in 1..=count {
        if get(db, account, "equip_storage", i).await?.is_null() {
            put(db, account, "equip_storage", i, &blank(i)).await?;
        }
    }
    Ok(())
}
pub(super) async fn reconcile(db: &mut DbConn, account: i64, v: &mut Value) -> Result<BTreeSet<i64>> {
    let mut missing = BTreeSet::new();
    let referenced: Vec<i64> = (1..=10).map(|part| n(v, &format!("EquipItemSlotIndex{part}"))).filter(|slot| *slot > 0).collect();
    // One round trip for all ten parts instead of one per part.
    let owned: BTreeSet<i64> = if referenced.is_empty() { BTreeSet::new() } else {
        crate::db::query_scalar::<i64>("SELECT slot_index FROM equip_items WHERE account_id=$1 AND slot_index IN (SELECT value FROM json_each($2))")
            .bind(account).bind(json!(referenced).to_string()).fetch_all(&mut *db).await?.into_iter().collect()
    };
    for part in 1..=10 {
        let key = format!("EquipItemSlotIndex{part}");
        let slot = n(v, &key);
        if slot <= 0 { continue; }
        // A preset is a reference, not an ownership lock. Keep references to
        // chest gear, but remove deleted/foreign gear when the preset is used.
        if !owned.contains(&slot) {
            v[key] = json!(0);
            missing.insert(part);
        }
    }
    if !missing.is_empty() {
        put(db, account, "equip_storage", n(v, "EquipStorageSlotIndex"), v).await?;
    }
    Ok(missing)
}
pub(super) async fn preset(db: &mut DbConn, account: i64, v: &Value) -> Result<Value> {
    let mut v = v.clone();
    reconcile(db, account, &mut v).await?;
    let mut slots = vec![];
    let mut uids = vec![];
    for i in 1..=10 {
        let slot = n(&v, &format!("EquipItemSlotIndex{i}"));
        slots.push(slot);
        let uid = if slot > 0 {
            slot.to_string()
        } else {
            String::new()
        };
        uids.push(uid);
    }
    Ok(
        json!({"EquipStorageSlotIndex":v["EquipStorageSlotIndex"],"Name":v["Name"],"EquipItemSlotIndex":slots,"EquipItemUid":uids}),
    )
}
pub(super) async fn execute(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    initialize(db, state, account).await?;
    let all = list(db, account, "equip_storage").await?;
    let mut out = item::success();
    if action == "buy_equip_storage_slot" {
        let next = all
            .iter()
            .map(|r| n(r, "EquipStorageSlotIndex"))
            .max()
            .unwrap_or(0)
            + 1;
        let r = state
            .tables
            .extensions
            .rows("StorageSlotExtend")
            .iter()
            .filter(|r| n(r, "SlotCount") >= next)
            .min_by_key(|r| n(r, "SlotCount"))
            .ok_or_else(|| rule("MaxSlotCount"))?;
        out["CurrencyResult"] = hero::currency(db, account, "Gem", -n(r, "ExtendPrice")).await?;
        let v = blank(next);
        put(db, account, "equip_storage", next, &v).await?;
        out["NewEquipStorageSlotInfo"] = v.clone();
        out["EquipPresetInfo"] = preset(db, account, &v).await?;
        return Ok(out);
    }
    let index = req.number("EquipStorageSlotIndex", 0)?;
    let mut v = get(db, account, "equip_storage", index).await?;
    if v.is_null() {
        return Err(rule("SlotNotFound"));
    }
    let missing = reconcile(db, account, &mut v).await?;
    match action {
        "change_equip_storage_slot_name" | "add_equip_storage_slot" => {
            let name = req.0.get("Name").map(|s| s.trim())
                .unwrap_or_else(|| v["Name"].as_str().unwrap_or(""));
            if name.chars().count() > 40 || name.chars().any(char::is_control) {
                return Err(rule("InvalidName"));
            }
            v["Name"] = json!(name);
            if action == "add_equip_storage_slot" {
                let hero_id =
                    i32::try_from(req.number("HeroIndex", 0)?).map_err(|_| rule("NoHero"))?;
                let h = hero::info(db, account, hero_id).await?;
                let parts: Vec<i64> = serde_json::from_str(req.text("HeroPartIndex"))
                    .map_err(|_| rule("InvalidEquipItem"))?;
                // Zero denotes an empty position; repeated zeros are valid.
                let slots: Vec<i64> = serde_json::from_str(req.text("EquipItemSlotIndex"))
                    .map_err(|_| rule("InvalidEquipItemSlotIndex"))?;
                if slots.is_empty()
                    || slots.len() > SAVE_PARTS.len()
                    || parts.len() != slots.len()
                    || parts.iter().collect::<BTreeSet<_>>().len() != parts.len()
                    || parts.iter().any(|p| !SAVE_PARTS.contains(p))
                    || slots.iter().any(|s| *s < 0)
                    || slots.iter().filter(|s| **s > 0).collect::<BTreeSet<_>>().len()
                        != slots.iter().filter(|s| **s > 0).count()
                    || !slots.iter().any(|s| *s > 0)
                {
                    return Err(rule("InvalidEquipItemSlotIndex"));
                }
                for i in 1..=10 {
                    v[format!("EquipItemSlotIndex{i}")] = json!(0);
                }
                for (part, slot) in parts.into_iter().zip(slots) {
                    if slot == 0 {
                        continue;
                    }
                    let eq = equip(db, account, slot).await?;
                    compatible(state, &h, &eq, part)?;
                    v[format!("EquipItemSlotIndex{}", part)] = json!(slot);
                }
                let old = req.number("OldEquipStorageSlotIndex", 0)?;
                if old > 0 && old != index {
                    let mut previous = get(db, account, "equip_storage", old).await?;
                    if previous.is_null() {
                        return Err(rule("SlotNotFound"));
                    }
                    previous["LinkInfo"] = json!("[]");
                    put(db, account, "equip_storage", old, &previous).await?;
                    out["OldEquipStorageSlotInfo"] = previous;
                } else {
                    out["OldEquipStorageSlotInfo"] = Value::Null;
                }
                v["LinkInfo"] = json!(json!([hero_id]).to_string());
            }
            out["NewName"] = v["Name"].clone();
        }
        "reset_equip_storage_slot" => {
            let name = v["Name"].clone();
            v = blank(index);
            v["Name"] = name;
        }
        "remove_hero_equip_storage_slot" => {
            v["LinkInfo"] = json!("[]");
        }
        "set_equip_storage_slot" => {
            let hero_id = i32::try_from(req.number("HeroIndex", 0)?).map_err(|_| rule("NoHero"))?;
            let h = hero::info(db, account, hero_id).await?;
            // Missing gear leaves the hero's current piece in place. Persist
            // that replacement so the next load no longer references deletion.
            for part in &missing {
                let key = format!("EquipItemSlotIndex{part}");
                v[&key] = h[&key].clone();
            }
            let mut equipped = vec![];
            let mut removed = vec![];
            let mut old_removed = vec![];
            let mut old_hero = 0;
            for part in SAVE_PARTS {
                let key = format!("EquipItemSlotIndex{part}");
                let slot = n(&v, &key);
                if slot > 0 {
                    let eq = equip(db, account, slot).await?;
                    compatible(state, &h, &eq, part)?;
                }
            }
            for part in SAVE_PARTS {
                let key = format!("EquipItemSlotIndex{part}");
                let slot = n(&v, &key);
                let previous = n(&h, &key);
                if previous > 0 && previous != slot {
                    removed.push(previous);
                }
                if slot > 0 {
                    for p in 1..=crate::models::hero::EQUIP_PARTS {
                        let col = format!("equip_item_slot_index_{p}");
                        let owners:Vec<i32>=crate::db::query_scalar(sqlx::AssertSqlSafe(format!("SELECT hero_index FROM heroes WHERE account_id=$1 AND hero_index<>$2 AND {col}=$3"))).bind(account).bind(hero_id).bind(slot).fetch_all(&mut *db).await?;
                        if let Some(owner) = owners.first() {
                            old_hero = *owner;
                            old_removed.push(slot);
                        }
                        crate::db::query(sqlx::AssertSqlSafe(format!(
                            "UPDATE heroes SET {col}=0 WHERE account_id=$1 AND {col}=$2"
                        )))
                        .bind(account)
                        .bind(slot)
                        .execute(&mut *db)
                        .await?;
                    }
                    equipped.push(slot);
                }
                crate::db::query(sqlx::AssertSqlSafe(format!("UPDATE heroes SET equip_item_slot_index_{part}=$1 WHERE account_id=$2 AND hero_index=$3"))).bind(slot).bind(account).bind(hero_id).execute(&mut *db).await?;
            }
            v["LinkInfo"] = json!(json!([hero_id]).to_string());
            out["NewHeroIndex"] = json!(hero_id);
            out["HeroIndex"] = json!(hero_id);
            out["OldHeroIndex"] = json!(old_hero);
            out["NewEquippedSlotIndex"] = json!(equipped);
            out["NewUnEquippedSlotIndex"] = json!(removed);
            // The native preset helper must clear previous owners in its cache too.
            out["UnEquippedSlotIndices"] = json!(removed.iter().chain(&old_removed)
                .copied().collect::<BTreeSet<_>>());
            out["OldUnEquippedSlotIndex"] = json!(old_removed);
            out["HeroInfo"] = hero::info(db, account, hero_id).await?;
        }
        _ => return Err(rule("Fail")),
    }
    put(db, account, "equip_storage", index, &v).await?;
    out["EquipStorageSlotIndex"] = json!(index);
    out["EquipStorageSlotInfo"] = v.clone();
    out["EquipPresetInfo"] = preset(db, account, &v).await?;
    Ok(out)
}
fn compatible(state: &AppState, h: &Value, eq: &EquipItemInfo, part: i64) -> Result<()> {
    let data = meta(state, eq.item_index)?;
    if n(data, "PartType") != part || n(data, "ReqLevel") > n(h, "Level") || eq.identified == 0 {
        return Err(rule("InvalidEquipItem"));
    }
    if data["CreatureIndex"]
        .as_array()
        .is_some_and(|v| !v.is_empty() && !v.contains(&h["HeroIndex"]))
    {
        return Err(rule("NotCorrectHero"));
    }
    let hero = state
        .tables
        .hero_shop
        .heroes
        .get(&(n(h, "HeroIndex") as i32))
        .ok_or_else(|| rule("NoHero"))?;
    if let Some(tags) = data["TagType"].as_array() {
        if !tags.is_empty() && !tags.contains(&hero["TagType"]) {
            return Err(rule("NotCorrectHero"));
        }
    }
    Ok(())
}
