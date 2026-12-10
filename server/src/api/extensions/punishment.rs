use super::*;
use crate::models::item::ItemGrant;
use rand::RngExt;

/// CachedHeroInfo needs the rolls of every rune referenced by its rune pages,
/// including inactive pages. Account login resolves these from EquipItemInfos;
/// remote heroes and saved battle snapshots have no account inventory to query.
pub(crate) async fn options(
    db: &mut DbConn,
    account: i64,
    hero: &Value,
) -> Result<Value> {
    let slots: BTreeSet<i64> = hero["HeroRunePageInfos"].as_array().into_iter().flatten()
        .map(|page| n(page, "EquipItemSlotIndex")).filter(|slot| *slot > 0).collect();
    let mut options = vec![];
    for slot in slots {
        let raw: Option<String> = crate::db::query_scalar(
            "SELECT punishment_rune_option FROM equip_items WHERE account_id=$1 AND slot_index=$2",
        ).bind(account).bind(slot).fetch_optional(&mut *db).await?.flatten();
        if let Some(raw) = raw {
            let mut option: Value = serde_json::from_str(&raw)
                .map_err(|e| ServerError::Internal(e.to_string()))?;
            option["EquipItemSlotIndex"] = json!(slot);
            options.push(option);
        }
    }
    Ok(json!(options))
}

/// `options` for several heroes with one statement.
pub(crate) async fn options_for(
    db: &mut DbConn,
    account: i64,
    heroes: &[Value],
) -> Result<Vec<Value>> {
    let slot_sets: Vec<BTreeSet<i64>> = heroes.iter().map(|hero| hero["HeroRunePageInfos"].as_array().into_iter().flatten()
        .map(|page| n(page, "EquipItemSlotIndex")).filter(|slot| *slot > 0).collect()).collect();
    let all: BTreeSet<i64> = slot_sets.iter().flatten().copied().collect();
    let mut stored = std::collections::HashMap::<i64, String>::new();
    if !all.is_empty() {
        let list = serde_json::to_string(&all).map_err(|e| ServerError::Internal(e.to_string()))?;
        for (slot, raw) in crate::db::query_as::<(i64, Option<String>)>(
            "SELECT slot_index,punishment_rune_option FROM equip_items WHERE account_id=$1 AND slot_index IN (SELECT value FROM json_each($2))",
        ).bind(account).bind(list).fetch_all(&mut *db).await? {
            if let Some(raw) = raw { stored.insert(slot, raw); }
        }
    }
    slot_sets.iter().map(|slots| {
        let mut options = vec![];
        for slot in slots {
            if let Some(raw) = stored.get(slot) {
                let mut option: Value = serde_json::from_str(raw)
                    .map_err(|e| ServerError::Internal(e.to_string()))?;
                option["EquipItemSlotIndex"] = json!(slot);
                options.push(option);
            }
        }
        Ok(json!(options))
    }).collect()
}

pub(crate) async fn attached(db: &mut DbConn, account: i64, slot: i64) -> Result<bool> {
    Ok(crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM hero_details h,json_each(h.data,'$.HeroRunePageInfos') r WHERE h.account_id=$1 AND json_extract(r.value,'$.EquipItemSlotIndex')=$2)").bind(account).bind(slot).fetch_one(db).await?)
}
async fn stored(
    db: &mut DbConn,
    account: i64,
    slot: i64,
) -> Result<EquipItemInfo> {
    let r = crate::db::query(
        "SELECT * FROM equip_items WHERE account_id=$1 AND slot_index=$2 AND inventory_type IN (0,3)",
    )
    .bind(account)
    .bind(slot)
    .fetch_optional(&mut *db)
    .await?
    .ok_or_else(|| rule("EquipItemNotFound"))?;
    Ok(EquipItemInfo::from_row(&r))
}
pub(crate) async fn available(
    db: &mut DbConn,
    account: i64,
    slot: i64,
) -> Result<EquipItemInfo> {
    let eq = stored(db, account, slot).await?;
    if eq.locked != 0 || attached(db, account, slot).await? {
        return Err(rule("LockedEquip"));
    }
    Ok(eq)
}
// Equipping moves a rune; unlike crafting and dismantling it does not consume
// the equipment. A lock must not prevent the move, but a rune already assigned
// to any hero/page must not be assigned a second time.
pub(super) async fn for_equipping(
    db: &mut DbConn,
    account: i64,
    slot: i64,
) -> Result<EquipItemInfo> {
    let eq = stored(db, account, slot).await?;
    if attached(db, account, slot).await? {
        return Err(rule("AlreadyEquippedRune"));
    }
    Ok(eq)
}
pub(super) async fn execute(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    let settings = get(db, account, "punishment_storage", 0).await?;
    let extend = n(&settings, "Extend");
    let storage = state
        .tables
        .inventory
        .extensions
        .iter()
        .find(|r| n(r, "InventoryType") == 3)
        .ok_or_else(|| rule("ItemDataNotFound"))?;
    if action == "extend_punishment_rune_storage_slot" {
        let cost = n(storage, "EquipItemExtendPrice");
        if req.number("ReqGem", -1)? != cost || extend >= n(storage, "EquipItemExtendCount") {
            return Err(rule("InvalidPrice"));
        }
        let currency = hero::currency(db, account, "Gem", -cost).await?;
        put(
            db,
            account,
            "punishment_storage",
            0,
            &json!({"Extend":extend+1}),
        )
        .await?;
        return Ok(
            json!({"BaseResult":"Success","Result":"Success","CurrencyResult":currency,"PunishmentRuneStorageExtend":extend+1}),
        );
    }
    let id = req.number("PunishmentRuneIndex", 0)?;
    let data = row(state, "PunishmentRune", &[("PunishmentRuneIndex", id)])?;
    let owned:i64=crate::db::query_scalar("SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND punishment_rune_option IS NOT NULL").bind(account).fetch_one(&mut *db).await?;
    let max = state
        .tables
        .hero_shop
        .constant("MaxPunishmentRuneItemCount", 100)
        + extend * n(storage, "EquipItemExtendSize");
    if owned >= max {
        return Err(rule("EquipItemFull"));
    }
    let cost = row(
        state,
        "PunishmentRuneItemCount",
        &[("PunishmentRuneCount", owned)],
    )?;
    let ingredients: Vec<i64> = serde_json::from_str(req.text("IngredientRuneIndices"))
        .map_err(|_| rule("InvalidMaterial"))?;
    if ingredients.is_empty() || ingredients.len() > 100 {
        return Err(rule("InvalidMaterial"));
    }
    let tags: Vec<String> = serde_json::from_str(
        state
            .tables
            .hero_shop
            .constants
            .get("PunishmentRuneIngredientRuneTags")
            .ok_or_else(|| rule("ItemDataNotFound"))?,
    )
    .map_err(|_| rule("ItemDataNotFound"))?;
    let gauges: Vec<i64> = serde_json::from_str(
        state
            .tables
            .hero_shop
            .constants
            .get("PunishmentRuneIngredientRuneGaugePerRune")
            .ok_or_else(|| rule("ItemDataNotFound"))?,
    )
    .map_err(|_| rule("ItemDataNotFound"))?;
    let mut gauge = 0;
    let mut counts = std::collections::BTreeMap::<i64, i32>::new();
    for id in ingredients {
        let r = row(state, "RuneItem", &[("ItemIndex", id)])?;
        let amount = tags
            .iter()
            .enumerate()
            .filter(|(_, tag)| r["Tag"].as_array().is_some_and(|v| v.contains(&json!(tag))))
            .filter_map(|(i, _)| gauges.get(i))
            .max()
            .copied()
            .ok_or_else(|| rule("InvalidMaterial"))?;
        gauge += amount;
        *counts.entry(id).or_default() += 1;
    }
    if gauge
        != state
            .tables
            .hero_shop
            .constant("PunishmentRuneMaxGauge", 1000)
    {
        return Err(rule("InvalidMaterial"));
    }
    for (id, count) in [
        (n(data, "VoidRuneIndex"), 1),
        (n(data, "LegendRuneIndex"), 1),
        (
            n(data, "ApostleBloodIndex"),
            n(cost, "ApostleBloodCount") as i32,
        ),
        (
            state
                .tables
                .hero_shop
                .constant("RuneFragmentItemIndex", 45005),
            n(cost, "RuneFragmentCount") as i32,
        ),
    ] {
        *counts.entry(id).or_default() += count;
    }
    let mut removed = vec![];
    for (id, count) in counts {
        removed.push(item::consume(db, account, id as i32, count).await?);
    }
    let mut rewards = Rewards::default();
    super::super::tutorial::equipment(
        db,
        account,
        EquipItemInfo::new(0, id as i32, 0, state.server_time_str()),
        &mut rewards,
    )
    .await?;
    let eq = &mut rewards.equipment[0];
    eq.inventory_type = 3;
    let option = row(
        state,
        "PunishmentRuneOption",
        &[("Index", n(data, "MainOptionIndex"))],
    )?;
    let mut stats = json!({"EquipItemSlotIndex":eq.slot_index,"MainOptionIndex":n(data,"MainOptionIndex"),"MainOptionValue":rand::rng().random_range(n(option,"OptionValueMin0")..=n(option,"OptionValueMax0"))});
    for i in 1..=3 {
        stats[format!("ExtraSkillIndex{i}")] = data[format!("ExtraSkillIndex{i}")].clone();
        stats[format!("ExtraSkillValue{i}")] = json!(rand::rng().random_range(
            n(data, &format!("ExtraSkillValue{i}Min"))..=n(data, &format!("ExtraSkillValue{i}Max"))
        ));
    }
    eq.punishment_rune_option = Some(stats);
    save_equip(db, account, eq).await?;
    Ok(
        json!({"BaseResult":"Success","Result":"Success","ItemResults":removed,"EquipItemResult":eq}),
    )
}
pub(crate) async fn dismantle(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    rewards: &mut Rewards,
) -> Result<()> {
    let slots = ids(req, "EquipItemSlotIndices")?;
    let drop = row(
        state,
        "PunishmentRuneItemBreak",
        &[(
            "BreakIndex",
            state
                .tables
                .hero_shop
                .constant("PunishmentRuneBreakIndex", 1),
        )],
    )?;
    for slot in slots {
        let eq = available(db, account, slot).await?;
        row(
            state,
            "PunishmentRune",
            &[("PunishmentRuneIndex", eq.item_index as i64)],
        )?;
        for i in 1..=5 {
            let max = n(drop, &format!("MaxItemCount{i}"));
            if max > 0 {
                let count =
                    rand::rng().random_range(n(drop, &format!("MinItemCount{i}"))..=max);
                item::give(
                    db,
                    state,
                    account,
                    ItemGrant {
                        index: n(drop, &format!("ItemIndex{i}")) as i32,
                        count: count as i32,
                        star: 0,
                        custom: 0,
                    },
                    rewards,
                )
                .await?;
            }
        }
        remove_equip(db, account, eq.slot_index).await?;
    }
    Ok(())
}
