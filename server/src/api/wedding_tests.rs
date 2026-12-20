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

// ---- Hero Info 5A: the ring's stats, level, material and Điểm tình nghĩa ----

async fn ring_stats(s: &AppState, a: i64) -> Vec<(i64, i64, i64, i64, i64, i64)> {
    crate::db::query_as("SELECT level,star,enchant_option_index_1,enchant_option_step_1,enchant_option_index_2,enchant_option_step_2 FROM equip_items WHERE account_id=$1 AND item_index>=9910000 ORDER BY slot_index")
        .bind(a).fetch_all(&s.db).await.unwrap()
}

fn assert_rolled(row: (i64, i64, i64, i64, i64, i64)) {
    let (level, star, main, main_value, sub, sub_value) = row;
    assert_eq!((level, star), (1, 0), "level 1, saved star 0");
    let (lo, hi) = wedding_rings::MAIN_RANGE[(main - 1) as usize];
    assert!((1..=2).contains(&main) && (i64::from(lo)..=i64::from(hi)).contains(&main_value), "{row:?}");
    let (slo, shi) = wedding_rings::SUBS[(sub - 1) as usize];
    assert!((1..=6).contains(&sub) && (i64::from(slo)..=i64::from(shi)).contains(&sub_value), "{row:?}");
}

async fn material(s: &AppState, a: i64) -> i64 {
    crate::db::query_scalar("SELECT COALESCE(SUM(count),0) FROM items WHERE account_id=$1 AND item_index=$2")
        .bind(a).bind(wedding_rings::MATERIAL).fetch_one(&s.db).await.unwrap()
}

async fn married(s: &AppState, name: &str, extra: &[(i64, i64)]) -> (i64, String, i64) {
    let mut heroes = vec![(FREY, MAX_POINT)];
    heroes.extend_from_slice(extra);
    let (a, key) = account(s, name, &heroes).await;
    let mut db = s.db.acquire().await.unwrap();
    do_propose(&mut db, a, FREY, 1).await.unwrap();
    let v = do_marry(&mut db, s, a, FREY, 1).await.unwrap();
    (a, key, n(&v["EquipItems"][0], "SlotIndex"))
}

#[tokio::test]
async fn a_new_ring_has_fixed_stats_and_the_marry_reply_shows_them() {
    let s = setup().await;
    let (a, _) = account(&s, "ring-roll", &[(FREY, MAX_POINT)]).await;
    let mut db = s.db.acquire().await.unwrap();
    do_propose(&mut db, a, FREY, 1).await.unwrap();
    let v = do_marry(&mut db, &s, a, FREY, 1).await.unwrap();
    drop(db);
    let rows = ring_stats(&s, a).await;
    assert_eq!(rows.len(), 1);
    assert_rolled(rows[0]);
    assert_eq!((n(&v["EquipItems"][0], "Level"), n(&v["EquipItems"][0], "EnchantOptionIndex1"), n(&v["EquipItems"][0], "EnchantOptionStep2")), (1, rows[0].2, rows[0].5));
    // Starting the server again never rerolls.
    for _ in 0..3 {
        adopt_rings(&s.db).await.unwrap();
        assert_eq!(ring_stats(&s, a).await, rows);
    }
}

/// Seria's ring from before 5A: rolled once at start, then never again.
#[tokio::test]
async fn an_old_ring_is_rolled_exactly_once() {
    let s = setup().await;
    let (a, _) = account(&s, "ring-seria", &[(55, MAX_POINT)]).await;
    crate::db::query("INSERT INTO equip_items(account_id,item_index,created_time) VALUES($1,9910055,'2026-12-13 06:00:02')").bind(a).execute(&s.db).await.unwrap();
    assert_eq!(ring_stats(&s, a).await, vec![(0, 0, 0, 0, 0, 0)]);
    adopt_rings(&s.db).await.unwrap();
    let rows = ring_stats(&s, a).await;
    assert_eq!(rows.len(), 1);
    assert_rolled(rows[0]);
    for _ in 0..3 {
        adopt_rings(&s.db).await.unwrap();
        assert_eq!(ring_stats(&s, a).await, rows, "never rerolled or doubled");
    }
    let mut db = s.db.acquire().await.unwrap();
    assert!(!roll_ring(&mut db, a, 1).await.unwrap() || ring_stats(&s, a).await == rows);
}

#[test]
fn rolls_stay_in_range_and_cover_both_mains_and_every_sub() {
    let mut rng = rand::rng();
    let (mut mains, mut subs) = ([0; 2], [0; 6]);
    for _ in 0..4000 {
        let [main, value, sub, sub_value] = wedding_rings::roll(&mut rng);
        let (lo, hi) = wedding_rings::MAIN_RANGE[(main - 1) as usize];
        assert!((lo..=hi).contains(&value));
        let (slo, shi) = wedding_rings::SUBS[(sub - 1) as usize];
        assert!((slo..=shi).contains(&sub_value));
        mains[(main - 1) as usize] += 1;
        subs[(sub - 1) as usize] += 1;
    }
    assert!(mains.iter().all(|m| *m > 1500), "50/50: {mains:?}");
    assert!(subs.iter().all(|c| *c > 400), "{subs:?}");
}

#[test]
fn the_level_cost_table() {
    use wedding_rings::cost;
    assert_eq!((cost(0), cost(1), cost(9), cost(10), cost(19), cost(20), cost(39), cost(40), cost(49), cost(50)),
        (None, Some((1, 100_000)), Some((1, 100_000)), Some((2, 200_000)), Some((2, 200_000)), Some((3, 300_000)), Some((4, 400_000)), Some((5, 500_000)), Some((5, 500_000)), None));
    let total = (1..50).map(|l| cost(l).unwrap()).fold((0, 0), |t, c| (t.0 + c.0, t.1 + c.1));
    assert_eq!(total, (149, 14_900_000));
}

async fn gold(s: &AppState, a: i64) -> i64 {
    crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap()
}

async fn set_gold(s: &AppState, a: i64, gold: i64) {
    crate::db::query("UPDATE user_info SET gold=$1 WHERE account_id=$2").bind(gold).bind(a).execute(&s.db).await.unwrap();
}

#[tokio::test]
async fn leveling_takes_the_material_and_gold_together_and_never_the_bond() {
    let s = setup().await;
    let (a, _, slot) = married(&s, "ring-level", &[(ARTEMIA, MAX_POINT)]).await;
    let mut db = s.db.acquire().await.unwrap();
    let mut f = Friendship::load(&mut db, a, FREY, 1).await.unwrap();
    f.set_bond(120);
    f.save(&mut db, a).await.unwrap();
    drop(db);
    set_gold(&s, a, 99_999).await;
    crate::db::query("INSERT INTO items(account_id,item_index,count) VALUES($1,$2,3)").bind(a).bind(wedding_rings::MATERIAL).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    let v = do_level_up(&mut db, a, slot, 1).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Level"), n(&v, "CostMaterial"), n(&v, "CostGold"), n(&v, "Gold")), (json!("NotEnoughGold"), 1, 1, 100_000, 99_999));
    drop(db);
    assert_eq!((gold(&s, a).await, material(&s, a).await), (99_999, 3), "short of gold: nothing taken");
    // Enough gold, no stone: nothing taken either.
    set_gold(&s, a, 1_000_000).await;
    crate::db::query("DELETE FROM items WHERE account_id=$1 AND item_index=$2").bind(a).bind(wedding_rings::MATERIAL).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    assert_eq!(do_level_up(&mut db, a, slot, 1).await.unwrap()["Reason"], json!("NotEnoughMaterial"));
    drop(db);
    assert_eq!(gold(&s, a).await, 1_000_000);
    crate::db::query("INSERT INTO items(account_id,item_index,count) VALUES($1,$2,3)").bind(a).bind(wedding_rings::MATERIAL).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    let v = do_level_up(&mut db, a, slot, 1).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Level"), n(&v, "Bond"), n(&v, "Material"), n(&v["EquipItem"], "Level")), (json!(""), 2, 120, 2, 2));
    assert_eq!((n(&v["GoldResult"], "AddValue"), n(&v["GoldResult"], "NewValue")), (-100_000, 900_000));
    let f = Friendship::load(&mut db, a, FREY, 1).await.unwrap();
    assert_eq!((f.point(), f.bond(), f.level_text()), (MAX_POINT, 120, "Lv.20 — Vợ".to_string()), "the bond is never spent");
    drop(db);
    assert_eq!((gold(&s, a).await, material(&s, a).await), (900_000, 2));
    // Stats never change with the level.
    let stats = ring_stats(&s, a).await[0];
    assert_eq!(stats.0, 2);
    // A tier-2 level costs 2 stones and 200 000 gold.
    crate::db::query("UPDATE equip_items SET level=10 WHERE account_id=$1 AND slot_index=$2").bind(a).bind(slot).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    let v = do_level_up(&mut db, a, slot, 1).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Level")), (json!(""), 11));
    drop(db);
    assert_eq!((gold(&s, a).await, material(&s, a).await), (700_000, 0));
    // The top level refuses and takes nothing.
    crate::db::query("UPDATE equip_items SET level=50 WHERE account_id=$1 AND slot_index=$2").bind(a).bind(slot).execute(&s.db).await.unwrap();
    crate::db::query("INSERT INTO items(account_id,item_index,count) VALUES($1,$2,9) ON CONFLICT(account_id,item_index) DO UPDATE SET count=excluded.count").bind(a).bind(wedding_rings::MATERIAL).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    let v = do_level_up(&mut db, a, slot, 1).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "CostGold"), n(&v, "Material")), (json!("MaxLevel"), 0, 9));
    drop(db);
    assert_eq!(gold(&s, a).await, 700_000);
    // Not a ring: an error, nothing taken.
    let gear: i64 = crate::db::query_scalar("INSERT INTO equip_items(account_id,item_index) VALUES($1,1001) RETURNING slot_index").bind(a).fetch_one(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    assert!(do_level_up(&mut db, a, gear, 1).await.is_err());
}

#[tokio::test]
async fn the_ring_routes_answer() {
    let s = setup().await;
    let (a, key, slot) = married(&s, "ring-routes", &[]).await;
    let body = |rest: String| Bytes::from(format!("SessionKey={key}{rest}"));
    let v = ring_info(State(s.clone()), body(format!("&EquipItemSlotIndex={slot}"))).await.unwrap().0;
    assert_eq!((n(&v, "SprkRing"), n(&v, "HeroIndex"), n(&v, "Level"), n(&v, "MaxLevel")), (1, FREY, 1, 50));
    crate::db::query("INSERT INTO items(account_id,item_index,count) VALUES($1,$2,1)").bind(a).bind(wedding_rings::MATERIAL).execute(&s.db).await.unwrap();
    set_gold(&s, a, 150_000).await;
    let v = ring_level_up(State(s.clone()), body(format!("&EquipItemSlotIndex={slot}"))).await.unwrap().0;
    assert_eq!((v["Reason"].clone(), n(&v, "Level"), n(&v, "Gold"), n(&v, "Material")), (json!(""), 2, 50_000, 0));
    assert_eq!(gold(&s, a).await, 50_000);
    assert!(ring_info(State(s.clone()), body("".into())).await.is_err());
}

#[tokio::test]
async fn a_wifes_points_past_the_maximum_become_bond() {
    let s = setup().await;
    let (a, key, _) = married(&s, "ring-bond", &[(ARTEMIA, MAX_POINT)]).await;
    let mut db = s.db.acquire().await.unwrap();
    extensions::put(&mut db, a, KIND, 0, &json!({"HeroIndex": FREY})).await.unwrap();
    drop(db);
    let body = || Bytes::from(format!("SessionKey={key}"));
    let v = crate::api::home::greet(State(s.clone()), body()).await.unwrap().0;
    assert_eq!((n(&v, "Point"), n(&v, "Added"), n(&v, "Bond"), v["Married"].clone()), (MAX_POINT, 10, 10, json!(true)));
    // A wife at the maximum takes no gift either: nothing is paid, the bond stays.
    crate::db::query("UPDATE user_info SET gold=1000000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let v = crate::api::home::gift(State(s.clone()), body()).await.unwrap().0;
    assert_eq!((v["Reason"].clone(), n(&v, "Bond")), (json!("MaxPoint"), 10));
    let gold: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(gold, 1_000_000);
    // Not married: the points stop at the maximum and no bond is kept.
    let mut db = s.db.acquire().await.unwrap();
    extensions::put(&mut db, a, KIND, 0, &json!({"HeroIndex": ARTEMIA})).await.unwrap();
    drop(db);
    let v = crate::api::home::greet(State(s.clone()), body()).await.unwrap().0;
    assert_eq!((n(&v, "Point"), n(&v, "Added"), n(&v, "Bond")), (MAX_POINT, 0, 0));
    assert_eq!(crate::api::home::gift(State(s.clone()), body()).await.unwrap().0["Reason"], json!("MaxPoint"));
}

#[tokio::test]
async fn a_won_battle_with_a_wife_gives_one_crystal() {
    let s = setup().await;
    let (a, _, _) = married(&s, "ring-drop", &[(ARTEMIA, MAX_POINT), (KASEL, 0)]).await;
    let mut db = s.db.acquire().await.unwrap();
    let mut out = json!({"ItemResults": [{"ItemIndex": 1}]});
    battle_reward(&mut db, &s, a, &[KASEL, ARTEMIA], &mut out).await.unwrap();
    assert_eq!(out["ItemResults"].as_array().unwrap().len(), 1, "no wife, nothing");
    // Two wives in the party still give one.
    do_propose(&mut db, a, ARTEMIA, 1).await.unwrap();
    do_marry(&mut db, &s, a, ARTEMIA, 1).await.unwrap();
    battle_reward(&mut db, &s, a, &[KASEL, FREY, ARTEMIA], &mut out).await.unwrap();
    let items = out["ItemResults"].as_array().unwrap();
    assert_eq!((items.len(), n(&items[1], "ItemIndex"), n(&items[1], "NewCount")), (2, i64::from(wedding_rings::MATERIAL), 1));
    drop(db);
    assert_eq!(material(&s, a).await, 1);
}

#[tokio::test]
async fn the_material_is_a_known_item_that_cannot_be_sold() {
    let s = setup().await;
    let item = &s.tables.inventory.items[&wedding_rings::MATERIAL];
    assert_eq!((item["Code"].clone(), n(item, "Type"), item["NotForSale"].clone(), item["Breakable"].clone()), (json!("SPRK_LOVE_CRYSTAL"), 14, json!(true), json!(false)));
}

/// The client's ring code: same material, level cap, cost table and stat codes, and its
/// kin table covers exactly the 63 women of HomeHeroes.json.
#[test]
fn the_client_ring_matches_the_server() {
    let ring = include_str!("../../../client/managed/Assembly-CSharp/SprkWeddingRing.cs");
    let panel = include_str!("../../../client/managed/Assembly-CSharp/SprkRingPanel.cs");
    assert!(ring.contains(&format!("Material = {};", wedding_rings::MATERIAL)));
    assert!(ring.contains(&format!("MaxLevel = {};", wedding_rings::MAX_LEVEL)));
    assert!(ring.contains(&format!("MainAtk = {};", wedding_rings::MAIN_ATK)) && ring.contains(&format!("MainHp = {};", wedding_rings::MAIN_HP)));
    assert!(panel.contains("int tier = level / 10 + 1;") && panel.contains(&format!("gold = {} * tier;", wedding_rings::GOLD_PER_TIER)));
    let digits = |s: &str| -> Vec<i64> {
        s.split(|c: char| !c.is_ascii_digit()).filter(|t| !t.is_empty()).map(|t| t.parse().unwrap()).collect()
    };
    let kins = ring.split("Kins = new Dictionary<int, Kin>").nth(1).unwrap().split("};").next().unwrap();
    let mut heroes: Vec<i64> = kins.lines().flat_map(|l| l.split("},").map(|p| p.trim_start_matches(|c: char| c == ' ' || c == '\t' || c == '{').split(',').next().unwrap_or("").trim().to_string())).filter_map(|t| t.parse().ok()).collect();
    assert_eq!(heroes.len(), 27);
    let humans = ring.split("Humans = new int[36]").nth(1).unwrap().split("};").next().unwrap();
    heroes.extend(digits(humans));
    heroes.sort();
    let women: Vec<Value> = serde_json::from_str(include_str!("../../tables/HomeHeroes.json")).unwrap();
    let mut women: Vec<i64> = women.iter().filter(|h| h["Gender"] == "FEMALE").map(|h| n(h, "HeroIndex")).collect();
    women.sort();
    assert_eq!(women.len(), 63);
    assert_eq!(heroes, women);
}

// ---- Prompt 7: each wife's own ring, given once ----

async fn wed_record(s: &AppState, a: i64, hero: i64, extra: Value) {
    let mut db = s.db.acquire().await.unwrap();
    let mut state = json!({"Point": MAX_POINT, "Married": true, "MarriedDay": 20_800});
    for (k, v) in extra.as_object().unwrap() {
        state[k] = v.clone();
    }
    extensions::put(&mut db, a, KIND, hero, &state).await.unwrap();
}

async fn ring_given(s: &AppState, a: i64, hero: i64) -> bool {
    let mut db = s.db.acquire().await.unwrap();
    extensions::get(&mut db, a, KIND, hero).await.unwrap()[RING_GIVEN] == true
}

/// A wife married before Prompt 7 without her ring gets exactly one, rolled at level 1;
/// starting again gives nothing more, and a wife who is not married gets nothing.
#[tokio::test]
async fn a_wife_without_her_ring_gets_exactly_one_once() {
    let s = setup().await;
    let (a, _) = account(&s, "ring-backfill", &[(FREY, MAX_POINT), (ARTEMIA, MAX_POINT)]).await;
    wed_record(&s, a, FREY, json!({})).await;
    for _ in 0..3 {
        adopt_rings(&s.db).await.unwrap();
        backfill_rings(&s.db).await.unwrap();
        assert_eq!(rings(&s, a).await, vec![(9_910_002, 1)], "Frey's ring only, never doubled");
    }
    let rows = ring_stats(&s, a).await;
    assert_rolled(rows[0]);
    assert!(ring_given(&s, a, FREY).await);
    assert!(!ring_given(&s, a, ARTEMIA).await);
    // The mark is the trace: a ring gone after it was given is not given again.
    crate::db::query("DELETE FROM equip_items WHERE account_id=$1 AND item_index=9910002").bind(a).execute(&s.db).await.unwrap();
    backfill_rings(&s.db).await.unwrap();
    assert_eq!(rings(&s, a).await, vec![]);
}

/// Seria's ring from before Prompt 7 (9910055, Lv2, rolled): kept as it is, only marked.
#[tokio::test]
async fn a_wife_who_holds_her_ring_keeps_it_untouched() {
    let s = setup().await;
    let (a, _) = account(&s, "ring-keep", &[(55, MAX_POINT)]).await;
    wed_record(&s, a, 55, json!({})).await;
    crate::db::query("INSERT INTO equip_items(account_id,item_index,level,enchant_option_index_1,enchant_option_step_1,enchant_option_index_2,enchant_option_step_2,created_time) VALUES($1,9910055,2,1,833,4,63,'2026-12-13 06:00:02')")
        .bind(a).execute(&s.db).await.unwrap();
    let before = ring_stats(&s, a).await;
    assert_eq!(before, vec![(2, 0, 1, 833, 4, 63)]);
    for _ in 0..3 {
        adopt_rings(&s.db).await.unwrap();
        backfill_rings(&s.db).await.unwrap();
        assert_eq!(ring_stats(&s, a).await, before, "same ring, same level and stats");
    }
    assert!(ring_given(&s, a, 55).await);
}

/// The wedding gives her ring and marks it in the same transaction: a second marry, a
/// start of the server, or the backfill never adds another.
#[tokio::test]
async fn a_wedding_ring_is_never_doubled() {
    let s = setup().await;
    let (a, _) = account(&s, "ring-once", &[(ARTEMIA, MAX_POINT)]).await;
    let mut db = s.db.acquire().await.unwrap();
    do_propose(&mut db, a, ARTEMIA, 1).await.unwrap();
    let v = do_marry(&mut db, &s, a, ARTEMIA, 1).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v["EquipItems"][0], "ItemIndex")), (json!(""), 9_910_064));
    for _ in 0..3 {
        let again = do_marry(&mut db, &s, a, ARTEMIA, 1).await.unwrap();
        assert_eq!((again["Reason"].clone(), again["EquipItems"].clone()), (json!("Married"), json!([])));
    }
    drop(db);
    assert!(ring_given(&s, a, ARTEMIA).await);
    backfill_rings(&s.db).await.unwrap();
    assert_eq!(rings(&s, a).await, vec![(9_910_064, 1)]);
}

/// SprkWeddingRings.csv: one row per Hero who can be married, her ring's index and name,
/// and either her own icon (a real 124x124 PNG, embedded) or the shared fallback.
#[test]
fn the_ring_catalog_covers_every_wife() {
    let csv = include_str!("../../../client/managed/SprkImageRecovery/SprkWeddingRings.csv");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/managed/SprkImageRecovery");
    let mut heroes = vec![];
    let mut icons = 0;
    for line in csv.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let cells: Vec<&str> = line.split(',').collect();
        assert_eq!(cells.len(), 6, "{line}");
        let hero: i64 = cells[0].parse().unwrap();
        assert_eq!(cells[3].parse::<i32>().unwrap(), wedding_rings::index(hero), "{line}");
        assert_eq!(cells[5], format!("Vật định tình {}", cells[1]), "{line}");
        if cells[4].is_empty() {
            assert!(cells[2].is_empty(), "{line}");
        } else {
            assert_eq!(cells[4], format!("SPRK_RING_{hero}"));
            let png = std::fs::read(dir.join(format!("SprkIcons.Item.{}.png", cells[4]))).unwrap();
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!((u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap())), (124, 124));
            let n: i64 = cells[2].parse().unwrap();
            assert!((1..=50).contains(&n), "{line}");
            icons += 1;
        }
        heroes.push(hero);
    }
    let mut allowed = crate::api::home::allowed().to_vec();
    allowed.sort();
    assert_eq!(heroes, allowed, "one row per Hero who can be married, in order");
    assert_eq!(icons, 32);
    assert!(dir.join("SprkIcons.Item.SPRK_WEDDING_RING.png").exists(), "the fallback icon");
    let project = std::fs::read_to_string(dir.join("SprkImageRecovery.csproj")).unwrap();
    assert!(project.contains("SprkWeddingRings.csv") && project.contains("SprkWeddingRingVariants.csv") && project.contains("SprkIcons.*.png"));
}

/// SprkWeddingRingVariants.csv: enemy forms named by hand belong to wives, Frey sa ngã's to
/// her (85, not Frey), and Ophelia's three cards to nobody.
#[test]
fn the_enemy_forms_name_real_wives() {
    let csv = include_str!("../../../client/managed/SprkImageRecovery/SprkWeddingRingVariants.csv");
    let allowed = crate::api::home::allowed();
    let rows: Vec<(i64, i64)> = csv.lines().skip(1).filter(|l| !l.trim().is_empty())
        .map(|l| { let c: Vec<&str> = l.split(',').collect(); (c[0].parse().unwrap(), c[1].parse().unwrap()) }).collect();
    assert_eq!(rows.len(), 19);
    for (creature, hero) in &rows {
        assert!(allowed.contains(hero), "{creature} -> {hero}");
        assert!(!allowed.contains(creature), "{creature} is a Hero, matched by its own index");
        assert!(!(50_064..=50_066).contains(creature), "Ophelia's cards are not her");
    }
    for fallen in [835, 6699, 7799, 33039, 33041] {
        assert!(rows.contains(&(fallen, 85)), "{fallen}");
    }
    let ring = include_str!("../../../client/managed/Assembly-CSharp/SprkWeddingRing.cs");
    assert!(ring.contains("WifeSkillFirst = 99200000;") && ring.contains("WifeCoefficient10 = 10;"));
}
