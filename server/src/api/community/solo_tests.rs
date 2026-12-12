use super::*;
use crate::api::community::tests::{login, setup};

async fn scalar(s: &AppState, sql: &str, a: i64) -> i64 {
    crate::db::query_scalar::<i64>(sqlx::AssertSqlSafe(sql)).bind(a).fetch_one(&s.db).await.unwrap()
}
async fn gold(s: &AppState, a: i64) -> i64 { scalar(s, "SELECT gold FROM user_info WHERE account_id=$1", a).await }

/// The rows Solo must never touch: real Arena standing, Heroes and gear.
async fn arena_rows(s: &AppState, a: i64) -> String {
    let scores: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT kind,score,wins,losses FROM arena_scores WHERE account=$1 ORDER BY kind")
        .bind(a).fetch_all(&s.db).await.unwrap();
    let runs = scalar(s, "SELECT count(*) FROM arena_runs WHERE account=$1", a).await;
    let heroes: Vec<(i64, i64, i64)> = crate::db::query_as("SELECT hero_index,level,star FROM heroes WHERE account_id=$1 ORDER BY hero_index")
        .bind(a).fetch_all(&s.db).await.unwrap();
    let gear = scalar(s, "SELECT count(*) FROM equip_items WHERE account_id=$1", a).await;
    let user: (i64, i64) = crate::db::query_as("SELECT team_level,gem FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
    format!("{scores:?}{runs}{heroes:?}{gear}{user:?}")
}

#[test]
fn tiers_are_drawn_ten_thirty_forty_twenty() {
    let mut count = std::collections::HashMap::new();
    for roll in 0..100 { *count.entry(tier_for(roll)).or_insert(0) += 1; }
    assert_eq!(count["weak"], 10);
    assert_eq!(count["medium"], 30);
    assert_eq!(count["strong"], 40);
    assert_eq!(count["elite"], 20);
}

#[tokio::test]
async fn solo_fields_one_bot_hero_and_settles_each_match_once() {
    let s = setup().await;
    let u = login(&s, "solo-player").await;
    let a = n(&u["UserInfo"], "AccountId");
    crate::db::query("UPDATE heroes SET level=40,star=5 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    crate::db::query("UPDATE user_info SET gold=1000000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let hero: i64 = scalar(&s, "SELECT min(hero_index) FROM heroes WHERE account_id=$1", a).await;
    super::super::bots::daily(&s).await.unwrap();
    let before = arena_rows(&s, a).await;

    // Only an owned Hero can be fielded.
    assert!(start_for(&s, a, 999_999, 50, 0).await.is_err());

    // One opponent Hero: the best of a bot of the drawn tier.
    for (roll, tier) in [(5, "weak"), (20, "medium"), (50, "strong"), (90, "elite")] {
        let m = start_for(&s, a, hero, roll, 1).await.unwrap();
        assert_eq!(m["OpponentTier"], tier);
        let npc = &m["MatchedNpcInfo"];
        let heroes = npc["HeroInfos"].as_object().unwrap();
        assert_eq!(heroes.len(), 1, "{npc}");
        assert_eq!(npc["IsNpc"], true);
        assert!(npc["BattleInfo"].is_object());
        assert_eq!(m["MyInfo"]["HeroInfos"].as_object().unwrap().len(), 1);
        let bot = n(&npc["UserInfo"], "AccountId");
        let bot_tier: String = crate::db::query_scalar("SELECT tier FROM bot_accounts WHERE account_id=$1").bind(bot).fetch_one(&s.db).await.unwrap();
        assert_eq!(bot_tier, tier);
        // The fielded Hero is the bot's strongest pool Hero.
        let gear = bot_gear::Gear::load(&s);
        let mut db = s.db.acquire().await.unwrap();
        let pool: String = crate::db::query_scalar("SELECT pool FROM bot_accounts WHERE account_id=$1").bind(bot).fetch_one(&mut *db).await.unwrap();
        let chosen: i64 = heroes.keys().next().unwrap().parse().unwrap();
        let best = hero_power(&mut db, &gear, bot, chosen).await.unwrap().unwrap();
        for other in serde_json::from_str::<Vec<i64>>(&pool).unwrap() {
            assert!(hero_power(&mut db, &gear, bot, other).await.unwrap().unwrap_or(0.0) <= best);
        }
    }

    // A win pays gold and points once; repeating or replaying an old match pays nothing.
    let day = 30_000;
    let g0 = gold(&s, a).await;
    let first = n(&start_for(&s, a, hero, 50, 0).await.unwrap(), "MatchUid");
    let won = result_for(&s, a, first, true, day).await.unwrap();
    assert_eq!(won["Result"], "Success");
    assert_eq!((n(&won, "Gold"), n(&won, "Points"), n(&won, "Score")), (WIN_GOLD, WIN_POINTS, START_SCORE + WIN_POINTS));
    assert_eq!(gold(&s, a).await, g0 + WIN_GOLD);
    assert_eq!(n(&won, "GoldBalance"), g0 + WIN_GOLD);
    let again = result_for(&s, a, first, true, day).await.unwrap();
    assert_eq!(again["Result"], "AlreadySettled");
    let second = n(&start_for(&s, a, hero, 50, 0).await.unwrap(), "MatchUid");
    assert_eq!(result_for(&s, a, first, true, day).await.unwrap()["Result"], "AlreadySettled");
    assert_eq!(gold(&s, a).await, g0 + WIN_GOLD);

    // Ten rewarded results a day; later matches count but pay nothing.
    let lost = result_for(&s, a, second, false, day).await.unwrap();
    assert_eq!((n(&lost, "Gold"), n(&lost, "Points")), (LOSS_GOLD, 0));
    for _ in 2..DAILY_REWARDS {
        let uid = n(&start_for(&s, a, hero, 10, 0).await.unwrap(), "MatchUid");
        assert_eq!(result_for(&s, a, uid, false, day).await.unwrap()["Rewarded"], true);
    }
    let paid = gold(&s, a).await;
    let uid = n(&start_for(&s, a, hero, 10, 0).await.unwrap(), "MatchUid");
    let extra = result_for(&s, a, uid, true, day).await.unwrap();
    assert_eq!((extra["Rewarded"].clone(), n(&extra, "Gold"), n(&extra, "Points")), (json!(false), 0, 0));
    assert_eq!(gold(&s, a).await, paid);
    assert_eq!((n(&extra, "Wins"), n(&extra, "Losses"), n(&extra, "RewardedToday")), (2, DAILY_REWARDS - 1, DAILY_REWARDS));
    assert_eq!(n(&extra, "Score"), START_SCORE + WIN_POINTS);
    // A new day pays again.
    let uid = n(&start_for(&s, a, hero, 10, 0).await.unwrap(), "MatchUid");
    let next = result_for(&s, a, uid, true, day + 1).await.unwrap();
    assert_eq!((n(&next, "Gold"), n(&next, "RewardedToday")), (WIN_GOLD, 1));

    // Its own ranking: every bot and the player.
    let bots = scalar(&s, "SELECT count(*) FROM bot_accounts WHERE $1=$1", 0).await;
    assert_eq!(n(&next, "Entries"), bots + 1);
    assert!(n(&next, "Rank") >= 1 && n(&next, "Rank") <= bots + 1);
    assert_eq!(next["Top"].as_array().unwrap().len(), 10);

    // Real Arena standing, Heroes, gear and ruby untouched.
    assert_eq!(arena_rows(&s, a).await, before);
}
