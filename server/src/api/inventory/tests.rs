#[path = "forge_shop_tests.rs"]
mod forge_shop;

#[path = "retired_rewards_tests.rs"]
mod retired_rewards;

#[path = "package_batch_tests.rs"]
mod package_batch;

use crate::api::{
    account::user,
    inventory::{craft, item},
};
use crate::models::item::ItemGrant;
use crate::state::AppState;
use axum::{body::Bytes, extract::State};
use serde_json::{json, Value};
use std::sync::Arc;

#[tokio::test]
async fn inventory_selection_tickets_accept_one_hundred_thousand_per_use() {
    let (state, u) = setup().await;
    let (ticket, target) = state
        .tables
        .inventory
        .selectors
        .iter()
        .filter(|(&id, _)| !crate::models::item::disabled_reward(id))
        .flat_map(|(&id, selector)| {
            selector["ItemIndices"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |target| (id, target.as_i64().unwrap() as i32))
        })
        .filter(|&(ticket, target)| {
            ticket != target
                && !crate::models::item::disabled_reward(target)
                && state
                    .tables
                    .items
                    .reward_item(target)
                    .is_some_and(|m| m.kind == "Item")
                && item::data(&state, target).is_ok_and(|row| {
                    let cap = item::n(row, "ItemMaxCap");
                    cap == 0 || cap >= 100_000
                })
        })
        .min()
        .unwrap();
    for batch in [1001, 100_000] {
        put(&state, &u, ticket, batch).await;
        put(&state, &u, target, 0).await;
        let response = item::use_package_select_item(
            State(state.clone()),
            form(
                &u,
                &format!("ItemIndex={ticket}&ItemCount={batch}&SelectItemIndex={target}"),
            ),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(response["Result"], "Success", "{response}");
        assert_eq!(response["RewardItemResult"]["AddCount"], batch);
        assert_eq!(count(&state, &u, ticket).await, 0);
        assert_eq!(count(&state, &u, target).await, batch);
    }
    put(&state, &u, ticket, 100_001).await;
    for batch in [-1, 0, 100_001, i64::MAX] {
        let response = item::use_package_select_item(
            State(state.clone()),
            form(
                &u,
                &format!("ItemIndex={ticket}&ItemCount={batch}&SelectItemIndex={target}"),
            ),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(response["Result"], "InvalidItemCount");
        assert_eq!(count(&state, &u, ticket).await, 100_001);
        assert_eq!(count(&state, &u, target).await, 100_000);
    }
    put(&state, &u, ticket, 99_999).await;
    let response = item::use_package_select_item(
        State(state.clone()),
        form(
            &u,
            &format!("ItemIndex={ticket}&ItemCount=100000&SelectItemIndex={target}"),
        ),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(response["Result"], "ItemNotOwned");
    assert_eq!(count(&state, &u, ticket).await, 99_999);
    assert_eq!(count(&state, &u, target).await, 100_000);
}

#[tokio::test]
async fn inventory_packages_raise_legacy_bulk_cap_and_preserve_special_limits() {
    let (mut state, u) = setup().await;
    let package = state
        .tables
        .inventory
        .packages
        .iter()
        .filter(|(&id, _)| !crate::models::item::disabled_reward(id))
        .filter(|(_, p)| {
            state
                .tables
                .get_reward(item::n(p, "RewardIndex1") as i32)
                .is_some_and(|r| {
                    r.gold_rate == 1000 && r.gold_min > 0 && r.sub_data_list.is_empty()
                })
        })
        .map(|(&id, _)| id)
        .min()
        .unwrap();
    let tables = Arc::make_mut(&mut state.tables);
    Arc::make_mut(&mut tables.inventory)
        .packages
        .get_mut(&package)
        .unwrap()["MaxOpenCount"] = json!(50);
    put(&state, &u, package, 1001).await;
    let rejected = item::use_package_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={package}&ItemCount=1001")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(rejected["Result"], "InvalidItemCount");
    assert_eq!(count(&state, &u, package).await, 1001);
    let opened = item::use_package_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={package}&ItemCount=1000")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(opened["Result"], "Success", "{opened}");
    assert_eq!(opened["RewardResults"].as_array().unwrap().len(), 1000);
    assert_eq!(count(&state, &u, package).await, 1);

    let tables = Arc::make_mut(&mut state.tables);
    Arc::make_mut(&mut tables.inventory)
        .packages
        .get_mut(&package)
        .unwrap()["MaxOpenCount"] = json!(1);
    put(&state, &u, package, 2).await;
    let rejected = item::use_package_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={package}&ItemCount=2")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(rejected["Result"], "InvalidItemCount");
    assert_eq!(count(&state, &u, package).await, 2);
}

#[tokio::test]
async fn legacy_legendary_rune_tickets_include_all_2022_runes() {
    let (state, u) = setup().await;
    let targets = [100115, 100136, 100137, 100138];
    assert_eq!(state.tables.inventory.selectors[&94609]["ItemIndices"],
        state.tables.inventory.selectors[&94650]["ItemIndices"]);
    put(&state, &u, 94609, 4).await;
    for target in targets {
        let response = item::use_package_select_item(State(state.clone()),
            form(&u, &format!("ItemIndex=94609&ItemCount=1&SelectItemIndex={target}")))
            .await.unwrap().0;
        assert_eq!(response["Result"], "Success");
        assert_eq!(count(&state, &u, target).await, 1);
    }
    assert_eq!(count(&state, &u, 94609).await, 0);
    let group = state.tables.item_groups.get("PACKAGE_RUNE_5_GROUP").unwrap();
    let positive: Vec<_> = group.sub_data_list.iter().filter(|r| r.rate > 0).collect();
    assert_eq!(positive.len(), 24);
    assert_eq!(positive.iter().map(|r| r.rate).sum::<i32>(), 2400);
    for code in ["RUNE_SWIFTNESS_5", "RUNE_LIFE_5", "RUNE_TENACITY_5", "RUNE_VITALITY_5"] {
        assert!(positive.iter().any(|r| r.item_code == code && r.rate == 100));
    }
    put(&state, &u, 91029, 1).await;
    let response = item::use_package_item(State(state.clone()),
        form(&u, "ItemIndex=91029&ItemCount=1")).await.unwrap().0;
    assert_eq!(response["Result"], "Success");
    assert_eq!(count(&state, &u, 91029).await, 0);
}

#[tokio::test]
async fn point_currencies_accept_balances_above_old_caps_up_to_i64_max() {
    let (s, u) = setup().await;
    let a = u.user_info.account_id;
    let mut db = s.db.acquire().await.unwrap();
    crate::db::query("UPDATE user_info SET pvp_coin=0, raid_point=0 WHERE account_id=$1")
        .bind(a).execute(&mut *db).await.unwrap();
    for (kind, old_cap) in [
        ("PvpCoin", 700_000), ("GloryPoint", 300_000), ("RankingPoint", 20_000),
        ("OrdealArenaPoint", 70_000), ("RaidPoint", 300_000_000),
        ("WorldBossPoint", 700_000), ("GuildPoint", 4_000_000), ("GuildArenaPoint", 100_000),
    ] {
        let first = crate::api::heroes::currency(&mut db, a, kind, old_cap + 1).await.unwrap();
        assert_eq!(first["NewValue"], old_cap + 1, "{kind}");
        let capped = crate::api::heroes::currency(&mut db, a, kind, i64::MAX - old_cap - 1).await.unwrap();
        assert_eq!(capped["NewValue"], i64::MAX, "{kind}");
        assert!(crate::api::heroes::currency(&mut db, a, kind, 1).await.is_err(), "{kind}");
        let spent = crate::api::heroes::currency(&mut db, a, kind, -1).await.unwrap();
        assert_eq!(spent["NewValue"], i64::MAX - 1, "{kind}");
    }
}

#[tokio::test]
async fn currency64_rubies_preserve_exact_totals_login_and_paid_spending() {
    let (s,u)=setup().await;let a=u.user_info.account_id;
    let large=9_007_199_254_740_993i64; // Deliberately above JavaScript's exact integer range.
    crate::db::query("UPDATE user_info SET gem=$1,pay_gem=3000000000,stamina=4000000000 WHERE account_id=$2")
        .bind(large).bind(a).execute(&s.db).await.unwrap();
    {
        let mut tx=s.db.begin().await.unwrap();
        let out=item::money(&mut tx,a,"Gem",5_000_000_000).await.unwrap();
        assert_eq!(out["NewValue"],large+8_000_000_000);
        let out=item::money(&mut tx,a,"Gem",-(large+6_000_000_000)).await.unwrap();
        assert_eq!(out["Value1"],0);assert_eq!(out["Value2"],2_000_000_000);
        assert!(item::money(&mut tx,a,"Gem",i64::MIN).await.is_err());
        tx.commit().await.unwrap();
    }
    let user=login(&s).await;
    assert_eq!(user.user_info.gem,0);assert_eq!(user.user_info.pay_gem,2_000_000_000);
    assert_eq!(user.user_info.stamina,4_000_000_000);
    crate::db::query("UPDATE user_info SET gem=$1,pay_gem=2 WHERE account_id=$2")
        .bind(i64::MAX-2).bind(a).execute(&s.db).await.unwrap();
    let mut tx=s.db.begin().await.unwrap();
    assert!(item::money(&mut tx,a,"Gem",1).await.is_err());
    assert!(item::money(&mut tx,a,"PayGem",1).await.is_err());
    assert_eq!(item::money(&mut tx,a,"Gem",0).await.unwrap()["NewValue"],i64::MAX);
    // Even direct SQL must never store overflowing currency. A failed statement
    // aborts a PostgreSQL transaction, so each runs in its own savepoint.
    for sql in ["UPDATE user_info SET gold=9223372036854775807+1 WHERE account_id=$1", "UPDATE user_info SET gem=9223372036854775807 WHERE account_id=$1"] {
        use sqlx::Acquire;
        let mut savepoint=tx.begin().await.unwrap();
        assert!(crate::db::query(sql).bind(a).execute(&mut *savepoint).await.is_err(),"{sql}");
        savepoint.rollback().await.unwrap();
    }
    assert_eq!(item::money(&mut tx,a,"Gem",0).await.unwrap()["NewValue"],i64::MAX);
    tx.rollback().await.unwrap();
    let json=serde_json::to_value(login(&s).await).unwrap();
    assert_eq!(json["UserInfo"]["Gem"],i64::MAX-2);
}

#[tokio::test]
async fn initialized_inventory_reads_without_row_changes_and_repairs_rolled_back_slots() {
    let (s,u)=setup().await;let a=u.user_info.account_id;
    let before:i64=crate::database::row_changes(&s.db).await;
    let mut db=s.db.acquire().await.unwrap();
    item::init(&mut db,&s,a).await.unwrap();
    drop(db);
    assert_eq!(crate::database::row_changes(&s.db).await,before);
    let mut db=s.db.acquire().await.unwrap();
    crate::db::query("DELETE FROM craft_slots WHERE account_id=$1 AND slot_index=1").bind(a).execute(&mut *db).await.unwrap();
    use sqlx::Connection;
    let mut tx=db.begin().await.unwrap();item::init(&mut tx,&s,a).await.unwrap();tx.rollback().await.unwrap();
    assert!(!crate::db::query_scalar::<bool>("SELECT EXISTS(SELECT 1 FROM craft_slots WHERE account_id=$1 AND slot_index=1)").bind(a).fetch_one(&mut *db).await.unwrap());
    item::init(&mut db,&s,a).await.unwrap();
    assert!(crate::db::query_scalar::<bool>("SELECT EXISTS(SELECT 1 FROM craft_slots WHERE account_id=$1 AND slot_index=1)").bind(a).fetch_one(&mut *db).await.unwrap());
}

#[tokio::test]
async fn unequip_all_preserves_native_repeated_slots_and_clears_every_gear_position() {
    let (s, u) = setup().await;
    let a = u.user_info.account_id;
    let mut slots = Vec::new();
    for _ in 1..=10 {
        slots.push(crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES($1,1001) RETURNING slot_index")
            .bind(a).fetch_one(&s.db).await.unwrap());
    }
    for encoding in ["native", "array", "json"] {
        for (part, slot) in slots.iter().enumerate() {
            crate::db::query(sqlx::AssertSqlSafe(format!("UPDATE heroes SET equip_item_slot_index_{}=$1 WHERE account_id=$2 AND hero_index=1", part+1)))
                .bind(slot).bind(a).execute(&s.db).await.unwrap();
        }
        let body = match encoding {
            "native" => form(&u, &slots.iter().map(|slot| format!("EquipItemSlotIndex={slot}")).collect::<Vec<_>>().join("&")),
            "array" => form(&u, &format!("EquipItemSlotIndex={}", json!(slots))),
            _ => Bytes::from(json!({"SessionKey":u.user_info.session_key,"EquipItemSlotIndex":slots}).to_string()),
        };
        let response = super::equip::unset_equip(State(s.clone()), body).await.unwrap().0;
        assert_eq!(response.result, "Success");
        assert_eq!(response.unequipped_slot_index.iter().map(|v| *v as i64).collect::<Vec<_>>(), slots);
        let hero = crate::api::heroes::info(&mut s.db.acquire().await.unwrap(), a, 1).await.unwrap();
        for part in 1..=10 { assert_eq!(hero[format!("EquipItemSlotIndex{part}")], 0); }
        assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM equip_items WHERE account_id=$1")
            .bind(a).fetch_one(&s.db).await.unwrap(), 10);
    }
    // Invalid trailing values must not unequip the valid leading slot.
    crate::db::query("UPDATE heroes SET equip_item_slot_index_1=$1 WHERE account_id=$2 AND hero_index=1")
        .bind(slots[0]).bind(a).execute(&s.db).await.unwrap();
    for trailing in ["bad", "0", "-1", "2147483648"] {
        let body = form(&u, &format!("EquipItemSlotIndex={}&EquipItemSlotIndex={trailing}", slots[0]));
        assert!(super::equip::unset_equip(State(s.clone()), body).await.is_err());
    }
    assert_eq!(crate::db::query_scalar::<i64>("SELECT equip_item_slot_index_1 FROM heroes WHERE account_id=$1 AND hero_index=1")
        .bind(a).fetch_one(&s.db).await.unwrap(), slots[0]);
    // Single-item clicks still use the same endpoint successfully.
    let response = super::equip::unset_equip(State(s.clone()), form(&u, &format!("EquipItemSlotIndex={}", slots[0]))).await.unwrap().0;
    assert_eq!(response.unequipped_slot_index, vec![slots[0] as i32]);
}

#[tokio::test]
async fn archived_arena_shops_restore_catalog_prices_and_purchase_receipts() {
    use crate::api::inventory::shop;
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    for kind in ["GloryPoint","RankingPoint","OrdealArenaPoint"] {
        crate::db::query("INSERT INTO battle_currencies(account,kind,value) VALUES($1,$2,1000000)")
            .bind(a).bind(kind).execute(&s.db).await.unwrap();
    }
    // Existing empty/retired stock must refresh without deleting purchase receipts.
    for id in [15,35] {
        crate::db::query("INSERT INTO shop_stock(account_id,shop_index,revision,restock_time,restock_count,stock) VALUES ($1,$2,1,0,0,'[]')")
            .bind(a).bind(id).execute(&s.db).await.unwrap();
        let out=shop::get_shop_list(State(s.clone()),form(&u,&format!("ShopIndex={id}"))).await.unwrap().0;
        assert_eq!(out["Result"],"Success","{out}");
        assert_eq!(out["ShopItems"].as_array().unwrap().len(),if id==15 {38}else{6});
        let rows:Vec<_>=s.tables.hero_shop.shop_items.iter().filter(|r|r["ShopIndex"]==id).collect();
        for row in rows {
            let index=item::n(row,"Index");
            let currency=match item::n(row,"BuyCostTypeForItem") {12=>"GloryPoint",15=>"RankingPoint",20=>"OrdealArenaPoint",_=>panic!("Wrong archive currency")};
            let price=if item::n(row,"TargetPrice")>0 {item::n(row,"TargetPrice")}else{
                item::n(&s.tables.hero_shop.items[&(item::n(row,"ItemIndex") as i32)],&format!("Buy{currency}"))*item::n(row,"Count")
            };
            let args=format!("ShopIndex={id}&ShopItemIndex={index}&ShopItemPurchaseCount=1");
            let bought=shop::buy_shop_item(State(s.clone()),form(&u,&args)).await.unwrap().0;
            assert_eq!(bought["Result"],"Success","row={row}, result={bought}");
            assert_eq!(bought["CurrencyResults"][0]["CurrencyType"],currency);
            assert_eq!(bought["CurrencyResults"][0]["AddValue"],-price);
            assert_eq!(bought["ItemResult"]["ItemIndex"],row["ItemIndex"]);
            assert_eq!(bought["ItemResult"]["AddCount"],row["Count"]);
        }
        crate::db::query("UPDATE shop_stock SET stock='[]' WHERE account_id=$1 AND shop_index=$2").bind(a).bind(id).execute(&s.db).await.unwrap();
        let out=shop::get_shop_list(State(s.clone()),form(&u,&format!("ShopIndex={id}"))).await.unwrap().0;
        assert!(out["ShopItems"].as_array().unwrap().iter().all(|r|r["Purchased"]==1),"{out}");
        let counters=shop::get_all_shop_item_purchase_count(State(s.clone()),form(&u,&format!("ShopIndex={id}"))).await.unwrap().0;
        let counts=counters["ShopItems"].as_array().unwrap();
        assert_eq!(counts.len(),out["ShopItems"].as_array().unwrap().len());
        assert!(counts.iter().all(|r|r["Purchased"]==1 && r.as_object().unwrap().len()==5));
        assert!(counters.get("RestockTimeInfo").is_none());
        assert!(serde_json::to_vec(&counters).unwrap().len()<serde_json::to_vec(&out).unwrap().len());
        println!("Shop {id} bytes: catalog={}, counters={}",serde_json::to_vec(&out).unwrap().len(),serde_json::to_vec(&counters).unwrap().len());
    }
    let out=shop::buy_shop_item(State(s.clone()),form(&u,"ShopIndex=35&ShopItemIndex=7&ShopItemPurchaseCount=1")).await.unwrap().0;
    assert_ne!(out["Result"],"Success");
    let args="ShopIndex=35&ShopItemIndex=2&ShopItemPurchaseCount=9";
    assert_eq!(shop::buy_shop_item(State(s.clone()),form(&u,args)).await.unwrap().0["Result"],"Success");
    let before: i64=crate::db::query_scalar("SELECT value FROM battle_currencies WHERE account=$1 AND kind='OrdealArenaPoint'").bind(a).fetch_one(&s.db).await.unwrap();
    let out=shop::buy_shop_item(State(s.clone()),form(&u,"ShopIndex=35&ShopItemIndex=2&ShopItemPurchaseCount=1")).await.unwrap().0;
    assert_ne!(out["Result"],"Success");
    assert_eq!(crate::db::query_scalar::<i64>("SELECT value FROM battle_currencies WHERE account=$1 AND kind='OrdealArenaPoint'").bind(a).fetch_one(&s.db).await.unwrap(),before);
}

async fn setup() -> (AppState, user::LoginResponse) {
    let pool = crate::database::test_pool().await;
    let state = AppState::new(pool, crate::tables::test_tables_without_event_bonuses());
    let user = login(&state).await;
    crate::db::query("UPDATE user_info SET gold=100000000,gem=100000").execute(&state.db).await.unwrap();
    (state, user)
}
async fn login(state: &AppState) -> user::LoginResponse {
    user::test_login(
        State(state.clone()),
        Bytes::from_static(b"LoginId=inventory-test"),
    )
    .await
    .unwrap()
    .0
}

#[tokio::test]
async fn gold_64_bit_payments_and_grants_preserve_large_balances_and_integer_storage() {
    let (s,u)=setup().await;let a=u.user_info.account_id;
    for initial in [2_147_483_648_i64,7_782_963_002,10_000_000_000] {
        crate::db::query("UPDATE user_info SET gold=$1 WHERE account_id=$2").bind(initial).bind(a).execute(&s.db).await.unwrap();
        let mut c=s.db.acquire().await.unwrap();
        let paid=item::money(&mut c,a,"Gold",-100_000).await.unwrap();
        assert_eq!(paid["NewValue"],initial-100_000);assert_eq!(paid["AddValue"],-100_000);
        let earned=item::money(&mut c,a,"Gold",200_000).await.unwrap();
        assert_eq!(earned["NewValue"],initial+100_000);
        assert_eq!(crate::db::query_scalar::<String>("SELECT typeof(gold) FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *c).await.unwrap(),"integer");
        drop(c);assert_eq!(login(&s).await.user_info.gold,initial+100_000);
    }
}

#[tokio::test]
async fn gold_64_bit_bounds_reject_overflow_and_insufficient_funds_without_mutation() {
    let (s,u)=setup().await;let a=u.user_info.account_id;
    let mut c=s.db.acquire().await.unwrap();
    for (balance,amount) in [(i64::MAX,1),(i64::MAX-10,11),(0,-1),(100,-101),(i64::MAX,i64::MIN)] {
        crate::db::query("UPDATE user_info SET gold=$1 WHERE account_id=$2").bind(balance).bind(a).execute(&mut *c).await.unwrap();
        assert!(item::money(&mut c,a,"Gold",amount).await.is_err());
        let saved:(i64,String)=crate::db::query_as("SELECT gold,typeof(gold) FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *c).await.unwrap();
        assert_eq!(saved,(balance,"integer".into()));
    }
    assert_eq!(item::money(&mut c,a,"Gold",-1).await.unwrap()["NewValue"],i64::MAX-1);
    assert_eq!(item::money(&mut c,a,"Gold",1).await.unwrap()["NewValue"],i64::MAX);
}

#[tokio::test]
async fn gold_64_bit_spending_preserves_reserved_entry_costs() {
    let (s,u)=setup().await;let a=u.user_info.account_id;
    let mut c=s.db.acquire().await.unwrap();let balance=7_782_963_002_i64;
    crate::db::query("UPDATE user_info SET gold=$1 WHERE account_id=$2").bind(balance).bind(a).execute(&mut *c).await.unwrap();
    crate::db::query("INSERT INTO battle_entry_holds VALUES($1,'gold-test','Currency',3,$2,$3)").bind(a).bind(balance-100).bind(crate::clock::now().timestamp()+1000).execute(&mut *c).await.unwrap();
    assert!(item::money(&mut c,a,"Gold",-101).await.is_err());
    assert_eq!(item::money(&mut c,a,"Gold",-100).await.unwrap()["NewValue"],balance-100);
    assert!(item::money(&mut c,a,"Gold",-1).await.is_err());
}
fn form(u: &user::LoginResponse, fields: &str) -> Bytes {
    Bytes::from(format!("SessionKey={}&{fields}", u.user_info.session_key))
}

async fn hero_level_request(state: &AppState, u: &user::LoginResponse, path: &str, fields: &str) -> Value {
    use axum::{Router, routing::post, middleware, http::Request, body::{Body,to_bytes}};
    use tower::ServiceExt;
    let app=Router::new()
        .route("/equip/set_equip",post(super::equip::set_equip))
        .route("/equip/unset_equip",post(super::equip::unset_equip))
        .route("/item/use_potion_item",post(item::use_potion_item))
        .route("/item/get_inventory",post(item::get_inventory))
        .layer(middleware::from_fn_with_state(state.clone(),super::hero_level::notify))
        .with_state(state.clone());
    let response=app.oneshot(Request::post(path).body(Body::from(form(u,fields))).unwrap()).await.unwrap();
    let status=response.status();
    let bytes=to_bytes(response.into_body(),16*1024*1024).await.unwrap();
    assert!(status.is_success(),"{path}: {status}: {}",String::from_utf8_lossy(&bytes));
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn hero_level_equipment_repairs_login_without_changing_ordinary_gear_or_other_accounts() {
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    let mut slots=Vec::new();
    for item in [1001,101001,50001] {
        slots.push(crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index,level,star,locked) VALUES($1,$2,0,3,1) RETURNING slot_index")
            .bind(a).bind(item).fetch_one(&s.db).await.unwrap());
    }
    // UW, UT and ordinary gear on the same level-90 hero.
    crate::db::query("UPDATE heroes SET level=90,equip_item_slot_index_1=$1,equip_item_slot_index_7=$2,equip_item_slot_index_2=$3 WHERE account_id=$4 AND hero_index=1")
        .bind(slots[0]).bind(slots[1]).bind(slots[2]).bind(a).execute(&s.db).await.unwrap();
    let again=login(&s).await;
    for (i,slot) in slots.iter().enumerate() {
        let gear=again.equip_items.iter().find(|e|e.slot_index as i64==*slot).unwrap();
        assert_eq!(gear.level,if i<2 {90}else{0});
        assert_eq!((gear.star,gear.locked),(3,1));
    }
    let other=user::test_login(State(s.clone()),Bytes::from_static(b"LoginId=other-gear-account")).await.unwrap().0;
    crate::db::query("UPDATE heroes SET level=100 WHERE account_id=$1").bind(other.user_info.account_id).execute(&s.db).await.unwrap();
    assert!(super::hero_level::synchronize(&mut *s.db.acquire().await.unwrap(),&s,other.user_info.account_id).await.unwrap().is_empty());
    assert_eq!(login(&s).await.equip_items.iter().find(|e|e.slot_index as i64==slots[0]).unwrap().level,90);
}

#[tokio::test]
async fn hero_level_equipment_synchronizes_spare_uw_and_ut_copies_to_their_own_heroes() {
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    crate::db::query("UPDATE heroes SET level=90 WHERE account_id=$1 AND hero_index=1")
        .bind(a).execute(&s.db).await.unwrap();
    crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,level,star) SELECT $1,90031,31,80,5 WHERE NOT EXISTS(SELECT 1 FROM heroes WHERE account_id=$2 AND hero_index=31)")
        .bind(a).bind(a).execute(&s.db).await.unwrap();
    crate::db::query("UPDATE heroes SET level=80 WHERE account_id=$1 AND hero_index=31")
        .bind(a).execute(&s.db).await.unwrap();
    let mut copies=Vec::new();
    // Kasel UW/UT and Arch's reported UT: stale high and low copies, in both bags.
    for item in [1001,101001,101031] {
        for (level,bag) in [(1,0),(100,1)] {
            let slot=crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index,level,star,locked,inventory_type,option_index_1,option_step_1) VALUES($1,$2,$3,3,1,$4,14,3) RETURNING slot_index")
                .bind(a).bind(item).bind(level).bind(bag).fetch_one(&s.db).await.unwrap();
            copies.push((slot,item,bag));
        }
    }
    // One UW and UT equipped; all other copies remain unequipped.
    crate::db::query("UPDATE heroes SET equip_item_slot_index_1=$1,equip_item_slot_index_7=$2 WHERE account_id=$3 AND hero_index=1")
        .bind(copies[0].0).bind(copies[2].0).bind(a).execute(&s.db).await.unwrap();
    let snapshot=login(&s).await;
    for &(slot,item,bag) in &copies {
        let gear=snapshot.equip_items.iter().find(|e|e.slot_index as i64==slot).unwrap();
        assert_eq!(gear.level,if item==101031 {80}else{90});
        let metadata:(i32,i32,i32,i32,i32)=crate::db::query_as("SELECT star,locked,inventory_type,option_index_1,option_step_1 FROM equip_items WHERE slot_index=$1")
            .bind(slot).fetch_one(&s.db).await.unwrap();
        assert_eq!(metadata,(3,1,bag,14,3));
    }
    // Live notifications and full snapshots must agree after either hero changes.
    crate::db::query("UPDATE heroes SET level=CASE hero_index WHEN 1 THEN 40 WHEN 31 THEN 70 ELSE level END WHERE account_id=$1")
        .bind(a).execute(&s.db).await.unwrap();
    let out=hero_level_request(&s,&u,"/item/get_inventory","").await;
    for &(slot,item,_) in &copies {
        let expected=if item==101031 {70}else{40};
        let update=out["ReservedUpdatedEquipItemInfos"].as_array().unwrap().iter().find(|e|e["SlotIndex"]==slot).unwrap();
        assert_eq!(update["Level"],expected);
        let gear=out["EquipItems"].as_array().unwrap().iter().find(|e|e["SlotIndex"]==slot).unwrap();
        assert_eq!(gear["Level"],expected);
    }
    // Use a valid low starting level so every EXP potion can advance the hero.
    crate::db::query("UPDATE heroes SET level=1,exp=0 WHERE account_id=$1 AND hero_index=1")
        .bind(a).execute(&s.db).await.unwrap();
    let (id,_)=potion(&s,3);
    put(&s,&u,id,3).await;
    let out=hero_level_request(&s,&u,"/item/use_potion_item",&format!("HeroIndex=1&ItemIndex={id}&ItemCount=3")).await;
    assert_eq!(out["Result"],"Success","{out}");
    let level=out["HeroExpResult"]["NewLevel"].as_i64().unwrap();
    assert!(level>1);
    for &(slot,item,_) in &copies {
        if item==101031 {continue;}
        let update=out["ReservedUpdatedEquipItemInfos"].as_array().unwrap().iter().find(|e|e["SlotIndex"]==slot).unwrap();
        assert_eq!(update["Level"],level);
    }
    let out=hero_level_request(&s,&u,"/item/get_inventory","").await;
    assert!(out.get("ReservedUpdatedEquipItemInfos").is_none(),"Unchanged copies must not cause repeated notifications");
}

#[tokio::test]
async fn hero_level_equipment_updates_on_equip_transfer_and_potions_without_relogin() {
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    let class=s.tables.extensions.rows("EquipItem").iter()
        .find(|r|item::n(r,"DetailIndex")==90003).unwrap();
    let class=item::n(class,"ItemIndex");
    let slot=crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index,level) VALUES($1,$2,0) RETURNING slot_index")
        .bind(a).bind(class).fetch_one(&s.db).await.unwrap();
    crate::db::query("UPDATE heroes SET level=30 WHERE account_id=$1 AND hero_index=1").bind(a).execute(&s.db).await.unwrap();
    let out=hero_level_request(&s,&u,"/equip/set_equip",&format!("HeroIndex=1&HeroPartIndex=1&EquipItemSlotIndex={slot}")).await;
    assert_eq!(out["Result"],"Success","{out}");
    assert_eq!(out["ReservedUpdatedEquipItemInfos"],json!([{"SlotIndex":slot,"ItemIndex":class,"Level":30}]));
    let out=hero_level_request(&s,&u,"/item/get_inventory","").await;
    assert!(out.get("ReservedUpdatedEquipItemInfos").is_none(),"No repeated unchanged notifications");
    crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,level,star) VALUES($1,2,2,1,5)").bind(a).execute(&s.db).await.unwrap();
    let out=hero_level_request(&s,&u,"/equip/set_equip",&format!("HeroIndex=2&HeroPartIndex=1&EquipItemSlotIndex={slot}")).await;
    assert_eq!(out["ReservedUpdatedEquipItemInfos"][0]["Level"],1);
    let (id,_)=potion(&s,3);
    put(&s,&u,id,3).await;
    let out=hero_level_request(&s,&u,"/item/use_potion_item",&format!("HeroIndex=2&ItemIndex={id}&ItemCount=3")).await;
    assert_eq!(out["Result"],"Success","{out}");
    let level=out["HeroExpResult"]["NewLevel"].as_i64().unwrap();
    assert!(level>1);
    assert_eq!(out["ReservedUpdatedEquipItemInfos"][0]["Level"],level);
    let out=hero_level_request(&s,&u,"/equip/unset_equip",&format!("EquipItemSlotIndex={slot}")).await;
    assert_eq!(out["Result"],"Success","{out}");
    assert_eq!(crate::db::query_scalar::<i64>("SELECT level FROM equip_items WHERE slot_index=$1").bind(slot).fetch_one(&s.db).await.unwrap(),level);
}

#[tokio::test]
async fn hero_level_equipment_repairs_full_inventory_snapshots_and_ignores_failed_actions() {
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    let slot=crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index,star,level) VALUES($1,101001,3,0) RETURNING slot_index")
        .bind(a).fetch_one(&s.db).await.unwrap();
    crate::db::query("UPDATE heroes SET level=100,equip_item_slot_index_7=$1 WHERE account_id=$2 AND hero_index=1")
        .bind(slot).bind(a).execute(&s.db).await.unwrap();
    // Failed gameplay must not silently write equipment state.
    let out=hero_level_request(&s,&u,"/item/use_potion_item","HeroIndex=1&ItemIndex=999999&ItemCount=1").await;
    assert_ne!(out["Result"],"Success");
    assert_eq!(crate::db::query_scalar::<i64>("SELECT level FROM equip_items WHERE slot_index=$1").bind(slot).fetch_one(&s.db).await.unwrap(),0);
    let out=hero_level_request(&s,&u,"/item/get_inventory","").await;
    assert_eq!(out["ReservedUpdatedEquipItemInfos"][0]["Level"],100);
    let gear=out["EquipItems"].as_array().unwrap().iter().find(|r|r["SlotIndex"]==slot).unwrap();
    assert_eq!(gear["Level"],100);
    assert_eq!(gear["Star"],3);
}
async fn put(state: &AppState, u: &user::LoginResponse, id: i32, count: i32) {
    crate::db::query("INSERT INTO items(account_id,item_index,count) VALUES ($1,$2,$3) ON CONFLICT(account_id,item_index) DO UPDATE SET count=excluded.count").bind(u.user_info.account_id).bind(id).bind(count).execute(&state.db).await.unwrap();
}
async fn count(state: &AppState, u: &user::LoginResponse, id: i32) -> i32 {
    crate::db::query_scalar("SELECT count FROM items WHERE account_id=$1 AND item_index=$2")
        .bind(u.user_info.account_id)
        .bind(id)
        .fetch_optional(&state.db)
        .await
        .unwrap()
        .unwrap_or(0)
}
fn potion(state: &AppState, action: i64) -> (i32, Value) {
    state
        .tables
        .inventory
        .potions
        .iter()
        .find(|(_, v)| {
            item::n(v, "ActionType") == action
                && v["ActionSubValue"] == ""
                && v["BoosterCodes"].as_array().unwrap().is_empty()
        })
        .map(|(i, v)| (*i, v.clone()))
        .unwrap()
}
fn recipe(state: &AppState) -> Value {
    state
        .tables
        .inventory
        .crafts
        .values()
        .find(|r| {
            r["IsOpen"] == true
                && item::n(r, "ItemIndex") > 0
                && r["Materials"].as_array().unwrap().len() >= 2
                && r["Materials"].as_array().unwrap().iter().all(|v| {
                    state
                        .tables
                        .items
                        .reward_item(item::n(v, "ItemIndex") as i32)
                        .is_some_and(|m| m.kind == "Item")
                })
        })
        .unwrap()
        .clone()
}
async fn materials(state: &AppState, u: &user::LoginResponse, r: &Value, batches: i32) {
    for m in r["Materials"].as_array().unwrap() {
        put(
            state,
            u,
            item::n(m, "ItemIndex") as i32,
            item::n(m, "Count") as i32 * batches,
        )
        .await;
    }
}
fn craft_form(u: &user::LoginResponse, r: &Value, count: i32) -> Bytes {
    form(
        u,
        &format!(
            "SlotIndex=1&CraftIndex={}&ItemIndex={}&ItemCount={count}",
            r["CraftIndex"], r["ItemIndex"]
        ),
    )
}

#[tokio::test]
async fn mail_achievement_token_auto_use_records_progress_once_and_preserves_rewards() {
    use crate::api::{community::mail,progression};
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    let mail_id=mail::send_system_mail(&s,a,"Conquest reward","Victory",123,7,
        Some(vec![mail::MailItemInfo {item_index:990203,item_count:1}])).await.unwrap();
    let before:(i64,i64)=crate::db::query_as("SELECT gold,gem FROM user_info WHERE account_id=$1")
        .bind(a).fetch_one(&s.db).await.unwrap();
    let claimed=mail::receive_mail(State(s.clone()),form(&u,&format!("MailIndex={mail_id}"))).await.unwrap().0;
    assert_eq!(claimed["Result"],"Success","{claimed}");
    assert_eq!(count(&s,&u,990203).await,1);
    let use_token=|| form(&u,"ItemIndex=990203&ItemCount=1&AchievementIndex=999999&Progress=999999");
    let result=item::use_potion_item(State(s.clone()),use_token()).await.unwrap().0;
    assert_eq!(result["Result"],"Success","{result}");
    assert_eq!(result["ItemResult"]["AddCount"],-1);
    assert_eq!(result["AchievementInfos"].as_array().unwrap().iter()
        .find(|r|r["AchievementIndex"]==203).unwrap()["Achievement"],1);
    assert_eq!(count(&s,&u,990203).await,0);
    assert_ne!(item::use_potion_item(State(s.clone()),use_token()).await.unwrap().0["Result"],"Success");
    assert_ne!(mail::receive_mail(State(s.clone()),form(&u,&format!("MailIndex={mail_id}"))).await.unwrap().0["Result"],"Success");
    let after:(i64,i64)=crate::db::query_as("SELECT gold,gem FROM user_info WHERE account_id=$1")
        .bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(after,(before.0+123,before.1+7));
    let reward=progression::reward_achievement(State(s.clone()),form(&u,"AchievementIndices=[203]&Steps=[0]")).await.unwrap().0;
    assert_eq!(reward["Result"],"Success","{reward}");
    assert_ne!(progression::reward_achievement(State(s.clone()),form(&u,"AchievementIndices=[203]&Steps=[0]")).await.unwrap().0["Result"],"Success");
}

#[tokio::test]
async fn mail_achievement_token_failed_use_rolls_back_and_login_recovers_once() {
    let (mut s,u)=setup().await;
    put(&s,&u,990203,2).await;
    Arc::make_mut(&mut Arc::make_mut(&mut s.tables).inventory)
        .potions.get_mut(&990203).unwrap()["ActionSubValue"]=json!("UnimplementedAction");
    let bad=item::use_potion_item(State(s.clone()),form(&u,"ItemIndex=990203&ItemCount=1")).await.unwrap().0;
    assert_eq!(bad["Result"],"InvalidAction");
    assert_eq!(count(&s,&u,990203).await,2);
    Arc::make_mut(&mut Arc::make_mut(&mut s.tables).inventory)
        .potions.get_mut(&990203).unwrap()["ActionSubValue"]=json!("WinGuildSuppress");
    for _ in 0..2 {
        let login=user::test_login(State(s.clone()),Bytes::from_static(b"LoginId=inventory-test")).await.unwrap().0;
        assert_eq!(count(&s,&u,990203).await,0);
        assert!(!login.items.iter().any(|r|r.item_index==990203));
        assert_eq!(login.achievement_infos.iter().find(|r|r["AchievementIndex"]==203).unwrap()["Achievement"],2);
    }
    let progress:i64=crate::db::query_scalar("SELECT SUM(value) FROM progression_metrics WHERE account_id=$1 AND kind='WinGuildSuppress'")
        .bind(u.user_info.account_id).fetch_one(&s.db).await.unwrap();
    assert_eq!(progress,2);
}

#[tokio::test]
async fn potions_use_client_amounts_and_full_recovery_uses_displayed_capacity() {
    let (state, u) = setup().await;
    let (id, p) = potion(&state, 1);
    put(&state, &u, id, 3).await;
    let response = item::use_potion_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={id}&ItemCount=2")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(response["Result"], "Success");
    assert_eq!(
        response["StaminaResult"]["AddValue"],
        item::n(&p, "ActionValue") * 2
    );
    assert_eq!(count(&state, &u, id).await, 1);
    let (full, _) = potion(&state, 2);
    put(&state, &u, full, 1).await;
    let response = item::use_potion_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={full}&ItemCount=1")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(response["Result"], "Success");
    let cap = |state: AppState| async move {
        crate::api::account::stamina::chicken_cap(
            &mut state.db.acquire().await.unwrap(), &state, u.user_info.account_id,
            u.user_info.team_level as i64).await.unwrap().0
    };
    let before = cap(state.clone()).await;
    assert!(before >= 200);
    assert_eq!(response["StaminaResult"]["AddValue"], before);
    // The displayed maximum includes owned heroes' AddStamina; a Full Stamina
    // Potion restores that whole maximum, not only the team-level base.
    let owned: Vec<i32> = crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1")
        .bind(u.user_info.account_id).fetch_all(&state.db).await.unwrap();
    let (hero, bonus) = state.tables.hero_shop.heroes.iter()
        .find(|(id, v)| item::n(v, "AddStamina") > 0 && !owned.contains(id))
        .map(|(id, v)| (*id, item::n(v, "AddStamina"))).unwrap();
    crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index) VALUES($1,$2,$3)")
        .bind(u.user_info.account_id).bind(hero).bind(hero).execute(&state.db).await.unwrap();
    let after = cap(state.clone()).await;
    assert_eq!(after, before + bonus);
    put(&state, &u, full, 1).await;
    let response = item::use_potion_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={full}&ItemCount=1")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(response["Result"], "Success", "{response}");
    assert_eq!(response["StaminaResult"]["AddValue"], after);
}
#[tokio::test]
async fn entry_refill_items_use_native_stamina_types_and_keep_their_timers() {
    let (state, u) = setup().await;
    let mut tested = std::collections::HashSet::new();
    for (&id, potion) in &state.tables.inventory.potions {
        let Some(name) = potion["ActionSubValue"].as_str().filter(|v| !v.is_empty()) else { continue; };
        if item::n(potion,"ActionType") != 1 || !tested.insert(name.to_owned()) { continue; }
        let Some(def) = state.tables.services.rows("Stamina").iter().find(|d| d["AttributeName"] == name) else { continue; };
        let kind = item::n(def,"StaminaType");
        let amount = item::n(potion,"ActionValue");
        assert!(amount > 0);
        let before = {
            let mut tx = state.db.begin().await.unwrap();
            let balance = crate::api::account::stamina::snapshot(&mut tx,&state,u.user_info.account_id,kind).await.unwrap();
            crate::api::battle::charge_key(&mut tx,&state,u.user_info.account_id,kind,item::n(&balance,"NewValue")).await.unwrap();
            let result = crate::api::account::stamina::snapshot(&mut tx,&state,u.user_info.account_id,kind).await.unwrap();
            tx.commit().await.unwrap(); result
        };
        put(&state,&u,id,2).await;
        let result = item::use_potion_item(State(state.clone()),form(&u,&format!("ItemIndex={id}&ItemCount=1"))).await.unwrap().0;
        assert_eq!(result["Result"],"Success","{name}: {result}");
        assert_eq!(result["StaminaResult"]["Type"],name);
        assert_eq!(item::n(&result["StaminaResult"],"NewValue"),if matches!(kind,11|18) {1}else{item::n(&before,"NewValue")+amount});
        assert_eq!(count(&state,&u,id).await,1);
        if item::n(def,"UpdateType") == 2 && !matches!(kind,11|18) {
            assert!(item::n(&result["StaminaResult"],"NextRechargeRemainTime")>0,"{name}: {result}");
        }
    }
    assert!(tested.contains("TechnoEnchantKey"));
    assert!(tested.contains("GodkingTrialKey"));
    assert!(tested.contains("ChallengeTowerKey"));
}

#[tokio::test]
async fn tower_cubes_share_recovered_entries_and_preserve_the_recharge_timer() {
    let (state, u) = setup().await;
    let (&id, cube) = state.tables.inventory.potions.iter()
        .find(|(_, v)| v["ActionSubValue"] == "ChallengeTowerKey").unwrap();
    assert_eq!(cube["ActionType"], 1);
    assert_eq!(cube["ActionValue"], 5);
    put(&state, &u, id, 3).await;
    let account = u.user_info.account_id;
    let anchor = crate::clock::now().timestamp() - 7200 - 1800;
    let mut db = state.db.acquire().await.unwrap();
    crate::api::battle::put(&mut db, account, "key", 9,
        &json!({"Count":0,"RechargeTime":anchor,"RechargeCount":0})).await.unwrap();
    drop(db);
    let response = item::use_potion_item(State(state.clone()),
        form(&u, &format!("ItemIndex={id}&ItemCount=2"))).await.unwrap().0;
    assert_eq!(response["Result"], "Success", "{response}");
    let result = &response["StaminaResult"];
    assert_eq!(result["Type"], "ChallengeTowerKey");
    assert_eq!(result["AddValue"], 11); // One elapsed recovery plus two cubes.
    assert_eq!(result["NewValue"], 11);
    assert!((5300..=5400).contains(&item::n(result, "NextRechargeRemainTime")));
    assert_eq!(item::n(result, "FullRechargeRemainTime"),
        item::n(result, "NextRechargeRemainTime") + 88 * 7200);
    assert_eq!(count(&state, &u, id).await, 1);
    let mut db = state.db.acquire().await.unwrap();
    let stored = crate::api::battle::get(&mut db, account, "key", 9).await.unwrap();
    assert_eq!(stored["RechargeTime"], anchor + 7200);
    let refreshed = crate::api::account::stamina::snapshot(&mut db, &state, account, 9).await.unwrap();
    assert_eq!(refreshed["NewValue"], 11);
    assert_eq!(refreshed["AddValue"], 0);
    drop(db);
    let login = crate::api::account::stamina::login(&state, account).await.unwrap();
    assert_eq!(login.as_array().unwrap().iter()
        .find(|v| v["Type"] == "ChallengeTowerKey").unwrap()["NewValue"], 11);
}

#[tokio::test]
async fn tower_cubes_allow_overflow_and_failed_uses_preserve_items_and_entries() {
    let (state, u) = setup().await;
    let id = *state.tables.inventory.potions.iter()
        .find(|(_, v)| v["ActionSubValue"] == "ChallengeTowerKey").unwrap().0;
    assert_eq!(state.tables.services.find("Stamina", &[("StaminaType", 9)]).unwrap()["AllowOverflow"], true);
    put(&state, &u, id, 2).await;
    let account = u.user_info.account_id;
    let initial = json!({"Count":99,"RechargeTime":crate::clock::now().timestamp(),"RechargeCount":0});
    let mut db = state.db.acquire().await.unwrap();
    crate::api::battle::put(&mut db, account, "key", 9, &initial).await.unwrap();
    drop(db);
    for amount in [0, -1, 3] {
        let response = item::use_potion_item(State(state.clone()),
            form(&u, &format!("ItemIndex={id}&ItemCount={amount}"))).await.unwrap().0;
        assert_ne!(response["Result"], "Success");
        assert_eq!(count(&state, &u, id).await, 2);
        let mut db = state.db.acquire().await.unwrap();
        assert_eq!(crate::api::battle::get(&mut db, account, "key", 9).await.unwrap(), initial);
    }
    let response = item::use_potion_item(State(state.clone()),
        form(&u, &format!("ItemIndex={id}&ItemCount=1"))).await.unwrap().0;
    assert_eq!(response["Result"], "Success", "{response}");
    assert_eq!(response["StaminaResult"]["AddValue"], 5);
    assert_eq!(response["StaminaResult"]["NewValue"], 104);
    assert_eq!(response["StaminaResult"]["NextRechargeRemainTime"], 0);
    assert_eq!(response["StaminaResult"]["FullRechargeRemainTime"], 0);
    assert_eq!(count(&state, &u, id).await, 1);
    let mut db = state.db.acquire().await.unwrap();
    let mut stored = crate::api::battle::get(&mut db, account, "key", 9).await.unwrap();
    stored["Count"] = json!(i64::MAX);
    crate::api::battle::put(&mut db, account, "key", 9, &stored).await.unwrap();
    drop(db);
    let response = item::use_potion_item(State(state.clone()),
        form(&u, &format!("ItemIndex={id}&ItemCount=1"))).await.unwrap().0;
    assert_ne!(response["Result"], "Success");
    assert_eq!(count(&state, &u, id).await, 1);
    let mut db = state.db.acquire().await.unwrap();
    assert_eq!(crate::api::battle::get(&mut db, account, "key", 9).await.unwrap(), stored);
}

#[tokio::test]
async fn invalid_counts_unknown_items_and_wrong_potion_types_do_not_mutate() {
    let (state, u) = setup().await;
    let (id, _) = potion(&state, 1);
    put(&state, &u, id, 2).await;
    for amount in [0, -1, 3, i32::MAX] {
        let response = item::use_potion_item(
            State(state.clone()),
            form(&u, &format!("ItemIndex={id}&ItemCount={amount}")),
        )
        .await
        .unwrap()
        .0;
        assert_ne!(response["Result"], "Success");
        assert_eq!(count(&state, &u, id).await, 2);
    }
    put(&state, &u, 99999999, 1).await;
    let response = item::use_potion_item(
        State(state.clone()),
        form(&u, "ItemIndex=99999999&ItemCount=1"),
    )
    .await
    .unwrap()
    .0;
    assert_ne!(response["Result"], "Success");
    assert_eq!(count(&state, &u, 99999999).await, 1);
}
#[tokio::test]
async fn concurrent_uses_cannot_spend_one_potion_twice() {
    let (state, u) = setup().await;
    let (id, p) = potion(&state, 1);
    put(&state, &u, id, 1).await;
    let (a, b) = tokio::join!(
        item::use_potion_item(
            State(state.clone()),
            form(&u, &format!("ItemIndex={id}&ItemCount=1"))
        ),
        item::use_potion_item(
            State(state.clone()),
            form(&u, &format!("ItemIndex={id}&ItemCount=1"))
        )
    );
    assert_eq!(
        [a.unwrap().0, b.unwrap().0]
            .iter()
            .filter(|v| v["Result"] == "Success")
            .count(),
        1
    );
    let stamina: i64 = crate::db::query_scalar("SELECT stamina FROM user_info WHERE account_id=$1")
        .bind(u.user_info.account_id)
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(
        stamina,
        u.user_info.stamina as i64 + item::n(&p, "ActionValue")
    );
}
#[tokio::test]
async fn hero_exp_potions_validate_ownership_and_use_level_tables() {
    let (state, u) = setup().await;
    let (id, p) = potion(&state, 3);
    put(&state, &u, id, 3).await;
    let fail = item::use_potion_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={id}&HeroIndex=999999&ItemCount=1")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(fail["Result"], "HeroNotOwned");
    assert_eq!(count(&state, &u, id).await, 3);
    let response = item::use_potion_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={id}&HeroIndex=1&ItemCount=1")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(response["Result"], "Success");
    assert_eq!(
        response["HeroExpResult"]["AddValue"],
        item::n(&p, "ActionValue")
    );
    let again = login(&state).await;
    assert_eq!(
        again.heroes[0].level as i64,
        response["HeroExpResult"]["NewLevel"].as_i64().unwrap()
    );
}
#[tokio::test]
async fn hero_exp_potions_accept_native_max_batches_above_one_thousand() {
    let (state, u) = setup().await;
    let (id, p) = potion(&state, 3);
    let cap = state.tables.tutorials.support.hero_stars.iter()
        .find(|s| s.star == 5 && s.transcended == 0).unwrap().max_hero_level;
    for batch in [1001, 25321] {
        crate::db::query("UPDATE heroes SET star=5,transcend=0,level=1,exp=0 WHERE account_id=$1 AND hero_index=1")
            .bind(u.user_info.account_id).execute(&state.db).await.unwrap();
        put(&state, &u, id, batch + 5).await;
        let expected = crate::tables::add_exp(&state.tables.tutorials.support.hero_levels,
            1, 0, item::n(&p, "ActionValue") * batch as i64, cap);
        let response = item::use_potion_item(State(state.clone()),
            form(&u, &format!("ItemIndex={id}&HeroIndex=1&ItemCount={batch}")))
            .await.unwrap().0;
        assert_eq!(response["Result"], "Success");
        assert_eq!(response["ItemResult"]["AddCount"], -batch);
        assert_eq!(response["ItemResult"]["NewCount"], 5);
        // The client reads AddValue as a 32-bit number; a larger batch reports that limit.
        assert_eq!(response["HeroExpResult"]["AddValue"], (item::n(&p, "ActionValue") * batch as i64).min(i32::MAX as i64));
        assert_eq!(response["HeroExpResult"]["NewLevel"], expected.0);
        assert_eq!(response["HeroExpResult"]["NewValue"], expected.1);
        assert_eq!(count(&state, &u, id).await, 5);
        let again = login(&state).await;
        let hero = again.heroes.iter().find(|h| h.hero_index == 1).unwrap();
        assert_eq!((hero.level, hero.exp as i64), expected);
    }
}

#[tokio::test]
async fn hero_exp_potion_bulk_validation_does_not_consume_on_failure() {
    let (state, u) = setup().await;
    let (id, _) = potion(&state, 3);
    put(&state, &u, id, 2000).await;
    for (batch, hero, expected) in [
        (0i64, 1, "InvalidItemCount"), (-1, 1, "InvalidItemCount"),
        (i32::MAX as i64 + 1, 1, "InvalidItemCount"),
        (2001, 1, "ItemNotOwned"), (1001, 999999, "HeroNotOwned"),
    ] {
        let response = item::use_potion_item(State(state.clone()),
            form(&u, &format!("ItemIndex={id}&HeroIndex={hero}&ItemCount={batch}")))
            .await.unwrap().0;
        assert_eq!(response["Result"], expected);
        assert_eq!(count(&state, &u, id).await, 2000);
    }
    let cap = state.tables.tutorials.support.hero_stars.iter()
        .find(|s| s.star == 5 && s.transcended == 0).unwrap().max_hero_level;
    crate::db::query("UPDATE heroes SET star=5,transcend=0,level=$1,exp=0 WHERE account_id=$2 AND hero_index=1")
        .bind(cap).bind(u.user_info.account_id).execute(&state.db).await.unwrap();
    let response = item::use_potion_item(State(state.clone()),
        form(&u, &format!("ItemIndex={id}&HeroIndex=1&ItemCount=1001"))).await.unwrap().0;
    assert_eq!(response["Result"], "MaxHeroLevel");
    assert_eq!(count(&state, &u, id).await, 2000);
    let (stamina, _) = potion(&state, 1);
    put(&state, &u, stamina, 2000).await;
    let response = item::use_potion_item(State(state.clone()),
        form(&u, &format!("ItemIndex={stamina}&ItemCount=1001"))).await.unwrap().0;
    assert_eq!(response["Result"], "InvalidItemCount");
    assert_eq!(count(&state, &u, stamina).await, 2000);
}

#[tokio::test]
async fn locked_items_and_malformed_batches_cannot_be_sold() {
    let (state, u) = setup().await;
    let id = *state
        .tables
        .inventory
        .items
        .iter()
        .find(|(_, v)| {
            item::n(v, "Type") == 2 && v["NotForSale"] == false && item::n(v, "SellGold") > 0
        })
        .unwrap()
        .0;
    put(&state, &u, id, 5).await;
    assert_eq!(
        item::set_lock_rune_item(
            State(state.clone()),
            form(&u, &format!("RuneItemIndex={id}&Locked=1"))
        )
        .await
        .unwrap()
        .0["Result"],
        "Success"
    );
    let fail = item::sell_item(
        State(state.clone()),
        form(&u, &format!("ItemIndices=[{id}]&ItemCount=[1]")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(fail["Result"], "LockedItemExists");
    assert_eq!(count(&state, &u, id).await, 5);
    let again = login(&state).await;
    assert_eq!(
        again
            .items
            .iter()
            .find(|i| i.item_index == id)
            .unwrap()
            .locked,
        1
    );
    let _ = item::set_lock_rune_item(
        State(state.clone()),
        form(&u, &format!("RuneItemIndex={id}&Locked=0")),
    )
    .await
    .unwrap();
    let fail = item::sell_item(
        State(state.clone()),
        form(&u, &format!("ItemIndices=[{id},{id}]&ItemCount=[1]")),
    )
    .await
    .unwrap()
    .0;
    assert_ne!(fail["Result"], "Success");
    let ok = item::sell_item(
        State(state.clone()),
        form(&u, &format!("ItemIndices=[{id},{id}]&ItemCount=[1,2]")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(ok["Result"], "Success");
    assert_eq!(count(&state, &u, id).await, 2);
    assert_eq!(
        ok["CurrencyResult"]["AddValue"],
        item::n(&state.tables.inventory.items[&id], "SellGold") * 3
    );
}
#[tokio::test]
async fn level_up_package_grants_both_ruby_entries_and_all_potions() {
    let (state, u) = setup().await;
    let package = 93008;
    put(&state, &u, package, 2).await;
    crate::db::query("UPDATE user_info SET gem=100,pay_gem=50 WHERE account_id=$1")
        .bind(u.user_info.account_id).execute(&state.db).await.unwrap();
    for id in [40005, 40006, 40007, 40008, 40010] {
        put(&state, &u, id, 0).await;
    }
    let opened = item::use_package_item(State(state.clone()), form(&u,
        &format!("ItemIndex={package}&ItemCount=2"))).await.unwrap().0;
    assert_eq!(opened["Result"], "Success");
    let rewards = opened["RewardResults"].as_array().unwrap();
    assert_eq!(rewards.len(), 2);
    for reward in rewards {
        let gems: i64 = reward["CurrencyResults"].as_array().unwrap().iter()
            .filter(|r| r["CurrencyType"] == "Gem")
            .map(|r| r["AddValue"].as_i64().unwrap()).sum();
        assert_eq!(gems, 2000); // 330 in the currency fields + 1,670 in the drop list.
        assert_eq!(reward["ItemResults"].as_array().unwrap().len(), 5);
        assert!(reward["CurrencyResults"].as_array().unwrap().iter()
            .any(|r| r["CurrencyType"] == "LuaPoint" && r["AddValue"] == 60));
    }
    assert_eq!(count(&state, &u, package).await, 0);
    for (id, expected) in [(40005, 1000), (40006, 1000), (40007, 1000), (40008, 1100), (40010, 1100)] {
        assert_eq!(count(&state, &u, id).await, expected);
    }
    let balances: (i64, i64) = crate::db::query_as("SELECT gem,pay_gem FROM user_info WHERE account_id=$1")
        .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
    assert_eq!(balances, (4100, 50));
}

#[tokio::test]
async fn packages_grant_gold_and_mileage_from_drop_lists() {
    let (state, u) = setup().await;
    for (package, expected) in [(94067, vec![("Gold", 100000000)]),
        (93999, vec![("Gem", 10000), ("Mileage", 1000)])] {
        put(&state, &u, package, 1).await;
        let opened = item::use_package_item(State(state.clone()), form(&u,
            &format!("ItemIndex={package}&ItemCount=1"))).await.unwrap().0;
        assert_eq!(opened["Result"], "Success", "package {package}");
        let currencies = opened["RewardResults"][0]["CurrencyResults"].as_array().unwrap();
        for (kind, amount) in expected {
            assert!(currencies.iter().any(|r| r["CurrencyType"] == kind && r["AddValue"] == amount),
                "package {package}: {currencies:?}");
        }
        assert_eq!(count(&state, &u, package).await, 0);
    }
    let balances: (i64, i64, i64) = crate::db::query_as("SELECT gold,gem,mileage FROM user_info WHERE account_id=$1")
        .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
    // Package 93999 also has 15,000 rubies in its fixed currency fields.
    assert_eq!(balances, (200000000, 125000, 1000));
}

#[tokio::test]
async fn random_pet_tickets_summon_pets_and_convert_duplicates_without_ruby_compensation() {
    for ticket in [800012,800014,800016,800020,800024] {
        let (state,u)=setup().await;
        put(&state,&u,ticket,2).await;
        let before:i64=crate::db::query_scalar("SELECT gem FROM user_info WHERE account_id=$1")
            .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
        let invalid=item::use_package_item(State(state.clone()),form(&u,
            &format!("ItemIndex={ticket}&ItemCount=3"))).await.unwrap().0;
        assert_ne!(invalid["Result"],"Success");
        assert_eq!(count(&state,&u,ticket).await,2);
        for duplicate in [false,true] {
            if duplicate {
                let mut db=state.db.acquire().await.unwrap();
                for pet in state.tables.live.rows("Pet") {
                    crate::api::live::add_pet(&mut db,&state,u.user_info.account_id,item::n(pet,"Index")).await.unwrap();
                }
            }
            let out=item::use_package_item(State(state.clone()),form(&u,
                &format!("ItemIndex={ticket}&ItemCount=1"))).await.unwrap().0;
            assert_eq!(out["Result"],"Success","ticket {ticket}: {out}");
            let reward=&out["RewardResults"][0];
            assert_eq!(reward["CurrencyResults"],json!([]));
            if duplicate {
                assert_eq!(reward["PetInfos"],json!([]));
                assert_eq!(reward["ItemResults"].as_array().unwrap().len(),1);
                assert_eq!(reward["ItemResults"][0]["AddCount"],1);
            } else {
                let pets=reward["PetInfos"].as_array().unwrap();
                assert_eq!(pets.len(),1,"ticket {ticket}: {out}");
                let pet=state.tables.live.find("Pet",&[("Index",item::n(&pets[0],"PetIndex"))]).unwrap();
                assert!(matches!(item::n(pet,"Grade"),5|6));
                if ticket==800024 { assert_eq!(pet["Grade"],6); }
            }
        }
        assert_eq!(count(&state,&u,ticket).await,0);
        assert_eq!(crate::db::query_scalar::<i64>("SELECT gem FROM user_info WHERE account_id=$1")
            .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap(),before);
        let replay=item::use_package_item(State(state.clone()),form(&u,
            &format!("ItemIndex={ticket}&ItemCount=1"))).await.unwrap().0;
        assert_ne!(replay["Result"],"Success");
    }
}

#[tokio::test]
async fn package_currency_overflow_rolls_back_all_rewards_and_consumption() {
    let (state, u) = setup().await;
    put(&state, &u, 93008, 1).await;
    crate::db::query("UPDATE user_info SET gem=9223372036854775707 WHERE account_id=$1")
        .bind(u.user_info.account_id).execute(&state.db).await.unwrap();
    let opened = item::use_package_item(State(state.clone()),
        form(&u, "ItemIndex=93008&ItemCount=1")).await.unwrap().0;
    assert_ne!(opened["Result"], "Success");
    assert_eq!(count(&state, &u, 93008).await, 1);
    let gem: i64 = crate::db::query_scalar("SELECT gem FROM user_info WHERE account_id=$1")
        .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
    assert_eq!(gem, 9223372036854775707);
    let lua: i64 = crate::db::query_scalar("SELECT COALESCE((SELECT value FROM battle_currencies WHERE account=$1 AND kind='LuaPoint'),0)")
        .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
    assert_eq!(lua, 0);
}

#[tokio::test]
async fn package_claim_rolls_back_on_missing_reward_data() {
    let (mut state, u) = setup().await;
    let id = *state.tables.inventory.packages.keys().next().unwrap();
    put(&state, &u, id, 1).await;
    let mut table = state.tables.as_ref().clone();
    Arc::make_mut(&mut table.inventory)
        .packages
        .get_mut(&id)
        .unwrap()["RewardIndex1"] = json!(i32::MAX);
    state.tables = Arc::new(table);
    let response = item::use_package_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={id}&ItemCount=1")),
    )
    .await
    .unwrap()
    .0;
    assert_ne!(response["Result"], "Success");
    assert_eq!(count(&state, &u, id).await, 1);
}
#[tokio::test]
async fn package_and_selector_rewards_have_native_shapes() {
    let (state, u) = setup().await;
    // HashMap order differs per process: choose deterministically, and skip
    // disabled selectors (they offer only disabled, ungrantable rewards).
    let (&id, selector) = state
        .tables
        .inventory
        .selectors
        .iter()
        .filter(|(&id, s)| {
            !crate::models::item::disabled_reward(id)
                && s["ItemIndices"].as_array().unwrap().iter().all(|i| {
                    let i = i.as_i64().unwrap() as i32;
                    !crate::models::item::disabled_reward(i)
                        && state.tables.items.reward_item(i).is_some_and(|m| m.kind == "Item")
                })
        })
        .min_by_key(|(&id, _)| id)
        .unwrap();
    let target = selector["ItemIndices"][0].as_i64().unwrap();
    // Every disabled selector is refused before anything is consumed.
    let disabled: Vec<i32> = state.tables.inventory.selectors.keys().copied()
        .filter(|id| crate::models::item::disabled_reward(*id)).collect();
    for &blocked in &disabled {
        let choice = state.tables.inventory.selectors[&blocked]["ItemIndices"][0].as_i64().unwrap();
        put(&state, &u, blocked, 1).await;
        let refused = item::use_package_select_item(State(state.clone()),
            form(&u, &format!("ItemIndex={blocked}&ItemCount=1&SelectItemIndex={choice}"))).await.unwrap().0;
        assert_ne!(refused["Result"], "Success", "{blocked}: {refused}");
        assert_eq!(count(&state, &u, blocked).await, 1, "{blocked} must not be consumed");
    }
    put(&state, &u, id, 2).await;
    let bad = item::use_package_select_item(
        State(state.clone()),
        form(
            &u,
            &format!("ItemIndex={id}&ItemCount=1&SelectItemIndex=99999999"),
        ),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(bad["Result"], "ImpossibleSelectItem");
    let ok = item::use_package_select_item(
        State(state.clone()),
        form(
            &u,
            &format!("ItemIndex={id}&ItemCount=2&SelectItemIndex={target}"),
        ),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(ok["Result"], "Success");
    assert_eq!(ok["RewardItemResult"]["AddCount"], 2);
    assert_eq!(count(&state, &u, id).await, 0);
    let (&package, def) = state
        .tables
        .inventory
        .packages
        .iter()
        .find(|(_, p)| {
            state
                .tables
                .get_reward(item::n(p, "RewardIndex1") as i32)
                .is_some_and(|r| {
                    r.gold_rate == 1000 && r.gold_min > 0 && r.sub_data_list.is_empty()
                })
        })
        .unwrap();
    put(&state, &u, package, 2).await;
    let opened = item::use_package_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={package}&ItemCount=2")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(opened["Result"], "Success");
    assert_eq!(opened["RewardResults"].as_array().unwrap().len(), 2);
    for reward in opened["RewardResults"].as_array().unwrap() {
        assert!(reward["CurrencyResults"].as_array().unwrap().iter()
            .any(|currency| currency["CurrencyType"] == "Gold"));
    }
    assert_eq!(count(&state, &u, package).await, 0);
    let _ = def;
}
#[tokio::test]
async fn class_unique_weapon_selector_is_dedicated_and_regular_pools_are_restored() {
    let (state, u) = setup().await;
    let ticket = 600101;
    assert_eq!(state.tables.inventory.equipment_selectors[&ticket]["ItemIndices"], json!([900001,900002,900003,900004,900005,900006,900007]));
    put(&state, &u, ticket, 7).await;
    for selected in 900001..=900007 {
        let result = item::use_weapon_unique_select_item(State(state.clone()),
            form(&u, &format!("ItemIndex={ticket}&WeaponUniqueItemIndex={selected}&ItemCount=1")))
            .await.unwrap().0;
        assert_eq!(result["Result"], "Success", "{result}");
        assert_eq!(result["EquipItemResults"][0]["ItemIndex"], selected);
        assert_eq!(result["EquipItemResults"][0]["Star"], 0);
    }
    assert_eq!(count(&state, &u, ticket).await, 0);
    for ticket in [2000,700066,700314,700338,700308,700067,700335,700334,700333,700316] {
        // 91 archived weapons plus Maya's (1014) and Siegfried's (1103), enabled by SPRK.
        assert_eq!(state.tables.inventory.equipment_selectors[&ticket]["ItemIndices"].as_array().unwrap().len(), 93);
        put(&state, &u, ticket, 1).await;
        let result = item::use_weapon_unique_select_item(State(state.clone()),
            form(&u, &format!("ItemIndex={ticket}&WeaponUniqueItemIndex=900001&ItemCount=1")))
            .await.unwrap().0;
        assert_eq!(result["Result"], "WeaponUniqueNotSelectable");
        assert_eq!(count(&state, &u, ticket).await, 1);
    }
    put(&state, &u, 600101, 1).await;
    let rejected = item::use_weapon_unique_select_item(State(state.clone()),
        form(&u, "ItemIndex=600101&WeaponUniqueItemIndex=1001&ItemCount=1"))
        .await.unwrap().0;
    assert_eq!(rejected["Result"], "WeaponUniqueNotSelectable");
    assert_eq!(count(&state, &u, 600101).await, 1);
}

#[tokio::test]
async fn equipment_selectors_enforce_choices_and_inventory_capacity() {
    let (state, u) = setup().await;
    let (&id, s) = state
        .tables
        .inventory
        .equipment_selectors
        .iter()
        .find(|(_, s)| {
            item::n(s, "SelectOptionCount") == 0
                && s["ItemIndices"].as_array().is_some_and(|v| {
                    v.iter().all(|i| {
                        state
                            .tables
                            .items
                            .reward_item(i.as_i64().unwrap() as i32)
                            .is_some_and(|m| m.kind == "Equip")
                    })
                })
                && s["ItemIndices"].as_array().is_some_and(|v| !v.is_empty())
        })
        .unwrap();
    let selected = s["ItemIndices"][0].as_i64().unwrap();
    put(&state, &u, id, 2).await;
    let result = item::use_weapon_unique_select_item(
        State(state.clone()),
        form(
            &u,
            &format!("ItemIndex={id}&WeaponUniqueItemIndex={selected}&ItemCount=1"),
        ),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(result["EquipItemResults"][0]["ItemIndex"], selected);
    crate::db::query("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<279) INSERT INTO equip_items(account_id,item_index) SELECT $1,$2 FROM n").bind(u.user_info.account_id).bind(selected).execute(&state.db).await.unwrap();
    let result = item::use_weapon_unique_select_item(
        State(state.clone()),
        form(
            &u,
            &format!("ItemIndex={id}&WeaponUniqueItemIndex={selected}&ItemCount=1"),
        ),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result["Result"], "EquipItemFull");
    assert_eq!(count(&state, &u, id).await, 1);
}
#[tokio::test]
async fn hero_selector_recruits_only_allowed_unowned_heroes() {
    let (state, u) = setup().await;
    let (&id, s) = state
        .tables
        .inventory
        .hero_selectors
        .iter()
        .find(|(_, s)| {
            s["HeroIndices"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v.as_i64().unwrap() > 1))
                && s["NpcType"] == false
        })
        .unwrap();
    let selected = s["HeroIndices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v.as_i64().unwrap() > 1)
        .unwrap()
        .as_i64()
        .unwrap();
    put(&state, &u, id, 2).await;
    let result = item::use_hero_select_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={id}&HeroIndex={selected}")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(result["HeroResult"]["HeroInfo"]["Star"], s["HeroStar"]);
    let again = item::use_hero_select_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={id}&HeroIndex={selected}")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(again["Result"], "HeroNotSelectable");
    assert_eq!(count(&state, &u, id).await, 1);
}
#[tokio::test]
async fn crafting_spends_table_materials_and_gold_and_rejects_forged_outputs() {
    let (state, u) = setup().await;
    let r = recipe(&state);
    materials(&state, &u, &r, 2).await;
    let bad = craft::craft_item(
        State(state.clone()),
        form(
            &u,
            &format!(
                "SlotIndex=1&CraftIndex={}&ItemIndex=99999999&ItemCount=2",
                r["CraftIndex"]
            ),
        ),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(bad["Result"], "ItemDataNotFound");
    let ok = craft::craft_item(State(state.clone()), craft_form(&u, &r, 2))
        .await
        .unwrap()
        .0;
    assert_eq!(ok["Result"], "Success");
    assert_eq!(
        ok["CurrencyResult"]["AddValue"],
        -2 * item::n(&r, "ReqGold")
    );
    assert_eq!(ok["CraftSlotResult"]["ItemIndex"], 0);
    let output = item::n(&r, "ItemIndex") as i32;
    assert_eq!(
        count(&state, &u, output).await,
        item::n(&r, "ResultItemCount") as i32 * 2
    );
    for m in r["Materials"].as_array().unwrap() {
        assert_eq!(count(&state, &u, item::n(m, "ItemIndex") as i32).await, 0);
    }
    let fail = craft::craft_item(State(state.clone()), craft_form(&u, &r, 1))
        .await
        .unwrap()
        .0;
    assert_eq!(fail["Result"], "NotEnoughMaterial");
}

#[tokio::test]
async fn restored_crafting_all_active_archive_recipes_pay_exact_costs_and_deliver_outputs() {
    let (state,u)=setup().await;
    let archived:Vec<Value>=serde_json::from_str(include_str!("../../../tests/fixtures/client/RestoredCrafting.json")).unwrap();
    assert_eq!(archived.iter().filter(|r|r["IsOpen"]==true).count(),101);
    for recipe in archived.iter().filter(|r|r["IsOpen"]==true) {
        let id=item::n(recipe,"CraftIndex") as i32;
        assert_eq!(&state.tables.inventory.crafts[&id],recipe);
        materials(&state,&u,recipe,1).await;
        crate::db::query("UPDATE user_info SET gold=1000000000 WHERE account_id=$1").bind(u.user_info.account_id).execute(&state.db).await.unwrap();
        let output=item::n(recipe,"ItemIndex") as i32;
        let before=count(&state,&u,output).await;
        let equipment_before:i64=crate::db::query_scalar("SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index=$2").bind(u.user_info.account_id).bind(output).fetch_one(&state.db).await.unwrap();
        let result=craft::craft_item(State(state.clone()),craft_form(&u,recipe,1)).await.unwrap().0;
        assert_eq!(result["Result"],"Success","recipe {id}: {result}");
        let gold:i64=crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
        assert_eq!(gold,1000000000-item::n(recipe,"ReqGold"),"recipe {id}");
        for material in recipe["Materials"].as_array().unwrap() {
            let material_id=item::n(material,"ItemIndex") as i32;
            if material_id!=output {assert_eq!(count(&state,&u,material_id).await,0,"recipe {id}");}
        }
        let is_equipment=state.tables.items.reward_item(output).unwrap().kind=="Equip";
        if is_equipment {
            let after:i64=crate::db::query_scalar("SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index=$2").bind(u.user_info.account_id).bind(output).fetch_one(&state.db).await.unwrap();
            assert_eq!(after-equipment_before,item::n(recipe,"ResultItemCount"),"recipe {id}");
        } else {
            let own_material=recipe["Materials"].as_array().unwrap().iter().filter(|m|item::n(m,"ItemIndex")==output as i64).map(|m|item::n(m,"Count")).sum::<i64>();
            assert_eq!(count(&state,&u,output).await as i64,before as i64-own_material+item::n(recipe,"ResultItemCount"),"recipe {id}");
        }
    }
    let refreshed=login(&state).await;
    for output in [3002,3035,151000,151001,151002,151003] {
        let kind=state.tables.items.reward_item(output).unwrap().kind.as_str();
        if kind=="Equip" {assert!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index=$2").bind(refreshed.user_info.account_id).bind(output).fetch_one(&state.db).await.unwrap()>0);}
        else {assert!(count(&state,&refreshed,output).await>0);}
    }
}

#[tokio::test]
async fn divine_punishment_artifacts_craft_several_at_once_instantly() {
    let (state,u)=setup().await;
    // Dragon's Doomstone, Apocalypsion's Tear, Golem's Fuel, Solenis' Engraving.
    for id in [126,127,128,129] {
        let recipe=state.tables.inventory.crafts[&id].clone();
        assert_eq!(recipe["Countable"],true,"recipe {id}");
        assert_eq!(item::n(&recipe,"ReqTime"),0,"recipe {id}");
        materials(&state,&u,&recipe,3).await;
        crate::db::query("UPDATE user_info SET gold=1000000000 WHERE account_id=$1").bind(u.user_info.account_id).execute(&state.db).await.unwrap();
        let output=item::n(&recipe,"ItemIndex") as i32;
        let equips=|| async {crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index=$2").bind(u.user_info.account_id).bind(output).fetch_one(&state.db).await.unwrap()};
        let before=count(&state,&u,output).await;
        let equip_before=equips().await;
        let result=craft::craft_item(State(state.clone()),craft_form(&u,&recipe,3)).await.unwrap().0;
        assert_eq!(result["Result"],"Success","recipe {id}: {result}");
        assert_eq!(result["CurrencyResult"]["AddValue"],-3*item::n(&recipe,"ReqGold"),"recipe {id}");
        assert_eq!(result["CraftSlotResult"]["ItemIndex"],0,"recipe {id}: the slot stays free");
        // Some artifacts are equipment (one gear row per copy), others stack as items.
        if state.tables.items.reward_item(output).unwrap().kind=="Equip" {
            assert_eq!(equips().await,equip_before+3*item::n(&recipe,"ResultItemCount"),"recipe {id}");
        } else {
            assert_eq!(count(&state,&u,output).await,before+3*item::n(&recipe,"ResultItemCount") as i32,"recipe {id}");
        }
        let material=item::n(&recipe["Materials"][0],"ItemIndex") as i32;
        assert_eq!(count(&state,&u,material).await,0,"recipe {id}");
    }
}

#[tokio::test]
async fn restored_artifact_crafts_reject_missing_materials_forged_outputs_and_retired_recipes() {
    let (state,u)=setup().await;
    for id in [65,106] {
        let recipe=state.tables.inventory.crafts[&id].clone();
        let material=&recipe["Materials"][0];let item_id=item::n(material,"ItemIndex") as i32;
        put(&state,&u,item_id,999).await;
        let result=craft::craft_item(State(state.clone()),craft_form(&u,&recipe,1)).await.unwrap().0;
        assert_eq!(result["Result"],"NotEnoughMaterial");assert_eq!(count(&state,&u,item_id).await,999);
        put(&state,&u,item_id,1000).await;
        let invalid=form(&u,&format!("SlotIndex=1&CraftIndex={id}&ItemIndex=2013&ItemCount=1"));
        assert_eq!(craft::craft_item(State(state.clone()),invalid).await.unwrap().0["Result"],"ItemDataNotFound");
        assert_eq!(count(&state,&u,item_id).await,1000);
    }
    let retired=state.tables.inventory.crafts.values().find(|r|r["IsOpen"]==false).unwrap();
    assert_eq!(craft::craft_item(State(state.clone()),craft_form(&u,retired,1)).await.unwrap().0["Result"],"CraftDataNotOpened");
}
#[tokio::test]
async fn crafting_insufficient_gold_rolls_back_all_materials() {
    let (state, u) = setup().await;
    let r = recipe(&state);
    materials(&state, &u, &r, 1).await;
    crate::db::query("UPDATE user_info SET gold=0 WHERE account_id=$1")
        .bind(u.user_info.account_id)
        .execute(&state.db)
        .await
        .unwrap();
    let result = craft::craft_item(State(state.clone()), craft_form(&u, &r, 1))
        .await
        .unwrap()
        .0;
    assert_eq!(result["Result"], "NotEnoughGold");
    for m in r["Materials"].as_array().unwrap() {
        assert_eq!(
            count(&state, &u, item::n(m, "ItemIndex") as i32).await,
            item::n(m, "Count") as i32
        );
    }
}
#[tokio::test]
async fn timed_crafting_persists_and_cancellation_refunds_recorded_costs() {
    let (mut state, u) = setup().await;
    let mut r = recipe(&state);
    r["ReqTime"] = json!(3600);
    let mut t = state.tables.as_ref().clone();
    Arc::make_mut(&mut t.inventory)
        .crafts
        .insert(item::n(&r, "CraftIndex") as i32, r.clone());
    state.tables = Arc::new(t);
    materials(&state, &u, &r, 1).await;
    let result = craft::craft_item(State(state.clone()), craft_form(&u, &r, 1))
        .await
        .unwrap()
        .0;
    assert_eq!(result["Result"], "Success");
    assert!(result["CraftSlotResult"]["RemainTime"].as_i64().unwrap() > 3500);
    let early = craft::take_craft_item(State(state.clone()), form(&u, "SlotIndex=1"))
        .await
        .unwrap()
        .0;
    assert_eq!(early["Result"], "NotYetCrafted");
    let restarted = AppState::new(state.db.clone(), state.tables.as_ref().clone());
    let again = login(&restarted).await;
    assert_eq!(again.craft_slot_infos[0]["CraftIndex"], r["CraftIndex"]);
    let cancel = craft::cancel_craft_item(State(restarted.clone()), form(&again, "SlotIndex=1"))
        .await
        .unwrap()
        .0;
    assert_eq!(cancel["Result"], "Success");
    assert_eq!(cancel["CurrencyResult"]["AddValue"], r["ReqGold"]);
    for m in r["Materials"].as_array().unwrap() {
        assert_eq!(
            count(&restarted, &again, item::n(m, "ItemIndex") as i32).await,
            item::n(m, "Count") as i32
        );
    }
    assert_ne!(
        craft::cancel_craft_item(State(restarted), form(&again, "SlotIndex=1"))
            .await
            .unwrap()
            .0["Result"],
        "Success"
    );
}
#[tokio::test]
async fn instant_craft_uses_server_time_and_collection_is_once_only() {
    let (mut state, u) = setup().await;
    let mut r = recipe(&state);
    r["ReqTime"] = json!(3600);
    let mut t = state.tables.as_ref().clone();
    Arc::make_mut(&mut t.inventory)
        .crafts
        .insert(item::n(&r, "CraftIndex") as i32, r.clone());
    state.tables = Arc::new(t);
    materials(&state, &u, &r, 1).await;
    let _ = craft::craft_item(State(state.clone()), craft_form(&u, &r, 1))
        .await
        .unwrap();
    let result =
        craft::instant_craft_item(State(state.clone()), form(&u, "SlotIndex=1&RemainTime=0"))
            .await
            .unwrap()
            .0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(result["CurrencyResult"]["AddValue"], -40);
    let collected = craft::take_craft_item(State(state.clone()), form(&u, "SlotIndex=1"))
        .await
        .unwrap()
        .0;
    assert_eq!(collected["Result"], "Success");
    assert_ne!(
        craft::take_craft_item(State(state.clone()), form(&u, "SlotIndex=1"))
            .await
            .unwrap()
            .0["Result"],
        "Success"
    );
}
#[tokio::test]
async fn expansion_accepts_multiple_gear_and_chest_purchases_and_persists_them() {
    let (state, u) = setup().await;
    let account = u.user_info.account_id;
    crate::db::query("UPDATE user_info SET gem=100,pay_gem=2000 WHERE account_id=$1")
        .bind(account).execute(&state.db).await.unwrap();
    let gear = item::extend_equip(State(state.clone()), form(&u, "ReqGem=750"))
        .await.unwrap().0;
    assert_eq!(gear["Result"], "Success");
    assert_eq!(gear["NewInventoryExtend"], 3);
    assert_eq!(gear["CurrencyResult"]["AddValue"], -750);
    let chest = item::extend_chest(State(state.clone()), form(&u, "ReqGem=1000"))
        .await.unwrap().0;
    assert_eq!(chest["Result"], "Success");
    assert_eq!(chest["NewChestExtend"], 2);
    assert_eq!(chest["CurrencyResult"]["AddValue"], -1000);
    let again = login(&state).await;
    assert_eq!(again.user_info.gem, 0);
    assert_eq!(again.user_info.pay_gem, 350);
    let misc = again.misc_info.unwrap();
    assert_eq!(misc.inventory_extend, 3);
    assert_eq!(misc.chest_extend, 2);
}

#[tokio::test]
async fn expansion_totals_cross_price_tiers_without_skipping_or_partial_payment() {
    let (mut state, u) = setup().await;
    let mut tables = state.tables.as_ref().clone();
    // Deliberately unsorted: prices apply to successive extension ranges.
    Arc::make_mut(&mut tables.inventory).extensions = vec![
        json!({"InventoryType":0,"EquipItemExtendCount":5,"EquipItemExtendPrice":300}),
        json!({"InventoryType":0,"EquipItemExtendCount":2,"EquipItemExtendPrice":100}),
    ];
    state.tables = Arc::new(tables);
    crate::db::query("UPDATE inventory_settings SET inventory_extend=1 WHERE account_id=$1")
        .bind(u.user_info.account_id).execute(&state.db).await.unwrap();
    // From count 1, three more extensions cost 100 + 300 + 300.
    let invalid = item::extend_equip(State(state.clone()), form(&u, "ReqGem=600"))
        .await.unwrap().0;
    assert_eq!(invalid["Result"], "ReqGemError");
    let ok = item::extend_equip(State(state.clone()), form(&u, "ReqGem=700"))
        .await.unwrap().0;
    assert_eq!(ok["Result"], "Success");
    assert_eq!(ok["NewInventoryExtend"], 4);
    assert_eq!(ok["CurrencyResult"]["AddValue"], -700);
    assert_eq!(login(&state).await.user_info.gem, 99300);
}

#[tokio::test]
async fn expansion_rejects_bad_totals_and_unaffordable_batches_without_mutation() {
    let (state, u) = setup().await;
    let account = u.user_info.account_id;
    crate::db::query("UPDATE user_info SET gem=100,pay_gem=200 WHERE account_id=$1")
        .bind(account).execute(&state.db).await.unwrap();
    for (price, expected) in [(0,"ReqGemError"),(-250,"ReqGemError"),(251,"ReqGemError"),
                             (2147483648i64,"ReqGemError"),(500,"NotEnoughGem")] {
        let result = item::extend_equip(State(state.clone()), form(&u, &format!("ReqGem={price}")))
            .await.unwrap().0;
        assert_eq!(result["Result"], expected, "price {price}");
        let again = login(&state).await;
        assert_eq!(again.user_info.gem, 100);
        assert_eq!(again.user_info.pay_gem, 200);
        assert_eq!(again.misc_info.unwrap().inventory_extend, 0);
    }
}

#[tokio::test]
async fn expansion_batches_respect_remaining_capacity_and_exact_maximum() {
    let (state, u) = setup().await;
    crate::db::query("UPDATE inventory_settings SET inventory_extend=138 WHERE account_id=$1")
        .bind(u.user_info.account_id).execute(&state.db).await.unwrap();
    assert_eq!(item::extend_equip(State(state.clone()), form(&u,"ReqGem=750"))
        .await.unwrap().0["Result"], "ReqGemError");
    let ok = item::extend_equip(State(state.clone()), form(&u,"ReqGem=500"))
        .await.unwrap().0;
    assert_eq!(ok["Result"], "Success");
    assert_eq!(ok["NewInventoryExtend"], 140);
    assert_eq!(item::extend_equip(State(state.clone()), form(&u,"ReqGem=250"))
        .await.unwrap().0["Result"], "ReqGemError");
    let again = login(&state).await;
    assert_eq!(again.user_info.gem, 99500);
    assert_eq!(again.misc_info.unwrap().inventory_extend, 140);
}

#[tokio::test]
async fn expansion_uses_table_prices_and_preserves_paid_ruby_balance() {
    let (state, u) = setup().await;
    crate::db::query("UPDATE user_info SET gem=100,pay_gem=200 WHERE account_id=$1")
        .bind(u.user_info.account_id)
        .execute(&state.db)
        .await
        .unwrap();
    assert_eq!(
        item::extend_equip(State(state.clone()), form(&u, "ReqGem=1"))
            .await
            .unwrap()
            .0["Result"],
        "ReqGemError"
    );
    let ok = item::extend_equip(State(state.clone()), form(&u, "ReqGem=250"))
        .await
        .unwrap()
        .0;
    assert_eq!(ok["Result"], "Success");
    assert_eq!(ok["NewInventoryExtend"], 1);
    let again = login(&state).await;
    assert_eq!(again.user_info.gem, 0);
    assert_eq!(again.user_info.pay_gem, 50);
    assert_eq!(again.misc_info.unwrap().inventory_extend, 1);
    let slot = craft::add_craft_slot(State(state.clone()), form(&u, "SlotIndex=3"))
        .await
        .unwrap()
        .0;
    assert_eq!(slot["Result"], "Success");
    assert_eq!(slot["CurrencyResult"]["AddValue"], -1500000);
    assert_ne!(
        craft::add_craft_slot(State(state.clone()), form(&u, "SlotIndex=3"))
            .await
            .unwrap()
            .0["Result"],
        "Success"
    );
}
#[tokio::test]
async fn potion_boosters_preserve_named_durations_and_survive_restart() {
    for (id, effects, seconds) in [
        (41010, vec![300001], 1800),
        (41011, vec![200001], 1800),
        (41012, vec![300001], 3600),
        (41013, vec![200001], 3600),
        (41014, vec![300001, 200001], 3600),
        (41110, vec![500003], 3600),
    ] {
        let (state, u) = setup().await;
        put(&state, &u, id, 3).await;
        let response = item::use_potion_item(State(state.clone()),
            form(&u, &format!("ItemIndex={id}&ItemCount=2"))).await.unwrap().0;
        assert_eq!(response["Result"], "Success", "{id}: {response}");
        assert_eq!(count(&state, &u, id).await, 1);
        assert_eq!(response["ItemTimeDurationInfos"].as_array().unwrap().len(), effects.len());
        for effect in &effects {
            let duration: i64 = crate::db::query_scalar("SELECT CAST(CAST(strftime('%s',end_time) AS INTEGER) AS INTEGER)-CAST(CAST(strftime('%s',start_time) AS INTEGER) AS INTEGER) FROM item_boosters WHERE account_id=$1 AND item_index=$2")
                .bind(u.user_info.account_id).bind(effect).fetch_one(&state.db).await.unwrap();
            assert_eq!(duration, seconds * 2, "{id}: effect {effect}");
        }
        let restarted = AppState::new(state.db.clone(), state.tables.as_ref().clone());
        let restored = item::booster_login(&restarted, u.user_info.account_id).await.unwrap();
        assert_eq!(restored.len(), effects.len());
        for effect in effects {
            assert!(restored.iter().any(|r| r["ItemIndex"] == effect));
        }
    }
}

#[tokio::test]
async fn potion_booster_missing_second_definition_rolls_back_the_whole_use() {
    let (mut state, u) = setup().await;
    put(&state, &u, 41014, 1).await;
    let before: i64 = crate::db::query_scalar("SELECT stamina FROM user_info WHERE account_id=$1")
        .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
    let mut tables = state.tables.as_ref().clone();
    Arc::make_mut(&mut tables.inventory).booster_definitions.remove("BOOSTER_EXP_1H");
    state.tables = Arc::new(tables);
    let response = item::use_potion_item(State(state.clone()),
        form(&u, "ItemIndex=41014&ItemCount=1")).await.unwrap().0;
    assert_ne!(response["Result"], "Success");
    assert_eq!(count(&state, &u, 41014).await, 1);
    let after: i64 = crate::db::query_scalar("SELECT stamina FROM user_info WHERE account_id=$1")
        .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
    assert_eq!(after, before);
    assert!(item::booster_login(&state, u.user_info.account_id).await.unwrap().is_empty());
}

#[tokio::test]
async fn day_and_week_boosters_extend_one_timer_in_either_order() {
    let (state, u) = setup().await;
    for (group, ids) in [(110007,[110007,110013]), (110008,[110014,110008])] {
        let mut total = 0;
        let mut first_start = None;
        for id in ids.into_iter().chain(ids.into_iter().rev()) {
            put(&state, &u, id, 1).await;
            total += item::n(&state.tables.inventory.boosters[&id], "Duration");
            let result=item::use_booster_item(State(state.clone()),form(&u,&format!("ItemIndex={id}&ItemCount=1")))
                .await.unwrap().0;
            assert_eq!(result["Result"],"Success","{id}: {result}");
            let timer = &result["ItemTimeDurationInfo"];
            assert_eq!(timer["ItemIndex"], group);
            let parse = |key: &str| chrono::NaiveDateTime::parse_from_str(timer[key].as_str().unwrap(), "%Y-%m-%d %H:%M:%S").unwrap();
            let start = *first_start.get_or_insert_with(|| parse("StartTime"));
            assert_eq!(parse("StartTime"), start);
            assert_eq!((parse("EndTime")-start).num_seconds(),total);
            assert_eq!(count(&state,&u,id).await,0,"Consumes the original inventory item");
        }
    }
    let restored = login(&state).await.item_time_durations;
    assert_eq!(restored.len(),2);
    let ids: Vec<i32> = crate::db::query_scalar("SELECT item_index FROM item_boosters ORDER BY item_index")
        .fetch_all(&state.db).await.unwrap();
    assert_eq!(ids,vec![110007,110008]);
}

#[tokio::test]
async fn legacy_booster_timers_merge_remaining_time_once_and_ignore_expired_aliases() {
    let (state, u) = setup().await;
    let account = u.user_info.account_id;
    let now = state.server_time_str();
    for (id, seconds) in [(110008,3600),(110014,7200),(110007,1800),(110013,-60)] {
        crate::db::query("INSERT INTO item_boosters VALUES($1,$2,$3,datetime($4,$5))")
            .bind(account).bind(id).bind(&now).bind(&now).bind(format!("{seconds:+} seconds"))
            .execute(&state.db).await.unwrap();
    }
    // A second account's legacy data must remain untouched.
    crate::db::query("INSERT INTO item_boosters VALUES($1,110014,$2,datetime($3,'+1 day'))")
        .bind(account+1).bind(&now).bind(&now).execute(&state.db).await.unwrap();
    let restored = item::booster_login(&state,account).await.unwrap();
    assert_eq!(restored.len(),2);
    let gold = restored.iter().find(|r|r["ItemIndex"]==110008).unwrap();
    let start = chrono::NaiveDateTime::parse_from_str(&now,"%Y-%m-%d %H:%M:%S").unwrap();
    let end = chrono::NaiveDateTime::parse_from_str(gold["EndTime"].as_str().unwrap(),"%Y-%m-%d %H:%M:%S").unwrap();
    assert!((10798..=10800).contains(&(end-start).num_seconds()),"{gold}");
    let exp = restored.iter().find(|r|r["ItemIndex"]==110007).unwrap();
    assert_eq!(exp["EndTime"],json!((start+chrono::Duration::seconds(1800)).format("%Y-%m-%d %H:%M:%S").to_string()));
    let restarted = AppState::new(state.db.clone(),state.tables.as_ref().clone());
    assert_eq!(item::booster_login(&restarted,account).await.unwrap(),restored);
    let aliases: Vec<(i64,i32)> = crate::db::query_as("SELECT account_id,item_index FROM item_boosters WHERE item_index IN (110013,110014)")
        .fetch_all(&state.db).await.unwrap();
    assert_eq!(aliases,vec![(account+1,110014)]);
}

#[tokio::test]
async fn booster_groups_stack_with_hot_time_and_potions_without_counting_days_twice() {
    let (state, u) = setup().await;
    let account = u.user_info.account_id;
    for id in [110001,110007,110017,110003,110008,110018,110013,110014] {
        put(&state,&u,id,1).await;
        let response = item::use_booster_item(State(state.clone()),form(&u,&format!("ItemIndex={id}&ItemCount=1"))).await.unwrap().0;
        assert_eq!(response["Result"],"Success","{response}");
    }
    let bonus = crate::api::battle::bonuses::calculate(&mut state.db.acquire().await.unwrap(),&state,account,1).await.unwrap();
    assert_eq!(bonus,(300,300),"Hour, day/week, and Hot Time each add 100%");
    put(&state,&u,41014,1).await;
    let potion = item::use_potion_item(State(state.clone()),form(&u,"ItemIndex=41014&ItemCount=1")).await.unwrap().0;
    assert_eq!(potion["Result"],"Success");
    assert_eq!(potion["ItemTimeDurationInfos"].as_array().unwrap().len(),8);
    assert_eq!(crate::api::battle::bonuses::calculate(&mut state.db.acquire().await.unwrap(),&state,account,1).await.unwrap(),(350,350),"Potion-only effect groups also contribute");
    assert_eq!(crate::api::battle::bonuses::calculate(&mut state.db.acquire().await.unwrap(),&state,account,999).await.unwrap(),(0,0),"Battle restrictions remain enforced");
    crate::db::query("UPDATE item_boosters SET end_time='2000-01-01 00:00:00' WHERE account_id=$1 AND item_index IN (110001,110003)")
        .bind(account).execute(&state.db).await.unwrap();
    assert_eq!(crate::api::battle::bonuses::calculate(&mut state.db.acquire().await.unwrap(),&state,account,1).await.unwrap(),(250,250),"Expired groups stop contributing");
}

#[tokio::test]
async fn unchanged_potions_and_rewards_preserve_boosters_without_reannouncing_them() {
    let (state, u) = setup().await;
    let account = u.user_info.account_id;
    for id in [110001,110008,110018] {
        put(&state,&u,id,1).await;
        assert_eq!(item::use_booster_item(State(state.clone()),form(&u,&format!("ItemIndex={id}&ItemCount=1"))).await.unwrap().0["Result"],"Success");
    }
    let original = item::booster_login(&state,account).await.unwrap();
    for id in [41010,41001] { // Gold stamina potion, then ordinary stamina potion.
        put(&state,&u,id,1).await;
        let response = item::use_potion_item(State(state.clone()),form(&u,&format!("ItemIndex={id}&ItemCount=1"))).await.unwrap().0;
        assert_eq!(response["Result"],"Success","{response}");
        if id == 41010 {
            let snapshot=response["ItemTimeDurationInfos"].as_array().unwrap();
            assert_eq!(snapshot.len(),4);
            for timer in &original { assert!(snapshot.contains(timer),"Unrelated timer lost: {timer}"); }
            assert!(snapshot.iter().any(|r|r["ItemIndex"]==300001));
        } else {
            assert!(response["ItemTimeDurationInfos"].is_null(),"Ordinary potions must neither clear boosters nor replay activation messages");
        }
    }
    let before = item::booster_login(&state,account).await.unwrap();
    for _ in 0..3 {
        let mut tx = state.db.begin().await.unwrap();
        let reward = item::reward_response(&mut tx,&state,account,crate::api::tutorial::Rewards::default()).await.unwrap();
        tx.commit().await.unwrap();
        assert!(reward["ItemTimeDurationInfos"].is_null(),"Repeated reward claims must not announce active boosters again");
        assert_eq!(item::booster_login(&state,account).await.unwrap(),before,"Existing timers remain intact");
    }
}

#[tokio::test]
async fn boosters_persist_extend_and_apply_campaign_bonuses() {
    let (state, u) = setup().await;
    let (&id, b) = state
        .tables
        .inventory
        .boosters
        .iter()
        .find(|(_, b)| {
            item::n(b, "Type") == 1
                && b["IsOnetime"] == false
                && b["BattleTypes"]
                    .as_array()
                    .is_some_and(|v| v.contains(&json!(1)))
        })
        .unwrap();
    put(&state, &u, id, 2).await;
    let one = item::use_booster_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={id}&ItemCount=1")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(one["Result"], "Success");
    let two = item::use_booster_item(
        State(state.clone()),
        form(&u, &format!("ItemIndex={id}&ItemCount=1")),
    )
    .await
    .unwrap()
    .0;
    assert!(
        two["ItemTimeDurationInfo"]["EndTime"].as_str().unwrap()
            > one["ItemTimeDurationInfo"]["EndTime"].as_str().unwrap()
    );
    assert_eq!(
        crate::api::battle::bonuses::calculate(
            &mut state.db.acquire().await.unwrap(),
            &state,
            u.user_info.account_id,
            1
        )
        .await
        .unwrap()
        .1,
        item::n(b, "Value")
    );
    let again = login(&state).await;
    assert_eq!(again.item_time_durations.len(), 1);
    crate::db::query("UPDATE item_boosters SET end_time='2000-01-01 00:00:00'")
        .execute(&state.db)
        .await
        .unwrap();
    assert_eq!(
        crate::api::battle::bonuses::calculate(
            &mut state.db.acquire().await.unwrap(),
            &state,
            u.user_info.account_id,
            1
        )
        .await
        .unwrap(),
        (0, 0)
    );
}

#[tokio::test]
async fn gold_and_timed_loot_boosters_activate_but_onetime_loot_is_not_consumable() {
    let (state, u) = setup().await;
    let (&gold, data) = state
        .tables
        .inventory
        .boosters
        .iter()
        .find(|(_, v)| {
            item::n(v, "Type") == 3
                && v["IsOnetime"] == false
                && v["BattleTypes"]
                    .as_array()
                    .is_some_and(|v| v.contains(&json!(1)))
        })
        .unwrap();
    put(&state, &u, gold, 1).await;
    assert_eq!(
        item::use_booster_item(
            State(state.clone()),
            form(&u, &format!("ItemIndex={gold}&ItemCount=1"))
        )
        .await
        .unwrap()
        .0["Result"],
        "Success"
    );
    assert_eq!(
        crate::api::battle::bonuses::calculate(
            &mut state.db.acquire().await.unwrap(),
            &state,
            u.user_info.account_id,
            1
        )
        .await
        .unwrap()
        .0,
        item::n(data, "Value")
    );
    let loot = *state
        .tables
        .inventory
        .boosters
        .iter()
        .find(|(_, v)| item::n(v, "Type") == 2 && v["IsOnetime"] == false)
        .unwrap()
        .0;
    put(&state, &u, loot, 1).await;
    assert_eq!(
        item::use_booster_item(
            State(state.clone()),
            form(&u, &format!("ItemIndex={loot}&ItemCount=1"))
        )
        .await
        .unwrap()
        .0["Result"],
        "Success"
    );
    assert_eq!(count(&state, &u, loot).await, 0);
    let onetime = *state.tables.inventory.boosters.iter()
        .find(|(_,v)| item::n(v,"Type")==2 && v["IsOnetime"]==true).unwrap().0;
    put(&state,&u,onetime,1).await;
    assert_ne!(item::use_booster_item(State(state.clone()),form(&u,&format!("ItemIndex={onetime}&ItemCount=1")))
        .await.unwrap().0["Result"],"Success");
    assert_eq!(count(&state,&u,onetime).await,1);
}

#[tokio::test]
async fn rune_dismantling_uses_grade_yields_and_obeys_locks() {
    let (state, u) = setup().await;
    let (&id, rune) = state
        .tables
        .inventory
        .items
        .iter()
        .find(|(_, v)| {
            item::n(v, "Type") == 2
                && state
                    .tables
                    .inventory
                    .rune_breaks
                    .contains_key(&(item::n(v, "Grade") as i32))
        })
        .unwrap();
    put(&state, &u, id, 2).await;
    let _ = item::set_lock_rune_item(
        State(state.clone()),
        form(&u, &format!("RuneItemIndex={id}&Locked=1")),
    )
    .await
    .unwrap();
    let body = format!("ItemIndices=[{id}]&Counts=[2]&EquipItemSlotIndices=[]");
    assert_eq!(
        item::break_rune(State(state.clone()), form(&u, &body))
            .await
            .unwrap()
            .0["Result"],
        "LockedItemExists"
    );
    let _ = item::set_lock_rune_item(
        State(state.clone()),
        form(&u, &format!("RuneItemIndex={id}&Locked=0")),
    )
    .await
    .unwrap();
    let broken = item::break_rune(State(state.clone()), form(&u, &body))
        .await
        .unwrap()
        .0;
    assert_eq!(broken["Result"], "Success");
    assert_eq!(count(&state, &u, id).await, 0);
    let drop = &state.tables.inventory.rune_breaks[&(item::n(rune, "Grade") as i32)][0];
    assert!(broken["ItemResults"][0]["AddCount"].as_i64().unwrap() >= item::n(drop, "Min") * 2);
}

#[tokio::test]
async fn equipment_storage_and_sales_check_ownership_equipped_state_and_locks() {
    let (state, u) = setup().await;
    let id = *state
        .tables
        .inventory
        .items
        .iter()
        .find(|(_, v)| {
            item::n(v, "Type") == 1 && v["NotForSale"] == false && item::n(v, "SellGold") > 0
        })
        .unwrap()
        .0;
    let slot = crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES ($1,$2) RETURNING slot_index")
        .bind(u.user_info.account_id)
        .bind(id)
        .fetch_one(&state.db)
        .await
        .unwrap()
        ;
    crate::db::query("UPDATE heroes SET equip_item_slot_index_1=$1 WHERE account_id=$2 AND hero_index=1")
        .bind(slot)
        .bind(u.user_info.account_id)
        .execute(&state.db)
        .await
        .unwrap();
    assert_ne!(
        item::set_chest(
            State(state.clone()),
            form(&u, &format!("EquipItemSlotIndex=[{slot}]"))
        )
        .await
        .unwrap()
        .0["Result"],
        "Success"
    );
    assert_eq!(
        item::sell_equip(
            State(state.clone()),
            form(&u, &format!("EquipItemSlotIndices=[{slot}]"))
        )
        .await
        .unwrap()
        .0["Result"],
        "Equipped"
    );
    crate::db::query("UPDATE heroes SET equip_item_slot_index_1=0 WHERE account_id=$1")
        .bind(u.user_info.account_id)
        .execute(&state.db)
        .await
        .unwrap();
    assert_eq!(
        item::set_chest(
            State(state.clone()),
            form(&u, &format!("EquipItemSlotIndex=[{slot}]"))
        )
        .await
        .unwrap()
        .0["Result"],
        "Success"
    );
    let again = login(&state).await;
    assert_eq!(
        again
            .equip_items
            .iter()
            .find(|e| e.slot_index as i64 == slot)
            .unwrap()
            .inventory_type,
        1
    );
    let result = item::unset_chest(
        State(state.clone()),
        form(&u, &format!("EquipItemSlotIndex=[{slot}]")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result["UnequippedSlotIndexInChest"], json!([slot]));
    let _ = item::set_lock_equip_item(
        State(state.clone()),
        form(&u, &format!("EquipItemSlotIndex={slot}&Locked=1")),
    )
    .await
    .unwrap();
    assert_eq!(
        item::sell_equip(
            State(state.clone()),
            form(&u, &format!("EquipItemSlotIndices=[{slot}]"))
        )
        .await
        .unwrap()
        .0["Result"],
        "LockedEquipItemExists"
    );
    let _ = item::set_lock_equip_item(
        State(state.clone()),
        form(&u, &format!("EquipItemSlotIndex={slot}&Locked=0")),
    )
    .await
    .unwrap();
    let result = item::sell_equip(
        State(state.clone()),
        form(&u, &format!("EquipItemSlotIndices=[{slot}]")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(
        result["CurrencyResult"]["AddValue"],
        state.tables.inventory.items[&id]["SellGold"]
    );
}

#[tokio::test]
async fn selling_a_full_expanded_bag_succeeds_in_one_request() {
    // A fully expanded bag holds 1400 pieces and the client sends every
    // selected piece in one request; 1100 used to fail with HTTP 400.
    let (state, u) = setup().await;
    let a = u.user_info.account_id;
    let (&id, item) = state
        .tables
        .inventory
        .items
        .iter()
        .find(|(_, v)| {
            item::n(v, "Type") == 1 && v["NotForSale"] == false && item::n(v, "SellGold") > 0
        })
        .unwrap();
    let slots: Vec<i64> = crate::db::query_scalar(
        "WITH RECURSIVE seq(g) AS (SELECT 1 UNION ALL SELECT g+1 FROM seq WHERE g<1400) INSERT INTO equip_items(account_id,item_index) SELECT $1,$2 FROM seq RETURNING slot_index",
    )
    .bind(a)
    .bind(id)
    .fetch_all(&state.db)
    .await
    .unwrap();
    let preset = json!([{"HeroIndex":1,"EquipItemSlotIndex":[slots[7],0],"EquipItemUid":["x",""],"EquipItemRunePage":[1,0]}]);
    crate::db::query("INSERT INTO hero_presets(account_id,storage_key,data) VALUES($1,'bulk',$2)")
        .bind(a)
        .bind(preset.to_string())
        .execute(&state.db)
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let result = item::sell_equip(
        State(state.clone()),
        form(&u, &format!("EquipItemSlotIndices={}", json!(slots))),
    )
    .await
    .unwrap()
    .0;
    eprintln!("sold 1400 pieces in {:?}", started.elapsed());
    assert_eq!(result["Result"], "Success", "{result}");
    assert_eq!(
        result["CurrencyResult"]["AddValue"],
        item::n(item, "SellGold") * 1400
    );
    let left: i64 = crate::db::query_scalar("SELECT count(*) FROM equip_items WHERE account_id=$1 AND slot_index IN (SELECT value FROM json_each($2))")
        .bind(a)
        .bind(json!(slots).to_string())
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
    let saved: String = crate::db::query_scalar("SELECT data FROM hero_presets WHERE account_id=$1 AND storage_key='bulk'")
        .bind(a)
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&saved).unwrap()[0]["EquipItemSlotIndex"], json!([0, 0]));
}

#[tokio::test]
async fn equipment_option_selection_validates_options_and_persists_them() {
    let (state, u) = setup().await;
    let (&ticket, selector) = state
        .tables
        .inventory
        .equipment_selectors
        .iter()
        .find(|(_, s)| item::n(s, "SelectOptionCount") == 1 && s["SelectUniqueOption"] == false)
        .unwrap();
    let target = selector["ItemIndices"][0].as_i64().unwrap() as i32;
    let eq = &state.tables.inventory.equipment[&target];
    let group = eq["OptionGroupIndex"][0].as_i64().unwrap() as i32;
    let option = state.tables.inventory.option_groups[&group][0];
    put(&state, &u, ticket, 2).await;
    let bad=item::use_equip_option_select_item(State(state.clone()),form(&u,&format!("ItemIndex={ticket}&ItemCount=1&EquipOptionItemIndex={target}&EquipOptionIndices=[99999999]&EquipExtraOptionIndices=[0]"))).await.unwrap().0;
    assert_ne!(bad["Result"], "Success");
    assert_eq!(count(&state, &u, ticket).await, 2);
    let result=item::use_equip_option_select_item(State(state.clone()),form(&u,&format!("ItemIndex={ticket}&ItemCount=1&EquipOptionItemIndex={target}&EquipOptionIndices=[{option}]&EquipExtraOptionIndices=[0]"))).await.unwrap().0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(result["EquipItemResults"][0]["OptionIndex1"], option);
    let again = login(&state).await;
    assert_eq!(again.equip_items[0].option_index_1, option);
}

#[tokio::test]
async fn gear_tickets_accept_native_repeated_options_and_preserve_duplicates() {
    let (state, u) = setup().await;
    // Pre-Doomsday T8 Legendary and two-option Technomagic selectors.
    for ticket in [2833, 2826] {
        let selector = &state.tables.inventory.equipment_selectors[&ticket];
        let target = selector["ItemIndices"][0].as_i64().unwrap() as i32;
        let data = &state.tables.inventory.equipment[&target];
        assert_eq!(data["EnableDuplicationOption"], true);
        let group = data["OptionGroupIndex"][0].as_i64().unwrap() as i32;
        let option = state.tables.inventory.option_groups[&group][0];
        let required = item::n(selector, "SelectOptionCount") as usize;
        let mut fields = format!("ItemIndex={ticket}&ItemCount=1&EquipOptionItemIndex={target}");
        // Native WWWForm repeats the key, including identical values. It sends
        // a scalar zero for the unused extra-option slot on ordinary tickets.
        for _ in 0..required { fields.push_str(&format!("&EquipOptionIndices={option}")); }
        if selector["SelectUniqueOption"] == true {
            let group = data["UniqueOptionGroupIndex"][0].as_i64().unwrap() as i32;
            fields.push_str(&format!("&EquipExtraOptionIndices={}", state.tables.inventory.option_groups[&group][0]));
        } else {
            fields.push_str("&EquipExtraOptionIndices=0");
        }
        put(&state, &u, ticket, 1).await;
        let result = item::use_equip_option_select_item(State(state.clone()), form(&u, &fields)).await.unwrap().0;
        assert_eq!(result["Result"], "Success", "ticket {ticket}: {result}");
        assert_eq!(count(&state, &u, ticket).await, 0);
        let gear = &result["EquipItemResults"][0];
        for slot in 1..=required { assert_eq!(gear[format!("OptionIndex{slot}")], option); }
        let stored: String = crate::db::query_scalar("SELECT json_array(option_index_1,option_index_2,option_index_3,option_index_4) FROM equip_items WHERE account_id=$1 AND slot_index=$2")
            .bind(u.user_info.account_id).bind(gear["SlotIndex"].as_i64().unwrap()).fetch_one(&state.db).await.unwrap();
        let stored: Vec<i32> = serde_json::from_str(&stored).unwrap();
        assert!(stored[..required].iter().all(|id| *id == option));
    }
}

#[tokio::test]
async fn gear_tickets_all_definitions_accept_native_and_json_forms() {
    use crate::models::equip::EquipItemInfo;
    let (state, u) = setup().await;
    // This archive table also contains Soulstone and other non-gear selectors,
    // which use different native endpoints and are outside gear redemption.
    let mut tickets: Vec<_> = state.tables.inventory.equipment_selectors.iter()
        .filter(|(_, selector)| selector["ItemIndices"].as_array().unwrap().iter()
            .all(|id| state.tables.inventory.equipment.contains_key(&(id.as_i64().unwrap() as i32))))
        .map(|(ticket, _)| *ticket).collect();
    tickets.sort_unstable();
    assert_eq!(tickets.len(), 460);
    for ticket in tickets {
        let selector = &state.tables.inventory.equipment_selectors[&ticket];
        let target = selector["ItemIndices"][0].as_i64().unwrap() as i32;
        let data = &state.tables.inventory.equipment[&target];
        let required = item::n(selector, "SelectOptionCount").min(item::n(data, "OptionCount")) as usize;
        let mut generated = EquipItemInfo::new(0, target, 0, state.server_time_str());
        item::make_options(&state, target, &mut generated, &[]).unwrap();
        let options = [generated.option_index_1, generated.option_index_2, generated.option_index_3, generated.option_index_4][..required].to_vec();
        let extra = if selector["SelectUniqueOption"] == true {
            let group = data["UniqueOptionGroupIndex"][0].as_i64().unwrap() as i32;
            vec![state.tables.inventory.option_groups[&group][0]]
        } else { vec![0] };
        put(&state, &u, ticket, 2).await;
        let option_ticket = item::n(&state.tables.inventory.items[&ticket], "Type") == 27;
        for native in [true, false] {
            let key = if option_ticket { "EquipOptionItemIndex" } else { "WeaponUniqueItemIndex" };
            let mut fields = format!("ItemIndex={ticket}&ItemCount=1&{key}={target}");
            if option_ticket {
                if native {
                    // An empty native array contributes no form fields.
                    for id in &options { fields.push_str(&format!("&EquipOptionIndices={id}")); }
                    for id in &extra { fields.push_str(&format!("&EquipExtraOptionIndices={id}")); }
                } else {
                    fields.push_str(&format!("&EquipOptionIndices={}&EquipExtraOptionIndices={}", json!(options), json!(extra)));
                }
            }
            let result = if option_ticket {
                item::use_equip_option_select_item(State(state.clone()), form(&u, &fields)).await.unwrap().0
            } else {
                item::use_weapon_unique_select_item(State(state.clone()), form(&u, &fields)).await.unwrap().0
            };
            assert_eq!(result["Result"], "Success", "ticket={ticket}, native={native}: {result}");
            let gear = &result["EquipItemResults"][0];
            assert_eq!(gear["ItemIndex"], target);
            assert_eq!(gear["Star"], selector["Star"]);
            assert_eq!(gear["Level"], selector["Level"]);
            for (slot, id) in options.iter().enumerate() { assert_eq!(gear[format!("OptionIndex{}", slot + 1)], *id); }
            if selector["SelectUniqueOption"] == true { assert_eq!(gear["ExtraOptionIndex1"], extra[0]); }
            // Keep this catalog sweep independent of inventory capacity.
            crate::db::query("DELETE FROM equip_items WHERE account_id=$1").bind(u.user_info.account_id).execute(&state.db).await.unwrap();
        }
        assert_eq!(count(&state, &u, ticket).await, 0);
    }
}

#[tokio::test]
async fn gear_tickets_invalid_selections_roll_back_without_consuming_tickets() {
    let (state, u) = setup().await;
    // This selector includes gear whose archive explicitly forbids duplicates.
    let ticket = 2502;
    let target = 60028;
    let data = &state.tables.inventory.equipment[&target];
    assert_eq!(data["EnableDuplicationOption"], false);
    let required = item::n(&state.tables.inventory.equipment_selectors[&ticket], "SelectOptionCount")
        .min(item::n(data, "OptionCount")) as usize;
    assert!(required > 1);
    let group = data["OptionGroupIndex"][0].as_i64().unwrap() as i32;
    let option = state.tables.inventory.option_groups[&group][0];
    put(&state, &u, ticket, 2).await;
    let repeated = std::iter::repeat_n(format!("&EquipOptionIndices={option}"), required).collect::<String>();
    let selected = std::iter::repeat_n(option, required).collect::<Vec<_>>();
    let cases = [
        ("".to_string(), "NotCorrectOptionCount"),
        (format!("&EquipOptionIndices={option}"), "NotCorrectOptionCount"),
        (format!("{repeated}&EquipOptionIndices=0"), "NotCorrectOptionCount"),
        ("&EquipOptionIndices=invalid".to_string(), "NotCorrectOptionCount"),
        (format!("&EquipOptionIndices={}", json!(vec![0; required])), "NotCorrectOptionCount"),
        (format!("&EquipOptionIndices={}", json!(vec![-1; required])), "NotCorrectOptionCount"),
        (format!("&EquipOptionIndices={}", json!(vec![i32::MAX; required])), "NoAvailableOption"),
        (repeated, "NoAvailableOption"),
        (format!("&EquipOptionIndices={}", json!(selected)), "NoAvailableOption"),
    ];
    for (options, expected) in cases {
        let result = item::use_equip_option_select_item(State(state.clone()),
            form(&u, &format!("ItemIndex={ticket}&ItemCount=1&EquipOptionItemIndex={target}{options}&EquipExtraOptionIndices=0")))
            .await.unwrap().0;
        assert_eq!(result["Result"], expected, "{result}");
        assert_eq!(count(&state, &u, ticket).await, 2);
        let gear: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM equip_items WHERE account_id=$1")
            .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
        assert_eq!(gear, 0);
    }
}

#[tokio::test]
async fn dismantle_material_rewards_and_locked_reward_stacks_keep_correct_counts() {
    let (state, u) = setup().await;
    let (&id, _) = state
        .tables
        .inventory
        .break_rewards
        .iter()
        .find(|(i, _)| {
            state
                .tables
                .inventory
                .items
                .get(i)
                .is_some_and(|d| d["Breakable"] == true)
        })
        .unwrap();
    put(&state, &u, id, 2).await;
    let result = item::break_item(
        State(state.clone()),
        form(&u, &format!("ItemIndices=[{id}]&Counts=[2]")),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(count(&state, &u, id).await, 0);
    assert!(
        !result["ItemResults"].as_array().unwrap().is_empty()
            || !result["CurrencyResults"].as_array().unwrap().is_empty()
    );
}

#[tokio::test]
async fn equipping_rejects_another_players_item_and_chest_items() {
    let (state, u) = setup().await;
    let other = user::test_login(
        State(state.clone()),
        Bytes::from_static(b"LoginId=inventory-other"),
    )
    .await
    .unwrap()
    .0;
    let slot = crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES ($1,1001) RETURNING slot_index")
        .bind(other.user_info.account_id)
        .fetch_one(&state.db)
        .await
        .unwrap()
        ;
    let fields = format!("HeroIndex=1&HeroPartIndex=[1]&EquipItemSlotIndex=[{slot}]");
    assert!(
        crate::api::inventory::equip::set_equip(State(state.clone()), form(&u, &fields))
            .await
            .is_err()
    );
    crate::db::query("UPDATE equip_items SET account_id=$1,inventory_type=1 WHERE slot_index=$2")
        .bind(u.user_info.account_id)
        .bind(slot)
        .execute(&state.db)
        .await
        .unwrap();
    assert!(
        crate::api::inventory::equip::set_equip(State(state.clone()), form(&u, &fields))
            .await
            .is_err()
    );
    crate::db::query("UPDATE equip_items SET inventory_type=0 WHERE slot_index=$1")
        .bind(slot)
        .execute(&state.db)
        .await
        .unwrap();
    assert_eq!(
        crate::api::inventory::equip::set_equip(State(state.clone()), form(&u, &fields))
            .await
            .unwrap()
            .0
            .result,
        "Success"
    );
    assert!(
        item::get_inventory(State(state), Bytes::from_static(b"SessionKey=invalid"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn inventory_consumption_serializes_on_separate_connections() {
    let (template, _) = setup().await;
    let pool = crate::database::test_pool().await;
    let state = AppState::new(pool.clone(), template.tables.as_ref().clone());
    let u = login(&state).await;
    let (id, p) = potion(&state, 1);
    put(&state, &u, id, 1).await;
    let body = format!("ItemIndex={id}&ItemCount=1");
    let (a, b) = tokio::join!(
        item::use_potion_item(State(state.clone()), form(&u, &body)),
        item::use_potion_item(State(state.clone()), form(&u, &body))
    );
    assert_eq!(
        [a.unwrap().0, b.unwrap().0]
            .iter()
            .filter(|v| v["Result"] == "Success")
            .count(),
        1
    );
    let stamina: i64 = crate::db::query_scalar("SELECT stamina FROM user_info WHERE account_id=$1")
        .bind(u.user_info.account_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        stamina,
        u.user_info.stamina as i64 + item::n(&p, "ActionValue")
    );
    // A restarted server still sees the consumed item.
    let pool = crate::database::reconnect(pool).await;
    let state = AppState::new(pool, template.tables.as_ref().clone());
    assert_eq!(count(&state, &u, id).await, 0);
}

#[tokio::test]
async fn soul_stone_selectors_use_stackable_response_and_cannot_fake_equipment() {
    let (state, u) = setup().await;
    put(&state, &u, 5044, 1).await;
    let wrong = item::use_weapon_unique_select_item(
        State(state.clone()),
        form(
            &u,
            "ItemIndex=5044&ItemCount=1&WeaponUniqueItemIndex=111001",
        ),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(wrong["Result"], "WeaponUniqueNotSelectable");
    assert_eq!(count(&state, &u, 5044).await, 1);
    let selected = item::use_package_select_item(
        State(state.clone()),
        form(&u, "ItemIndex=5044&ItemCount=1&SelectItemIndex=111001"),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(selected["Result"], "Success");
    assert_eq!(selected["RewardItemResult"]["ItemIndex"], 111001);
    assert_eq!(count(&state, &u, 5044).await, 0);
    assert_eq!(count(&state, &u, 111001).await, 1);
}

#[tokio::test]
async fn kings_pass_artifacts_are_selectable_from_normal_and_lua_tickets_only() {
    let (s,u)=setup().await;
    let resource:Value=serde_json::from_str(include_str!("../../../tests/fixtures/client/ArtifactSelectorPools.json")).unwrap();
    for ticket in [3030,2013] {
        let pool=&s.tables.inventory.equipment_selectors[&ticket]["ItemIndices"];
        let client=resource.as_array().unwrap().iter().find(|row|row["ItemIndex"]==ticket).unwrap();
        assert_eq!(*pool,client["Choices"],"Client/server selector pools must agree");
        put(&s,&u,ticket,3).await;
        let denied=item::use_weapon_unique_select_item(State(s.clone()),form(&u,
            &format!("ItemIndex={ticket}&ItemCount=1&WeaponUniqueItemIndex=150999"))).await.unwrap().0;
        assert_ne!(denied["Result"],"Success");
        assert_eq!(count(&s,&u,ticket).await,3);
        for selected in [150900,150901,150902] {
            assert_eq!(pool.as_array().unwrap().iter().filter(|v|**v==selected).count(),1);
            let result=item::use_weapon_unique_select_item(State(s.clone()),form(&u,
                &format!("ItemIndex={ticket}&ItemCount=1&WeaponUniqueItemIndex={selected}"))).await.unwrap().0;
            assert_eq!(result["Result"],"Success","{result}");
            assert_eq!(result["EquipItemResults"][0]["ItemIndex"],selected);
            assert_eq!(result["EquipItemResults"][0]["Star"],0);
        }
        assert_eq!(count(&s,&u,ticket).await,0);
    }
    for (ticket,pool) in &s.tables.inventory.equipment_selectors {
        if [3030,2013].contains(ticket) {continue;}
        assert!(!pool["ItemIndices"].as_array().unwrap().iter().any(|v|[150900,150901,150902].iter().any(|id|*v==*id)),"Unrelated ticket changed: {ticket}");
    }
}

#[tokio::test]
async fn restored_selectors_grant_late_hero_weapons_treasures_and_souls() {
    let (s, u) = setup().await;
    // The archived normal UW ticket excludes NPC-only weapons. Universal
    // treasure/soul selectors keep their separate archived pools.
    // Both also offer Maya's and Siegfried's weapon and four treasures, enabled by SPRK.
    assert_eq!(s.tables.inventory.equipment_selectors[&2000]["ItemIndices"].as_array().unwrap().len(), 93);
    assert!(!s.tables.inventory.equipment_selectors[&2000]["ItemIndices"].as_array().unwrap().contains(&json!(1111)));
    assert!(s.tables.inventory.equipment_selectors[&2000]["ItemIndices"].as_array().unwrap().contains(&json!(1014)));
    assert_eq!(s.tables.inventory.equipment_selectors[&2017]["ItemIndices"].as_array().unwrap().len(), 416);
    for maya in [101014, 102014, 103014, 104014] {
        assert!(s.tables.inventory.equipment_selectors[&2017]["ItemIndices"].as_array().unwrap().contains(&json!(maya)));
    }
    for (ticket, selected) in [(2000, 1083), (2017, 104111)] {
        put(&s, &u, ticket, 1).await;
        let bad = item::use_weapon_unique_select_item(State(s.clone()), form(&u,
            &format!("ItemIndex={ticket}&ItemCount=1&WeaponUniqueItemIndex=1111"))).await.unwrap().0;
        assert_ne!(bad["Result"], "Success");
        assert_eq!(count(&s, &u, ticket).await, 1);
        let result = item::use_weapon_unique_select_item(State(s.clone()), form(&u,
            &format!("ItemIndex={ticket}&ItemCount=1&WeaponUniqueItemIndex={selected}"))).await.unwrap().0;
        assert_eq!(result["Result"], "Success", "{result}");
        assert_eq!(result["EquipItemResults"][0]["ItemIndex"], selected);
        assert_eq!(count(&s, &u, ticket).await, 0);
    }
    put(&s, &u, 5001, 1).await;
    let result = item::use_package_select_item(State(s.clone()), form(&u,
        "ItemIndex=5001&ItemCount=1&SelectItemIndex=111083")).await.unwrap().0;
    assert_eq!(result["Result"], "Success", "{result}");
    assert_eq!(count(&s, &u, 111083).await, 1);
    assert_eq!(count(&s, &u, 5001).await, 0);
    // Class selectors stay class-bound; named fallen-hero selectors stay narrow.
    let knight = s.tables.inventory.selectors[&5010]["ItemIndices"].as_array().unwrap();
    assert!(knight.contains(&json!(111093)));
    assert!(!knight.contains(&json!(111085)));
    assert_eq!(s.tables.inventory.equipment_selectors[&5031]["ItemIndices"], json!([111084,111085]));
}

#[tokio::test]
async fn auto_equip_preserves_all_native_slot_pairs() {
    let (state, u) = setup().await;
    let mut slots = vec![];
    for item in [50001, 60001, 70002, 80002] {
        let slot = crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES ($1,$2) RETURNING slot_index")
            .bind(u.user_info.account_id).bind(item).fetch_one(&state.db).await.unwrap();
        slots.push(slot);
    }
    let mut args = "HeroIndex=1".to_string();
    for (part, slot) in [1,2,3,4].iter().zip(&slots) {
        args += &format!("&HeroPartIndex={part}&EquipItemSlotIndex={slot}");
    }
    let response = super::equip::set_equip(State(state.clone()), form(&u, &args)).await.unwrap().0;
    assert_eq!(response.result, "Success");
    assert_eq!(response.equipped_slot_index, slots.iter().map(|v| *v as i32).collect::<Vec<_>>());
    let saved: (i64,i64,i64,i64) = crate::db::query_as("SELECT equip_item_slot_index_1,equip_item_slot_index_2,equip_item_slot_index_3,equip_item_slot_index_4 FROM heroes WHERE account_id=$1 AND hero_index=1")
        .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
    assert_eq!(saved,(slots[0],slots[1],slots[2],slots[3]));
    let malformed = args + "&HeroPartIndex=4";
    assert!(super::equip::set_equip(State(state.clone()), form(&u, &malformed)).await.is_err());
}

#[tokio::test]
async fn native_equip_replacement_preserves_other_parts_and_accepts_slot_ten() {
    let (state, u) = setup().await;
    let mut slots = Vec::new();
    for _ in 0..11 {
        slots.push(crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES ($1,50001) RETURNING slot_index")
            .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap() as i32);
    }
    for part in 1..=10 {
        let response = super::equip::set_equip(State(state.clone()), form(&u,
            &format!("HeroIndex=1&HeroPartIndex={part}&EquipItemSlotIndex={}", slots[part-1])))
            .await.unwrap().0;
        assert!(response.un_equipped_slot_index.is_empty());
    }
    let response = super::equip::set_equip(State(state.clone()), form(&u,
        &format!("HeroIndex=1&HeroPartIndex=5&EquipItemSlotIndex={}", slots[10])))
        .await.unwrap().0;
    assert_eq!(response.un_equipped_slot_index, vec![slots[4]]);
    slots[4] = slots[10];
    for part in 1..=10 {
        let saved: i32 = crate::db::query_scalar(sqlx::AssertSqlSafe(format!("SELECT equip_item_slot_index_{part} FROM heroes WHERE account_id=$1 AND hero_index=1")))
            .bind(u.user_info.account_id).fetch_one(&state.db).await.unwrap();
        assert_eq!(saved, slots[part-1], "part {part}");
    }
    assert!(super::equip::set_equip(State(state.clone()), form(&u,
        &format!("HeroIndex=1&HeroPartIndex=0&EquipItemSlotIndex={}", slots[0])))
        .await.is_err());
}


#[tokio::test]
async fn battle_overflow_mail_preserves_equipment_and_full_claim_is_atomic() {
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    let base=s.tables.inventory.constant("EquipItemMaxCount",280);
    let mut tx=s.db.begin().await.unwrap();
    for _ in 0..base {
        crate::db::query("INSERT INTO equip_items(account_id,item_index) VALUES($1,1001)").bind(a).execute(&mut *tx).await.unwrap();
    }
    let slot: i64 =
        crate::db::query_scalar("SELECT MIN(slot_index) FROM equip_items WHERE account_id=$1")
            .bind(a)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    crate::db::query("UPDATE heroes SET equip_item_slot_index_1=$1 WHERE account_id=$2")
        .bind(slot)
        .bind(a)
        .execute(&mut *tx)
        .await
        .unwrap();
    item::capacity(&mut tx, &s, a, 0, 1).await.unwrap(); // Equipped weapons do not fill the bag.
    let mut r = crate::api::tutorial::Rewards {
        mail_overflow: true,
        ..Default::default()
    };
    item::give(
        &mut tx,
        &s,
        a,
        ItemGrant {
            index: 1001,
            count: 3,
            star: 3,
            custom: 0,
        },
        &mut r,
    )
    .await
    .unwrap();
    assert_eq!(r.equipment.len(), 1);
    let (id,raw):(i64,String)=crate::db::query_as("SELECT mail_id,reward_equipment FROM mails WHERE account_id=$1 AND title='Battle equipment rewards'").bind(a).fetch_one(&mut *tx).await.unwrap();
    let eq:Vec<crate::models::equip::EquipItemInfo>=serde_json::from_str(&raw).unwrap();
    assert_eq!(eq.len(),2); assert!(eq.iter().all(|e|e.star==3 && e.item_index==1001));
    tx.commit().await.unwrap();
    let req=format!("MailIndex={id}");
    let fail=crate::api::community::mail::receive_mail(State(s.clone()),form(&u,&req)).await.unwrap().0;
    assert_eq!(fail["Result"],"Fail");
    assert!(fail["InternalErrorMessage"].as_str().unwrap().contains("Equipment bag is full"));
    let bulk_fail=crate::api::community::mail::receive_all_mail(State(s.clone()),form(&u,"MaxCount=50")).await.unwrap().0;
    assert_eq!(bulk_fail["InternalErrorMessage"],fail["InternalErrorMessage"]);
    assert_eq!(crate::db::query_scalar::<i64>("SELECT is_received FROM mails WHERE mail_id=$1").bind(id).fetch_one(&s.db).await.unwrap(),0);
    crate::db::query("INSERT INTO inventory_settings(account_id,inventory_extend) VALUES($1,1) ON CONFLICT(account_id) DO UPDATE SET inventory_extend=1").bind(a).execute(&s.db).await.unwrap();
    let ok=crate::api::community::mail::receive_mail(State(s.clone()),form(&u,&req)).await.unwrap().0;
    assert_eq!(ok["Result"],"Success");
    assert_eq!(ok["MailReceiveResult"]["EquipItemResults"].as_array().unwrap().len(),2);
    for (expected, actual) in eq.iter().zip(ok["MailReceiveResult"]["EquipItemResults"].as_array().unwrap()) {
        let mut expected = serde_json::to_value(expected).unwrap();
        for key in ["SlotIndex", "Uid", "CreatedTime"] { expected[key] = actual[key].clone(); }
        assert_eq!(&expected, actual);
    }
    assert_ne!(crate::api::community::mail::receive_mail(State(s.clone()),form(&u,&req)).await.unwrap().0["Result"],"Success");
}

#[tokio::test]
async fn native_batch_sales_remove_every_selection_and_persist_across_login() {
    let (state,u)=setup().await;
    let account=u.user_info.account_id;
    let (&id, data)=state.tables.inventory.items.iter().find(|(_,v)|
        item::n(v,"Type")==1 && v["NotForSale"]==false && item::n(v,"SellGold")>0).unwrap();
    let mut slots=Vec::new();
    for _ in 0..150 {
        slots.push(crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES ($1,$2) RETURNING slot_index")
            .bind(account).bind(id).fetch_one(&state.db).await.unwrap());
    }
    let before: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1")
        .bind(account)
        .fetch_one(&state.db)
        .await
        .unwrap();
    let result = item::sell_equip(
        State(state.clone()),
        form(
            &u,
            &slots
                .iter()
                .map(|slot| format!("EquipItemSlotIndices={slot}"))
                .collect::<Vec<_>>()
                .join("&")
                .to_string(),
        ),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result["Result"], "Success", "{result}");
    assert_eq!(
        result["CurrencyResult"]["AddValue"],
        item::n(data, "SellGold") * 150
    );
    let again = login(&state).await;
    assert!(again
        .equip_items
        .iter()
        .all(|eq| !slots.contains(&(eq.slot_index as i64))));
    assert_eq!(
        again.user_info.gold as i64,
        before + item::n(data, "SellGold") * 150
    );
}

#[tokio::test]
async fn native_item_batch_sales_keep_item_count_pairing_and_rollback_invalid_entries() {
    let (state,u)=setup().await;
    let ids:Vec<_>=state.tables.inventory.items.iter().filter(|(_,v)|
        item::n(v,"Type")==2 && v["NotForSale"]==false && item::n(v,"SellGold")>0).take(2).map(|(&id,_)|id).collect();
    assert_eq!(ids.len(),2);
    for id in &ids {put(&state,&u,*id,5).await;}
    let fail=item::sell_item(State(state.clone()),form(&u,&format!(
        "ItemIndices={}&ItemIndices={}&ItemCount=2&ItemCount=6",ids[0],ids[1]))).await.unwrap().0;
    assert_ne!(fail["Result"],"Success");
    for id in &ids {assert_eq!(count(&state,&u,*id).await,5);}
    let result=item::sell_item(State(state.clone()),form(&u,&format!(
        "ItemIndices={}&ItemIndices={}&ItemCount=2&ItemCount=3",ids[0],ids[1]))).await.unwrap().0;
    assert_eq!(result["Result"],"Success","{result}");
    assert_eq!(result["ItemResults"].as_array().unwrap().len(),2);
    let again=login(&state).await;
    for (id,remaining) in [(ids[0],3),(ids[1],2)] {
        assert_eq!(again.items.iter().find(|i|i.item_index==id).unwrap().count,remaining);
    }
}

#[tokio::test]
async fn retired_hero_rewards_cannot_be_granted_or_rolled() {
    let (state, u) = setup().await;
    let mut tx = state.db.begin().await.unwrap();
    let mut rewards = crate::api::tutorial::Rewards::default();
    for index in [30005,30010,30015,30020,30025,30030,30035,91006,9001001] {
        let grant = ItemGrant {index,count:10,star:0,custom:0};
        item::give(&mut tx,&state,u.user_info.account_id,grant,&mut rewards).await.unwrap();
        crate::api::tutorial::grant_item(&mut tx,&state,u.user_info.account_id,grant,&mut rewards).await.unwrap();
    }
    assert!(rewards.items.is_empty());
    tx.commit().await.unwrap();
    assert!(state.tables.roll_item_from_group_code("PACKAGE_SKILLBOOK_5_GROUP",&[]).is_none());
    put(&state,&u,91006,1).await;
    let opened=item::use_package_item(State(state.clone()),form(&u,"ItemIndex=91006&ItemCount=1")).await.unwrap().0;
    assert_ne!(opened["Result"],"Success");
    assert_eq!(count(&state,&u,91006).await,1);

    for index in [45044,45045,45046] {
        let mut tx = state.db.begin().await.unwrap();
        item::give(&mut tx,&state,u.user_info.account_id,ItemGrant{index,count:1,star:0,custom:0},&mut rewards).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(count(&state,&u,index).await,1);
    }
}

#[tokio::test]
async fn large_inventory_ticket_adds_400_slots_caps_at_1400_and_preserves_unused_tickets() {
    let (state, u) = setup().await;
    let a = u.user_info.account_id;
    assert_eq!(state.tables.inventory.potions[&2401]["ActionValue"], 50);
    crate::db::query("INSERT INTO items(account_id,item_index,count) VALUES($1,2401,3) ON CONFLICT(account_id,item_index) DO UPDATE SET count=3").bind(a).execute(&state.db).await.unwrap();
    crate::db::query("UPDATE inventory_settings SET inventory_extend=90 WHERE account_id=$1").bind(a).execute(&state.db).await.unwrap();
    let result = item::use_potion_item(State(state.clone()), form(&u, "ItemIndex=2401&ItemCount=1")).await.unwrap().0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(result["NewInventoryExtend"], 140);
    assert_eq!(login(&state).await.misc_info.unwrap().inventory_extend, 140);
    let remaining = || crate::db::query_scalar::<i32>("SELECT count FROM items WHERE account_id=$1 AND item_index=2401").bind(a).fetch_one(&state.db);
    assert_eq!(remaining().await.unwrap(), 2);
    assert_ne!(item::use_potion_item(State(state.clone()), form(&u, "ItemIndex=2401&ItemCount=1")).await.unwrap().0["Result"], "Success");
    assert_eq!(remaining().await.unwrap(), 2);
    // A partial final ticket adds 80 slots and compensates the unused 320 slots.
    crate::db::query("UPDATE inventory_settings SET inventory_extend=130 WHERE account_id=$1").bind(a).execute(&state.db).await.unwrap();
    assert_ne!(item::use_potion_item(State(state.clone()), form(&u, "ItemIndex=2401&ItemCount=2")).await.unwrap().0["Result"], "Success");
    assert_eq!(remaining().await.unwrap(), 2);
    let args=format!("ItemIndex=2401&ItemCount=1&InventoryTicketToken={}&ExpectedInventoryExtend=130&ExpectedCompensationGem=10000",uuid::Uuid::new_v4().simple());
    let result = item::use_potion_item(State(state.clone()), form(&u, &args)).await.unwrap().0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(result["NewInventoryExtend"], 140);
    assert_eq!(remaining().await.unwrap(), 1);
    assert_eq!(login(&state).await.user_info.gem, 110000);
    // The actual server delivery check uses the increased 1400-slot capacity.
    let mut db = state.db.acquire().await.unwrap();
    assert!(item::capacity(&mut db, &state, a, 0, 1400).await.is_ok());
    assert!(item::capacity(&mut db, &state, a, 0, 1401).await.is_err());
}

#[tokio::test]
async fn large_inventory_ticket_partial_compensation_matches_confirmation_and_retries_once() {
    let (s,u)=setup().await;let a=u.user_info.account_id;
    put(&s,&u,2401,3).await;
    crate::db::query("UPDATE inventory_settings SET inventory_extend=115 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    crate::db::query("UPDATE user_info SET pay_gem=123 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let token=uuid::Uuid::new_v4().simple();
    let args=format!("ItemIndex=2401&ItemCount=1&InventoryTicketToken={token}&ExpectedInventoryExtend=115&ExpectedCompensationGem=6250");
    let use_ticket=|args:&str|item::use_potion_item(State(s.clone()),form(&u,args));
    let result=use_ticket(&args).await.unwrap().0;
    assert_eq!(result["Result"],"Success","{result}");
    assert_eq!(result["NewInventoryExtend"],140);
    assert_eq!(result["CurrencyResult"]["AddValue"],6250);
    assert_eq!(count(&s,&u,2401).await,2);
    let after=login(&s).await;assert_eq!(after.user_info.gem,106250);assert_eq!(after.user_info.pay_gem,123);
    // Another balance change must not be overwritten in a retried response.
    crate::db::query("UPDATE user_info SET gem=gem+1 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let retry=use_ticket(&args).await.unwrap().0;
    assert_eq!(retry["Result"],"Success");assert_eq!(retry["CurrencyResult"]["NewValue"],106374); // free + paid gem total
    assert_eq!(retry["CurrencyResult"]["AddValue"],0);
    assert_eq!(count(&s,&u,2401).await,2);
    assert_eq!(login(&s).await.user_info.gem,106251);
    let forged=use_ticket(&args.replace("6250","12500")).await.unwrap().0;
    assert_ne!(forged["Result"],"Success");
    assert_eq!(count(&s,&u,2401).await,2);
    let used:i64=crate::db::query_scalar("SELECT SUM(value) FROM progression_metrics WHERE account_id=$1 AND kind='UsePotionItem' AND arg=2401").bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(used,1,"Retry must not advance item-use missions twice");
}

#[tokio::test]
async fn large_inventory_ticket_full_compensation_validates_quote_ownership_and_atomic_currency_cap() {
    let (s,u)=setup().await;let a=u.user_info.account_id;
    put(&s,&u,2401,2).await;
    crate::db::query("UPDATE inventory_settings SET inventory_extend=140 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let args=format!("ItemIndex=2401&ItemCount=1&InventoryTicketToken={}&ExpectedInventoryExtend=140&ExpectedCompensationGem=12500",uuid::Uuid::new_v4().simple());
    for bad in ["ItemIndex=2401&ItemCount=1".to_owned(),args.replace("12500","99999"),args.replace("Extend=140","Extend=115"),args.replace("ItemCount=1","ItemCount=2")] {
        assert_ne!(item::use_potion_item(State(s.clone()),form(&u,&bad)).await.unwrap().0["Result"],"Success");
        assert_eq!(count(&s,&u,2401).await,2);
    }
    crate::db::query("UPDATE user_info SET gem=9223372036854775807 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    assert_ne!(item::use_potion_item(State(s.clone()),form(&u,&args)).await.unwrap().0["Result"],"Success");
    assert_eq!(count(&s,&u,2401).await,2,"Failed currency grant must roll back ticket consumption");
    assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM inventory_ticket_redemptions WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap(),0);
    crate::db::query("UPDATE user_info SET gem=100000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let out=item::use_potion_item(State(s.clone()),form(&u,&args)).await.unwrap().0;
    assert_eq!(out["Result"],"Success","{out}");assert_eq!(out["NewInventoryExtend"],140);assert_eq!(out["CurrencyResult"]["AddValue"],12500);
    assert_eq!(count(&s,&u,2401).await,1);assert_eq!(login(&s).await.user_info.gem,112500);
    let new_request=args.replace(&args.split("InventoryTicketToken=").nth(1).unwrap().split('&').next().unwrap(),&uuid::Uuid::new_v4().simple().to_string());
    crate::db::query("UPDATE items SET locked=1 WHERE account_id=$1 AND item_index=2401").bind(a).execute(&s.db).await.unwrap();
    assert_ne!(item::use_potion_item(State(s.clone()),form(&u,&new_request)).await.unwrap().0["Result"],"Success");
    assert_eq!(login(&s).await.user_info.gem,112500);
}

#[tokio::test]
async fn stamina_potion_batches_allow_1000_and_reject_1001_without_consumption() {
    let (state, u) = setup().await;
    put(&state, &u, 120001, 1000017).await;
    let a = u.user_info.account_id;
    let stamina: i64 = crate::db::query_scalar("SELECT stamina FROM user_info WHERE account_id=$1").bind(a).fetch_one(&state.db).await.unwrap();
    let rejected = item::use_potion_item(State(state.clone()), form(&u, "ItemIndex=120001&ItemCount=1001")).await.unwrap().0;
    assert_eq!(rejected["Result"], "InvalidItemCount");
    assert_eq!(count(&state, &u, 120001).await, 1000017);
    let result = item::use_potion_item(State(state.clone()), form(&u, "ItemIndex=120001&ItemCount=1000")).await.unwrap().0;
    assert_eq!(result["Result"], "Success");
    assert_eq!(count(&state, &u, 120001).await, 999017);
    let after: i64 = crate::db::query_scalar("SELECT stamina FROM user_info WHERE account_id=$1").bind(a).fetch_one(&state.db).await.unwrap();
    assert_eq!(after, stamina + 150000);
}

#[tokio::test]
async fn bag_overflow_counts_once_and_packs_a_batch_into_few_mails() {
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    let base=s.tables.inventory.constant("EquipItemMaxCount",280);
    let mut tx=s.db.begin().await.unwrap();
    // One free slot left.
    for _ in 0..base-1 {
        crate::db::query("INSERT INTO equip_items(account_id,item_index) VALUES($1,1001)").bind(a).execute(&mut *tx).await.unwrap();
    }
    let mut r = crate::api::tutorial::Rewards { mail_overflow: true, ..Default::default() };
    let grant = |count| ItemGrant { index: 1001, count, star: 4, custom: 0 };
    // First grant: one piece fits, one overflows, and the bag is now exactly full.
    item::give(&mut tx,&s,a,grant(2),&mut r).await.unwrap();
    assert_eq!(r.equipment.len(), 1);
    assert!(r.bag_full);
    // Later drops overflow without recounting and join the same mail.
    for _ in 0..30 { item::give(&mut tx,&s,a,grant(1),&mut r).await.unwrap(); }
    assert_eq!(r.equipment.len(), 1);
    assert_eq!(item::free_slots(&mut tx,&s,a,0).await.unwrap(), 0);
    let mails:Vec<String>=crate::db::query_scalar("SELECT reward_equipment FROM mails WHERE account_id=$1 AND title='Battle equipment rewards' ORDER BY mail_id").bind(a).fetch_all(&mut *tx).await.unwrap();
    let pieces:Vec<Vec<crate::models::equip::EquipItemInfo>>=mails.iter().map(|m|serde_json::from_str(m).unwrap()).collect();
    assert_eq!(pieces.iter().map(Vec::len).collect::<Vec<_>>(), [25, 6]);
    assert!(pieces.iter().flatten().all(|e| e.item_index==1001 && e.star==4 && e.slot_index==0));
    // Every overflowed piece left the bag; none was lost or duplicated.
    let owned:i64=crate::db::query_scalar("SELECT COUNT(*) FROM equip_items WHERE account_id=$1").bind(a).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(owned, base);
    tx.commit().await.unwrap();
    // A fresh batch counts again: the bag may have changed between requests.
    let mut tx=s.db.begin().await.unwrap();
    crate::db::query("DELETE FROM equip_items WHERE slot_index=(SELECT MAX(slot_index) FROM equip_items WHERE account_id=$1)").bind(a).execute(&mut *tx).await.unwrap();
    let mut fresh = crate::api::tutorial::Rewards { mail_overflow: true, ..Default::default() };
    item::give(&mut tx,&s,a,grant(1),&mut fresh).await.unwrap();
    assert_eq!(fresh.equipment.len(), 1);
    assert!(fresh.overflow_mail.is_none());
}

#[tokio::test]
async fn rolled_drops_are_stored_with_their_options_and_the_batch_tracks_free_slots() {
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    let base=s.tables.inventory.constant("EquipItemMaxCount",280);
    let mut tx=s.db.begin().await.unwrap();
    // Three free slots.
    for _ in 0..base-3 {
        crate::db::query("INSERT INTO equip_items(account_id,item_index) VALUES($1,1001)").bind(a).execute(&mut *tx).await.unwrap();
    }
    let mut r = crate::api::tutorial::Rewards { mail_overflow: true, ..Default::default() };
    // A rewardable piece of equipment that rolls options.
    let mut indices: Vec<i32> = s.tables.inventory.equipment.keys().copied().collect();
    indices.sort();
    let index = indices.into_iter().find(|i| s.tables.items.reward_item(*i).is_some_and(|m| m.kind == "Equip") && {
        let mut e = crate::models::equip::EquipItemInfo::default();
        item::make_options(&s, *i, &mut e, &[]).is_ok() && e.option_index_1 != 0
    }).expect("equipment with options");
    let grant = ItemGrant { index, count: 1, star: 4, custom: 0 };
    item::give(&mut tx,&s,a,grant,&mut r).await.unwrap();
    // The piece is inserted with the options it was rolled with.
    let piece = r.equipment[0].clone();
    let stored: (i64,i64,i64,i64,i64) = crate::db::query_as("SELECT option_index_1,option_step_1,option_index_2,option_step_2,rune_slot_count FROM equip_items WHERE account_id=$1 AND slot_index=$2")
        .bind(a).bind(piece.slot_index).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(stored, (piece.option_index_1.into(), piece.option_step_1.into(), piece.option_index_2.into(), piece.option_step_2.into(), piece.rune_slot_count.into()));
    assert_ne!(piece.option_index_1, 0, "a rolled drop has options");
    // Equipment added to the batch by another path makes the next grant
    // recount instead of trusting the batch's own free-slot count.
    crate::api::tutorial::equipment(&mut tx, a, crate::models::equip::EquipItemInfo { item_index: 1001, ..Default::default() }, &mut r).await.unwrap();
    item::give(&mut tx,&s,a,grant,&mut r).await.unwrap();
    assert!(r.bag_full);
    assert!(r.overflow_mail.is_none(), "the last free slot took the piece");
    item::give(&mut tx,&s,a,grant,&mut r).await.unwrap();
    assert_eq!(r.equipment.len(), 3);
    assert_eq!(item::free_slots(&mut tx,&s,a,0).await.unwrap(), 0, "never over capacity");
    let mailed: String = crate::db::query_scalar("SELECT reward_equipment FROM mails WHERE account_id=$1 AND title='Battle equipment rewards'").bind(a).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(serde_json::from_str::<Vec<crate::models::equip::EquipItemInfo>>(&mailed).unwrap().len(), 1);
}

#[tokio::test]
async fn item_grants_check_the_cap_in_their_upsert_and_stamp_new_rows() {
    let (mut s,u)=setup().await;
    let a=u.user_info.account_id;
    Arc::make_mut(&mut Arc::make_mut(&mut s.tables).inventory).items.get_mut(&40005).unwrap()["ItemMaxCap"]=json!(10);
    let mut tx=s.db.begin().await.unwrap();
    crate::db::query("DELETE FROM items WHERE account_id=$1 AND item_index=40005").bind(a).execute(&mut *tx).await.unwrap();
    let grant=|count|ItemGrant { index: 40005, count, star: 0, custom: 0 };
    let mut r=crate::api::tutorial::Rewards::default();
    assert!(item::give(&mut tx,&s,a,grant(11),&mut r).await.is_err(),"over the cap for a new row");
    item::give(&mut tx,&s,a,grant(8),&mut r).await.unwrap();
    let row:(i64,Option<String>)=crate::db::query_as("SELECT count,created_time FROM items WHERE account_id=$1 AND item_index=40005").bind(a).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(row.0,8);assert!(row.1.is_some(),"a new row records its first grant");
    assert!(item::give(&mut tx,&s,a,grant(3),&mut r).await.is_err(),"over the cap with the stored count");
    let count:i64=crate::db::query_scalar("SELECT count FROM items WHERE account_id=$1 AND item_index=40005").bind(a).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(count,8,"a refused grant writes nothing");
    item::give(&mut tx,&s,a,grant(2),&mut r).await.unwrap();
    assert_eq!(r.items.last().unwrap()["NewCount"],10);
}

#[tokio::test]
async fn rewarding_a_locked_item_reports_its_lock_and_creation_time() {
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    let mut tx=s.db.begin().await.unwrap();
    crate::db::query("INSERT INTO items(account_id,item_index,count,locked) VALUES($1,120001,1,1) ON CONFLICT(account_id,item_index) DO UPDATE SET locked=1")
        .bind(a).execute(&mut *tx).await.unwrap();
    let mut r = crate::api::tutorial::Rewards::default();
    item::give(&mut tx,&s,a,ItemGrant { index: 120001, count: 5, star: 0, custom: 0 },&mut r).await.unwrap();
    let result = r.items.last().unwrap().clone();
    assert_eq!((result["ItemIndex"].clone(), result["Locked"].clone()), (json!(120001), json!(1)));
    let created: Option<String> = crate::db::query_scalar("SELECT created_time FROM items WHERE account_id=$1 AND item_index=120001").bind(a).fetch_one(&mut *tx).await.unwrap();
    assert!(created.is_some());
    // An equipment grant adds no item result and leaves the earlier one as it was.
    item::give(&mut tx,&s,a,ItemGrant { index: 1001, count: 1, star: 4, custom: 0 },&mut r).await.unwrap();
    assert_eq!(r.items.last().unwrap(), &result);
}

#[tokio::test]
async fn crafting_records_the_crafted_item_for_missions() {
    let (state, u) = setup().await;
    // Recipe 16 crafts a Stone of Infinity (10000) from Fragments of Infinity.
    let r = state.tables.inventory.crafts[&16].clone();
    assert_eq!(item::n(&r, "ItemIndex"), 10000);
    materials(&state, &u, &r, 2).await;
    let ok = craft::craft_item(State(state.clone()), craft_form(&u, &r, 2)).await.unwrap().0;
    assert_eq!(ok["Result"], "Success");
    let failed = craft::craft_item(State(state.clone()), craft_form(&u, &r, 1)).await.unwrap().0;
    assert_eq!(failed["Result"], "NotEnoughMaterial");
    let rows: Vec<(i64, i64, i64)> = crate::db::query_as("SELECT arg,arg2,value FROM progression_metrics WHERE account_id=$1 AND kind='CraftItem'")
        .bind(u.user_info.account_id).fetch_all(&state.db).await.unwrap();
    assert_eq!(rows, [(10000, 16, 2)], "two crafts of the item, nothing for the failed attempt");
}

/// Hero Info 3A: position 11 (wedding ring) is a real equipment position.
/// It equips, replaces, moves between Heroes and unequips like 1-10, counts as
/// worn (not in the bag, not for sale), and 0, 12 and negatives stay rejected.
#[tokio::test]
async fn ring_slot_eleven_equips_unequips_and_counts_as_worn() {
    let (state, u) = setup().await;
    let a = u.user_info.account_id;
    let id = *state.tables.inventory.items.iter()
        .find(|(_, v)| item::n(v, "Type") == 1 && v["NotForSale"] == false && item::n(v, "SellGold") > 0)
        .unwrap().0;
    let mut slots = Vec::new();
    // Ten pieces of gear, then two wedding rings for position 11.
    for piece in [id; 10].into_iter().chain([9_910_002, 9_910_064]) {
        slots.push(crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES ($1,$2) RETURNING slot_index")
            .bind(a).bind(piece).fetch_one(&state.db).await.unwrap() as i32);
    }
    crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index) VALUES($1,777,777)").bind(a).execute(&state.db).await.unwrap();
    let column = |hero: i32, part: i32| {
        let db = state.db.clone();
        async move {
            crate::db::query_scalar::<i32>(sqlx::AssertSqlSafe(format!("SELECT equip_item_slot_index_{part} FROM heroes WHERE account_id=$1 AND hero_index=$2")))
                .bind(a).bind(hero).fetch_one(&db).await.unwrap()
        }
    };
    let bag = || {
        let db = state.db.clone();
        async move { crate::db::query_scalar::<i64>(super::item::EQUIP_BAG_COUNT).bind(a).bind(0).fetch_one(&db).await.unwrap() }
    };
    let equip = |hero: i32, part: i32, slot: i32| super::equip::set_equip(State(state.clone()),
        form(&u, &format!("HeroIndex={hero}&HeroPartIndex={part}&EquipItemSlotIndex={slot}")));

    // The ten native positions behave as before.
    for part in 1..=10 {
        let r = equip(1, part, slots[part as usize - 1]).await.unwrap().0;
        assert!(r.un_equipped_slot_index.is_empty());
    }
    let bag_with_ten = bag().await;

    // Ring position: saved in its own column, reported by HeroInfo.
    let r = equip(1, 11, slots[10]).await.unwrap().0;
    assert_eq!((r.equipped_slot_index, r.un_equipped_slot_index), (vec![slots[10]], vec![]));
    assert_eq!(column(1, 11).await, slots[10]);
    for part in 1..=10 { assert_eq!(column(1, part).await, slots[part as usize - 1], "part {part}"); }
    let hero = crate::api::heroes::info(&mut state.db.acquire().await.unwrap(), a, 1).await.unwrap();
    assert_eq!(hero["EquipItemSlotIndex11"], slots[10]);
    assert_eq!(hero["EquipItemSlotIndex10"], slots[9]);
    assert_eq!(bag().await, bag_with_ten - 1, "a worn ring is not in the bag");
    assert_eq!(item::sell_equip(State(state.clone()), form(&u, &format!("EquipItemSlotIndices=[{}]", slots[10])))
        .await.unwrap().0["Result"], "Equipped");

    // Replacing the ring reports the old one; a ring worn by another Hero moves.
    let r = equip(1, 11, slots[11]).await.unwrap().0;
    assert_eq!(r.un_equipped_slot_index, vec![slots[10]]);
    let r = equip(777, 11, slots[11]).await.unwrap().0;
    assert_eq!(r.un_equipped_slot_index, vec![slots[11]]);
    assert_eq!((column(1, 11).await, column(777, 11).await), (0, slots[11]));

    // Unequip by item finds it in position 11.
    let r = super::equip::unset_equip(State(state.clone()), form(&u, &format!("EquipItemSlotIndex={}", slots[11]))).await.unwrap().0;
    assert_eq!(r.unequipped_slot_index, vec![slots[11]]);
    assert_eq!(column(777, 11).await, 0);
    for part in 1..=10 { assert_eq!(column(1, part).await, slots[part as usize - 1], "part {part}"); }

    // Out-of-range positions stay rejected and change nothing.
    for part in [0, 12, 13, -1] {
        assert!(equip(1, part, slots[10]).await.is_err(), "part {part}");
    }
    let too_many = (1..=12).map(|p| p.to_string()).collect::<Vec<_>>().join(",");
    let twelve = slots.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
    assert!(super::equip::set_equip(State(state.clone()),
        form(&u, &format!("HeroIndex=1&HeroPartIndex=[{too_many}]&EquipItemSlotIndex=[{twelve}]"))).await.is_err());
    assert_eq!(column(1, 11).await, 0);
    for part in 1..=10 { assert_eq!(column(1, part).await, slots[part as usize - 1], "part {part}"); }
}

#[tokio::test]
async fn siegfried_unique_gear_is_in_the_full_selectors_and_matches_the_client_patches() {
    // Prompt Siegfried 3B2: his weapon (1103) and four treasures (101103-104103) join the 25 full
    // unique-gear tickets (11 weapon, 10 treasure, 4 both) and the 6 GACHA selectors, never sold.
    let (s, u) = setup().await;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/tables/siegfried");
    let read = |name: &str| -> Value { serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap() };
    let unique = read("72-unique-selectors.json");
    let gacha = read("73-unique-gacha-selectors.json");
    let uw = [2000, 2016, 700066, 700067, 700308, 700314, 700316, 700333, 700334, 700335, 700338];
    let ut = [2017, 700068, 700069, 700309, 700329, 700330, 700331, 700336, 700337, 700339];
    let all = [700071, 700099, 700134, 700303];
    let gear = [1103, 101103, 102103, 103103, 104103];
    let mut gacha_rows = 0;
    for ticket in uw.iter().chain(ut.iter()).chain(all.iter()).copied() {
        let server = &s.tables.inventory.equipment_selectors[&ticket];
        let code = server["ItemCode"].clone();
        let client = unique["upsert"].as_array().unwrap().iter().find(|r| r["ItemCode"] == code).unwrap();
        assert_eq!(server["ItemIndices"], client["ItemIndices"], "client/server pool of {ticket}");
        let pool = server["ItemIndices"].as_array().unwrap();
        let expected: &[i32] = if uw.contains(&ticket) { &gear[..1] } else if ut.contains(&ticket) { &gear[1..] } else { &gear };
        for id in gear {
            assert_eq!(pool.iter().filter(|v| **v == json!(id)).count(), usize::from(expected.contains(&id)), "{ticket} {id}");
        }
        let size = if ticket == 2016 { 104 } else if uw.contains(&ticket) { 93 } else if ut.contains(&ticket) { 416 } else { 509 };
        assert_eq!(pool.len(), size, "{ticket}");
        if let Some(row) = gacha["upsert"].as_array().unwrap().iter().find(|r| r["ItemCode"] == code) {
            assert_eq!(s.tables.inventory.selectors[&ticket]["ItemIndices"], row["ItemIndices"], "GACHA {ticket}");
            gacha_rows += 1;
        }
    }
    assert_eq!(gacha_rows, 6);
    // No other ticket offers them.
    for (ticket, pool) in &s.tables.inventory.equipment_selectors {
        if uw.contains(ticket) || ut.contains(ticket) || all.contains(ticket) { continue; }
        assert!(!pool["ItemIndices"].as_array().unwrap().iter().any(|v| gear.iter().any(|id| *v == json!(*id))), "{ticket}");
    }
    for id in gear {
        assert_eq!(s.tables.inventory.items[&id]["NotForSale"], true);
    }
    for (ticket, selected) in [(2000, 1103), (2017, 103103), (700071, 104103)] {
        put(&s, &u, ticket, 1).await;
        let result = item::use_weapon_unique_select_item(State(s.clone()), form(&u,
            &format!("ItemIndex={ticket}&ItemCount=1&WeaponUniqueItemIndex={selected}"))).await.unwrap().0;
        assert_eq!(result["Result"], "Success", "{result}");
        assert_eq!(result["EquipItemResults"][0]["ItemIndex"], selected);
        assert_eq!(count(&s, &u, ticket).await, 0);
    }
}

#[tokio::test]
async fn siegfried_unique_gear_levels_with_his_hero_like_other_unique_gear() {
    // Prompt Siegfried 3B2 fix: his UW/UT had no ExtensionSupport EquipItem rows, so they stayed at
    // level 0 (low base stats) while other heroes' unique gear follows the hero's level.
    let (s,u)=setup().await;
    let a=u.user_info.account_id;
    {
        let mut db=s.db.acquire().await.unwrap();
        crate::api::heroes::recruit_at(&mut db,&s,a,103,5,70,0).await.unwrap();
    }
    let mut slots=Vec::new();
    for item in [1103,101103,102103,103103,104103] {
        slots.push(crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index,level,star,locked) VALUES($1,$2,0,5,1) RETURNING slot_index")
            .bind(a).bind(item).fetch_one(&s.db).await.unwrap());
    }
    // UW and one UT worn; the other three stay in the bag and still follow him.
    crate::db::query("UPDATE heroes SET equip_item_slot_index_1=$1,equip_item_slot_index_7=$2 WHERE account_id=$3 AND hero_index=103")
        .bind(slots[0]).bind(slots[1]).bind(a).execute(&s.db).await.unwrap();
    let again=login(&s).await;
    for slot in &slots {
        let gear=again.equip_items.iter().find(|e|e.slot_index as i64==*slot).unwrap();
        assert_eq!((gear.level,gear.star),(70,5),"slot {slot}");
    }
}
