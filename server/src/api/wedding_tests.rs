use super::*;
use crate::api::community::tests::{login, setup};
use crate::api::heroes;

const FREY: i64 = 2;
const ARTEMIA: i64 = 64;
/// A man and a minor: never in the hall, whatever their points.
const KASEL: i64 = 1;
const CLEO: i64 = 3;

async fn account(s: &AppState, name: &str, points: &[(i64, i64)]) -> (i64, String) {
    let u = login(s, name).await;
    let a = n(&u["UserInfo"], "AccountId");
    crate::db::query("DELETE FROM heroes WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    for (hero, point) in points {
        crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,level,star) VALUES($1,$2,$2,1,5)")
            .bind(a).bind(hero).execute(&s.db).await.unwrap();
        let mut db = s.db.acquire().await.unwrap();
        extensions::put(&mut db, a, KIND, *hero, &json!({"Point": point})).await.unwrap();
    }
    (a, u["UserInfo"]["SessionKey"].as_str().unwrap().into())
}

fn indices(v: &Value) -> Vec<i64> {
    v.as_array().unwrap().iter().map(|h| n(h, "HeroIndex")).collect()
}

async fn rings(s: &AppState, a: i64) -> Vec<(i64, i64)> {
    crate::db::query_as("SELECT item_index,COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index>=9910000 GROUP BY item_index ORDER BY item_index").bind(a).fetch_all(&s.db).await.unwrap()
}

#[tokio::test]
async fn only_unmarried_women_of_age_with_full_friendship_can_be_proposed_to() {
    let s = setup().await;
    let (a, _) = account(&s, "wed-list", &[(KASEL, MAX_POINT), (CLEO, MAX_POINT), (FREY, MAX_POINT), (ARTEMIA, MAX_POINT - 1)]).await;
    let mut db = s.db.acquire().await.unwrap();
    let v = view(&mut db, a, 100).await.unwrap();
    assert_eq!((indices(&v["Eligible"]), v["Eligible"][0]["Title"].clone()), (vec![FREY], json!("Lv.19 — Vị hôn thê")));
    assert_eq!((v["Spouses"].clone(), n(&v, "Fiancee")), (json!([]), 0));
    for (hero, reason) in [(KASEL, "NotAllowed"), (CLEO, "NotAllowed"), (55, "NotAllowed"), (0, "NotAllowed"), (ARTEMIA, "NotEnoughPoint")] {
        let v = do_propose(&mut db, a, hero, 100).await.unwrap();
        assert_eq!((v["Reason"].clone(), n(&v, "Fiancee")), (json!(reason), 0), "{hero}");
        assert_eq!(do_marry(&mut db, &s, a, hero, 100).await.unwrap()["Reason"], json!(reason));
    }
    // No wedding without a proposal.
    assert_eq!(do_marry(&mut db, &s, a, FREY, 100).await.unwrap()["Reason"], json!("NotProposed"));
    assert_eq!(indices(&view(&mut db, a, 100).await.unwrap()["Spouses"]), Vec::<i64>::new());
    drop(db);
    assert_eq!(rings(&s, a).await, vec![]);
}

#[tokio::test]
async fn the_wedding_records_the_day_and_gives_one_ring() {
    let s = setup().await;
    let (a, _) = account(&s, "wed-marry", &[(FREY, MAX_POINT), (ARTEMIA, MAX_POINT)]).await;
    let mut db = s.db.acquire().await.unwrap();
    // The room's Hero is in the same record as the fiancée and stays.
    extensions::put(&mut db, a, KIND, 0, &json!({"HeroIndex": ARTEMIA})).await.unwrap();
    assert_eq!(n(&do_propose(&mut db, a, FREY, 20_799).await.unwrap(), "Fiancee"), FREY);
    // 20799 = 12/12/2026.
    let v = do_marry(&mut db, &s, a, FREY, 20_799).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Fiancee"), indices(&v["Eligible"])), (json!(""), 0, vec![ARTEMIA]));
    assert_eq!(v["Spouses"], json!([{"HeroIndex": FREY, "Title": "Lv.20 — Vợ", "Date": "12/12/2026", "Days": 0}]));
    assert_eq!((v["Items"].clone(), v["EquipItems"].as_array().unwrap().len(), n(&v["EquipItems"][0], "ItemIndex")), (json!([]), 1, 9_910_002));
    assert_eq!(n(&extensions::get(&mut db, a, KIND, 0).await.unwrap(), "HeroIndex"), ARTEMIA);

    // Again, on a later day: refused; the day, the ring and the points stay.
    for _ in 0..2 {
        assert_eq!(do_propose(&mut db, a, FREY, 20_809).await.unwrap()["Reason"], json!("Married"));
        let v = do_marry(&mut db, &s, a, FREY, 20_809).await.unwrap();
        assert_eq!((v["Reason"].clone(), v["EquipItems"].clone()), (json!("Married"), json!([])));
        assert_eq!((v["Spouses"][0]["Date"].clone(), n(&v["Spouses"][0], "Days")), (json!("12/12/2026"), 10));
    }
    assert_eq!(Friendship::load(&mut db, a, FREY, 20_809).await.unwrap().point(), MAX_POINT);
    drop(db);
    assert_eq!(rings(&s, a).await, vec![(9_910_002, 1)]);

    // A second wife has her own ring.
    let mut db = s.db.acquire().await.unwrap();
    do_propose(&mut db, a, ARTEMIA, 20_810).await.unwrap();
    assert_eq!(indices(&do_marry(&mut db, &s, a, ARTEMIA, 20_810).await.unwrap()["Spouses"]).len(), 2);
    drop(db);
    assert_eq!(rings(&s, a).await, vec![(9_910_002, 1), (9_910_064, 1)]);
}

#[tokio::test]
async fn only_the_wifes_hero_json_carries_the_marriage() {
    let s = setup().await;
    let (a, _) = account(&s, "wed-buff", &[(KASEL, 0), (FREY, MAX_POINT), (ARTEMIA, MAX_POINT)]).await;
    let (other, _) = account(&s, "wed-buff-other", &[(FREY, MAX_POINT)]).await;
    let mut db = s.db.acquire().await.unwrap();
    do_propose(&mut db, a, FREY, 1).await.unwrap();
    assert!(heroes::info(&mut db, a, FREY as i32).await.unwrap()["SprkMarried"].is_null());
    do_marry(&mut db, &s, a, FREY, 1).await.unwrap();
    // Every way a hero reaches the client: one, several, login, battle snapshot.
    assert_eq!(heroes::info(&mut db, a, FREY as i32).await.unwrap()["SprkMarried"], json!(1));
    let many = heroes::infos(&mut db, a, &[KASEL, FREY, ARTEMIA]).await.unwrap();
    assert_eq!(many.iter().map(|h| n(h, "SprkMarried")).collect::<Vec<_>>(), [0, 1, 0]);
    for hero in json!(heroes::snapshot(&mut db, a).await.unwrap()).as_array().unwrap() {
        assert_eq!(n(hero, "SprkMarried"), (n(hero, "HeroIndex") == FREY) as i64);
    }
    assert_eq!(crate::api::community::cached_hero(&mut db, a, FREY).await.unwrap()["SprkMarried"], json!(1));
    // Another account's Frey is not married.
    assert!(heroes::info(&mut db, other, FREY as i32).await.unwrap()["SprkMarried"].is_null());
}

/// The client adds the numbers the hall shows, and names the same ring items.
#[test]
fn the_client_has_the_same_buff_and_ring_items() {
    let marriage = include_str!("../../../client/managed/Assembly-CSharp/SprkMarriage.cs");
    for (name, value) in ["Attack", "MaxHp", "Defense"].iter().zip(BUFF) {
        assert!(marriage.contains(&format!("public const int {name} = {value};")), "{name}");
    }
    assert!(include_str!("../../../client/managed/Assembly-CSharp/SprkWeddingRing.cs").contains("First = 9910000;"));
}

#[tokio::test]
async fn the_routes_answer_for_the_logged_in_account() {
    let s = setup().await;
    let (a, key) = account(&s, "wed-routes", &[(FREY, MAX_POINT)]).await;
    let body = |rest: &str| Bytes::from(format!("SessionKey={key}{rest}"));
    assert_eq!(indices(&get(State(s.clone()), body("")).await.unwrap().0["Eligible"]), vec![FREY]);
    assert!(propose(State(s.clone()), body("")).await.is_err());
    assert_eq!(n(&propose(State(s.clone()), body("&HeroIndex=2")).await.unwrap().0, "Fiancee"), FREY);
    let v = marry(State(s.clone()), body("&HeroIndex=2")).await.unwrap().0;
    assert_eq!((v["Reason"].clone(), n(&v["Spouses"][0], "Days")), (json!(""), 0));
    assert_eq!(rings(&s, a).await, vec![(9_910_002, 1)]);
    // The ring is a keepsake: it cannot be sold.
    assert_eq!(s.tables.inventory.items[&9_910_002]["NotForSale"], true);
}

async fn ring_rows(s: &AppState, a: i64) -> (i64, i64) {
    crate::db::query_as("SELECT (SELECT COUNT(*) FROM items WHERE account_id=$1 AND item_index>=9910000),(SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index>=9910000)")
        .bind(a).fetch_one(&s.db).await.unwrap()
}

#[tokio::test]
async fn an_old_ring_item_becomes_one_piece_of_equipment() {
    let s = setup().await;
    let (a, _) = account(&s, "wed-adopt", &[(FREY, MAX_POINT)]).await;
    crate::db::query("INSERT INTO items(account_id,item_index,count,created_time) VALUES($1,9910002,1,'2026-12-13 06:00:02'),($1,9900001,7,NULL)")
        .bind(a).execute(&s.db).await.unwrap();
    for _ in 0..2 {
        adopt_rings(&s.db).await.unwrap();
        assert_eq!(ring_rows(&s, a).await, (0, 1));
    }
    let row: (i64, String, i64) = crate::db::query_as("SELECT item_index,created_time,inventory_type FROM equip_items WHERE account_id=$1 AND item_index>=9910000")
        .bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(row, (9_910_002, "2026-12-13 06:00:02".into(), 0));
    // Other items are left alone, and the moved ring counts as already given.
    let other: i64 = crate::db::query_scalar("SELECT count FROM items WHERE account_id=$1 AND item_index=9900001").bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(other, 7);
    let mut db = s.db.acquire().await.unwrap();
    do_propose(&mut db, a, FREY, 1).await.unwrap();
    do_marry(&mut db, &s, a, FREY, 1).await.unwrap();
    drop(db);
    assert_eq!(ring_rows(&s, a).await, (0, 1));
}

#[tokio::test]
async fn a_full_bag_does_not_withhold_the_ring() {
    let s = setup().await;
    let (a, _) = account(&s, "wed-full", &[(FREY, MAX_POINT)]).await;
    crate::db::query("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<$2) INSERT INTO equip_items(account_id,item_index) SELECT $1,1001 FROM n")
        .bind(a).bind(s.tables.inventory.constant("EquipItemMaxCount", 280)).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    do_propose(&mut db, a, FREY, 1).await.unwrap();
    assert_eq!(do_marry(&mut db, &s, a, FREY, 1).await.unwrap()["Reason"], json!(""));
    drop(db);
    assert_eq!(rings(&s, a).await, vec![(9_910_002, 1)]);
}

#[tokio::test]
async fn the_ring_goes_only_in_slot_eleven_and_is_never_consumed() {
    let s = setup().await;
    let (a, key) = account(&s, "wed-wear", &[(KASEL, 0), (FREY, MAX_POINT)]).await;
    let add = |index: i64| {
        let db = s.db.clone();
        async move {
            crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES($1,$2) RETURNING slot_index")
                .bind(a).bind(index).fetch_one(&db).await.unwrap()
        }
    };
    let (ring, other, gear) = (add(9_910_002).await, add(9_910_064).await, add(1001).await);
    let wear = |hero: i64, part: i64, slot: i64| {
        crate::api::inventory::equip::set_equip(State(s.clone()), Bytes::from(format!("SessionKey={key}&HeroIndex={hero}&HeroPartIndex={part}&EquipItemSlotIndex={slot}")))
    };
    let worn = |hero: i64| {
        let db = s.db.clone();
        async move {
            crate::db::query_as::<(i64, i64)>("SELECT equip_item_slot_index_1,equip_item_slot_index_11 FROM heroes WHERE account_id=$1 AND hero_index=$2")
                .bind(a).bind(hero).fetch_one(&db).await.unwrap()
        }
    };
    assert!(wear(KASEL, 1, ring).await.is_err(), "a ring is not a weapon");
    assert!(wear(KASEL, 11, gear).await.is_err(), "gear is not a ring");
    // Any Hero may wear any ring; a second ring replaces the first.
    wear(KASEL, 11, ring).await.unwrap();
    let swapped = wear(KASEL, 11, other).await.unwrap().0;
    assert_eq!((swapped.un_equipped_slot_index.clone(), worn(KASEL).await), (vec![ring as i32], (0, other)));
    wear(FREY, 11, other).await.unwrap();
    assert_eq!((worn(KASEL).await, worn(FREY).await), ((0, 0), (0, other)));
    let mut db = s.db.acquire().await.unwrap();
    assert!(extensions::material(&mut db, a, ring).await.is_err(), "never fodder");
    assert!(extensions::material(&mut db, a, gear).await.is_ok());
}
