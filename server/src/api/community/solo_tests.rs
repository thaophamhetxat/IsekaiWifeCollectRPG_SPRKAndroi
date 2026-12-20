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

async fn set_state(s: &AppState, a: i64, state: &Value) {
    crate::db::query("INSERT INTO extension_state(account_id,kind,idx,data) VALUES($1,'sprk_solo',0,$2) ON CONFLICT(account_id,kind,idx) DO UPDATE SET data=excluded.data")
        .bind(a).bind(state.to_string()).execute(&s.db).await.unwrap();
}
async fn state_of(s: &AppState, a: i64) -> Value {
    let raw: String = crate::db::query_scalar("SELECT data FROM extension_state WHERE account_id=$1 AND kind='sprk_solo' AND idx=0").bind(a).fetch_one(&s.db).await.unwrap();
    serde_json::from_str(&raw).unwrap()
}

#[test]
fn bot_records_grow_through_the_week_and_follow_the_score() {
    for day in 0..14 {
        for bot in 900_001..900_100 {
            let (w, l) = bot_record(1200, bot, day);
            assert!(w > 0 && l > 0, "{bot} {day}");
            let (weak, _) = bot_record(900, bot, day);
            let (elite, _) = bot_record(1700, bot, day);
            assert!(weak <= w && w <= elite);
        }
    }
}

/// The board rows of a season, by account: (zero-based rank, score).
async fn board_rows(s: &AppState, a: i64) -> std::collections::HashMap<i64, (i64, i64)> {
    let mut out = std::collections::HashMap::new();
    for page in 0..5 {
        let r = ranking_for(s, a, false, page, today()).await.unwrap();
        for row in r["Rankers"].as_array().unwrap() {
            out.insert(n(&row["UserInfo"], "AccountId"), (n(row, "Rank"), n(row, "MatchScore")));
        }
    }
    out
}

#[tokio::test]
async fn solo_vs_and_result_show_solo_rank_score_and_record() {
    let s = setup().await;
    let u = login(&s, "solo-vs").await;
    let a = n(&u["UserInfo"], "AccountId");
    super::super::bots::daily(&s).await.unwrap();
    let hero: i64 = scalar(&s, "SELECT min(hero_index) FROM heroes WHERE account_id=$1", a).await;
    let before = arena_rows(&s, a).await;
    let m = start_for(&s, a, hero, 50, 0).await.unwrap();
    let rows = board_rows(&s, a).await;
    // The player: Solo rank, score and record, not Victory's.
    let me = &m["MyInfo"];
    assert_eq!((n(me, "Rank"), n(&me["BattleInfo"], "MatchScore")), rows[&a]);
    assert_eq!(n(&me["BattleInfo"], "Rank"), n(me, "Rank"));
    assert_eq!((n(&me["BattleInfo"], "SeasonWin"), n(&me["BattleInfo"], "SeasonLose")), (0, 0));
    // The bot: its place and score on the same board, and a record.
    let npc = &m["MatchedNpcInfo"];
    let bot = n(&npc["UserInfo"], "AccountId");
    assert_eq!((n(npc, "Rank"), n(&npc["BattleInfo"], "MatchScore")), rows[&bot]);
    assert!(n(&npc["BattleInfo"], "SeasonWin") + n(&npc["BattleInfo"], "SeasonLose") > 0, "{npc}");
    // The result tells the standing before and after (one-based).
    let won = result_for(&s, a, n(&m, "MatchUid"), true, today()).await.unwrap();
    assert_eq!((n(&won, "PrevScore"), n(&won, "PrevRank")), (START_SCORE, rows[&a].0 + 1));
    assert_eq!(n(&won, "Score"), START_SCORE + WIN_POINTS);
    assert!(n(&won, "Rank") <= n(&won, "PrevRank"));
    // Showing Solo on the VS screen changes no Arena standing.
    assert_eq!(arena_rows(&s, a).await, before);
}

#[tokio::test]
async fn solo_board_pages_through_a_hundred_players_with_one_hero_each() {
    let s = setup().await;
    let u = login(&s, "solo-board").await;
    let a = n(&u["UserInfo"], "AccountId");
    super::super::bots::daily(&s).await.unwrap();
    let before = arena_rows(&s, a).await;
    let day = today();
    for prev in [false, true] {
        let mut seen = std::collections::BTreeSet::new();
        let mut last = i64::MAX;
        let mut mine = 0;
        for page in 0..5 {
            let r = ranking_for(&s, a, prev, page, day).await.unwrap();
            assert_eq!((n(&r, "Pages"), n(&r, "Page"), n(&r, "BoardEntries")), (5, page, 100));
            let rows = r["Rankers"].as_array().unwrap();
            assert_eq!(rows.len(), 20);
            for row in rows {
                assert_eq!(n(row, "Rank"), seen.len() as i64, "zero-based, in order");
                assert!(seen.insert(n(&row["UserInfo"], "AccountId")));
                assert!(n(row, "MatchScore") <= last);
                last = n(row, "MatchScore");
                let heroes = row["HeroInfos"].as_array().unwrap();
                assert_eq!(heroes.len(), 1, "one Hero: {row}");
                assert!(n(&heroes[0], "Index") > 0 && n(&heroes[0], "Star") > 0);
                assert!(!row["UserInfo"]["Nick"].as_str().unwrap().is_empty() || row["IsMe"] == true);
                if row["IsMe"] == true {
                    mine += 1;
                    assert_eq!(n(&r, "BoardRank"), n(row, "Rank") + 1);
                    assert_eq!(n(&row["UserInfo"], "AccountId"), a);
                }
            }
        }
        assert_eq!((seen.len(), mine), (100, 1));
        // Page -1 is the player's own page.
        let own = ranking_for(&s, a, prev, -1, day).await.unwrap();
        assert!(own["Rankers"].as_array().unwrap().iter().any(|r| r["IsMe"] == true));
    }
    let now = ranking_for(&s, a, false, 0, day).await.unwrap();
    let last = ranking_for(&s, a, true, 0, day).await.unwrap();
    assert_ne!(now["Rankers"], last["Rankers"], "last season is its own board");
    let r = ranking_for(&s, a, false, 0, day).await.unwrap();
    assert!(n(&r, "SeasonRemain") > 0 && n(&r, "SeasonRemain") <= n(&r, "SeasonLength"));
    // Looking at the board changes nothing.
    assert_eq!(arena_rows(&s, a).await, before);
    // The Hero shown for the player is the one they registered.
    let hero: i64 = scalar(&s, "SELECT min(hero_index) FROM heroes WHERE account_id=$1", a).await;
    start_for(&s, a, hero, 50, 0).await.unwrap();
    let own = ranking_for(&s, a, false, -1, day).await.unwrap();
    let me = own["Rankers"].as_array().unwrap().iter().find(|r| r["IsMe"] == true).unwrap().clone();
    assert_eq!(n(&me["HeroInfos"][0], "Index"), hero);
    assert_eq!(n(&own["MyHero"][0], "Index"), hero);
}

#[tokio::test]
async fn solo_season_pays_the_bracket_of_the_final_rank_once() {
    let s = setup().await;
    let u = login(&s, "solo-season").await;
    let a = n(&u["UserInfo"], "AccountId");
    super::super::bots::daily(&s).await.unwrap();
    let current = arena::season(&s).0;
    let before = arena_rows(&s, a).await;
    let g0 = gold(&s, a).await;
    let mails = "SELECT count(*) FROM mails WHERE account_id=$1 AND title='Solo 1v1 season reward'";
    let ruby = |raw: String| n(&serde_json::from_str::<Value>(&raw).unwrap()[0], "Amount");

    // A state from before Solo seasons joins the running one with its score.
    set_state(&s, a, &json!({"Score": 1200, "Wins": 10, "Losses": 2, "Day": 1, "Rewarded": 3, "NextUid": 13, "Pending": null})).await;
    let r = ranking_for(&s, a, false, 0, today()).await.unwrap();
    assert_eq!((n(&r, "Score"), n(&r, "Wins")), (1200, 10));
    assert_eq!(n(&state_of(&s, a).await, "Season"), current);
    assert_eq!(scalar(&s, mails, a).await, 0);

    // Final ranks across the brackets, each paid for its own season.
    let mut paid = std::collections::BTreeMap::new();
    for (i, score) in [9999, 1570, 1540, 1480, 1300, 900].into_iter().enumerate() {
        let old = current - 1 - i as i64;
        set_state(&s, a, &json!({"Season": old, "Score": score, "Wins": 5, "Losses": 1, "Streak": 2, "Day": 7, "Rewarded": 4, "NextUid": 20, "Pending": {"MatchUid": 19}, "Hero": 1})).await;
        for _ in 0..2 { ranking_for(&s, a, false, 0, today()).await.unwrap(); }
        let state = state_of(&s, a).await;
        assert_eq!((n(&state, "Season"), n(&state, "Score"), n(&state, "Wins"), n(&state, "Streak")), (current, START_SCORE, 0, 0));
        // A match in flight and the day's reward count carry over.
        assert_eq!((n(&state["Pending"], "MatchUid"), n(&state, "Rewarded"), n(&state, "NextUid")), (19, 4, 20));
        let rank = n(&state["Prev"], "Rank");
        assert_eq!((n(&state["Prev"], "Season"), n(&state["Prev"], "Score")), (old, score));
        let (content, raw): (String, String) = crate::db::query_as("SELECT content,reward_currencies FROM mails WHERE account_id=$1 AND title='Solo 1v1 season reward' ORDER BY mail_id DESC LIMIT 1").bind(a).fetch_one(&s.db).await.unwrap();
        assert_eq!(content, format!("Rank {rank}, period {old}"));
        let expected = match rank { 1 => 10000, 2..=5 => 7000, 6..=10 => 5000, 11..=25 => 4000, 26..=50 => 3000, 51..=75 => 2000, _ => 1800 };
        assert_eq!(ruby(raw), expected, "rank {rank}");
        paid.insert(rank, expected);
        assert_eq!(scalar(&s, mails, a).await, i as i64 + 1, "one mail per season");
        // Last season's board keeps the final score.
        if old == current - 1 {
            let prev = ranking_for(&s, a, true, -1, today()).await.unwrap();
            assert_eq!(n(&prev, "BoardRank"), rank);
            assert!(prev["Rankers"].as_array().unwrap().iter().any(|r| r["IsMe"] == true && n(r, "MatchScore") == score));
        }
    }
    assert_eq!(paid.keys().next(), Some(&1));
    assert!(paid.len() >= 5, "{paid:?}");

    // A season without a match pays nothing.
    set_state(&s, a, &json!({"Season": current - 20, "Score": 1000, "Wins": 0, "Losses": 0})).await;
    ranking_for(&s, a, false, 0, today()).await.unwrap();
    assert_eq!(scalar(&s, mails, a).await, 6);
    // Nothing else moved: the rewards wait in the mailbox.
    assert_eq!(gold(&s, a).await, g0);
    assert_eq!(arena_rows(&s, a).await, before);

    // A match started last season settles in the new one, once, on login or poll too.
    set_state(&s, a, &json!({"Season": current - 30, "Score": 1100, "Wins": 1, "Losses": 0, "NextUid": 3, "Pending": {"MatchUid": 2, "Opponent": 1}})).await;
    let won = result_for(&s, a, 2, true, today()).await.unwrap();
    assert_eq!((won["Result"].clone(), n(&won, "Score"), n(&won, "Wins"), n(&won, "Streak")), (json!("Success"), START_SCORE + WIN_POINTS, 1, 1));
    assert_eq!(scalar(&s, mails, a).await, 7);
    set_state(&s, a, &json!({"Season": current - 31, "Score": 1100, "Wins": 1, "Losses": 0})).await;
    login(&s, "solo-season").await;
    assert_eq!(scalar(&s, mails, a).await, 8);
}

#[tokio::test]
async fn arena_rank_mail_pays_the_hundred_player_brackets() {
    let s = setup().await;
    let u = login(&s, "rank100-arena").await;
    let a = n(&u["UserInfo"], "AccountId");
    let mut tx = crate::database::begin(&s.db).await.unwrap();
    for (kind, expected) in [("arena_season_reward", [10000, 7000, 5000, 4000, 3000, 2000, 1800]), ("arena_daily_reward", [6000, 5000, 3500, 3300, 3000, 2800, 2600])] {
        for (b, amount) in crate::api::community::rank100::BRACKETS.iter().zip(expected) {
            for rank in [b.0, b.1] {
                arena::rank_mail(&mut tx, &s, a, rank, kind, &format!("t{rank}")).await.unwrap();
                let raw: String = crate::db::query_scalar("SELECT reward_currencies FROM mails WHERE account_id=$1 ORDER BY mail_id DESC LIMIT 1").bind(a).fetch_one(&mut *tx).await.unwrap();
                assert_eq!(n(&serde_json::from_str::<Value>(&raw).unwrap()[0], "Amount"), amount, "{kind} rank {rank}");
            }
        }
    }
}

#[tokio::test]
async fn levels_past_160_add_no_solo_strength() {
    let s = setup().await;
    let u = login(&s, "solo-level-cap").await;
    let a = n(&u["UserInfo"], "AccountId");
    let gear = bot_gear::Gear::load(&s);
    let mut power = Vec::new();
    for level in [100, 160, 161, 999] {
        crate::db::query("UPDATE heroes SET level=$1 WHERE account_id=$2 AND hero_index=1").bind(level).bind(a).execute(&s.db).await.unwrap();
        power.push(hero_power(&mut s.db.acquire().await.unwrap(), &gear, a, 1).await.unwrap().unwrap());
    }
    assert!(power[0] < power[1]);
    assert_eq!((power[2], power[3]), (power[1], power[1]));
}
