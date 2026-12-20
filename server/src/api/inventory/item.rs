//! Inventory mutations use client table rules and one database transaction per request.
use crate::models::item::ItemGrant;
use crate::api::{
    battle::campaign_handlers::CurrencyResultInfo3,
    system::request::Request,
    tutorial::{self, Rewards},
};
use crate::{
    error::{Result, ServerError},
    models::equip::EquipItemInfo,
    state::AppState,
};
use axum::{body::Bytes, extract::State, Json};
use serde_json::{json, Value};
use crate::database::DbConn;
use crate::db::RowExt;

#[path = "package_rewards.rs"]
mod package_rewards;
use package_rewards::PackageRewards;

/// The 200M EXP potion (SPRK_EXPPOTION_BLUE).
const BLUE_EXP_POTION: i32 = 43093;

pub(crate) fn rule(code: &str) -> ServerError {
    ServerError::InvalidRequest(code.into())
}
pub(crate) fn n(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}
pub(crate) fn success() -> Value {
    json!({"BaseResult":"Success","Result":"Success"})
}
pub(crate) fn positive(req: &Request, key: &str) -> Result<i32> {
    let value = req.number(key, 1)?;
    if !(1..=1000).contains(&value) {
        return Err(rule("InvalidItemCount"));
    }
    Ok(value as i32)
}
pub(crate) fn item_index(req: &Request, key: &str) -> Result<i32> {
    i32::try_from(req.number(key, 0)?).map_err(|_| rule("ItemDataNotFound"))
}
pub(crate) fn data(state: &AppState, index: i32) -> Result<&Value> {
    state
        .tables
        .inventory
        .items
        .get(&index)
        .ok_or_else(|| rule("ItemDataNotFound"))
}
/// Read-only: whether `init` would write nothing for this account.
pub(crate) async fn initialized(db: &mut DbConn, state: &AppState, account: i64) -> Result<bool> {
    let slots = state.tables.inventory.constant("CraftSlotCountMin", 2);
    Ok(crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM inventory_settings WHERE account_id=$1) AND (SELECT COUNT(*) FROM craft_slots WHERE account_id=$2 AND slot_index BETWEEN 1 AND $3) = $4")
        .bind(account).bind(account).bind(slots).bind(slots)
        .fetch_one(db).await?)
}
pub(crate) async fn init(db: &mut DbConn, state: &AppState, account: i64) -> Result<()> {
    // Check persisted state instead of caching initialization before its caller's
    // transaction commits. This also repairs old accounts and missing slots.
    // Nothing removes these rows, so an initialized account needs no lock
    // (every battle request runs this check).
    if initialized(&mut *db, state, account).await? { return Ok(()); }
    // Serialize with the account's other writers before repairing.
    crate::postgres::lock_account(&mut *db, account).await?;
    if initialized(&mut *db, state, account).await? { return Ok(()); }
    let slots = state.tables.inventory.constant("CraftSlotCountMin", 2);
    crate::db::query("INSERT INTO inventory_settings(account_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(account)
        .execute(&mut *db)
        .await?;
    for slot in 1..=slots {
        crate::db::query("INSERT INTO craft_slots(account_id,slot_index) VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(account)
            .bind(slot)
            .execute(&mut *db)
            .await?;
    }
    Ok(())
}
pub(crate) async fn consume(
    db: &mut DbConn,
    account: i64,
    index: i32,
    count: i32,
) -> Result<Value> {
    if count <= 0 {
        return Err(rule("InvalidItemCount"));
    }
    let reserved=crate::api::battle::entry_costs::held(db,account,"Item",index as i64).await?;
    let row=crate::db::query("UPDATE items SET count=count-$1 WHERE account_id=$2 AND item_index=$3 AND count>=$4 AND locked=0 RETURNING count,locked")
        .bind(count).bind(account).bind(index).bind(count as i64+reserved).fetch_optional(&mut *db).await?;
    let Some(row) = row else {
        return Err(rule("ItemNotOwned"));
    };
    Ok(
        json!({"ItemIndex":index,"AddCount":-count,"NewCount":row.get::<i32,_>("count"),"Locked":row.get::<i32,_>("locked"),"AddBoosterCount":0,"AddNPCBoosterCount":0,"AddBonusAssignedItemPercent":0,"IsFirstClearReward":false}),
    )
}
pub(crate) async fn money(
    db: &mut DbConn,
    account: i64,
    kind: &str,
    amount: i64,
) -> Result<Value> {
    if kind == "Gold" {
        let held = if amount < 0 { crate::api::battle::entry_costs::held(db, account, "Currency", 3).await? } else { 0 };
        let value = crate::currency::user(db, account, "gold", amount, held).await?;
        return Ok(json!(CurrencyResultInfo3::new(kind, amount, value)));
    }
    if !matches!(kind, "Gem" | "PayGem") { return Err(rule("Fail")); }
    let row = crate::db::query("SELECT gem,pay_gem FROM user_info WHERE account_id=$1")
        .bind(account).fetch_one(&mut *db).await?;
    let free: i64 = row.try_get("gem")?;
    let paid: i64 = row.try_get("pay_gem")?;
    let total = free.checked_add(paid).filter(|_| free >= 0 && paid >= 0).ok_or_else(|| rule("InvalidCurrency"))?;
    let new_total = crate::currency::balance(total, amount).map_err(|_| rule("NotEnoughGem"))?;
    let (new_free, new_paid) = if kind == "PayGem" {
        (free, crate::currency::balance(paid, amount)?)
    } else if amount < 0 {
        let held = crate::api::battle::entry_costs::held(db, account, "Currency", 4).await?;
        if new_total < held { return Err(rule("NotEnoughGem")); }
        let cost = amount.checked_neg().ok_or_else(|| rule("NotEnoughGem"))?;
        let used_free = free.min(cost);
        (free - used_free, paid - (cost - used_free))
    } else {
        (crate::currency::balance(free, amount)?, paid)
    };
    let updated=crate::db::query("UPDATE user_info SET gem=$1,pay_gem=$2 WHERE account_id=$3 AND gem=$4 AND pay_gem=$5")
        .bind(new_free).bind(new_paid).bind(account).bind(free).bind(paid).execute(db).await?;
    if updated.rows_affected()!=1 {return Err(rule("NotEnoughGem"));}
    Ok(json!(CurrencyResultInfo3::gem(amount, new_free, new_paid)))
}

/// Unequipped equipment in one bag. `?1` = account, `?2` = inventory type.
/// It collects the equipped slots once instead of rescanning the account's
/// heroes per bag row (5 ms vs 0.15 ms for ~1000 items; this runs per drop).
pub(super) const EQUIP_BAG_COUNT: &str = "SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND inventory_type=$2 AND slot_index NOT IN (\
    SELECT equip_item_slot_index_1 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_1 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_2 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_2 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_3 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_3 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_4 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_4 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_5 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_5 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_6 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_6 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_7 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_7 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_8 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_8 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_9 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_9 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_10 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_10 IS NOT NULL UNION ALL \
    SELECT equip_item_slot_index_11 FROM heroes WHERE account_id=$1 AND equip_item_slot_index_11 IS NOT NULL)";

pub(crate) async fn capacity(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    inventory: i32,
    extra: i64,
) -> Result<()> {
    if free_slots(db, state, account, inventory).await? < extra {
        return Err(rule("EquipItemFull"));
    }
    Ok(())
}

/// Bag size minus unequipped items; negative when over capacity.
pub(crate) async fn free_slots(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    inventory: i32,
) -> Result<i64> {
    let column = if inventory == 1 {
        "chest_extend"
    } else {
        "inventory_extend"
    };
    // The bag's extension and its unequipped pieces in one statement.
    let (extend, count): (i64, i64) = crate::db::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COALESCE((SELECT {column} FROM inventory_settings WHERE account_id=$1),0),({EQUIP_BAG_COUNT})"
    )))
    .bind(account)
    .bind(inventory)
    .fetch_one(&mut *db)
    .await?;
    let size = state
        .tables
        .inventory
        .extensions
        .iter()
        .find(|v| {
            n(v, "InventoryType") == inventory as i64 && n(v, "EquipItemExtendCount") > extend
        })
        .or_else(|| {
            state
                .tables
                .inventory
                .extensions
                .iter()
                .rfind(|v| n(v, "InventoryType") == inventory as i64)
        })
        .map(|v| n(v, "EquipItemExtendSize"))
        .unwrap_or(8);
    let base = if inventory == 1 {
        state.tables.inventory.constant("EquipCHESTMaxCount", 40)
    } else {
        state.tables.inventory.constant("EquipItemMaxCount", 280)
    };
    Ok(base + extend * size - count)
}
pub(crate) async fn give(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    grant: ItemGrant,
    rewards: &mut Rewards,
) -> Result<()> {
    give_with(db, state, account, grant, rewards, false).await
}
/// `give`; with `bag_checked`, the caller has already made sure the bag holds
/// the equipment (`PackageRewards` counts it once per batch, not per piece).
pub(super) async fn give_with(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    grant: ItemGrant,
    rewards: &mut Rewards,
    bag_checked: bool,
) -> Result<()> {
    let ItemGrant {
        index,
        count,
        star,
        custom,
    } = grant;
    if count <= 0 {
        return Err(rule("InvalidItemCount"));
    }
    if crate::models::item::disabled_reward(index) {
        return Ok(());
    }
    let metadata = state
        .tables
        .items
        .reward_item(index)
        .ok_or_else(|| rule("ItemDataNotFound"))?;
    if state.tables.live.find("Pet", &[("Index",index as i64)]).is_some() {
        if count > 100 {return Err(rule("InvalidItemCount"));}
        for _ in 0..count {
            let result=Box::pin(crate::api::live::add_pet(db,state,account,index as i64)).await?;
            if !result["PetResult"].is_null(){rewards.pets.push(result["PetResult"].clone());}
            rewards.items.extend(result["PetSoulResults"].as_array().into_iter().flatten().cloned());
        }
        return Ok(());
    }
    if metadata.kind == "Hero" {
        let owned: bool = crate::db::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND hero_index=$2)",
        )
        .bind(account)
        .bind(metadata.hero_index)
        .fetch_one(&mut *db)
        .await?;
        if owned {
            if metadata.duplicate_reward_index > 0 {
                Box::pin(reward(
                    db,
                    state,
                    account,
                    metadata.duplicate_reward_index,
                    rewards,
                ))
                .await?;
            }
            return Ok(());
        }
    }
    if metadata.kind == "Equip" {
        if count > 1000 {
            return Err(rule("EquipItemFull"));
        }
        // A full bag never withholds a wedding ring.
        if !rewards.mail_overflow && !bag_checked && !crate::tables::wedding_rings::is(index) { capacity(db, state, account, 0, count as i64).await?; }
    }
    // The new count must stay within ItemMaxCap and i32. The items upsert
    // checks it against the stored count (nothing is written past it) and
    // stamps the first-grant time: one statement per grant, which matters
    // for packages that roll a different item on every opening.
    let limit = if metadata.kind != "Equip" && metadata.kind != "Hero" {
        let cap = n(data(state, index)?, "ItemMaxCap");
        let limit = if cap > 0 { cap.min(i32::MAX as i64) } else { i32::MAX as i64 };
        if count as i64 > limit {
            return Err(rule("InvalidItemCount"));
        }
        Some(limit)
    } else {
        Some(i32::MAX as i64)
    };
    let equip_start = rewards.equipment.len();
    let items_before = rewards.items.len();
    // Rolled equipment is inserted with its options in one statement.
    tutorial::grant_item_rolled(
        db,
        state,
        account,
        ItemGrant {
            index,
            count,
            star,
            custom,
        },
        rewards,
        true,
        limit,
    )
    .await?;
    if metadata.kind == "Equip" && custom == 0 {
        let unidentified = crate::api::extensions::equip_item(&state,index as i64).is_some_and(|v|n(v,"EquipType")==1);
        let (pieces, deferred) = (&mut rewards.equipment, &mut rewards.deferred_equipment);
        for equip in pieces[equip_start..].iter_mut().filter(|_| unidentified) {
            equip.identified=0;
            // A deferred piece has no row yet: its pending row is inserted so.
            match deferred.as_mut().and_then(|d| d.pending.iter_mut().find(|p| p.slot_index == equip.slot_index)) {
                Some(pending) => pending.identified = 0,
                None => crate::api::extensions::save_equip(db,account,equip).await?,
            }
        }
    }
    if metadata.kind == "Equip" && rewards.mail_overflow && rewards.equipment.len() > equip_start && !crate::tables::wedding_rings::is(index) {
        // Count the bag once per grant: a 100-fight dispatch can roll hundreds of
        // pieces, and recounting per piece held the writer for ~24 s in production.
        let added = (rewards.equipment.len() - equip_start) as i64;
        let overflow = if rewards.bag_full { added } else {
            let free = match rewards.bag_free {
                Some((free, len)) if len == equip_start => free - added,
                _ => free_slots(db, state, account, 0).await?,
            };
            let overflow = (-free).clamp(0, added);
            rewards.bag_full = free + overflow <= 0;
            rewards.bag_free = Some((free + overflow, rewards.equipment.len() - overflow as usize));
            overflow
        };
        // Remove only the newly rolled overflow; preserve its exact options in mail.
        let mut mailed = Vec::new();
        for _ in 0..overflow {
            let mut equip = rewards.equipment.pop().unwrap();
            crate::db::query("DELETE FROM equip_items WHERE account_id=$1 AND slot_index=$2")
                .bind(account).bind(equip.slot_index).execute(&mut *db).await?;
            equip.slot_index = 0;
            equip.uid = String::new();
            mailed.push(equip);
        }
        mailed.reverse();
        mail_overflow(db, account, rewards, mailed).await?;
    }
    // An items row this grant upserted has its first-grant time (`limit`).
    // Rewarding additional copies must preserve the item's lock in the client
    // response. A result this grant added already carries it (its upsert
    // returned `locked`); re-read it only for an earlier result.
    let added = rewards.items.len() > items_before;
    if let Some(result) = rewards.items.last_mut().filter(|r| !added && r["ItemIndex"] == index) {
        let locked: i32 =
            crate::db::query_scalar("SELECT locked FROM items WHERE account_id=$1 AND item_index=$2")
                .bind(account)
                .bind(index)
                .fetch_one(db)
                .await?;
        result["Locked"] = json!(locked);
    }
    Ok(())
}
/// Equipment per bag-overflow mail; each extra piece rewrites that mail's JSON.
const OVERFLOW_MAIL_EQUIPMENT: usize = 25;

/// Persist overflowed equipment now (never only in memory), appending to the
/// batch's open overflow mail while it has room.
async fn mail_overflow(db: &mut DbConn, account: i64, rewards: &mut Rewards, equipment: Vec<EquipItemInfo>) -> Result<()> {
    for equip in equipment {
        match rewards.overflow_mail.as_mut() {
            Some((id, held)) if held.len() < OVERFLOW_MAIL_EQUIPMENT => {
                held.push(equip);
                crate::db::query("UPDATE mails SET reward_equipment=$1 WHERE mail_id=$2 AND account_id=$3")
                    .bind(serde_json::to_string(held).map_err(|e|ServerError::Internal(e.to_string()))?)
                    .bind(*id).bind(account).execute(&mut *db).await?;
            }
            _ => {
                let held = vec![equip];
                let id: i64 = crate::db::query_scalar("INSERT INTO mails(account_id,sender,title,content,reward_equipment) VALUES($1,'System','Battle equipment rewards','Your equipment bag was full. Free bag space to claim these rewards.',$2) RETURNING mail_id")
                    .bind(account).bind(serde_json::to_string(&held).map_err(|e|ServerError::Internal(e.to_string()))?)
                    .fetch_one(&mut *db).await?;
                rewards.overflow_mail = Some((id, held));
            }
        }
    }
    Ok(())
}
pub(crate) async fn reward(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    index: i32,
    rewards: &mut Rewards,
) -> Result<()> {
    reward_with_loot_bonus(db, state, account, index, rewards, 0).await
}

/// Apply the additive loot percentage to this drop roll; currencies and first-clear
/// rewards use their own paths. Equipment copies still roll their own options.
pub(crate) async fn reward_with_loot_bonus(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    index: i32,
    rewards: &mut Rewards,
    loot_percent: i64,
) -> Result<()> {
    reward_with_loot_bonus_batched(db, state, account, index, rewards, loot_percent,
        &mut PackageRewards::default()).await
}

async fn reward_with_loot_bonus_batched(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    index: i32,
    rewards: &mut Rewards,
    loot_percent: i64,
    batch: &mut PackageRewards,
) -> Result<()> {
    let row = state
        .tables
        .get_reward(index)
        .ok_or_else(|| rule("ItemDataNotFound"))?;
    for (kind, rate, min, max) in [
        ("LuaPoint", row.lua_point_rate, row.lua_point_min, row.lua_point_max),
        ("ShopEventPoint", row.shop_event_point_rate, row.shop_event_point_min, row.shop_event_point_max),
        ("LimitedShopEventPoint", row.limited_shop_event_point_rate, row.limited_shop_event_point_value, row.limited_shop_event_point_value),
    ] {
        use rand::RngExt;
        let amount = if max > 0 && rand::rng().random_range(0..1000) < rate {
            rand::rng().random_range(min.max(0)..=max.max(min).max(0)) as i64
        } else { 0 };
        if amount > 0 { batch.currency(db, state, account, kind, amount, rewards).await?; }
    }
    for (kind, amount) in [("Gold", row.roll_gold()), ("Gem", row.roll_gem())] {
        if amount != 0 { batch.currency(db, state, account, kind, amount, rewards).await?; }
    }
    for mut drop in row.roll_items(&state.tables.reward_string_pool) {
        let (mut code, mut filter) = crate::tables::parse_item_code(&drop.item_code);
        if state.tables.get_item_index(&code).is_none() && state.tables.item_groups.contains(&code) {
            let (leaf,count,minimum,maximum)=state.tables.roll_reward_from_group_code(&code,&filter)
                .ok_or_else(||rule("ItemDataNotFound"))?;
            drop.count=drop.count.checked_mul(count).ok_or_else(||rule("InvalidItemCount"))?;
            drop.star_min=minimum;drop.star_max=maximum;
            (code,filter)=crate::tables::parse_item_code(&leaf);
        }
        // Currency can appear in the drop list as well as the reward's fixed
        // currency fields (e.g. the Level Up Package has two Gem entries).
        if matches!(code.as_str(), "Gold" | "Gem" | "Mileage" | "FriendshipPoint" | "WorldBossPoint" | "ShakmehMiddleBossPoint" | "GuildPoint" | "GuildArenaPoint" | "PvpCoin" | "RaidPoint" | "EventDungeonPoint2" | "GloryPoint" | "EventGiftPoint" | "LuaPoint" | "GuildActivityPoint" | "GuildSuppressPoint" | "GuildWood" | "GuildStone" | "GuildMetal" | "RankingPoint" | "EventDungeonPoint3" | "EclipsePoint" | "ShopEventPoint" | "LimitedShopEventPoint" | "OrdealArenaPoint" | "TreasureHousePoint" | "EventOrvelPoint" | "ChallengeRaidPoint" | "CraftEventPoint" | "GrowWorldTreePoint") {
            let mut amount=drop.count as i64;
            if code=="ShakmehMiddleBossPoint" {
                let max=state.tables.battle.find("CurrencyType",&[("CurrencyType",48)]).map(|v|n(v,"MaxValue")).filter(|v|*v>0).ok_or_else(||rule("ItemDataNotFound"))?;
                let balance:i64=crate::db::query_scalar("SELECT COALESCE((SELECT value FROM battle_currencies WHERE account=$1 AND kind='ShakmehMiddleBossPoint'),0)").bind(account).fetch_one(&mut *db).await?;
                amount=amount.min((max-balance).max(0));
            }
            batch.currency(db, state, account, &code, amount, rewards).await?;
            continue;
        }
        if code == "EventDungeonPoint" || code == "RaidPoint" {
            if drop.count != 0 { batch.currency(db, state, account, &code, drop.count as i64, rewards).await?; }
            continue;
        }
        let (index, count, star) = if let Some(index) = state.tables.get_item_index(&code) {
            use rand::RngExt;
            (
                index,
                drop.count,
                rand::rng().random_range(drop.star_min..=drop.star_max.max(drop.star_min)),
            )
        } else if let Some((i, c, s, _)) = state.tables.roll_item_from_group_code(&code, &filter) {
            (
                i,
                c.checked_mul(drop.count)
                    .ok_or_else(|| rule("InvalidItemCount"))?,
                s,
            )
        } else {
            return Err(rule("ItemDataNotFound"));
        };
        let item_start = rewards.items.len();
        let equip_start = rewards.equipment.len();
        let bonus = i64::from(count).checked_mul(loot_percent.max(0))
            .and_then(|v| i32::try_from(v / 100).ok())
            .ok_or_else(|| rule("InvalidItemCount"))?;
        batch.give(
            db,
            state,
            account,
            ItemGrant {
                index,
                count: count.checked_add(bonus)
                    .ok_or_else(|| rule("InvalidItemCount"))?,
                star,
                custom: drop.custom_option_index,
            },
            rewards,
        )
        .await?;
        if bonus > 0 {
            for result in &mut rewards.items[item_start..] {
                result["AddBoosterCount"] = json!(bonus);
            }
            for equip in rewards.equipment[equip_start..].iter().skip(count as usize) {
                rewards.equipment_boosts.push(json!({"SlotIndex":equip.slot_index,"BoostPercent":loot_percent}));
            }
        }
    }
    Ok(())
}
pub(crate) async fn reward_response(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    mut r: Rewards,
) -> Result<Value> {
    tutorial::team_exp(db, state, account, r.team_exp_to_add, &mut r).await?;
    let mut heroes = vec![];
    for index in &r.heroes {
        heroes.push(tutorial::hero_info(db, account, *index).await?);
    }
    // No booster activation occurs here. Native Apply(null) preserves timers;
    // a populated array marks every entry as new and replays its notification.
    Ok(
        json!({"CurrencyResults":r.currencies,"ItemResults":r.items,"EquipItemResults":r.equipment,"HeroInfos":heroes,"PetInfos":r.pets,"ExpResultInfos":r.team_exp,"StaminaResultInfos":[],"ItemTimeDurationInfos":null,"EquipItemBoostInfos":r.equipment_boosts,"HeroFriendlyInfos":[],"PlayerAnyMiscs":[]}),
    )
}

macro_rules! endpoint {($($name:ident),*)=>{$(pub async fn $name(State(state):State<AppState>,body:Bytes)->Result<Json<Value>>{handle(state,body,stringify!($name)).await})*};}
endpoint!(
    break_rune,
    use_equip_option_select_item,
    use_booster_item,
    use_potion_item,
    use_package_item,
    use_package_select_item,
    use_weapon_unique_select_item,
    use_hero_select_item,
    sell_item,
    break_item,
    set_lock_rune_item,
    sell_equip,
    set_lock_equip_item,
    extend_equip,
    extend_chest,
    set_chest,
    unset_chest
);
async fn complete_achievement_token(
    db: &mut DbConn, state: &AppState, account: i64, potion: &Value, amount: i64,
) -> Result<Value> {
    // The recovered Guild Conquest mail token awards one victory towards the
    // WinGuildSuppress achievement. The action comes from trusted item data,
    // never from client-supplied achievement indices or progress.
    if potion["ActionSubValue"] != "WinGuildSuppress" || n(potion,"ActionValue2") != 0 || amount <= 0 {
        return Err(rule("InvalidAction"));
    }
    crate::api::progression::record(db,account,"WinGuildSuppress",0,0,amount).await?;
    Ok(crate::api::progression::snapshot(db,state,account).await?["AchievementInfos"].clone())
}

pub(crate) async fn recover_pending_achievement_tokens(state: &AppState, account: i64) -> Result<()> {
    let mut tx=crate::database::begin(&state.db).await?;
    // Serialize against a concurrent native auto-use request. Tokens left by
    // the old unsupported-action response are consumed and credited together.
    crate::postgres::lock_account(&mut *tx, account).await?;
    for (&index,potion) in &state.tables.inventory.potions {
        if potion["AutoUse"] != true || n(potion,"ActionType") != 8 ||
            potion["ActionSubValue"] != "WinGuildSuppress" || n(potion,"ActionValue2") != 0 { continue; }
        let count:Option<i32>=crate::db::query_scalar("SELECT count FROM items WHERE account_id=$1 AND item_index=$2 AND count>0")
            .bind(account).bind(index).fetch_optional(&mut *tx).await?;
        if let Some(count)=count {
            let amount=n(potion,"ActionValue").checked_mul(count as i64)
                .filter(|v|*v>0).ok_or_else(||rule("InvalidActionValue"))?;
            consume(&mut tx,account,index,count).await?;
            complete_achievement_token(&mut tx,state,account,potion,amount).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn handle(state: AppState, body: Bytes, action: &str) -> Result<Json<Value>> {
    let arrays: &[&str] = match action {
        // WWWForm emits one field per selected option. Preserve order and
        // repeated values: some legacy gear explicitly permits duplicate stats.
        "use_equip_option_select_item" => &["EquipOptionIndices", "EquipExtraOptionIndices"],
        "sell_equip" => &["EquipItemSlotIndices"],
        "set_chest" | "unset_chest" => &["EquipItemSlotIndex"],
        "sell_item" => &["ItemIndices", "ItemCount"],
        "break_item" => &["ItemIndices", "Counts"],
        "break_rune" => &["ItemIndices", "Counts", "EquipItemSlotIndices"],
        _ => &[],
    };
    let req = Request::parse_with_integer_arrays(&body, arrays)?;
    let account = req.account(&state)?;
    let mut tx = crate::database::begin(&state.db).await?;
    init(&mut tx, &state, account).await?;
    match execute(&mut tx, &state, account, &req, action).await {
        Ok(mut value) => {
            let replay=value.as_object_mut().and_then(|v|v.remove("_TicketReplay"))==Some(json!(true));
            if !replay && action.starts_with("use_") {
                crate::api::progression::record(&mut tx,account,"UseItem",req.number("ItemIndex",0)?,0,req.number("ItemCount",1)?).await?;
            }
            let kind=match action {"use_potion_item"=>"UsePotionItem","use_booster_item"=>"UseBoosterItem",_=>""};
            if !replay && !kind.is_empty() {crate::api::progression::record(&mut tx,account,kind,req.number("ItemIndex",0)?,0,req.number("ItemCount",1)?.max(1)).await?;}
            tx.commit().await?;
            Ok(Json(value))
        }
        Err(ServerError::InvalidRequest(code)) => {
            tx.rollback().await?;
            Ok(Json(
                json!({"BaseResult":"Success","Result":native_result(action,&code)}),
            ))
        }
        Err(e) => Err(e),
    }
}
async fn execute(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    let mut out = success();
    if action == "break_rune" {
        return dismantle_runes(db, state, account, req).await;
    }
    if matches!(action, "sell_item" | "break_item") {
        return sell_or_break(db, state, account, req, action == "break_item").await;
    }
    if matches!(
        action,
        "sell_equip" | "set_lock_equip_item" | "set_chest" | "unset_chest"
    ) {
        return equipment_action(db, state, account, req, action).await;
    }
    if matches!(action, "extend_equip" | "extend_chest") {
        return expand(db, state, account, req, action == "extend_chest").await;
    }
    let index = item_index(
        req,
        if action == "set_lock_rune_item" {
            "RuneItemIndex"
        } else {
            "ItemIndex"
        },
    )?;
    let item = data(state, index)?;
    if action == "set_lock_rune_item" {
        if n(item, "Type") != 2 {
            return Err(rule("InvalidItemType"));
        }
        let locked = req.number("Locked", 0)?;
        if ![0, 1].contains(&locked) {
            return Err(rule("Fail"));
        }
        let changed = crate::db::query(
            "UPDATE items SET locked=$1 WHERE account_id=$2 AND item_index=$3 AND count>0",
        )
        .bind(locked)
        .bind(account)
        .bind(index)
        .execute(db)
        .await?
        .rows_affected();
        if changed == 0 {
            return Err(rule("ItemNotOwned"));
        }
        return Ok(out);
    }
    // The native hero EXP screen batches all potions needed by its Max action.
    // Unlike other consumables, a legitimate EXP batch can exceed 1,000 items.
    let count = if action == "use_potion_item"
        && state.tables.inventory.potions.get(&index).is_some_and(|p| n(p, "ActionType") == 3)
    {
        i32::try_from(req.number("ItemCount", 1)?)
            .ok().filter(|count| *count > 0)
            .ok_or_else(|| rule("InvalidItemCount"))?
    } else if action == "use_package_select_item" {
        let count = req.number("ItemCount", 1)?;
        if !(1..=100_000).contains(&count) {
            return Err(rule("InvalidItemCount"));
        }
        count as i32
    } else {
        positive(req, "ItemCount")?
    };
    if action=="use_potion_item" && index==2401 {
        if let Some(value)=super::inventory_ticket::redeem(db,state,account,req,count).await? {return Ok(value);}
    }
    match action {
        "use_booster_item" => {
            if let Some(percent) = super::honor_buff::definition(state, index) {
                out["ItemResult"] = consume(db, account, index, count).await?;
                let activated = super::honor_buff::activate(db, state, percent, count).await?;
                out["InternalErrorMessage"] = activated["Message"].clone();
                out["HonorServerBuff"] = activated;
                out["ItemTimeDurationInfo"] = Value::Null;
                return Ok(out);
            }
            let booster = state
                .tables
                .inventory
                .boosters
                .get(&index)
                .ok_or_else(|| rule("BoosterDataNotFound"))?;
            if booster["IsOnetime"] == true {
                return Err(rule("ItemTypeMismatch"));
            }
            out["ItemResult"] = consume(db, account, index, count).await?;
            out["ItemTimeDurationInfo"] =
                activate_booster(db, state, account, index, count).await?;
        }
        "use_potion_item" => {
            let potion = state
                .tables
                .inventory
                .potions
                .get(&index)
                .ok_or_else(|| rule("PotionDataNotFound"))?;
            out["ItemResult"] = consume(db, account, index, count).await?;
            let amount = n(potion, "ActionValue")
                .checked_mul(count as i64)
                .ok_or_else(|| rule("InvalidItemCount"))?;
            if amount <= 0 {
                return Err(rule("InvalidActionValue"));
            }
            match n(potion, "ActionType") {
                8 => {
                    out["AchievementInfos"] = complete_achievement_token(db,state,account,potion,amount).await?;
                }
                1 | 2 => {
                    let kind = potion["ActionSubValue"].as_str().unwrap_or("");
                    let kind=if matches!(kind,""|"Stamina"){"Chicken"}else{kind};
                    let stamina_type=state.tables.services.enums.get("StaminaType")
                        .and_then(|types|types.get(kind)).copied()
                        .filter(|k|*k>0 && !matches!(*k,3|4|7))
                        .ok_or_else(||rule("InvalidStaminaType"))?;
                    let amount = if n(potion, "ActionType") == 2 {
                        // StaminaTable uses the team's level-based stamina maximum.
                        let level: i32 = crate::db::query_scalar(
                            "SELECT team_level FROM user_info WHERE account_id=$1",
                        )
                        .bind(account)
                        .fetch_one(&mut *db)
                        .await?;
                        // Chicken potions restore a share of the displayed
                        // maximum, which includes owned heroes' AddStamina.
                        let max = if kind == "Chicken" {
                            crate::api::account::stamina::chicken_cap(db, state, account, level as i64)
                                .await?.0
                        } else {
                            state
                                .tables
                                .inventory
                                .team_levels
                                .iter()
                                .find(|r| n(r, "Level") == level as i64)
                                .map(|r| n(r, "MaxStamina"))
                                .unwrap_or(0)
                        };
                        if max <= 0 {
                            return Err(rule("InvalidActionValue"));
                        }
                        max * amount / 100
                    } else {
                        amount
                    };
                    out["StaminaResult"] = crate::api::account::stamina::add(
                        db,state,account,stamina_type,amount).await?;
                }
                4 => out["CurrencyResult"] = money(db, account, "Gem", amount).await?,
                3 => {
                    let hero = item_index(req, "HeroIndex")?;
                    let row=crate::db::query("SELECT level,exp,star,transcend,ascend FROM heroes WHERE account_id=$1 AND hero_index=$2").bind(account).bind(hero).fetch_optional(&mut *db).await?.ok_or_else(||rule("HeroNotOwned"))?;
                    let cap = crate::tables::hero_level_cap(
                        &state.tables.tutorials.support.hero_stars,
                        row.get("star"),
                        row.get("transcend"),
                        row.get("ascend"),
                    )
                    .ok_or_else(|| rule("CreatureDataNotFound"))?;
                    let old: i32 = row.get("level");
                    if old >= cap {
                        return Err(rule("MaxHeroLevel"));
                    }
                    // The blue potion is for Lv100 and above (the client says so first).
                    if index == BLUE_EXP_POTION && old < 100 {
                        return Err(rule("InvalidHeroExp"));
                    }
                    let (level, exp) = crate::tables::add_exp(
                        &state.tables.tutorials.support.hero_levels,
                        old,
                        row.get("exp"),
                        amount,
                        cap,
                    );
                    crate::db::query(
                        "UPDATE heroes SET level=$1,exp=$2 WHERE account_id=$3 AND hero_index=$4",
                    )
                    .bind(level)
                    .bind(exp)
                    .bind(account)
                    .bind(hero)
                    .execute(&mut *db)
                    .await?;
                    out["HeroExpResult"] = json!({"HeroIndex":hero,"AddValue":amount.min(i32::MAX as i64),"NewValue":exp,"OldLevel":old,"NewLevel":level});
                }
                6 | 10 => {
                    let chest = n(potion, "ActionType") == 10;
                    let column = if chest {
                        "chest_extend"
                    } else {
                        "inventory_extend"
                    };
                    let old: i64 = crate::db::query_scalar(sqlx::AssertSqlSafe(format!(
                        "SELECT {column} FROM inventory_settings WHERE account_id=$1"
                    )))
                    .bind(account)
                    .fetch_one(&mut *db)
                    .await?;
                    let max = state
                        .tables
                        .inventory
                        .extensions
                        .iter()
                        .filter(|v| n(v, "InventoryType") == if chest { 1 } else { 0 })
                        .map(|v| n(v, "EquipItemExtendCount"))
                        .max()
                        .unwrap_or(0);
                    // Native ticket confirmation permits a partial final expansion.
                    // Reject batches containing tickets that would add no slots.
                    let unit = n(potion, "ActionValue");
                    if old >= max || count as i64 > (max - old + unit - 1) / unit {
                        return Err(rule("InvalidActionValue"));
                    }
                    let added = amount.min(max - old);
                    crate::db::query(sqlx::AssertSqlSafe(format!(
                        "UPDATE inventory_settings SET {column}={column}+$1 WHERE account_id=$2"
                    )))
                    .bind(added)
                    .bind(account)
                    .execute(&mut *db)
                    .await?;
                    out[if chest {
                        "NewChestExtend"
                    } else {
                        "NewInventoryExtend"
                    }] = json!(old + added);
                }
                11=>{
                    let id=item_index(req,"HeroIndex")?;
                    let h=crate::api::heroes::info(db,account,id).await?;
                    let max=state.tables.hero_shop.constant("MaxExtraTranscendPoint",15);
                    let points=n(&h,"TranscendPoint").checked_add(amount).filter(|p|*p<=max).ok_or_else(||rule("MaxHeroTranscendPoint"))?;
                    if amount<=0{return Err(rule("InvalidHeroTranscendPoint"));}
                    let mut details=crate::api::heroes::details(db,account,id).await?;details["TranscendPoint"]=json!(points);crate::api::heroes::save_details(db,account,id,&details).await?;
                    out["HeroTranscendResult"]=json!({"HeroIndex":id,"AddPointValue":amount,"NewPointValue":points});
                }
                _ => return Err(rule("InvalidAction")),
            }
            for booster in potion["BoosterCodes"].as_array().into_iter().flatten() {
                if let Some(code) = booster.as_str() {
                    let data = state.tables.inventory.booster_definitions.get(code)
                        .ok_or_else(|| rule("BoosterDataNotFound"))?;
                    if !matches!(n(data, "Type"), 1..=3) || data["IsOnetime"] == true {
                        return Err(rule("ItemTypeMismatch"));
                    }
                    activate_booster_definition(db, state, account, count, data).await?;
                    continue;
                }
                activate_booster(db, state, account, booster.as_i64().unwrap_or(0) as i32, count).await?;
            }
            // Native Apply(array) replaces all timers and announces its entries.
            // Only activating a booster needs a snapshot; null preserves the
            // existing timers silently for ordinary stamina/EXP/etc. potions.
            out["ItemTimeDurationInfos"] = if potion["BoosterCodes"].as_array().is_some_and(|v| !v.is_empty()) {
                json!(booster_snapshot(db, state, account).await?)
            } else {
                Value::Null
            };
        }
        "use_package_item" => {
            if crate::models::item::disabled_reward(index) {
                return Err(rule("InvalidItemType"));
            }
            let package = state
                .tables
                .inventory
                .packages
                .get(&index)
                .ok_or_else(|| rule("PackageDataNotFound"))?;
            // Match the client's raised legacy cap, preserving special package limits.
            let max_open = match n(package, "MaxOpenCount") {
                50 => 1000,
                limit => limit,
            };
            if max_open > 0 && count as i64 > max_open {
                return Err(rule("InvalidItemCount"));
            }
            out["ItemResult"] = consume(db, account, index, count).await?;
            let mut results = vec![];
            let mut batch = PackageRewards::new();
            for _ in 0..count {
                use rand::RngExt;
                let mut roll = rand::rng().random_range(0..1000);
                let mut selected = 0;
                for i in 1..=5 {
                    let rate = n(package, &format!("RewardRate{i}"));
                    if roll < rate {
                        selected = n(package, &format!("RewardIndex{i}"));
                        break;
                    }
                    roll -= rate;
                }
                if selected <= 0 {
                    return Err(rule("PackageDataNotFound"));
                }
                let mut rewards = Rewards::default();
                reward_with_loot_bonus_batched(db, state, account, selected as i32,
                    &mut rewards, 0, &mut batch).await?;
                if rewards.team_exp_to_add != 0 || !rewards.heroes.is_empty() {
                    batch.flush(db, state, account).await?;
                }
                results.push(reward_response(db, state, account, rewards).await?);
            }
            batch.flush(db, state, account).await?;
            out["RewardResults"] = json!(results);
        }
        "use_package_select_item" => {
            if crate::models::item::disabled_reward(index) {
                return Err(rule("InvalidItemType"));
            }
            let selector = state
                .tables
                .inventory
                .selectors
                .get(&index)
                .or_else(|| state.tables.inventory.equipment_selectors.get(&index))
                .ok_or_else(|| rule("SelectItemDataNotFound"))?;
            let selected = item_index(req, "SelectItemIndex")?;
            if !selector["ItemIndices"]
                .as_array()
                .is_some_and(|a| a.contains(&json!(selected)))
            {
                return Err(rule("ImpossibleSelectItem"));
            }
            // Disabled rewards grant nothing: never consume a selector for one.
            if crate::models::item::disabled_reward(selected) || state
                .tables
                .items
                .reward_item(selected)
                .is_none_or(|m| m.kind != "Item")
            {
                return Err(rule("ImpossibleSelectItem"));
            }
            out["ItemResult"] = consume(db, account, index, count).await?;
            let mut r = Rewards::default();
            give(
                db,
                state,
                account,
                ItemGrant {
                    index: selected,
                    count,
                    star: 0,
                    custom: 0,
                },
                &mut r,
            )
            .await?;
            // A grant without an item result (e.g. a pet) rolls the request back
            // instead of panicking after the selector was consumed.
            out["RewardItemResult"] = r.items.first().cloned().ok_or_else(|| rule("ImpossibleSelectItem"))?;
        }
        "use_weapon_unique_select_item" | "use_equip_option_select_item" => {
            let selector = state
                .tables
                .inventory
                .equipment_selectors
                .get(&index)
                .ok_or_else(|| rule("WeaponUniqueSelectDataNotFound"))?;
            let selected = item_index(
                req,
                if action == "use_equip_option_select_item" {
                    "EquipOptionItemIndex"
                } else {
                    "WeaponUniqueItemIndex"
                },
            )?;
            if !selector["ItemIndices"]
                .as_array()
                .is_some_and(|a| a.contains(&json!(selected)))
            {
                return Err(rule("WeaponUniqueNotSelectable"));
            }
            if state
                .tables
                .items
                .reward_item(selected)
                .is_none_or(|m| m.kind != "Equip")
            {
                return Err(rule("WeaponUniqueNotSelectable"));
            }
            let options: Vec<i32> = if action == "use_equip_option_select_item"
                && !req.text("EquipOptionIndices").is_empty()
            {
                serde_json::from_str(req.text("EquipOptionIndices"))
                    .map_err(|_| rule("NotCorrectOptionCount"))?
            } else {
                vec![]
            };
            if action == "use_equip_option_select_item" {
                let max = state
                    .tables
                    .inventory
                    .equipment
                    .get(&selected)
                    .map(|e| n(e, "OptionCount"))
                    .unwrap_or(0);
                // Zero-option tickets omit the native array entirely. Other
                // tickets send exactly the chosen slots, without placeholders.
                if options.len() as i64 != n(selector, "SelectOptionCount").min(max)
                    || options.iter().any(|i| *i <= 0)
                {
                    return Err(rule("NotCorrectOptionCount"));
                }
                let extra: Vec<i32> = if req.text("EquipExtraOptionIndices").is_empty() {
                    vec![]
                } else {
                    serde_json::from_str(req.text("EquipExtraOptionIndices"))
                        .map_err(|_| rule("NoAvailableOption"))?
                };
                if extra.iter().any(|i| *i != 0) && selector["SelectUniqueOption"]!=true {
                    return Err(rule("NoAvailableOption"));
                }
            }
            out["ItemResult"] = consume(db, account, index, count).await?;
            let mut r = Rewards::default();
            give(
                db,
                state,
                account,
                ItemGrant {
                    index: selected,
                    count,
                    star: n(selector, "Star") as i32,
                    custom: 0,
                },
                &mut r,
            )
            .await?;
            for equip in &mut r.equipment {
                if selector["SelectUniqueOption"]==true {
                    let extra:Vec<i32>=serde_json::from_str(req.text("EquipExtraOptionIndices")).map_err(|_|rule("NoAvailableOption"))?;
                    crate::api::extensions::valance::select_unique(state,equip,&extra)?;
                    crate::api::extensions::save_equip(db,account,equip).await?;
                }
                if !options.is_empty() {
                    make_options(state, selected, equip, &options)?;
                    save_options(db, account, equip).await?;
                }
                equip.level = n(selector, "Level") as i32;
                crate::db::query("UPDATE equip_items SET level=$1 WHERE account_id=$2 AND slot_index=$3")
                    .bind(equip.level)
                    .bind(account)
                    .bind(equip.slot_index)
                    .execute(&mut *db)
                    .await?;
            }
            out["EquipItemResults"] = json!(r.equipment);
        }
        "use_hero_select_item" => {
            let selector = state
                .tables
                .inventory
                .hero_selectors
                .get(&index)
                .ok_or_else(|| rule("HeroSelectDataNotFound"))?;
            let selected = item_index(req, "HeroIndex")?;
            let choices = selector["HeroIndices"]
                .as_array()
                .ok_or_else(|| rule("HeroSelectDataNotFound"))?;
            if req.text("GetOtherReward").eq_ignore_ascii_case("true")
                || req.text("GetOtherReward") == "1"
            {
                for id in choices {
                    let owned: bool = crate::db::query_scalar(
                        "SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND hero_index=$2)",
                    )
                    .bind(account)
                    .bind(id.as_i64().unwrap_or(0))
                    .fetch_one(&mut *db)
                    .await?;
                    if !owned {
                        return Err(rule("AllHeroNotOwned"));
                    }
                }
                let mut r = Rewards::default();
                reward(
                    db,
                    state,
                    account,
                    n(selector, "AllOwnedRewardIndex") as i32,
                    &mut r,
                )
                .await?;
                let mut items = vec![consume(db, account, index, 1).await?];
                items.extend(r.items);
                out["ItemResults"] = json!(items);
                out["CurrencyResults"] = json!(r.currencies);
                out["ItemUseResults"] = json!([]);
            } else {
                if !choices.contains(&json!(selected)) {
                    return Err(rule("HeroNotSelectable"));
                }
                let owned: bool = crate::db::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND hero_index=$2)",
                )
                .bind(account)
                .bind(selected)
                .fetch_one(&mut *db)
                .await?;
                if owned {
                    return Err(rule("HeroNotSelectable"));
                }
                out["ItemResults"] = json!([consume(db, account, index, 1).await?]);
                let star = n(selector, "HeroStar");
                let level = n(selector, "HeroLevel").max(1);
                let transcend = n(selector, "HeroTranscend");
                crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,star,level,transcend) SELECT $1,COALESCE(MAX(hero_id),0)+1,$2,$3,$4,$5 FROM heroes WHERE account_id=$6")
                    .bind(account).bind(selected).bind(star).bind(level).bind(transcend).bind(account).execute(&mut *db).await?;
                let exp = state
                    .tables
                    .tutorials
                    .support
                    .hero_stars
                    .iter()
                    .find(|s| s.star == star as i32 && s.transcended == transcend as i32)
                    .ok_or_else(|| rule("CreatureStarDataNotFound"))?
                    .get_hero_team_exp;
                let mut r = Rewards::default();
                tutorial::team_exp(db, state, account, exp, &mut r).await?;
                out["HeroResult"] = json!({"HeroInfo":tutorial::hero_info(db,account,selected).await?,"TeamExpResult":r.team_exp.first()});
                out["ItemUseResults"] = json!([]);
                out["CurrencyResults"] = json!([]);
            }
        }
        _ => return Err(rule("Fail")),
    }
    Ok(out)
}
fn pairs(req: &Request, counts_key: &str) -> Result<Vec<(i32, i32)>> {
    let ids: Vec<i32> =
        serde_json::from_str(req.text("ItemIndices")).map_err(|_| rule("InvalidItemCount"))?;
    let counts: Vec<i32> =
        serde_json::from_str(req.text(counts_key)).map_err(|_| rule("InvalidItemCount"))?;
    if ids.is_empty() || ids.len() > 100 || ids.len() != counts.len() {
        return Err(rule("InvalidItemCount"));
    }
    let mut combined = std::collections::BTreeMap::<i32, i32>::new();
    for (id, count) in ids.into_iter().zip(counts) {
        if count <= 0 {
            return Err(rule("InvalidItemCount"));
        }
        let sum = combined.entry(id).or_default();
        *sum = sum
            .checked_add(count)
            .ok_or_else(|| rule("InvalidItemCount"))?;
    }
    Ok(combined.into_iter().collect())
}
async fn sell_or_break(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    breaking: bool,
) -> Result<Value> {
    let pairs = pairs(req, if breaking { "Counts" } else { "ItemCount" })?;
    let mut gold = 0i64;
    let mut consumed = vec![];
    let mut r = Rewards::default();
    for (id, count) in pairs {
        let item = data(state, id)?;
        let locked: Option<i32> = crate::db::query_scalar(
            "SELECT locked FROM items WHERE account_id=$1 AND item_index=$2 AND count>=$3",
        )
        .bind(account)
        .bind(id)
        .bind(count)
        .fetch_optional(&mut *db)
        .await?;
        if locked.is_none() {
            return Err(rule(if breaking { "ItemNotOwned" } else { "NotOwned" }));
        }
        if locked != Some(0) {
            return Err(rule("LockedItemExists"));
        }
        if breaking {
            if count > 1000 || item["Breakable"] != true {
                return Err(rule("NotBreakableItemExists"));
            }
            let reward_index = *state
                .tables
                .inventory
                .break_rewards
                .get(&id)
                .ok_or_else(|| rule("ItemBreakDataNotFound"))?;
            consumed.push(consume(db, account, id, count).await?);
            for _ in 0..count {
                reward(db, state, account, reward_index, &mut r).await?;
            }
        } else {
            if item["NotForSale"] == true || n(item, "SellGold") <= 0 {
                return Err(rule("NotForSale"));
            }
            gold = gold
                .checked_add(n(item, "SellGold") * count as i64)
                .ok_or_else(|| rule("InvalidItemCount"))?;
            consumed.push(consume(db, account, id, count).await?);
        }
    }
    let mut out = success();
    if breaking {
        out["DecItemResults"] = json!(consumed);
        out["ItemResults"] = json!(r.items);
        out["CurrencyResults"] = json!(r.currencies);
    } else {
        out["ItemResults"] = json!(consumed);
        out["CurrencyResult"] = money(db, account, "Gold", gold).await?;
    }
    Ok(out)
}
/// Most pieces one sell/chest request may name. The client sends every
/// selected piece in one request with no cap of its own, and a fully expanded
/// bag (280 + 140 x 8) plus the chest holds 1440 (more when over capacity).
/// The former 1000 cap answered such "sell all" requests with HTTP 400, which
/// the client shows as a generic network error.
pub(crate) const EQUIP_BATCH_LIMIT: usize = 5000;
async fn equipment_action(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    let ids = if action == "set_lock_equip_item" {
        vec![req.number("EquipItemSlotIndex", 0)?]
    } else {
        req.ids_with_limit(if action == "sell_equip" {
            "EquipItemSlotIndices"
        } else {
            "EquipItemSlotIndex"
        }, EQUIP_BATCH_LIMIT)?
    };
    if ids.is_empty() {
        return Err(rule("EquipNotOwned"));
    }
    let mut gold = 0;
    let mut changed = vec![];
    let mut sold = std::collections::BTreeSet::new();
    for id in ids {
        let row = crate::db::query("SELECT * FROM equip_items WHERE account_id=$1 AND slot_index=$2")
            .bind(account)
            .bind(id)
            .fetch_optional(&mut *db)
            .await?
            .ok_or_else(|| rule("EquipNotOwned"))?;
        let in_use:bool=crate::db::query_scalar("SELECT ($1<>0 AND EXISTS(SELECT 1 FROM equipment_pending WHERE account_id=$2 AND slot_index=$3)) OR EXISTS(SELECT 1 FROM extension_state WHERE account_id=$4 AND kind='soul' AND idx=$5)").bind(action != "sell_equip").bind(account).bind(id).bind(account).bind(id).fetch_one(&mut *db).await?;
        if (row.get::<i32, _>("inventory_type") > 1 || in_use) && action != "set_lock_equip_item" {
            return Err(rule("Equipped"));
        }
        if action == "set_lock_equip_item" {
            let locked = req.number("Locked", 0)?;
            if ![0, 1].contains(&locked) {
                return Err(rule("Fail"));
            }
            crate::db::query("UPDATE equip_items SET locked=$1 WHERE account_id=$2 AND slot_index=$3")
                .bind(locked)
                .bind(account)
                .bind(id)
                .execute(&mut *db)
                .await?;
            continue;
        }
        let equipped:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND $2 IN (equip_item_slot_index_1,equip_item_slot_index_2,equip_item_slot_index_3,equip_item_slot_index_4,equip_item_slot_index_5,equip_item_slot_index_6,equip_item_slot_index_7,equip_item_slot_index_8,equip_item_slot_index_9,equip_item_slot_index_10,equip_item_slot_index_11))").bind(account).bind(id).fetch_one(&mut *db).await?;
        if equipped {
            return Err(rule("Equipped"));
        }
        if action == "sell_equip" {
            if row.get::<i32, _>("locked") != 0 {
                return Err(rule("LockedEquipItemExists"));
            }
            let item = data(state, row.get("item_index"))?;
            if item["NotForSale"] == true || n(item, "SellGold") <= 0 {
                return Err(rule("NotForSale"));
            }
            gold += n(item, "SellGold");
            sold.insert(id);
        } else {
            let destination = if action == "set_chest" { 1 } else { 0 };
            if row.get::<i32, _>("inventory_type") != destination {
                capacity(db, state, account, destination, 1).await?;
            }
            crate::db::query(
                "UPDATE equip_items SET inventory_type=$1 WHERE account_id=$2 AND slot_index=$3",
            )
            .bind(destination)
            .bind(account)
            .bind(id)
            .execute(&mut *db)
            .await?;
            changed.push(id);
        }
    }
    if !sold.is_empty() {
        // Every piece is validated first; presets and rows are then cleared
        // once for the whole sale instead of re-reading presets per piece.
        crate::api::heroes::presets::forget_equipments(db, account, &sold).await?;
        crate::db::query("DELETE FROM equip_items WHERE account_id=$1 AND slot_index IN (SELECT value FROM json_each($2))")
            .bind(account)
            .bind(json!(sold).to_string())
            .execute(&mut *db)
            .await?;
    }
    let mut out = success();
    if action == "sell_equip" {
        out["CurrencyResult"] = money(db, account, "Gold", gold).await?;
    } else {
        out[if action == "set_chest" {
            "EquippedSlotIndexInChest"
        } else {
            "UnequippedSlotIndexInChest"
        }] = json!(changed);
    }
    Ok(out)
}
async fn expand(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    chest: bool,
) -> Result<Value> {
    let column = if chest {
        "chest_extend"
    } else {
        "inventory_extend"
    };
    let count: i64 = crate::db::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {column} FROM inventory_settings WHERE account_id=$1"
    )))
    .bind(account)
    .fetch_one(&mut *db)
    .await?;
    let mut tiers: Vec<_> = state
        .tables
        .inventory
        .extensions
        .iter()
        .filter(|r| {
            n(r, "InventoryType") == if chest { 1 } else { 0 }
                && n(r, "EquipItemExtendCount") > count
        })
        .collect();
    tiers.sort_by_key(|r| n(r, "EquipItemExtendCount"));
    // The native request contains only the total price, not an expansion count.
    // Recover the unique quantity from the same successive table tiers the
    // client's GetTotalPrice uses. Never accept partial prices or skip a tier.
    let price = req.number("ReqGem", 0)?;
    if price <= 0 {
        return Err(rule("ReqGemError"));
    }
    let mut remaining = price;
    let mut new_count = count;
    for tier in tiers {
        let unit_price = n(tier, "EquipItemExtendPrice");
        if unit_price <= 0 {
            return Err(rule("ReqGemError"));
        }
        let available = n(tier, "EquipItemExtendCount") - new_count;
        if available <= 0 { continue; }
        let purchased = (remaining / unit_price).min(available);
        new_count += purchased;
        remaining -= purchased * unit_price;
        if remaining == 0 { break; }
        if purchased < available {
            return Err(rule("ReqGemError"));
        }
    }
    if remaining != 0 || new_count == count {
        return Err(rule("ReqGemError"));
    }
    let mut out = success();
    out["CurrencyResult"] = money(db, account, "Gem", -price).await?;
    crate::db::query(sqlx::AssertSqlSafe(format!(
        "UPDATE inventory_settings SET {column}=$1 WHERE account_id=$2"
    )))
    .bind(new_count)
    .bind(account)
    .execute(db)
    .await?;
    out[if chest {
        "NewChestExtend"
    } else {
        "NewInventoryExtend"
    }] = json!(new_count);
    Ok(out)
}

pub async fn get_inventory(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let account = Request::parse(&body)?.account(&state)?;
    let rows =
        crate::db::query("SELECT * FROM items WHERE account_id=$1 AND count>0 ORDER BY item_index")
            .bind(account)
            .fetch_all(&state.db)
            .await?;
    let items:Vec<_>=rows.iter().map(|r|json!({"ItemIndex":r.get::<i32,_>("item_index"),"Count":r.get::<i32,_>("count"),"Locked":r.get::<i32,_>("locked"),"CreatedTime":r.get::<Option<String>,_>("created_time"),"Uid":r.get::<i32,_>("item_index").to_string()})).collect();
    let equip: Vec<_> =
        crate::db::query("SELECT * FROM equip_items WHERE account_id=$1 ORDER BY slot_index")
            .bind(account)
            .fetch_all(&state.db)
            .await?
            .iter()
            .map(EquipItemInfo::from_row)
            .collect();
    Ok(Json(
        json!({"BaseResult":"Success","Result":"Success","Items":items,"EquipItems":equip}),
    ))
}

pub(crate) async fn activate_booster(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    index: i32,
    count: i32,
) -> Result<Value> {
    let data = state
        .tables
        .inventory
        .boosters
        .get(&index)
        .ok_or_else(|| rule("BoosterDataNotFound"))?;
    if !matches!(n(data, "Type"), 1 | 2 | 3) || data["IsOnetime"] == true {
        return Err(rule("ItemTypeMismatch"));
    }
    activate_booster_definition(db, state, account, count, data).await
}

async fn activate_booster_definition(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    count: i32,
    data: &Value,
) -> Result<Value> {
    let duration = n(data, "Duration")
        .checked_mul(count as i64)
        .ok_or_else(|| rule("Fail"))?;
    if duration <= 0 || duration > 31536000 {
        return Err(rule("Fail"));
    }
    let index = i32::try_from(n(data, "BoosterItemIndex"))
        .ok().filter(|id| *id > 0).ok_or_else(|| rule("BoosterDataNotFound"))?;
    normalize_booster_timers(db, state, account).await?;
    let now = state.server_time_str();
    let row=crate::db::query("INSERT INTO item_boosters(account_id,item_index,start_time,end_time) VALUES ($1,$2,$3,datetime($4,$5)) ON CONFLICT(account_id,item_index) DO UPDATE SET start_time=CASE WHEN item_boosters.end_time>excluded.start_time THEN item_boosters.start_time ELSE excluded.start_time END,end_time=datetime(MAX(item_boosters.end_time,excluded.start_time),$6) RETURNING start_time,end_time")
        .bind(account).bind(index).bind(&now).bind(&now).bind(format!("+{duration} seconds")).bind(format!("+{duration} seconds")).fetch_one(db).await?;
    Ok(
        json!({"ItemIndex":index,"StartTime":row.get::<String,_>("start_time"),"EndTime":row.get::<String,_>("end_time")}),
    )
}
pub(crate) async fn booster_login(state: &AppState, account: i64) -> Result<Vec<Value>> {
    let mut tx = crate::database::begin(&state.db).await?;
    // Serialize legacy timer repair against an item use or battle settlement.
    crate::postgres::lock_account(&mut *tx, account).await?;
    let result = booster_snapshot(&mut tx, state, account).await?;
    tx.commit().await?;
    Ok(result)
}

/// Legacy booster item indices whose timers belong to another booster.
fn booster_aliases(state: &AppState) -> Vec<i32> {
    state.tables.inventory.boosters.iter()
        .filter(|(&index, data)| {
            let group = n(data, "BoosterItemIndex");
            matches!(n(data, "Type"), 1 | 2 | 3) && group > 0 && group != i64::from(index)
        })
        .map(|(&index, _)| index).collect()
}

/// Unexpired booster timers (with `started_only`, also already started), as
/// `normalize_booster_timers` followed by a read would return them: one read
/// unless a legacy alias row is left to merge.
pub(crate) async fn active_boosters(
    db: &mut DbConn, state: &AppState, account: i64, started_only: bool,
) -> Result<Vec<i32>> {
    let aliases = booster_aliases(state);
    let mut normalized = false;
    loop {
        let rows: Vec<(i32, bool, bool)> = crate::db::query_as("SELECT item_index,end_time>datetime('now'),start_time<=datetime('now') FROM item_boosters WHERE account_id=$1")
            .bind(account).fetch_all(&mut *db).await?;
        if !normalized && rows.iter().any(|(index, ..)| aliases.contains(index)) {
            normalize_booster_timers(db, state, account).await?;
            normalized = true;
            continue;
        }
        return Ok(rows.into_iter().filter(|(_, unexpired, started)| *unexpired && (*started || !started_only))
            .map(|(index, ..)| index).collect());
    }
}

pub(crate) async fn normalize_booster_timers(
    db: &mut DbConn, state: &AppState, account: i64,
) -> Result<()> {
    let now = state.server_time_str();
    let aliases = booster_aliases(state);
    if aliases.is_empty() { return Ok(()); }
    // Almost every account has no legacy alias row left: find them in one read.
    let present: Vec<i32> = crate::db::query_scalar("SELECT item_index FROM item_boosters WHERE account_id=$1 AND item_index IN (SELECT value FROM json_each($2))")
        .bind(account).bind(serde_json::to_string(&aliases).map_err(|e| ServerError::Internal(e.to_string()))?)
        .fetch_all(&mut *db).await?;
    for (&index, data) in &state.tables.inventory.boosters {
        if !present.contains(&index) {
            continue;
        }
        let group = n(data, "BoosterItemIndex");
        // Older servers stored day/week consumable IDs separately, while the
        // client maps both onto one timer. Preserve every unexpired second once
        // and delete the alias in the same caller-owned transaction.
        crate::db::query("INSERT INTO item_boosters(account_id,item_index,start_time,end_time)
            SELECT account_id,$1,start_time,end_time FROM item_boosters
            WHERE account_id=$2 AND item_index=$3 AND end_time>$4
            ON CONFLICT(account_id,item_index) DO UPDATE SET
            start_time=CASE WHEN item_boosters.end_time>$5 THEN MIN(item_boosters.start_time,excluded.start_time) ELSE excluded.start_time END,
            end_time=datetime(MAX(item_boosters.end_time,$6), '+' || (CAST(strftime('%s',excluded.end_time) AS INTEGER)-CAST(strftime('%s',$7) AS INTEGER)) || ' seconds')")
            .bind(group).bind(account).bind(index).bind(&now)
            .bind(&now).bind(&now).bind(&now).execute(&mut *db).await?;
        crate::db::query("DELETE FROM item_boosters WHERE account_id=$1 AND item_index=$2")
            .bind(account).bind(index).execute(&mut *db).await?;
    }
    Ok(())
}

async fn booster_snapshot(db: &mut DbConn, state: &AppState, account: i64) -> Result<Vec<Value>> {
    normalize_booster_timers(db, state, account).await?;
    let rows =
        crate::db::query("SELECT * FROM item_boosters WHERE account_id=$1 AND end_time>datetime('now') ORDER BY item_index")
            .bind(account)
            .fetch_all(db)
            .await?;
    Ok(rows.iter().map(|r|json!({"ItemIndex":r.get::<i32,_>("item_index"),"StartTime":r.get::<String,_>("start_time"),"EndTime":r.get::<String,_>("end_time")})).collect())
}
fn option_pool(state: &AppState, eq: &Value) -> Vec<i32> {
    let mut pool = std::collections::BTreeSet::new();
    for id in eq["OptionIndex"].as_array().into_iter().flatten() {
        if let Some(id) = id.as_i64() {
            pool.insert(id as i32);
        }
    }
    for group in eq["OptionGroupIndex"].as_array().into_iter().flatten() {
        if let Some(ids) = state
            .tables
            .inventory
            .option_groups
            .get(&(group.as_i64().unwrap_or(0) as i32))
        {
            pool.extend(ids);
        }
    }
    pool.into_iter()
        .filter(|i| {
            state
                .tables
                .inventory
                .options
                .get(i)
                .is_some_and(|v| n(v, "Ratio") > 0)
        })
        .collect()
}
pub(crate) fn make_options(
    state: &AppState,
    index: i32,
    item: &mut EquipItemInfo,
    chosen: &[i32],
) -> Result<()> {
    use rand::RngExt;
    let eq = state
        .tables
        .inventory
        .equipment
        .get(&index)
        .ok_or_else(|| rule("EquipItemDataNotFound"))?;
    let count = n(eq, "OptionCount").clamp(0, 4) as usize;
    if chosen.len() > count {
        return Err(rule("NotCorrectOptionCount"));
    }
    let pool = option_pool(state, eq);
    let duplicates = eq["EnableDuplicationOption"] == true;
    let reserved: std::collections::BTreeSet<_> = chosen
        .iter()
        .filter(|i| **i > 0)
        .map(|i| {
            state
                .tables
                .inventory
                .options
                .get(i)
                .map(|v| n(v, "Type"))
                .ok_or_else(|| rule("NoAvailableOption"))
        })
        .collect::<Result<_>>()?;
    let mut values = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for slot in 0..count {
        let chosen = chosen.get(slot).copied().unwrap_or(0);
        let available: Vec<_> = pool
            .iter()
            .copied()
            .filter(|i| {
                duplicates
                    || (!seen.contains(&n(&state.tables.inventory.options[i], "Type"))
                        && (chosen != 0
                            || !reserved.contains(&n(&state.tables.inventory.options[i], "Type"))))
            })
            .collect();
        let id = if chosen != 0 {
            if !available.contains(&chosen) {
                return Err(rule("NoAvailableOption"));
            }
            chosen
        } else {
            let total: i64 = available
                .iter()
                .map(|i| n(&state.tables.inventory.options[i], "Ratio"))
                .sum();
            if total <= 0 {
                return Err(rule("NoAvailableOption"));
            }
            let mut roll = rand::rng().random_range(0..total);
            *available
                .iter()
                .find(|i| {
                    roll -= n(&state.tables.inventory.options[i], "Ratio");
                    roll < 0
                })
                .unwrap()
        };
        let option = &state.tables.inventory.options[&id];
        seen.insert(n(option, "Type"));
        let steps = n(option, "Steps").max(0) as i32;
        values.push((
            id,
            if chosen != 0 {
                steps
            } else {
                rand::rng().random_range(0..=steps)
            },
        ));
    }
    values.resize(4, (0, 0));
    (item.option_index_1, item.option_step_1) = values[0];
    (item.option_index_2, item.option_step_2) = values[1];
    (item.option_index_3, item.option_step_3) = values[2];
    (item.option_index_4, item.option_step_4) = values[3];
    item.rune_slot_count = rand::rng()
        .random_range(n(eq, "MinRuneCount")..=n(eq, "MaxRuneCount").max(n(eq, "MinRuneCount")))
        as i32;
    Ok(())
}
async fn save_options(db: &mut DbConn, account: i64, item: &EquipItemInfo) -> Result<()> {
    crate::db::query("UPDATE equip_items SET option_index_1=$1,option_step_1=$2,option_index_2=$3,option_step_2=$4,option_index_3=$5,option_step_3=$6,option_index_4=$7,option_step_4=$8,rune_slot_count=$9 WHERE account_id=$10 AND slot_index=$11")
        .bind(item.option_index_1).bind(item.option_step_1).bind(item.option_index_2).bind(item.option_step_2).bind(item.option_index_3).bind(item.option_step_3).bind(item.option_index_4).bind(item.option_step_4).bind(item.rune_slot_count).bind(account).bind(item.slot_index).execute(db).await?;
    Ok(())
}
async fn dismantle_runes(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
) -> Result<Value> {
    let batch = if matches!(req.text("ItemIndices"),""|"[]"|"null"){vec![]}else{pairs(req, "Counts")?};
    let mut consumed = vec![];
    let mut rewards = Rewards::default();
    if !matches!(req.text("EquipItemSlotIndices"),""|"[]"|"null") {
        crate::api::extensions::punishment::dismantle(db,state,account,req,&mut rewards).await?;
    }
    for (id, count) in batch {
        if count > 1000 {
            return Err(rule("InvalidItemCount"));
        }
        let metadata = data(state, id)?;
        if n(metadata, "Type") != 2 {
            return Err(rule("InvalidItemType"));
        }
        let locked: Option<i32> =
            crate::db::query_scalar("SELECT locked FROM items WHERE account_id=$1 AND item_index=$2")
                .bind(account)
                .bind(id)
                .fetch_optional(&mut *db)
                .await?;
        if locked == Some(1) {
            return Err(rule("LockedItemExists"));
        }
        let drops = state
            .tables
            .inventory
            .rune_breaks
            .get(&(n(metadata, "Grade") as i32))
            .ok_or_else(|| rule("NotBreakableItemExists"))?;
        consumed.push(consume(db, account, id, count).await?);
        for drop in drops {
            use rand::RngExt;
            let total: i64 = (0..count)
                .map(|_| rand::rng().random_range(n(drop, "Min")..=n(drop, "Max")))
                .sum();
            give(
                db,
                state,
                account,
                ItemGrant {
                    index: n(drop, "ItemIndex") as i32,
                    count: i32::try_from(total).map_err(|_| rule("InvalidItemCount"))?,
                    star: 0,
                    custom: 0,
                },
                &mut rewards,
            )
            .await?;
        }
    }
    Ok(
        json!({"BaseResult":"Success","Result":"Success","DecItemResults":consumed,"ItemResults":rewards.items,"RemoveEquipItemSlotIndices":req.ids("EquipItemSlotIndices")?}),
    )
}

// Only return result names present in the native endpoint enum.
pub(crate) fn native_result(action: &str, code: &str) -> String {
    let code = match (action, code) {
        ("set_chest", "Equipped") => "AlreadyOtherHeroEquipped",
        ("set_chest", "EquipItemFull") => "ChestFull",
        ("unset_chest", "EquipItemFull") => "InventoryFull",
        ("unset_chest", "EquipNotOwned") => "EquipItemNotFound",
        _ => code,
    };
    let allowed: &[&str] = match action {
        "break_rune" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "InvalidItemCount",
            "Equipped",
            "EquipNotOwned",
            "NotBreakableItemExists",
            "LockedItemExists",
            "LockedEquipItemExists",
            "ItemDataNotFound",
            "InvalidItemType",
        ],
        "use_equip_option_select_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "ItemDataNotFound",
            "ItemTypeMismatch",
            "WeaponUniqueSelectDataNotFound",
            "WeaponUniqueNotSelectable",
            "EquipItemDataNotFound",
            "EquipItemFull",
            "NoAvailableOption",
            "NotCorrectOptionCount",
            "ItemCountError",
        ],
        "use_booster_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "ItemDataNotFound",
            "ItemTypeMismatch",
            "SameBoosterApplied",
            "BoosterDataNotFound",
        ],
        "use_potion_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "ItemDataNotFound",
            "ItemTypeMismatch",
            "PotionDataNotFound",
            "CreatureDataNotFound",
            "InvalidAction",
            "InvalidItemCount",
            "InvalidHeroIndex",
            "InvalidHeroExp",
            "MaxHeroTranscendPoint",
            "InvalidHeroTranscendPoint",
            "HeroNotOwned",
            "MaxHeroLevel",
            "InvalidActionValue",
            "InvalidStaminaType",
            "ItemExpired",
            "InvalidChapterIndex",
            "PlayerDungeonNotFound",
            "NotFoundChapterData",
            "IsNotOpenDungeon",
            "NotAvailableRecharge",
            "NotHeroTanscended",
        ],
        "use_package_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "InvalidItemCount",
            "ItemDataNotFound",
            "ItemTypeMismatch",
            "PackageDataNotFound",
            "EquipItemFull",
        ],
        "use_package_select_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "InvalidItemCount",
            "ItemDataNotFound",
            "ItemTypeMismatch",
            "SelectItemDataNotFound",
            "ImpossibleSelectItem",
            "EquipItemFull",
        ],
        "use_weapon_unique_select_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "ItemDataNotFound",
            "WeaponUniqueSelectDataNotFound",
            "WeaponUniqueNotSelectable",
            "ItemTypeMismatch",
            "EquipItemDataNotFound",
            "EquipItemFull",
            "ItemCountError",
            "WeaponUniqueSelectDataValueError",
        ],
        "use_hero_select_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "ItemDataNotFound",
            "ItemTypeMismatch",
            "HeroSelectDataNotFound",
            "HeroNotSelectable",
            "HeroFragmentDataError",
            "HeroDataNotFound",
            "AwakeChallengeDataError",
            "AwakeItemDataError",
            "CreatureStarDataNotFound",
            "AllHeroNotOwned",
        ],
        "sell_item" => &[
            "Fail",
            "Success",
            "NoItemData",
            "NoSellCount",
            "NotOwned",
            "InvalidItemCount",
            "LockedItemExists",
            "NotForSale",
        ],
        "break_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "InvalidItemCount",
            "Equipped",
            "NotBreakableItemExists",
            "LockedItemExists",
            "ItemDataNotFound",
            "ItemBreakDataNotFound",
            "InvalidItemType",
        ],
        "set_lock_rune_item" => &[
            "Fail",
            "Success",
            "ItemNotOwned",
            "ItemDataNotFound",
            "InvalidItemType",
            "AlreadyLocked",
            "AlreadyUnLocked",
        ],
        "sell_equip" => &[
            "Fail",
            "Success",
            "EquipNotOwned",
            "EquipDataNotFound",
            "Equipped",
            "NotForSale",
            "LockedEquipItemExists",
        ],
        "set_lock_equip_item" => &[
            "Fail",
            "Success",
            "EquipNotOwned",
            "ItemDataNotFound",
            "EquipItemDataNotFound",
            "AlreadyLocked",
            "AlreadyUnLocked",
        ],
        "set_chest" => &[
            "Fail",
            "Success",
            "EquipNotOwned",
            "AlreadyOtherHeroEquipped",
            "ItemDataNotFound",
            "EquipItemDataNotFound",
            "LockedPartIndex",
            "EquipPartError",
            "UnequipOldFailed",
            "EquipSlotDataNotFound",
            "NotMatchSubType",
            "ChestFull",
        ],
        "unset_chest" => &[
            "Fail",
            "Success",
            "EquipItemNotFound",
            "RemoveFailed",
            "InventoryFull",
        ],
        "extend_equip" => &["Fail", "Success", "ReqGemError", "NotEnoughGem"],
        "extend_chest" => &["Fail", "Success", "ReqGemError", "NotEnoughGem", "MaxChest"],
        "craft_item" => &[
            "Fail",
            "Success",
            "WrongSlotIndex",
            "NotSelectableSlotIndex",
            "ItemNotOwned",
            "ItemDataNotFound",
            "InvalidItemCount",
            "CraftDataNotFound",
            "NotEnoughMaterial",
            "NotEnoughGold",
            "CraftDataNotOpened",
        ],
        "add_craft_slot" => &[
            "Fail",
            "Success",
            "WrongSlotIndex",
            "NotSelectableSlotIndex",
            "CraftSlotPriceDataNotFound",
            "NotEnoughGold",
        ],
        "take_craft_item" => &[
            "Fail",
            "Success",
            "WrongSlotIndex",
            "NotSelectableSlotIndex",
            "NotCraftSlotIndex",
            "ItemDataNotFound",
            "CraftDataNotFound",
            "NotYetCrafted",
        ],
        "cancel_craft_item" => &[
            "Fail",
            "Success",
            "WrongSlotIndex",
            "NotSelectableSlotIndex",
            "NotCraftSlotIndex",
            "AlreadyCompletedCraftItem",
            "ItemDataNotFound",
            "CraftDataNotFound",
            "NotEnoughMaterial",
            "NotEnoughGold",
        ],
        "instant_craft_item" => &[
            "Fail",
            "Success",
            "WrongSlotIndex",
            "NotSelectableSlotIndex",
            "NotCraftSlotIndex",
            "AlreadyCompletedCraftItem",
            "ItemDataNotFound",
            "CraftDataNotFound",
            "NotEnoughGem",
            "WrongRemainTime",
        ],
        _ => &["Fail"],
    };
    if allowed.contains(&code) {
        code.into()
    } else {
        "Fail".into()
    }
}
