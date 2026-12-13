use super::*;
use crate::models::item::ItemGrant;
use rand::{seq::IndexedRandom, RngExt};

pub(super) async fn execute(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    if action == "restore_artifact" {
        let r = row(
            state,
            "ArtifactRestore",
            &[("Index", req.number("ArtifactRestoreIndex", 0)?)],
        )?;
        let consumed = item::consume(
            db,
            account,
            n(r, "MaterialItemIndex") as i32,
            n(r, "MaterialItemCount") as i32,
        )
        .await?;
        let mut rewards = Rewards::default();
        let (id, count, star, _) = state
            .tables
            .roll_item_from_group_code(r["ArtifactItemGroup"].as_str().unwrap_or(""), &[])
            .ok_or_else(|| rule("ItemDataNotFound"))?;
        item::give(
            db,
            state,
            account,
            ItemGrant {
                index: id,
                count,
                star,
                custom: 0,
            },
            &mut rewards,
        )
        .await?;
        if rewards.equipment.len() != 1 {
            return Err(rule("InvalidRewardData"));
        }
        super::super::progression::record(db, account, "ArtifactRestore", 0, 0, 1).await?;
        return Ok(
            json!({"BaseResult":"Success","Result":"Success","ItemResult":consumed,"EquipItem":rewards.equipment[0]}),
        );
    }
    if action == "break_equip" {
        return break_equipment(db, state, account, req).await;
    }
    let mut eq = equip(db, account, req.number("EquipItemSlotIndex", 0)?).await?;
    // A wedding ring levels only through /sprk/wedding/ring_level_up; its
    // enchant columns hold its own stats.
    if crate::tables::wedding_rings::is(eq.item_index) {
        return Err(rule("InvalidMaterial"));
    }
    // Event forge levels must only advance through their event material rules.
    if n(item::data(state,eq.item_index)?,"Type")==52 {
        return Err(rule("InvalidMaterial"));
    }
    let data = meta(state, eq.item_index)?;
    let detail = row(
        state,
        "EquipItemDetail",
        &[("DetailIndex", n(data, "DetailIndex"))],
    )?;
    let mut out = item::success();
    match action {
        "awaken_equip" => {
            if eq.star as i64 >= n(detail, "MaxStar") || n(data, "EquipType") != 0 {
                return Err(rule("MaxStar"));
            }
            let materials = ids(req, "MaterialSlotIndices")?;
            let pairs = item_pairs(req, "MaterialItemInfors")?;
            if materials.is_empty() && pairs.is_empty() {
                return Err(rule("NotEnoughMaterial"));
            }
            let mut points = 0;
            for slot in &materials {
                if *slot == eq.slot_index as i64 {
                    return Err(rule("InvalidMaterial"));
                }
                let m = material(db, account, *slot).await?;
                if m.item_index != eq.item_index
                    || (m.level as i64) < n(detail, "ReqAwakeMaterialLevel")
                {
                    return Err(rule("InvalidMaterial"));
                }
                points += n(
                    row(state, "EquipAwakenPoint", &[("Star", m.star as i64)])?,
                    "AwakenPoint",
                );
            }
            // The client charges the awakened star's price once per material
            // icon, and shows each awakening stone as its own icon.
            let material_count =
                materials.len() as i64 + pairs.iter().map(|(_, count)| count).sum::<i64>();
            let mut consumed = vec![];
            for (id, count) in pairs {
                let stone = row(state, "AwakenStone", &[("ItemIndex", id)])?;
                let valid_type = match n(stone, "Type") {
                    42 => matches!(n(detail, "EquipItemDetailType"), 11 | 13),
                    43 => n(detail, "EquipItemDetailType") == 14,
                    _ => false,
                };
                if !valid_type
                    || stone["ItemIndices"]
                        .as_array()
                        .is_some_and(|ids| !ids.is_empty() && !ids.contains(&json!(eq.item_index)))
                {
                    return Err(rule("InvalidMaterial"));
                }
                if stone["IsAllowNPC"] == false
                    && data["CreatureIndex"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|v| {
                            v.as_i64().is_some_and(|i| {
                                state
                                    .tables
                                    .extensions
                                    .rows("NPCFriendlyPoint")
                                    .iter()
                                    .any(|npc| n(npc, "HeroIndex") == i)
                                    && state.tables.hero_shop.heroes.get(&(i as i32))
                                        .is_some_and(|hero| n(hero,"OpenType")==1)
                            })
                        })
                {
                    return Err(rule("InvalidMaterial"));
                }
                points += n(
                    row(
                        state,
                        "EquipAwakenPoint",
                        &[("Star", n(stone, "AwakenStar"))],
                    )?,
                    "AwakenPoint",
                ) * count;
                consumed.push(item::consume(db, account, id as i32, count as i32).await?);
            }
            let max = state
                .tables
                .extensions
                .rows("EquipAwakenRatio")
                .iter()
                .filter(|r| n(r, "Star") == eq.star as i64 + 1)
                .map(|r| n(r, "AwakenPoint"))
                .max()
                .ok_or_else(|| rule("MaxStar"))?;
            let ratio = row(
                state,
                "EquipAwakenRatio",
                &[
                    ("Star", eq.star as i64 + 1),
                    ("AwakenPoint", points.min(max)),
                ],
            )?;
            let price = row(
                state,
                "EquipAwakenPrice",
                &[
                    ("DetailIndex", n(data, "DetailIndex")),
                    ("Tier", n(data, "Tier")),
                    ("Star", eq.star as i64 + 1),
                ],
            )?;
            out["CurrencyResult"] =
                hero::currency(db, account, "Gold", -n(price, "ReqGold") * material_count).await?;
            if n(price, "ItemCount1") > 0 {
                consumed.push(
                    item::consume(
                        db,
                        account,
                        n(price, "ItemIndex1") as i32,
                        n(price, "ItemCount1") as i32,
                    )
                    .await?,
                );
            }
            let success = roll(
                n(ratio, "SuccessRatio") + eq.upgrade_star_fail_bonus as i64,
                100,
            );
            if success {
                eq.star += 1;
                eq.upgrade_star_fail_bonus = 0;
            } else {
                eq.upgrade_star_fail_bonus += n(ratio, "FailBonusRatio") as i32;
            }
            for slot in &materials {
                remove_equip(db, account, *slot as i32).await?;
            }
            out["Success"] = json!(success);
            out["RemovedEquipItemSlotIndices"] = json!(materials);
            out["RemovedItemResultInfos"] = json!(consumed);
            out["ItemResults"] = json!([]);
            super::super::progression::record(db, account, "AwakenGearAttempt", eq.item_index as i64, 0, 1).await?;
            if success {
                super::super::progression::record(db, account, "AwakenGear", eq.item_index as i64, eq.star as i64, 1).await?;
            }
        }
        "upgrade_equip" => {
            let target = req.number("UpgradeLevel", 0)?;
            if target <= eq.level as i64
                || target > n(detail, "MaxLevel")
                || detail["MaxLevelByHero"] == true
            {
                return Err(rule("MaxLevel"));
            }
            let materials = ids(req, "MaterialSlotIndices")?;
            let mut gained = eq.exp as i64;
            for slot in &materials {
                if *slot == eq.slot_index as i64 {
                    return Err(rule("InvalidMaterial"));
                }
                let m = material(db, account, *slot).await?;
                let md = meta(state, m.item_index)?;
                gained += n(
                    row(
                        state,
                        "EquipUpgradeExp",
                        &[
                            ("PartType", n(md, "PartType")),
                            ("Tier", n(md, "Tier")),
                            ("DetailIndex", n(md, "DetailIndex")),
                            ("Level", m.level as i64),
                        ],
                    )?,
                    "GiveExp",
                );
            }
            let mut cost = 0;
            for level in eq.level as i64..target {
                cost += n(
                    row(
                        state,
                        "EquipUpgradePrice",
                        &[
                            ("Tier", n(data, "Tier")),
                            ("DetailIndex", n(data, "DetailIndex")),
                            ("Level", level),
                        ],
                    )?,
                    "ReqGold",
                );
                let need = n(
                    row(
                        state,
                        "EquipUpgradeExp",
                        &[
                            ("PartType", n(data, "PartType")),
                            ("Tier", n(data, "Tier")),
                            ("DetailIndex", n(data, "DetailIndex")),
                            ("Level", level),
                        ],
                    )?,
                    "ReqExp",
                );
                if gained < need {
                    return Err(rule("NotEnoughMaterial"));
                }
                gained -= need;
            }
            out["CurrencyResult"] = hero::currency(db, account, "Gold", -cost).await?;
            eq.level = target as i32;
            eq.exp = i32::try_from(gained).map_err(|_| rule("InvalidMaterial"))?;
            for slot in &materials {
                remove_equip(db, account, *slot as i32).await?;
            }
            out["RemovedEquipItemSlotIndices"] = json!(materials);
            out["ItemResults"] = json!([]);
        }
        "upgrade_equip_tier" => {
            let pending:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM equipment_pending WHERE account_id=$1 AND slot_index=$2)").bind(account).bind(eq.slot_index).fetch_one(&mut *db).await?;
            if pending {
                return Err(rule("UnconfirmedOption"));
            }
            if eq.star as i64 != n(detail, "MaxStar") {
                return Err(rule("NotEnoughStar"));
            }
            let r = row(
                state,
                "EquipUpgradeTier",
                &[("ItemIndex", eq.item_index as i64)],
            )?;
            let target = n(r, "ResultItemIndex") as i32;
            meta(state, target)?;
            let mut consumed = vec![];
            for i in 1..=5 {
                let count = n(r, &format!("MaterialItemCount{i}"));
                if count > 0 {
                    consumed.push(
                        item::consume(
                            db,
                            account,
                            n(r, &format!("MaterialItemIndex{i}")) as i32,
                            count as i32,
                        )
                        .await?,
                    );
                }
            }
            out["CurrencyResults"] = json!([hero::currency(
                db,
                account,
                currency_type(n(r, "CostType"))?,
                -n(r, "CostValue")
            )
            .await?]);
            out["ItemResults"] = json!(consumed);
            let before = n(data, "Tier");
            let after = n(meta(state, target)?, "Tier");
            let mut v = json!(eq);
            for i in 1..=5 {
                let key = format!("OptionIndex{i}");
                if let Some(r) = state.tables.extensions.find(
                    "EquipOptionChange",
                    &[
                        ("OptionIndex", n(&v, &key)),
                        ("BeforeTier", before),
                        ("AfterTier", after),
                    ],
                ) {
                    v[key] = r["ResultOptionIndex"].clone();
                }
            }
            eq = serde_json::from_value(v).map_err(|_| rule("InvalidOption"))?;
            eq.item_index = target;
            eq.star = 0;
            eq.upgrade_star_fail_bonus = 0;
            // Restoration keeps the same equipment slot on the server. The
            // native client removes and reapplies it using this owner field.
            let parts = (1..=crate::models::hero::EQUIP_PARTS).map(|part| format!("equip_item_slot_index_{part}")).collect::<Vec<_>>().join(",");
            let owner: Option<i32> = crate::db::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT hero_index FROM heroes WHERE account_id=$1 AND $2 IN ({parts}) ORDER BY hero_index LIMIT 1")))
                .bind(account).bind(eq.slot_index).fetch_optional(&mut *db).await?;
            out["EquipHeroIndex"] = json!(owner.unwrap_or(0));
            out["NewEquipStorageSlotInfo"] = Value::Null;
            out["EquipPresetInfos"] = json!([]);
            super::super::progression::record(db, account, "UpgradeEquipTier", eq.item_index as i64, 0, 1).await?;
        }
        "upgrade_equip_option" | "max_upgrade_equip_option" => {
            let price = row(
                state,
                "EquipOptionUpgrade",
                &[
                    ("Tier", n(data, "Tier")),
                    ("DetailIndex", n(data, "DetailIndex")),
                ],
            )?;
            if req.number("MaterialItemIndex", 0)? != n(price, "MaterialItemIndex") {
                return Err(rule("MaterialItemIndexMismatch"));
            }
            // Both native buttons send the cost of ONE step, even when the
            // max-upgrade confirmation displays the total batch cost.
            let material_cost = n(price, "MaterialItemCount");
            let gold_cost = n(price, "ReqGold");
            if req.number("MaterialItemCount", 0)? != material_cost {
                return Err(rule("MaterialItemCountMismatch"));
            }
            if material_cost <= 0 || gold_cost <= 0 {
                return Err(rule("InvalidReqGold"));
            }
            let owned: i64 = crate::db::query_scalar("SELECT count FROM items WHERE account_id=$1 AND item_index=$2 AND locked=0")
                .bind(account).bind(n(price, "MaterialItemIndex"))
                .fetch_optional(&mut *db).await?.unwrap_or(0);
            let gold: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1")
                .bind(account).fetch_one(&mut *db).await?;
            let owned = owned - crate::api::battle::entry_costs::held(db, account, "Item", n(price, "MaterialItemIndex")).await?;
            let gold = gold - crate::api::battle::entry_costs::held(db, account, "Currency", 3).await?;
            if owned < material_cost {
                return Err(rule("NotEnoughMaterialItem"));
            }
            if gold < gold_cost {
                return Err(rule("NotEnoughGold"));
            }
            let max = if action == "max_upgrade_equip_option" {
                (owned / material_cost).min(gold / gold_cost)
            } else {
                1
            };
            let mut v = json!(eq);
            let mut steps = 0;
            for _ in 0..max {
                let available: Vec<usize> = (1..=5)
                    .filter(|i| {
                        state
                            .tables
                            .inventory
                            .options
                            .get(&(n(&v, &format!("OptionIndex{i}")) as i32))
                            .is_some_and(|o| n(&v, &format!("OptionStep{i}")) < n(o, "Steps"))
                    })
                    .collect();
                if available.is_empty() {
                    break;
                }
                let slot = *available.choose(&mut rand::rng()).unwrap();
                let key = format!("OptionStep{slot}");
                v[&key] = json!(n(&v, &key) + 1);
                steps += 1;
            }
            if steps == 0 {
                return Err(rule("NoUpgradableOptionSlot"));
            }
            let count = material_cost * steps;
            out["ItemResult"] = item::consume(
                db,
                account,
                n(price, "MaterialItemIndex") as i32,
                count as i32,
            )
            .await?;
            out["CurrencyResult"] =
                hero::currency(db, account, "Gold", -gold_cost * steps).await?;
            eq = serde_json::from_value(v).map_err(|_| rule("InvalidOption"))?;
            super::super::progression::record(db, account, "UpgradeEquipOption", eq.item_index as i64, 0, steps)
                .await?;
        }
        "renew_equip_option" | "renew_equip_skill" => {
            return renew(db, state, account, req, eq, action).await
        }
        "renew_confirm_equip_option"
        | "renew_confirm_equip_skill"
        | "confirm_equip_enchant_option" => return confirm(db, account, req, eq, action).await,
        "enchant_equip" => return enchant(db, state, account, req, eq).await,
        _ => return Err(rule("Fail")),
    }
    save_equip(db, account, &eq).await?;
    out["ResultEquipItem"] = json!(eq);
    Ok(out)
}

pub(super) fn item_pairs(req: &Request, key: &str) -> Result<Vec<(i64, i64)>> {
    if req.text(key).is_empty() {
        return Ok(vec![]);
    }
    let values: Vec<i64> =
        serde_json::from_str(req.text(key)).map_err(|_| rule("InvalidMaterial"))?;
    if !values.len().is_multiple_of(2) || values.len() > 200 {
        return Err(rule("InvalidMaterial"));
    }
    let mut seen = BTreeSet::new();
    values
        .chunks_exact(2)
        .map(|v| {
            if v[0] > 0 && (1..=100000).contains(&v[1]) && seen.insert(v[0]) {
                Ok((v[0], v[1]))
            } else {
                Err(rule("InvalidMaterial"))
            }
        })
        .collect()
}
async fn break_equipment(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
) -> Result<Value> {
    // Grinding a whole bag (up to 1440 pieces) is one request; see EQUIP_BATCH_LIMIT.
    let ids = ids_with_limit(req, "EquipItemSlotIndices", item::EQUIP_BATCH_LIMIT)?;
    if ids.is_empty() {
        return Err(rule("InvalidMaterial"));
    }
    // Validate and roll every piece first, then remove them and grant the
    // summed materials once per item: batches of up to 1000 pieces otherwise
    // re-read presets and wrote inventory rows piece by piece.
    let all = state.tables.extensions.rows("EquipItemBreak");
    let mut rows: std::collections::HashMap<(i32, i32), usize> = std::collections::HashMap::new();
    let mut grants: Vec<(i32, i64)> = vec![];
    let mut removed = BTreeSet::new();
    for slot in ids {
        let eq = material_checked(db, account, slot, true).await?;
        let key = (eq.item_index, eq.star);
        let row = match rows.get(&key) {
            Some(row) => *row,
            None => {
                let data = meta(state, eq.item_index)?;
                let found = if n(data, "SetIndex") > 0 {
                    all.iter().position(|r| {
                        n(r, "Tier") == n(data, "Tier")
                            && n(r, "DetailIndex") == n(data, "DetailIndex")
                            && n(r, "SetIndex") == n(data, "SetIndex")
                    })
                } else {
                    all.iter()
                        .position(|r| n(r, "ItemIndex") == eq.item_index as i64)
                        .or_else(|| {
                            all.iter()
                                .enumerate()
                                .filter(|(_, r)| {
                                    n(r, "Tier") == n(data, "Tier")
                                        && n(r, "DetailIndex") == n(data, "DetailIndex")
                                        && n(r, "SetIndex") == 0
                                        && n(r, "ItemIndex") == 0
                                        && n(r, "Star") <= eq.star as i64
                                })
                                .max_by_key(|(_, r)| n(r, "Star"))
                                .map(|(i, _)| i)
                        })
                }
                .ok_or_else(|| rule("ItemDataNotFound"))?;
                rows.insert(key, found);
                found
            }
        };
        let r = &all[row];
        for i in 1..=5 {
            let max = n(r, &format!("MaxItemCount{i}"));
            let mut count = if max > 0 {
                rand::rng().random_range(n(r, &format!("MinItemCount{i}"))..=max)
            } else {
                0
            };
            for bonus in 1..=2 {
                if roll(n(r, &format!("ItemRate{i}_{bonus}")), 1000) {
                    count += n(r, &format!("ItemCount{i}_{bonus}"));
                }
            }
            if count > 0 {
                let index = n(r, &format!("ItemIndex{i}")) as i32;
                match grants.iter_mut().find(|(item, _)| *item == index) {
                    Some((_, total)) => *total += count,
                    None => grants.push((index, count)),
                }
            }
        }
        removed.insert(eq.slot_index as i64);
    }
    remove_equips(db, account, &removed).await?;
    let mut rewards = Rewards::default();
    for (index, count) in grants {
        item::give(
            db,
            state,
            account,
            ItemGrant {
                index,
                count: i32::try_from(count).map_err(|_| rule("InvalidItemCount"))?,
                star: 0,
                custom: 0,
            },
            &mut rewards,
        )
        .await?;
    }
    let r = item::reward_response(db, state, account, rewards).await?;
    Ok(json!({"BaseResult":"Success","Result":"Success","ItemResults":r["ItemResults"]}))
}
pub(super) async fn pending(
    db: &mut DbConn,
    account: i64,
    slot: i32,
    kind: &str,
    value: &Value,
) -> Result<()> {
    let exists: bool = crate::db::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM equipment_pending WHERE account_id=$1 AND kind=$2)",
    )
    .bind(account)
    .bind(kind)
    .fetch_one(&mut *db)
    .await?;
    if exists {
        return Err(rule("UnconfirmedOption"));
    }
    crate::db::query("INSERT INTO equipment_pending(account_id,slot_index,kind,data) VALUES($1,$2,$3,$4)")
        .bind(account)
        .bind(slot)
        .bind(kind)
        .bind(value.to_string())
        .execute(db)
        .await?;
    Ok(())
}
pub(super) fn option(state: &AppState, candidates: &[i64]) -> Result<(i64, i64)> {
    let mut pool = vec![];
    for id in candidates {
        if let Some(r) = state.tables.inventory.options.get(&(*id as i32)) {
            if n(r, "Ratio") > 0 {
                pool.push((*id, n(r, "Ratio"), 0, n(r, "Steps").max(0)));
            }
        }
    }
    choose_option(&pool)
}

fn choose_option(pool: &[(i64, i64, i64, i64)]) -> Result<(i64, i64)> {
    let total: i64 = pool.iter().map(|r| r.1).sum();
    if total <= 0 {
        return Err(rule("InvalidOption"));
    }
    let mut value = rand::rng().random_range(0..total);
    let chosen = pool
        .iter()
        .find(|r| {
            value -= r.1;
            value < 0
        })
        .unwrap();
    Ok((chosen.0, rand::rng().random_range(chosen.2..=chosen.3)))
}

pub(super) fn option_value(data: &Value, star: i32, step: i64) -> Result<i64> {
    let star = usize::try_from(star).ok().filter(|s| *s <= 5).ok_or_else(|| rule("InvalidOption"))?;
    let min = data["MinValues"][star].as_i64().ok_or_else(|| rule("InvalidOption"))?;
    let max = data["MaxValues"][star].as_i64().filter(|max| *max >= min).ok_or_else(|| rule("InvalidOption"))?;
    let steps = n(data, "Steps");
    // Match the native GetOptionValue formula, including integer rounding.
    Ok(if steps <= 0 { min } else { min + (max - min) * step.clamp(0, steps) / steps })
}

pub(super) fn reforge_step_range(
    state: &AppState, candidate: i64, current: i64, current_step: i64, star: i32, allow_same: bool,
) -> Result<Option<(i64, i64)>> {
    let options = &state.tables.inventory.options;
    let old = options.get(&(current as i32)).ok_or_else(|| rule("InvalidOption"))?;
    let new = options.get(&(candidate as i32)).ok_or_else(|| rule("InvalidOption"))?;
    let steps = n(new, "Steps").max(0);
    if n(new, "Type") != n(old, "Type") { return Ok(Some((0, steps))); }
    if !allow_same { return Ok(None); }
    let previous = option_value(old, star, current_step)?;
    // Match by stat type, not option ID: different rows may have different ranges.
    // Equal values are excluded too, even if integer rounding spans several steps.
    for first in 0..=steps {
        if option_value(new, star, first)? > previous { return Ok(Some((first, steps))); }
    }
    Ok(None)
}

fn reforge_option(state: &AppState, candidates: &[i64], current: i64, current_step: i64, star: i32, allow_same: bool) -> Result<(i64, i64)> {
    choose_option(&reforge_pool(state, candidates, current, current_step, star, allow_same)?)
}

/// Weighted outcomes of one option reforge: (option, weight, first step, last step).
fn reforge_pool(state: &AppState, candidates: &[i64], current: i64, current_step: i64, star: i32, allow_same: bool) -> Result<Vec<(i64, i64, i64, i64)>> {
    let mut pool = Vec::new();
    for &id in candidates {
        let Some(data) = state.tables.inventory.options.get(&(id as i32)) else { continue; };
        if n(data, "Ratio") <= 0 { continue; }
        if let Some((first, last)) = reforge_step_range(state, id, current, current_step, star, allow_same)? {
            pool.push((id, n(data, "Ratio"), first, last));
        }
    }
    // Preserve option weights, then roll uniformly within the permitted steps.
    // A fully exhausted pool fails before charging rather than retrying forever.
    Ok(pool)
}

/// "Reforge until" guarantee: the 100th accumulated try on a line rolls the target.
pub(super) const REFORGE_PITY: i64 = 100;

/// Most reforges one "reforge until" request may perform: the guarantee hits
/// by then, so more tries could never be used.
pub(super) const RENEW_UNTIL_MAX_TRIES: i64 = REFORGE_PITY;

/// Misses so far toward a guarantee for `target` on this item; 0 when the saved
/// misses were for another target.
pub(super) async fn pity_misses(db: &mut DbConn, account: i64, slot: i32, kind: &str, target: &str) -> Result<i64> {
    let row: Option<(String, i64)> = crate::db::query_as(
        "SELECT target,misses FROM sprk_target_pity WHERE account_id=$1 AND slot_index=$2 AND kind=$3",
    )
    .bind(account)
    .bind(i64::from(slot))
    .bind(kind)
    .fetch_optional(&mut *db)
    .await?;
    Ok(row.filter(|(saved, _)| saved == target).map(|(_, misses)| misses.max(0)).unwrap_or(0))
}

pub(super) async fn save_pity(db: &mut DbConn, account: i64, slot: i32, kind: &str, target: &str, misses: i64) -> Result<()> {
    crate::db::query(
        "INSERT INTO sprk_target_pity(account_id,slot_index,kind,target,misses) VALUES($1,$2,$3,$4,$5) \
         ON CONFLICT (account_id,slot_index,kind) DO UPDATE SET target=EXCLUDED.target, misses=EXCLUDED.misses",
    )
    .bind(account)
    .bind(i64::from(slot))
    .bind(kind)
    .bind(target)
    .bind(misses)
    .execute(db)
    .await?;
    Ok(())
}

/// Unlocked, unreserved count of one item.
pub(super) async fn spendable_item(db: &mut DbConn, account: i64, index: i64) -> Result<i64> {
    let count: Option<i32> = crate::db::query_scalar(
        "SELECT count FROM items WHERE account_id=$1 AND item_index=$2 AND locked=0",
    )
    .bind(account)
    .bind(index as i32)
    .fetch_optional(&mut *db)
    .await?;
    let held = crate::api::battle::entry_costs::held(db, account, "Item", index).await?;
    Ok((i64::from(count.unwrap_or(0)) - held).max(0))
}

/// Gold less any amount reserved by a pending battle entry.
pub(super) async fn spendable_gold(db: &mut DbConn, account: i64) -> Result<i64> {
    let gold: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1")
        .bind(account)
        .fetch_one(&mut *db)
        .await?;
    let held = crate::api::battle::entry_costs::held(db, account, "Currency", 3).await?;
    Ok((gold - held).max(0))
}

/// Free plus paid rubies, less any amount reserved by a pending battle entry.
pub(super) async fn spendable_gem(db: &mut DbConn, account: i64) -> Result<i64> {
    let row = crate::db::query("SELECT gem,pay_gem FROM user_info WHERE account_id=$1")
        .bind(account)
        .fetch_one(&mut *db)
        .await?;
    let total = row.try_get::<i64, _>("gem")?.max(0) + row.try_get::<i64, _>("pay_gem")?.max(0);
    let held = crate::api::battle::entry_costs::held(db, account, "Currency", 4).await?;
    Ok((total - held).max(0))
}

/// SPRK "reforge until": reroll one option line until its stat type is `target`.
///
/// `SprkPreview=1` only reports the per-try odds. Otherwise up to `SprkMaxTries`
/// rolls run in memory, paying each like a normal reforge (coupon first, then
/// the table currency, plus any per-try items). The run stops at the first hit
/// or when the next try is unaffordable; the costs are charged once and only
/// the last roll is left pending, so the client confirms it as usual.
///
/// Guarantee: misses add up across runs for this line and target
/// (`sprk_target_pity`); the `REFORGE_PITY`th accumulated try rolls the target.
#[allow(clippy::too_many_arguments)]
async fn renew_until(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    eq: &EquipItemInfo,
    mut value: Value,
    detail: &Value,
    slot: i64,
    candidates: &[i64],
    target: i64,
) -> Result<Value> {
    let options = &state.tables.inventory.options;
    let stat = |id: i64| options.get(&(id as i32)).map(|o| n(o, "Type")).unwrap_or(0);
    let pool = reforge_pool(
        state,
        candidates,
        n(&value, &format!("OptionIndex{slot}")),
        n(&value, &format!("OptionStep{slot}")),
        eq.star,
        detail["EnableRenewSameOption"] == true,
    )?;
    let total: i64 = pool.iter().map(|r| r.1).sum();
    let hit: i64 = pool.iter().filter(|r| stat(r.0) == target).map(|r| r.1).sum();
    if total <= 0 || hit <= 0 {
        return Err(rule("NoAvailableOption"));
    }
    // Only the target's own options, for the guaranteed roll.
    let target_pool: Vec<_> = pool.iter().copied().filter(|r| stat(r.0) == target).collect();
    let pity_kind = format!("reforge{slot}");
    let pity_target = target.to_string();
    let mut misses = pity_misses(db, account, eq.slot_index, &pity_kind, &pity_target).await?;
    if matches!(req.text("SprkPreview"), "1" | "true" | "True") {
        return Ok(json!({"BaseResult":"Success","Result":"Success","SprkHitWeight":hit,"SprkTotalWeight":total,
            "SprkPityMisses":misses,"SprkPityLimit":REFORGE_PITY}));
    }
    let used = (1..=4)
        .filter(|i| n(&value, &format!("IsRenewedOption{i}")) != 0)
        .count() as i64;
    if used >= n(detail, "RenewableOptionCount") && n(&value, &format!("IsRenewedOption{slot}")) == 0 {
        return Err(rule("InvalidOption"));
    }
    let max_tries = req.number("SprkMaxTries", 0)?;
    if !(1..=RENEW_UNTIL_MAX_TRIES).contains(&max_tries) {
        return Err(rule("InvalidOption"));
    }
    // Budget, read once: coupons, then the table currency, plus per-try items.
    let coupon = n(detail, "RenewTicketItemIndex");
    let coupons = if coupon > 0 { spendable_item(db, account, coupon).await? } else { 0 };
    let currency = n(detail, "RenewCurrencyType");
    let prices: Vec<i64> = detail["RenewPrice"]
        .as_array()
        .map(|p| p.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default();
    let mut money = match currency {
        0 => 0,
        2 if !prices.is_empty() => spendable_gem(db, account).await?,
        _ => return Err(rule("InvalidPriceType")),
    };
    let mut per_try = vec![];
    for i in 1..=3 {
        let count = n(detail, &format!("RenewItemCount{i}"));
        if count > 0 {
            let index = n(detail, &format!("RenewItemIndex{i}"));
            per_try.push((index, count, spendable_item(db, account, index).await?));
        }
    }
    let count_key = format!("OptionRenewCount{slot}");
    let mut renew_count = n(&value, &count_key);
    let (mut tries, mut coupons_used, mut spent) = (0i64, 0i64, 0i64);
    let mut last = None;
    let mut guaranteed = false;
    while tries < max_tries {
        if per_try.iter().any(|(_, count, have)| have / count <= tries) {
            break;
        }
        if coupons_used < coupons {
            coupons_used += 1;
        } else if currency != 0 {
            let price = prices[(renew_count as usize).min(prices.len() - 1)];
            if price > money {
                break;
            }
            money -= price;
            spent += price;
        } else if coupon > 0 {
            break; // A coupon-only item with none left.
        }
        tries += 1;
        renew_count += 1;
        guaranteed = misses + 1 >= REFORGE_PITY;
        let roll = choose_option(if guaranteed { &target_pool } else { &pool })?;
        last = Some(roll);
        if stat(roll.0) == target {
            misses = 0;
            break;
        }
        misses += 1;
    }
    let Some((new, step)) = last else {
        return Err(rule(if !per_try.is_empty() { "NotEnoughItem" } else if currency != 0 { "NotEnoughGem" } else { "NotEnoughCouponItem" }));
    };
    pending(db, account, eq.slot_index, "option", &json!({"Slot":slot,"Index":new,"Step":step})).await?;
    let mut out = item::success();
    let mut consumed = vec![];
    if coupons_used > 0 {
        consumed.push(item::consume(db, account, coupon as i32, coupons_used as i32).await?);
    }
    if spent > 0 {
        out["CurrencyResult"] = hero::currency(db, account, "Gem", -spent).await?;
    }
    for (index, count, _) in &per_try {
        consumed.push(item::consume(db, account, *index as i32, (count * tries) as i32).await?);
    }
    value[&count_key] = json!(renew_count);
    value[format!("IsRenewedOption{slot}")] = json!(1);
    let eq: EquipItemInfo = serde_json::from_value(value).map_err(|_| rule("InvalidOption"))?;
    save_equip(db, account, &eq).await?;
    out["ResultEquipItem"] = json!(eq);
    out["ItemResults"] = json!(consumed);
    out["NewOptionIndex"] = json!(new);
    out["NewOptionStep"] = json!(step);
    out["SprkTries"] = json!(tries);
    out["SprkHit"] = json!(stat(new) == target);
    out["SprkCouponsUsed"] = json!(coupons_used);
    out["SprkGemsSpent"] = json!(spent);
    out["SprkGuaranteed"] = json!(guaranteed);
    out["SprkPityMisses"] = json!(misses);
    out["SprkPityLimit"] = json!(REFORGE_PITY);
    save_pity(db, account, eq.slot_index, &pity_kind, &pity_target, misses).await?;
    super::super::progression::record(db, account, "RenewEquipOption", eq.item_index as i64, 0, tries).await?;
    Ok(out)
}

/// SPRK "reroll until" for a Technomagic additional skill: reroll one skill line
/// until it shows the same skill as option `target` (same type and value; several
/// option rows may show one skill). Same protocol and guarantee as `renew_until`;
/// each try costs the skill reroll material.
#[allow(clippy::too_many_arguments)]
async fn renew_skill_until(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    eq: &EquipItemInfo,
    mut value: Value,
    detail: &Value,
    slot: i64,
    candidates: &[i64],
    target: i64,
) -> Result<Value> {
    let options = &state.tables.inventory.options;
    let skill_of = |id: i64| {
        options
            .get(&(id as i32))
            .and_then(|o| option_value(o, eq.star, 0).ok().map(|v| (n(o, "Type"), v)))
    };
    let wanted = skill_of(target).ok_or_else(|| rule("NoAvailableOption"))?;
    let pool: Vec<(i64, i64, i64, i64)> = candidates
        .iter()
        .filter_map(|&id| options.get(&(id as i32)).map(|o| (id, n(o, "Ratio"), 0, n(o, "Steps").max(0))))
        .filter(|r| r.1 > 0)
        .collect();
    let total: i64 = pool.iter().map(|r| r.1).sum();
    let target_pool: Vec<_> = pool.iter().copied().filter(|r| skill_of(r.0) == Some(wanted)).collect();
    let hit: i64 = target_pool.iter().map(|r| r.1).sum();
    if total <= 0 || hit <= 0 {
        return Err(rule("NoAvailableOption"));
    }
    let pity_kind = format!("skill{slot}");
    let pity_target = format!("{}:{}", wanted.0, wanted.1);
    let mut misses = pity_misses(db, account, eq.slot_index, &pity_kind, &pity_target).await?;
    if matches!(req.text("SprkPreview"), "1" | "true" | "True") {
        return Ok(json!({"BaseResult":"Success","Result":"Success","SprkHitWeight":hit,"SprkTotalWeight":total,
            "SprkPityMisses":misses,"SprkPityLimit":REFORGE_PITY}));
    }
    let max_tries = req.number("SprkMaxTries", 0)?;
    if !(1..=RENEW_UNTIL_MAX_TRIES).contains(&max_tries) {
        return Err(rule("InvalidOption"));
    }
    let material = n(detail, "ExtraSkillRenewItemIndex");
    let per_try = n(detail, "ExtraSkillRenewItemCount");
    if material <= 0 || per_try <= 0 {
        return Err(rule("InvalidOption"));
    }
    let affordable = spendable_item(db, account, material).await? / per_try;
    let (mut tries, mut last, mut guaranteed) = (0i64, None, false);
    while tries < max_tries.min(affordable) {
        tries += 1;
        guaranteed = misses + 1 >= REFORGE_PITY;
        let roll = choose_option(if guaranteed { &target_pool } else { &pool })?;
        last = Some(roll);
        if skill_of(roll.0) == Some(wanted) {
            misses = 0;
            break;
        }
        misses += 1;
    }
    let Some((new, step)) = last else {
        return Err(rule("NotEnoughItem"));
    };
    pending(db, account, eq.slot_index, "skill", &json!({"Slot":slot,"Index":new,"Step":step})).await?;
    let mut out = item::success();
    let consumed = vec![item::consume(db, account, material as i32, (per_try * tries) as i32).await?];
    let count_key = format!("ExtraOptionRenewCount{slot}");
    value[&count_key] = json!(n(&value, &count_key) + tries);
    value[format!("IsRenewedExtraOption{slot}")] = json!(1);
    let eq: EquipItemInfo = serde_json::from_value(value).map_err(|_| rule("InvalidOption"))?;
    save_equip(db, account, &eq).await?;
    out["ResultEquipItem"] = json!(eq);
    out["ItemResults"] = json!(consumed);
    out["NewSkillIndex"] = json!(new);
    out["NewSkillStep"] = json!(step);
    out["SprkTries"] = json!(tries);
    out["SprkHit"] = json!(skill_of(new) == Some(wanted));
    out["SprkCouponsUsed"] = json!(0);
    out["SprkGemsSpent"] = json!(0);
    out["SprkGuaranteed"] = json!(guaranteed);
    out["SprkPityMisses"] = json!(misses);
    out["SprkPityLimit"] = json!(REFORGE_PITY);
    save_pity(db, account, eq.slot_index, &pity_kind, &pity_target, misses).await?;
    super::super::progression::record(db, account, "RenewEquipOption", eq.item_index as i64, 0, tries).await?;
    Ok(out)
}

async fn renew(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    eq: EquipItemInfo,
    action: &str,
) -> Result<Value> {
    let skill = action == "renew_equip_skill";
    let kind = if skill { "skill" } else { "option" };
    let slot = req.number(
        if skill {
            "SkillSlotIndex"
        } else {
            "OptionSlotIndex"
        },
        0,
    )?;
    if !(1..=if skill { 2 } else { 4 }).contains(&slot) {
        return Err(rule("InvalidOptionSlotIndex"));
    }
    let data = meta(state, eq.item_index)?;
    if skill && slot==2 && n(data,"EquipType")==1 {
        return Err(rule("InvalidOptionSlotIndex"));
    }
    let detail = row(
        state,
        "EquipItemDetail",
        &[("DetailIndex", n(data, "DetailIndex"))],
    )?;
    let mut value = json!(eq);
    let key = format!(
        "{}Index{slot}",
        if skill { "ExtraOption" } else { "Option" }
    );
    if n(&value, &key) == 0 {
        return Err(rule("InvalidOption"));
    }
    let mut candidates = BTreeSet::new();
    for id in data[if skill {
        "UniqueOptionIndex"
    } else {
        "OptionIndex"
    }]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(Value::as_i64)
    {
        candidates.insert(id);
    }
    for group in data[if skill {
        "UniqueOptionGroupIndex"
    } else {
        "OptionGroupIndex"
    }]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(Value::as_i64)
    {
        if let Some(ids) = state.tables.inventory.option_groups.get(&(group as i32)) {
            candidates.extend(ids.iter().map(|i| *i as i64));
        }
    }
    // A skill has a fixed value, so rerolling into the current one would only
    // show the same line again; "renew same option" applies to stat options.
    if skill || detail["EnableRenewSameOption"] != true {
        candidates.remove(&n(&value, &key));
    }
    if !skill && data["EnableDuplicationOption"] != true {
        let occupied: BTreeSet<i64> = (1..=4)
            .filter(|i| *i != slot)
            .filter_map(|i| {
                state
                    .tables
                    .inventory
                    .options
                    .get(&(n(&value, &format!("OptionIndex{i}")) as i32))
                    .map(|o| n(o, "Type"))
            })
            .collect();
        candidates.retain(|i| {
            state
                .tables
                .inventory
                .options
                .get(&(*i as i32))
                .is_some_and(|o| !occupied.contains(&n(o, "Type")))
        });
    }
    let candidates = candidates.into_iter().collect::<Vec<_>>();
    let target = req.number(if skill { "SprkTargetSkillOption" } else { "SprkTargetOptionType" }, 0)?;
    if target > 0 {
        return if skill {
            renew_skill_until(db, state, account, req, &eq, value, detail, slot, &candidates, target).await
        } else {
            renew_until(db, state, account, req, &eq, value, detail, slot, &candidates, target).await
        };
    }
    let (new, step) = if skill {
        option(state, &candidates)?
    } else {
        reforge_option(state, &candidates, n(&value, &key), n(&value, &format!("OptionStep{slot}")), eq.star,
            detail["EnableRenewSameOption"] == true)?
    };
    pending(
        db,
        account,
        eq.slot_index,
        kind,
        &json!({"Slot":slot,"Index":new,"Step":step}),
    )
    .await?;
    let mut out = item::success();
    let mut consumed = vec![];
    if skill {
        consumed.push(
            item::consume(
                db,
                account,
                n(detail, "ExtraSkillRenewItemIndex") as i32,
                n(detail, "ExtraSkillRenewItemCount") as i32,
            )
            .await?,
        );
    } else {
        let used = (1..=4)
            .filter(|i| n(&value, &format!("IsRenewedOption{i}")) != 0)
            .count() as i64;
        if used >= n(detail, "RenewableOptionCount")
            && n(&value, &format!("IsRenewedOption{slot}")) == 0
        {
            return Err(rule("InvalidOption"));
        }
        let coupon = req.number("CouponItemIndex", 0)?;
        if coupon > 0 {
            if coupon != n(detail, "RenewTicketItemIndex") {
                return Err(rule("InvalidMaterial"));
            }
            consumed.push(item::consume(db, account, coupon as i32, 1).await?);
        } else if n(detail, "RenewCurrencyType") != 0 {
            // Technomagic has no currency price: its ticket and fragments are
            // charged through RenewItemIndex/Count below.
            let prices = detail["RenewPrice"]
                .as_array()
                .filter(|p| !p.is_empty())
                .ok_or_else(|| rule("InvalidOption"))?;
            let count = n(&value, &format!("OptionRenewCount{slot}"));
            let price = prices[(count as usize).min(prices.len() - 1)]
                .as_i64()
                .ok_or_else(|| rule("InvalidOption"))?;
            out["CurrencyResult"] = hero::currency(
                db,
                account,
                currency_type(n(detail, "RenewCurrencyType"))?,
                -price,
            )
            .await?;
        }
        for i in 1..=3 {
            let count = n(detail, &format!("RenewItemCount{i}"));
            if count > 0 {
                consumed.push(
                    item::consume(
                        db,
                        account,
                        n(detail, &format!("RenewItemIndex{i}")) as i32,
                        count as i32,
                    )
                    .await?,
                );
            }
        }
    }
    let prefix = if skill { "ExtraOption" } else { "Option" };
    let countkey = format!("{prefix}RenewCount{slot}");
    value[&countkey] = json!(n(&value, &countkey) + 1);
    value[format!("IsRenewed{prefix}{slot}")] = json!(1);
    let eq: EquipItemInfo = serde_json::from_value(value).map_err(|_| rule("InvalidOption"))?;
    save_equip(db, account, &eq).await?;
    out["ResultEquipItem"] = json!(eq);
    out["ItemResults"] = json!(consumed);
    out[if skill {
        "NewSkillIndex"
    } else {
        "NewOptionIndex"
    }] = json!(new);
    out[if skill {
        "NewSkillStep"
    } else {
        "NewOptionStep"
    }] = json!(step);
    super::super::progression::record(db, account, "RenewEquipOption", eq.item_index as i64, 0, 1).await?;
    Ok(out)
}
async fn confirm(
    db: &mut DbConn,
    account: i64,
    req: &Request,
    eq: EquipItemInfo,
    action: &str,
) -> Result<Value> {
    let kind = if action == "confirm_equip_enchant_option" {
        "enchant"
    } else if action == "renew_confirm_equip_skill" {
        "skill"
    } else {
        "option"
    };
    let text: Option<String> = crate::db::query_scalar(
        "SELECT data FROM equipment_pending WHERE account_id=$1 AND slot_index=$2 AND kind=$3",
    )
    .bind(account)
    .bind(eq.slot_index)
    .bind(kind)
    .fetch_optional(&mut *db)
    .await?;
    let pending: Value = serde_json::from_str(&text.ok_or_else(|| rule("UnconfirmedOption"))?)
        .map_err(|_| rule("InvalidOption"))?;
    let slot = n(&pending, "Slot");
    let accepted = matches!(req.text("IsNew"), "true" | "True" | "1");
    if kind != "enchant"
        && req.number(
            if kind == "skill" {
                "SkillSlotIndex"
            } else {
                "OptionSlotIndex"
            },
            0,
        )? != slot
    {
        return Err(rule("InvalidOption"));
    }
    let prefix = match kind {
        "enchant" => "EnchantOption",
        "skill" => "ExtraOption",
        _ => "Option",
    };
    let mut value = json!(eq);
    let expected = if accepted {
        n(&pending, "Index")
    } else {
        n(&value, &format!("{prefix}Index{slot}"))
    };
    if req.number(
        match kind {
            "enchant" => "ConfirmEnchantOptionIndex",
            "skill" => "ConfirmSkillIndex",
            _ => "ConfirmOptionIndex",
        },
        0,
    )? != expected
    {
        return Err(rule("InvalidOption"));
    }
    if accepted {
        value[format!("{prefix}Index{slot}")] = pending["Index"].clone();
        value[format!("{prefix}Step{slot}")] = pending["Step"].clone();
    }
    if kind == "enchant" {
        value["RenewEnchantOptionSlotIndex"] = json!(0);
    }
    let result: EquipItemInfo = serde_json::from_value(value).map_err(|_| rule("InvalidOption"))?;
    save_equip(db, account, &result).await?;
    crate::db::query("DELETE FROM equipment_pending WHERE account_id=$1 AND slot_index=$2 AND kind=$3")
        .bind(account)
        .bind(eq.slot_index)
        .bind(kind)
        .execute(db)
        .await?;
    Ok(json!({"BaseResult":"Success","Result":"Success","ResultEquipItem":result}))
}
async fn enchant(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    mut eq: EquipItemInfo,
) -> Result<Value> {
    let id = req.number("EnchantItemIndex", 0)?;
    let r = row(state, "EquipEnchantOptionItem", &[("ItemIndex", id)])?;
    let data = meta(state, eq.item_index)?;
    let code = r["ItemCode"].as_str().unwrap_or("");
    let allowed = data["EnchantOptionItemCodes"]
        .as_array()
        .is_some_and(|a| a.contains(&json!(code)))
        || state
            .tables
            .extensions
            .rows("EquipEnchantableCondition")
            .iter()
            .any(|c| {
                n(c, "TierIndex") == n(data, "Tier")
                    && n(c, "DetailIndex") == n(data, "DetailIndex")
                    && c["EnchantOptionItemCodes"]
                        .as_array()
                        .is_some_and(|a| a.contains(&json!(code)))
            });
    if !allowed {
        return Err(rule("InvalidEnchantItem"));
    }
    let slot = (1..=3)
        .find(|i| {
            r[format!("EnchantOptionIndex{i}")]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        })
        .ok_or_else(|| rule("InvalidEnchantItem"))?;
    let candidates: Vec<i64> = r[format!("EnchantOptionIndex{slot}")]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_i64)
        .collect();
    let value = json!(eq);
    let current = n(&value, &format!("EnchantOptionIndex{slot}"));
    let (new, step) = if current == 0 {
        option(state, &candidates)?
    } else {
        // Enchants use the zero-star range even on awakened equipment. Compare
        // actual values by stat type so another scroll's row cannot downgrade it.
        reforge_option(state, &candidates, current,
            n(&value, &format!("EnchantOptionStep{slot}")), 0, true)?
    };
    pending(
        db,
        account,
        eq.slot_index,
        "enchant",
        &json!({"Slot":slot,"Index":new,"Step":step}),
    )
    .await?;
    let consumed = item::consume(db, account, id as i32, n(r, "ReqCount") as i32).await?;
    let currency = hero::currency(db, account, "Gold", -n(r, "ReqGold")).await?;
    eq.renew_enchant_option_slot_index = slot as u8;
    save_equip(db, account, &eq).await?;
    super::super::progression::record(db, account, "Enchant", eq.item_index as i64, id, 1).await?;
    Ok(
        json!({"BaseResult":"Success","Result":"Success","ResultEquipItem":eq,"CurrencyResult":currency,"ItemResult":consumed,"EquipHeroIndex":0,"NewEnchantOptionIndex":new,"NewEnchantOptionStep":step}),
    )
}
