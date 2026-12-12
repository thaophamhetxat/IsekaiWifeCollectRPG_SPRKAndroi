//! Table-priced shops with persistent stock and atomic purchase limits.
use crate::models::item::ItemGrant;
use crate::api::{
    heroes as hero,
    inventory::item::{self, n, rule},
    system::request::Request,
    tutorial::Rewards,
};
use crate::{
    error::{Result, ServerError},
    state::AppState,
};
use axum::{body::Bytes, extract::State, Json};
use chrono::{Datelike, TimeZone, Utc};
use serde_json::{json, Value};
use crate::database::DbConn;
use crate::db::RowExt;

macro_rules! endpoints {($($name:ident),*)=>{$(pub async fn $name(State(state):State<AppState>,body:Bytes)->Result<Json<Value>> {handle(state,body,stringify!($name)).await})*};}
endpoints!(
    get_shop_list,
    request_shop_list,
    get_all_shop_item_purchase_count,
    buy_shop_item
);
fn period(row: &Value, now: i64, revision: i64, rotating: bool, festival: Option<i64>) -> String {
    if rotating {
        return format!("stock:{revision}");
    }
    let d = Utc.timestamp_opt(now, 0).single().unwrap_or_else(Utc::now);
    if row["DailyReset"] == true {
        return d.format("day:%Y-%m-%d").to_string();
    }
    if row["WeeklyReset"] == true {
        let week = d.iso_week();
        return format!("week:{}:{}", week.year(), week.week());
    }
    if let Some(days) = row["MonthlyResetDate"].as_array().filter(|v| !v.is_empty()) {
        let today = d.date_naive();
        // The most recent configured reset date identifies the purchase period.
        for offset in 0..=62 {
            let date = today - chrono::Duration::days(offset);
            if days.iter().any(|v| v.as_u64() == Some(date.day() as u64)) {
                return date.format("month:%Y-%m-%d").to_string();
            }
        }
    }
    // Lifetime limits of a festival shop restart with each festival run.
    festival.map_or_else(|| "all".into(), |season| format!("festival:{season}"))
}
fn kind(cost: i64) -> Result<&'static str> {
    match cost {
        1 => Ok("Gold"),
        2 => Ok("Gem"),
        3 => Ok("PvpCoin"),
        4 => Ok("GuildPoint"),
        5 => Ok("RoyalPoint"),
        6 => Ok("Mileage"),
        7 => Ok("FriendshipPoint"),
        8 => Ok("RaidPoint"),
        9 => Ok("WorldBossPoint"), 10 => Ok("EventDungeonPoint"), 11 => Ok("EventDungeonPoint2"),
        12 => Ok("GloryPoint"), 13 => Ok("EventGiftPoint"), 14 => Ok("LuaPoint"), 15 => Ok("RankingPoint"),
        16 => Ok("EventDungeonPoint3"), 17 => Ok("GuildArenaPoint"), 18 => Ok("ShopEventPoint"),
        19 => Ok("LimitedShopEventPoint"), 20 => Ok("OrdealArenaPoint"), 21 => Ok("EventOrvelPoint"),
        22 => Ok("ChallengeRaidPoint"), 23 => Ok("CraftEventPoint"),
        _ => Err(rule("InvalidCost")),
    }
}
async fn handle(state: AppState, body: Bytes, action: &str) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let account = req.account(&state)?;
    let mut tx = crate::database::begin(&state.db).await?;
    item::init(&mut tx, &state, account).await?;
    match execute(&mut tx, &state, account, &req, action).await {
        Ok(v) => {
            tx.commit().await?;
            Ok(Json(v))
        }
        Err(ServerError::InvalidRequest(code)) => {
            tx.rollback().await?;
            Ok(Json(
                json!({"BaseResult":"Success","Result":state.tables.hero_shop.result(action,&code)}),
            ))
        }
        Err(e) => Err(e),
    }
}
async fn purchased(
    db: &mut DbConn,
    account: i64,
    shop: i32,
    index: i64,
    period: &str,
) -> Result<i64> {
    Ok(crate::db::query_scalar("SELECT purchased FROM shop_purchase_ledger WHERE account_id=$1 AND shop_index=$2 AND item_index=$3 AND period=$4").bind(account).bind(shop).bind(index).bind(period).fetch_optional(db).await?.unwrap_or(0))
}
fn purchasable(state: &AppState, shop: &Value, row: &Value) -> bool {
    let cost = if n(row, "BuyCostTypeForItem") > 0 {
        n(row, "BuyCostTypeForItem")
    } else {
        n(shop, "BuyCostType")
    };
    kind(cost).is_ok()
        && !crate::models::item::disabled_reward(n(row, "ItemIndex") as i32)
        && n(row, "ItemIndex") > 0
        && n(row, "Condition") == 0
        && state
            .tables
            .items
            .reward_item(n(row, "ItemIndex") as i32)
            .is_some_and(|r| matches!(r.kind.as_str(), "Item" | "Equip"))
}
async fn stock(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    shop: &Value,
    refresh: bool,
) -> Result<(Vec<Value>, Value)> {
    let shop_id = n(shop, "Index") as i32;
    let now = state.server_time();
    let old = crate::db::query("SELECT * FROM shop_stock WHERE account_id=$1 AND shop_index=$2")
        .bind(account)
        .bind(shop_id)
        .fetch_optional(&mut *db)
        .await?;
    let rotating = n(shop, "MaxStock") > 0;
    let expired = old.as_ref().is_some_and(|r| {
        r.get::<i64, _>("restock_time") > 0 && r.get::<i64, _>("restock_time") <= now
    });
    let mut expected: Vec<Value> = state.tables.hero_shop.shop_items.iter()
        .filter(|v| n(v,"ShopIndex")==shop_id as i64 && purchasable(state,shop,v)).cloned().collect();
    expected.sort_by_key(|r| n(r,"Index"));
    // Fixed stock follows the catalog; rotating slots and their revision must survive.
    let catalog_changed = !rotating && old.as_ref().is_some_and(|r|
        serde_json::from_str::<Vec<Value>>(&r.get::<String,_>("stock")).ok().as_ref()!=Some(&expected));
    let needs = old.is_none() || refresh || expired || catalog_changed;
    if needs {
        let rev = old
            .as_ref()
            .map(|r| r.get::<i64, _>("revision") + 1)
            .unwrap_or(1);
        let mut rows: Vec<Value> = state
            .tables
            .hero_shop
            .shop_items
            .iter()
            .filter(|v| n(v, "ShopIndex") == shop_id as i64 && purchasable(state, shop, v))
            .cloned()
            .collect();
        if rotating {
            if rows.is_empty() {
                rows = state
                    .tables
                    .hero_shop
                    .shop_items
                    .iter()
                    .filter(|v| n(v, "ShopIndex") == 0 && purchasable(state, shop, v))
                    .cloned()
                    .collect();
            }
            use rand::seq::SliceRandom;
            rows.shuffle(&mut rand::rng());
            rows.truncate(n(shop, "MaxStock") as usize);
            for (i, r) in rows.iter_mut().enumerate() {
                r["Index"] = json!(i + 1);
                r["PurchasableCount"] = json!(1);
            }
        }
        rows.sort_by_key(|r| n(r, "Index"));
        let next = if n(shop, "RestockSecond") > 0 {
            now + n(shop, "RestockSecond")
        } else {
            0
        };
        let count = if refresh {
            old.as_ref()
                .map(|r| r.get::<i64, _>("restock_count") + 1)
                .unwrap_or(1)
        } else {
            0
        };
        crate::db::query("INSERT INTO shop_stock(account_id,shop_index,revision,restock_time,restock_count,stock) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT(account_id,shop_index) DO UPDATE SET revision=excluded.revision,restock_time=excluded.restock_time,restock_count=excluded.restock_count,stock=excluded.stock").bind(account).bind(shop_id).bind(rev).bind(next).bind(count).bind(json!(rows).to_string()).execute(&mut *db).await?;
    }
    let row = crate::db::query("SELECT * FROM shop_stock WHERE account_id=$1 AND shop_index=$2")
        .bind(account)
        .bind(shop_id)
        .fetch_one(&mut *db)
        .await?;
    let mut rows: Vec<Value> = serde_json::from_str(row.get::<String, _>("stock").as_str())
        .map_err(|_| rule("NoShopItemInfo"))?;
    rows.retain(|r| !crate::models::item::disabled_reward(n(r, "ItemIndex") as i32));
    let time = row.get::<i64, _>("restock_time");
    let info = json!({"ShopIndex":shop_id,"ShopItemListIndex":row.get::<i64,_>("revision"),"RestockTime":if time>0 {Utc.timestamp_opt(time,0).single().map(|d|d.format("%Y-%m-%d %H:%M:%S").to_string())}else{None},"RestockCount":row.get::<i64,_>("restock_count"),"RestockCountResetTime":null});
    Ok((rows, info))
}
async fn execute(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    let id = item::item_index(req, "ShopIndex")?;
    let table = &state.tables.hero_shop;
    let shop = table.shops.get(&id).ok_or_else(|| rule("NoShopData"))?;
    // EventOnly shops open with their festival run (LiveRules.json Festivals).
    let festival = if n(shop, "EventOnly") != 0 {
        let calendar = crate::api::festivals::Calendar::load(db, state).await?;
        let season = calendar.shop(id as i64).ok_or_else(|| rule("ContentsDisabled"))?.season();
        crate::api::festivals::expire(db, state, account, &calendar).await?;
        Some(season)
    } else { None };
    let guild_level = if matches!(n(shop, "BuyCostType"), 4 | 17) {
        Some(crate::api::community::validate_shop(db, state, account, id as i64).await?)
    } else { None };
    let mut out = item::success();
    if action == "buy_shop_item" && n(shop, "MaxStock") > 0 {
        let expiry: Option<i64> = crate::db::query_scalar(
            "SELECT restock_time FROM shop_stock WHERE account_id=$1 AND shop_index=$2",
        )
        .bind(account)
        .bind(id)
        .fetch_optional(&mut *db)
        .await?;
        if expiry.is_none_or(|t| t > 0 && t <= state.server_time()) {
            return Err(rule("InvalidShopItemListIndex"));
        }
    }
    let refresh = action == "request_shop_list";
    if refresh {
        if n(shop, "MaxStock") == 0 || n(shop, "RestockSecond") <= 0 || n(shop, "RestockGem") <= 0 {
            return Err(rule("CannotRestock"));
        }
        out["CurrencyResult"] = hero::currency(db, account, "Gem", -n(shop, "RestockGem")).await?;
    }
    let (mut rows, restock) = stock(db, state, account, shop, refresh).await?;
    if let Some(level) = guild_level {
        if shop["UseGroupIndexForLevel"] == true { rows.retain(|r|n(r,"GroupIndex")==level); }
    }
    let rotating = n(shop, "MaxStock") > 0;
    let revision = n(&restock, "ShopItemListIndex");
    let now = state.server_time();
    if action == "buy_shop_item" {
        let index = req.number(if rotating { "ListNo" } else { "ShopItemIndex" }, 0)?;
        let row = rows
            .iter()
            .find(|v| n(v, "Index") == index)
            .ok_or_else(|| rule("ShopItemDataNotFound"))?;
        let count = item::positive(req, "ShopItemPurchaseCount")? as i64;
        if rotating && count != 1 {
            return Err(rule("InvalidValue"));
        }
        let period = period(row, now, revision, rotating, festival);
        let old = purchased(db, account, id, index, &period).await?;
        let max = n(row, "PurchasableCount");
        if max > 0 && old + count > max {
            return Err(rule("SoldOut"));
        }
        let item_id = n(row, "ItemIndex") as i32;
        let meta = table
            .items
            .get(&item_id)
            .ok_or_else(|| rule("ItemDataNotFound"))?;
        // Native rotating ShopListItemInfo has no per-item currency or price.
        // Cached stock can originate in another shop's catalog, but its source
        // overrides are not shown by the client and must not affect the charge.
        let cost_type = if !rotating && n(row, "BuyCostTypeForItem") > 0 {
            n(row, "BuyCostTypeForItem")
        } else {
            n(shop, "BuyCostType")
        };
        let kind = kind(cost_type)?;
        if kind == "GuildPoint" {
            crate::api::community::validate_shop(db,state,account,id as i64).await?;
        }
        let target_price = if rotating { 0 } else { n(row, "TargetPrice") };
        let mut price = if target_price > 0 {
            target_price
        } else {
            n(meta, &format!("Buy{kind}")) * n(row, "Count")
        };
        if target_price == 0
            && state
                .tables
                .items
                .reward_item(item_id)
                .is_some_and(|m| m.kind == "Equip")
        {
            if let Some(star) = table
                .equip_star_prices
                .iter()
                .find(|v| n(v, "Star") == n(row, "Star"))
            {
                price = price * n(star, "BuyPriceFactor") / 1000;
            }
        }
        if price <= 0 {
            return Err(rule("InvalidCost"));
        }
        if n(shop, "HeroIndex") > 0 {
            let owned = crate::db::query(
                "SELECT star,transcend FROM heroes WHERE account_id=$1 AND hero_index=$2",
            )
            .bind(account)
            .bind(n(shop, "HeroIndex"))
            .fetch_optional(&mut *db)
            .await?;
            if let Some(owned) = owned {
                if let Some(bonus) = table.hero_bonuses.iter().find(|v| {
                    n(v, "HeroIndex") == n(shop, "HeroIndex")
                        && n(v, "HeroStar") == owned.get::<i64, _>("star")
                        && n(v, "HeroTranscended") == owned.get::<i64, _>("transcend")
                }) {
                    let mut ratio = 1.0_f64;
                    for i in 1..=5 {
                        if n(bonus, &format!("BonusType{i}")) != 19 {
                            continue;
                        }
                        if let Some(values) = bonus[format!("BonusValue{i}")]
                            .as_array()
                            .filter(|v| v.len() == 2)
                        {
                            let number = |v: &Value| {
                                v.as_str().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0)
                            };
                            if number(&values[0]) == id as i64 {
                                ratio *= 1.0 - number(&values[1]).clamp(0, 100) as f64 / 100.0;
                            }
                        }
                    }
                    price = ((price as f64 * ratio * 100.0).round() / 100.0).ceil() as i64;
                }
            }
        }
        let cost = price
            .checked_mul(count)
            .ok_or_else(|| rule("InvalidCost"))?;
        let currency = hero::currency(db, account, kind, -cost).await?;
        if kind == "FriendshipPoint" {
            out["FriendshipPointResult"] = currency;
        } else if kind == "GuildPoint" {
            out["GuildPointResult"] = crate::api::community::guild_point_result(db, account, currency).await?;
        } else if kind == "RoyalPoint" {
            out["RoyalPointResult"] = currency;
        } else {
            out["CurrencyResults"] = json!([currency]);
        }
        let amount = n(row, "Count")
            .checked_mul(count)
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| rule("InvalidValue"))?;
        let mut rewards = Rewards::default();
        item::give(
            db,
            state,
            account,
            ItemGrant {
                index: item_id,
                count: amount,
                star: n(row, "Star") as i32,
                custom: 0,
            },
            &mut rewards,
        )
        .await?;
        if rewards.items.len() > 1 || !rewards.heroes.is_empty() {
            return Err(rule("InvalidItemType"));
        }
        out["ItemResult"] = json!(rewards.items.first());
        out["EquipItems"] = json!(rewards.equipment);
        crate::db::query("INSERT INTO shop_purchase_ledger(account_id,shop_index,item_index,period,purchased,purchased_time) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT(account_id,shop_index,item_index,period) DO UPDATE SET purchased=excluded.purchased,purchased_time=excluded.purchased_time").bind(account).bind(id).bind(index).bind(period).bind(old+count).bind(now).execute(&mut *db).await?;
        out["ShopItem"] = json!({"ShopIndex":id,"ListNo":index,"Sold":if max>0&&old+count>=max {1}else{0},"Purchased":old+count,"PurchasedTime":now});
    } else {
        // One indexed read for the catalog, rather than a query per product.
        // Keep period in the key: daily, weekly and lifetime products may share
        // the same shop, and expired periods must read as zero.
        let purchases: std::collections::HashMap<(i64, String), i64> =
            crate::db::query_as::<(i64, String, i64)>("SELECT item_index,period,purchased FROM shop_purchase_ledger WHERE account_id=$1 AND shop_index=$2")
                .bind(account).bind(id).fetch_all(&mut *db).await?
                .into_iter().map(|(index, period, count)| ((index, period), count)).collect();
        let mut result = vec![];
        for row in rows {
            let period = period(&row, now, revision, rotating, festival);
            let count = purchases.get(&(n(&row, "Index"), period)).copied().unwrap_or(0);
            let max = n(&row, "PurchasableCount");
            let sold=if max>0&&count>=max {1}else{0};
            result.push(if action=="get_all_shop_item_purchase_count" {
                // Native ShopItemInfo needs counters only. Catalog metadata is
                // already local or comes from GetShopList's ShopListItemInfo.
                json!({"ShopIndex":id,"ListNo":n(&row,"Index"),"Sold":sold,"Purchased":count,"PurchasedTime":0})
            } else {
                json!({"ShopIndex":id,"ListNo":n(&row,"Index"),"ItemCode":row["ItemCode"],"Count":row["Count"],"Star":row["Star"],"Sold":sold,"PurchasableCount":max,"Purchased":count,"PurchasedTime":0})
            });
        }
        out["ShopItems"] = json!(result);
        if action!="get_all_shop_item_purchase_count" {out["RestockTimeInfo"] = restock;}
    }
    Ok(out)
}

// Platform payment checks remain unavailable.
pub async fn unavailable_product(
    State(state): State<AppState>,
    body: Bytes,
) -> Result<Json<Value>> {
    Request::parse(&body)?.account(&state)?;
    Ok(Json(json!({"BaseResult":"Success","Result":"Fail"})))
}

/// Gold shops the SPRK assistant may buy from: the merchant, skill books,
/// soul stones and runes (not the Goblin's equipment).
pub(crate) const ASSISTANT_GOLD_SHOPS: [i32; 4] = [1, 7, 8, 9];

/// SPRK assistant: buy the unsold items (never equipment) of the safe gold
/// shops through the native purchase, cheapest first, while the day's spend
/// stays within `budget` and at least `reserve` gold is left.
/// Returns (gold spent, purchases as {ShopIndex, ItemIndex, Count, Price}).
pub(crate) async fn assistant_gold_shop(db: &mut DbConn, state: &AppState, account: i64, budget: i64, reserve: i64) -> Result<(i64, Vec<Value>)> {
    item::init(db, state, account).await?;
    let (mut spent, mut bought) = (0, vec![]);
    for shop in ASSISTANT_GOLD_SHOPS {
        let Some(info) = state.tables.hero_shop.shops.get(&shop) else { continue };
        if n(info, "BuyCostType") != 1 || n(info, "EventOnly") != 0 {
            continue;
        }
        let list = Request(std::collections::HashMap::from([("ShopIndex".to_owned(), shop.to_string())]));
        let listed = execute(db, state, account, &list, "get_shop_list").await?;
        let mut offers = vec![];
        for row in listed["ShopItems"].as_array().into_iter().flatten() {
            if n(row, "Sold") != 0 {
                continue;
            }
            let item_id = n(row, "ItemIndex").max(0) as i32;
            let item_id = if item_id > 0 { item_id } else {
                state.tables.hero_shop.items.iter().find(|(_, v)| v["Code"] == row["ItemCode"]).map(|(k, _)| *k).unwrap_or(0)
            };
            if !state.tables.items.reward_item(item_id).is_some_and(|m| m.kind == "Item") {
                continue;
            }
            let Some(meta) = state.tables.hero_shop.items.get(&item_id) else { continue };
            let price = n(meta, "BuyGold") * n(row, "Count").max(1);
            if price > 0 {
                offers.push((price, n(row, "ListNo"), item_id, n(row, "Count")));
            }
        }
        offers.sort();
        for (price, list_no, item_id, count) in offers {
            let gold: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(account).fetch_one(&mut *db).await?;
            if spent + price > budget || gold - price < reserve {
                continue;
            }
            let buy = Request(std::collections::HashMap::from([
                ("ShopIndex".to_owned(), shop.to_string()),
                ("ListNo".to_owned(), list_no.to_string()),
                ("ShopItemPurchaseCount".to_owned(), "1".to_owned()),
            ]));
            crate::db::query("SAVEPOINT sprk_assistant_shop").execute(&mut *db).await?;
            match execute(db, state, account, &buy, "buy_shop_item").await {
                Ok(_) => {
                    crate::db::query("RELEASE SAVEPOINT sprk_assistant_shop").execute(&mut *db).await?;
                    let after: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(account).fetch_one(&mut *db).await?;
                    spent += gold - after;
                    bought.push(json!({"ShopIndex": shop, "ItemIndex": item_id, "Count": count, "Price": gold - after}));
                }
                Err(ServerError::InvalidRequest(_)) => {
                    crate::db::query("ROLLBACK TO SAVEPOINT sprk_assistant_shop").execute(&mut *db).await?;
                    crate::db::query("RELEASE SAVEPOINT sprk_assistant_shop").execute(&mut *db).await?;
                }
                Err(e) => return Err(e),
            }
        }
    }
    Ok((spent, bought))
}
