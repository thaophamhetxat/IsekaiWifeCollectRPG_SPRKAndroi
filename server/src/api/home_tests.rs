use super::*;
use crate::api::community::tests::{login, setup};

/// Frey: an adult woman of the Hero table. Kasel (1) is a man, Cleo (3) is 17.
const FREY: i64 = 2;
const ARTEMIA: i64 = 64;

async fn table(s: &AppState, sql: &str, a: i64) -> String {
    crate::db::query_scalar::<Option<String>>(sqlx::AssertSqlSafe(sql)).bind(a).fetch_one(&s.db).await.unwrap().unwrap_or_default()
}

async fn own(s: &AppState, a: i64, hero: i64, star: i64) {
    crate::db::query("DELETE FROM heroes WHERE account_id=$1 AND hero_index=$2").bind(a).bind(hero).execute(&s.db).await.unwrap();
    crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,level,star) VALUES($1,$2,$2,1,$3)")
        .bind(a).bind(hero).bind(star).execute(&s.db).await.unwrap();
}

async fn account(s: &AppState, name: &str, heroes: &[(i64, i64)]) -> i64 {
    let a = n(&login(s, name).await["UserInfo"], "AccountId");
    crate::db::query("DELETE FROM heroes WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    for (hero, star) in heroes {
        own(s, a, *hero, *star).await;
    }
    a
}

async fn gold(s: &AppState, a: i64) -> i64 {
    crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap()
}

async fn set_point(db: &mut DbConn, a: i64, hero: i64, point: i64) {
    let mut f = Friendship::load(db, a, hero, 0).await.unwrap();
    f.state["Point"] = json!(point);
    f.save(db, a).await.unwrap();
}

#[tokio::test]
async fn home_keeps_the_chosen_hero_and_changes_nothing_else() {
    let s = setup().await;
    let a = account(&s, "home-hero", &[(1, 5), (3, 5), (FREY, 3), (ARTEMIA, 2)]).await;
    const PLAYER: &str = "SELECT json_group_array(json_array(gold,gem,stamina)) FROM user_info WHERE account_id=$1";
    const HEROES: &str = "SELECT json_group_array(json_array(hero_index,level,closeness)) FROM heroes WHERE account_id=$1";
    const REST: &str = "SELECT json_group_array(json_array(kind,idx,data)) FROM extension_state WHERE account_id=$1 AND kind<>'sprk_home'";
    let before = (table(&s, PLAYER, a).await, table(&s, HEROES, a).await, table(&s, REST, a).await);

    let mut db = s.db.acquire().await.unwrap();
    let v = view(&mut db, a, 10).await.unwrap();
    assert_eq!(v["Heroes"], json!([FREY, ARTEMIA]));
    assert_eq!((n(&v, "HeroIndex"), n(&v, "Point"), n(&v, "Level")), (FREY, 0, 0));
    let residents = residents(&mut db, a).await.unwrap();
    store(&mut db, a, ARTEMIA, &residents).await.unwrap();
    // A man, a minor, a Hero not owned, or nonsense: refused, the saved Hero stays.
    for bad in [1, 3, 55, 0, -1, 999_999] {
        assert!(store(&mut db, a, bad, &residents).await.is_err(), "{bad}");
    }
    assert_eq!(view(&mut db, a, 10).await.unwrap()["HeroIndex"], json!(ARTEMIA));
    drop(db);
    assert_eq!(before, (table(&s, PLAYER, a).await, table(&s, HEROES, a).await, table(&s, REST, a).await));
}

#[tokio::test]
async fn a_hero_who_may_not_live_here_gives_way_and_that_is_saved() {
    let s = setup().await;
    let a = account(&s, "home-kasel", &[(1, 5), (FREY, 1), (ARTEMIA, 4)]).await;
    let mut db = s.db.acquire().await.unwrap();
    for old in [1, 3] {
        crate::api::extensions::put(&mut db, a, KIND, 0, &json!({"HeroIndex": old})).await.unwrap();
        assert_eq!(view(&mut db, a, 10).await.unwrap()["HeroIndex"], json!(ARTEMIA));
        assert_eq!(n(&crate::api::extensions::get(&mut db, a, KIND, 0).await.unwrap(), "HeroIndex"), ARTEMIA);
    }
    drop(db);
    // Nobody to move in: an empty room, not an error; the buttons are refused.
    let men = account(&s, "home-men", &[(1, 5)]).await;
    let mut db = s.db.acquire().await.unwrap();
    let v = view(&mut db, men, 10).await.unwrap();
    assert_eq!((v["HeroIndex"].clone(), v["Heroes"].clone(), v["Result"].clone()), (json!(0), json!([]), json!("Success")));
    assert!(act(&mut db, men, Action::Greet, 10).await.is_err());
}

#[tokio::test]
async fn greeting_and_talking_add_their_points_within_the_days_turns() {
    let s = setup().await;
    let a = account(&s, "home-talk", &[(FREY, 3), (ARTEMIA, 2)]).await;
    let mut db = s.db.acquire().await.unwrap();
    let v = act(&mut db, a, Action::Greet, 10).await.unwrap();
    assert_eq!((n(&v, "Added"), n(&v, "Point"), v["Greeted"].clone()), (10, 10, json!(true)));
    let v = act(&mut db, a, Action::Greet, 10).await.unwrap();
    assert_eq!((n(&v, "Added"), n(&v, "Point"), v["Reason"].clone()), (0, 10, json!("Greeted")));

    let mut total = 10;
    for (i, pick) in [0, 1, 0, 1, 1].into_iter().enumerate() {
        let v = act(&mut db, a, Action::Talk(pick), 10).await.unwrap();
        total += TALK_POINTS[pick];
        assert_eq!((n(&v, "Added"), n(&v, "Point"), n(&v, "TalksLeft")), (TALK_POINTS[pick], total, 4 - i as i64));
    }
    let v = act(&mut db, a, Action::Talk(0), 10).await.unwrap();
    assert_eq!((n(&v, "Added"), n(&v, "Point"), v["Reason"].clone()), (0, total, json!("NoTalks")));

    // Each Hero has their own points and turns.
    let residents = residents(&mut db, a).await.unwrap();
    store(&mut db, a, ARTEMIA, &residents).await.unwrap();
    let v = view(&mut db, a, 10).await.unwrap();
    assert_eq!((n(&v, "Point"), n(&v, "TalksLeft"), v["Greeted"].clone()), (0, 5, json!(false)));
    store(&mut db, a, FREY, &residents).await.unwrap();

    // The next day gives the turns back and keeps the points.
    let v = view(&mut db, a, 11).await.unwrap();
    assert_eq!((n(&v, "Point"), n(&v, "TalksLeft"), n(&v, "GiftsLeft"), v["Greeted"].clone()), (total, 5, 3, json!(false)));
    assert_eq!(n(&act(&mut db, a, Action::Greet, 11).await.unwrap(), "Point"), total + 10);

    assert_eq!((choice("0", "0").unwrap(), choice("15", "1").unwrap()), (0, 1));
    for (q, c) in [("16", "0"), ("-1", "0"), ("0", "2"), ("", ""), ("0", "-1")] {
        assert!(choice(q, c).is_err());
    }
}

#[tokio::test]
async fn gifts_cost_gold_three_times_a_day_and_never_without_effect() {
    let s = setup().await;
    let a = account(&s, "home-gift", &[(FREY, 3)]).await;
    let start = gold(&s, a).await;
    for i in 1..=3 {
        let mut db = s.db.acquire().await.unwrap();
        let v = act(&mut db, a, Action::Gift(1), 10).await.unwrap();
        assert_eq!((n(&v, "Added"), n(&v, "Point"), n(&v, "GiftsLeft"), n(&v, "Gold")), (50, 50 * i, 3 - i, start - 60_000 * i));
        drop(db);
        assert_eq!(gold(&s, a).await, start - 60_000 * i);
    }
    let left = start - 180_000;
    {
        let mut db = s.db.acquire().await.unwrap();
        let v = act(&mut db, a, Action::Gift(1), 10).await.unwrap();
        assert_eq!((n(&v, "Added"), n(&v, "Point"), v["Reason"].clone(), n(&v, "Gold")), (0, 150, json!("NoGifts"), 0));
    }
    assert_eq!(gold(&s, a).await, left);

    // One gold short: refused, nothing taken, the turn stays. Exactly enough: sold.
    for (have, reason, point, rest, turns) in [(59_999, "NoGold", 150, 59_999, 3), (60_000, "", 200, 0, 2)] {
        crate::db::query("UPDATE user_info SET gold=$1 WHERE account_id=$2").bind(have).bind(a).execute(&s.db).await.unwrap();
        let mut db = s.db.acquire().await.unwrap();
        let v = act(&mut db, a, Action::Gift(1), 11).await.unwrap();
        assert_eq!((v["Reason"].clone(), n(&v, "Point"), n(&v, "GiftsLeft"), n(&v, "Gold")), (json!(reason), point, turns, rest));
        drop(db);
        assert_eq!(gold(&s, a).await, rest);
    }

    // Friendship is full: the gift is not sold.
    crate::db::query("UPDATE user_info SET gold=100000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    set_point(&mut db, a, FREY, MAX_POINT).await;
    let v = act(&mut db, a, Action::Gift(1), 12).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Point"), n(&v, "GiftsLeft")), (json!("MaxPoint"), MAX_POINT, 3));
    drop(db);
    assert_eq!(gold(&s, a).await, 100_000);
}

async fn give_potions(s: &AppState, a: i64, count: i64) {
    crate::db::query("DELETE FROM items WHERE account_id=$1 AND item_index=$2").bind(a).bind(HEART_POTION).execute(&s.db).await.unwrap();
    crate::db::query("INSERT INTO items(account_id,item_index,count) VALUES($1,$2,$3)").bind(a).bind(HEART_POTION).bind(count).execute(&s.db).await.unwrap();
}

#[tokio::test]
async fn heart_potions_leave_the_bag_with_their_points_and_the_excess_is_cut() {
    let s = setup().await;
    let a = account(&s, "home-potion", &[(FREY, 3)]).await;
    let mut db = s.db.acquire().await.unwrap();
    let v = view(&mut db, a, 10).await.unwrap();
    assert_eq!((n(&v, "Potions"), n(&v, "PotionPoint")), (0, 1_000));
    let v = act(&mut db, a, Action::Potion(1), 10).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Point")), (json!("NoPotion"), 0));
    drop(db);
    give_potions(&s, a, 12).await;
    let start = gold(&s, a).await;
    let mut db = s.db.acquire().await.unwrap();
    set_point(&mut db, a, FREY, 265).await;
    // Ten fill 265 exactly past the maximum; an eleventh would give nothing.
    let v = act(&mut db, a, Action::Potion(11), 10).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Point"), n(&v, "Potions")), (json!("TooMany"), 265, 12));
    let v = act(&mut db, a, Action::Potion(2), 10).await.unwrap();
    assert_eq!((n(&v, "Added"), n(&v, "Point"), n(&v, "Potions"), n(&v["Items"][0], "AddCount"), n(&v["Items"][0], "NewCount"), n(&v, "GiftsLeft")), (2_000, 2_265, 10, -2, 10, 3));
    let v = act(&mut db, a, Action::Potion(8), 10).await.unwrap();
    assert_eq!((n(&v, "Added"), n(&v, "Point"), n(&v, "Potions"), v["LevelUp"].clone()), (7_735, MAX_POINT, 2, json!(true)));
    let v = act(&mut db, a, Action::Potion(1), 10).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Potions")), (json!("MaxPoint"), 2));
    drop(db);
    assert_eq!(gold(&s, a).await, start);
}

#[tokio::test]
async fn several_gold_gifts_at_once_stay_within_the_days_turns() {
    let s = setup().await;
    let a = account(&s, "home-many", &[(FREY, 3)]).await;
    crate::db::query("UPDATE user_info SET gold=1000000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    let v = act(&mut db, a, Action::Gift(4), 10).await.unwrap();
    assert_eq!((v["Reason"].clone(), n(&v, "Point"), n(&v, "GiftsLeft")), (json!("NoGifts"), 0, 3));
    let v = act(&mut db, a, Action::Gift(2), 10).await.unwrap();
    assert_eq!((n(&v, "Point"), n(&v, "GiftsLeft"), n(&v, "Gold")), (100, 1, 880_000));
    let v = act(&mut db, a, Action::Gift(2), 10).await.unwrap();
    assert_eq!(v["Reason"], json!("NoGifts"));
    set_point(&mut db, a, FREY, MAX_POINT - 60).await;
    let v = act(&mut db, a, Action::Gift(3), 11).await.unwrap();
    assert_eq!(v["Reason"], json!("TooMany"));
    let v = act(&mut db, a, Action::Gift(2), 11).await.unwrap();
    assert_eq!((n(&v, "Added"), n(&v, "Point"), n(&v, "Gold")), (60, MAX_POINT, 760_000));
}

#[tokio::test]
async fn levels_follow_the_table_and_stop_at_fiancee_without_a_wedding() {
    for (i, (point, _)) in LEVELS.iter().enumerate() {
        assert_eq!(level(point - 1, true), i);
        assert_eq!(level(*point, true), i + 1);
    }
    assert_eq!((level(0, false), level(9_100, false), level(MAX_POINT, false), level(MAX_POINT, true)), (0, 19, 19, 20));

    let s = setup().await;
    let a = account(&s, "home-level", &[(FREY, 3)]).await;
    let mut db = s.db.acquire().await.unwrap();
    for (point, expect, title) in [(95, 1, "Người lạ"), (1245, 6, "Crush đơn phương"), (3395, 11, "Người đặc biệt"), (6645, 16, "Người yêu chính thức"), (9095, 19, "Vị hôn thê")] {
        set_point(&mut db, a, FREY, point).await;
        let v = act(&mut db, a, Action::Talk(1), 10 + point).await.unwrap();
        assert_eq!((n(&v, "Level"), v["Title"].clone(), v["LevelUp"].clone()), (expect, json!(title), json!(true)));
        let v = act(&mut db, a, Action::Talk(1), 10 + point).await.unwrap();
        assert_eq!((n(&v, "Level"), v["LevelUp"].clone()), (expect, json!(false)));
    }
    // The points stop at 10000, and full points alone do not marry.
    set_point(&mut db, a, FREY, MAX_POINT - 4).await;
    let v = act(&mut db, a, Action::Talk(0), 1).await.unwrap();
    assert_eq!((n(&v, "Added"), n(&v, "Point"), n(&v, "Level"), v["Title"].clone(), v["LevelUp"].clone()), (4, MAX_POINT, 19, json!("Vị hôn thê"), json!(false)));
    assert_eq!(n(&act(&mut db, a, Action::Greet, 1).await.unwrap(), "Added"), 0);
}

#[tokio::test]
async fn the_routes_answer_for_the_logged_in_account() {
    let s = setup().await;
    let u = login(&s, "home-routes").await;
    let a = n(&u["UserInfo"], "AccountId");
    own(&s, a, FREY, 5).await;
    let body = |rest: &str| Bytes::from(format!("SessionKey={}{rest}", u["UserInfo"]["SessionKey"].as_str().unwrap()));
    assert_eq!(save(State(s.clone()), body("&HeroIndex=2")).await.unwrap().0["HeroIndex"], json!(FREY));
    assert_eq!(greet(State(s.clone()), body("")).await.unwrap().0["Added"], json!(10));
    assert_eq!(talk(State(s.clone()), body("&Question=3&Choice=1")).await.unwrap().0["Added"], json!(5));
    assert!(talk(State(s.clone()), body("&Question=3&Choice=7")).await.is_err());
    assert_eq!(gift(State(s.clone()), body("")).await.unwrap().0["Added"], json!(50));
    assert_eq!(get(State(s.clone()), body("")).await.unwrap().0["Point"], json!(65));
    // Today's turns are on the game clock's day.
    let saved = table(&s, "SELECT data FROM extension_state WHERE account_id=$1 AND kind='sprk_home' AND idx=2", a).await;
    assert_eq!(n(&serde_json::from_str(&saved).unwrap(), "Day"), crate::clock::now().timestamp().div_euclid(86400));
}
