use super::*;
use crate::api::community::tests::{login, setup};

async fn scalar(s: &AppState, sql: &str, a: i64) -> i64 {
    crate::db::query_scalar::<i64>(sqlx::AssertSqlSafe(sql)).bind(a).fetch_one(&s.db).await.unwrap()
}
async fn mail(s: &AppState, a: i64, gold: i64) {
    crate::db::query("INSERT INTO mails(account_id,sender,title,content,reward_gold,reward_gem,reward_items,reward_currencies,expires_at) VALUES($1,'Test','Gift','Gift',$2,0,'[]','[]','2099-01-01 00:00:00')")
        .bind(a).bind(gold).execute(&s.db).await.unwrap();
}
async fn pending(s: &AppState, a: i64) -> i64 {
    scalar(s, "SELECT count(*) FROM mails WHERE account_id=$1 AND is_received=0", a).await
}
async fn gold(s: &AppState, a: i64) -> i64 { scalar(s, "SELECT gold FROM user_info WHERE account_id=$1", a).await }
async fn gem(s: &AppState, a: i64) -> i64 { scalar(s, "SELECT gem FROM user_info WHERE account_id=$1", a).await }
async fn claims(s: &AppState, a: i64) -> i64 {
    scalar(s, "SELECT COALESCE((SELECT claims FROM attendance_calendar_state WHERE account_id=$1 AND idx=1),0)", a).await
}
async fn tick(s: &AppState, a: i64, tasks: Value) {
    let mut db = s.db.acquire().await.unwrap();
    save_choices(&mut db, a, &tasks).await.unwrap();
}
/// Move the assistant's own record `days` into the past (a player away).
async fn age(s: &AppState, a: i64, days: i64) {
    let mut db = s.db.acquire().await.unwrap();
    let mut state = load(&mut db, a).await.unwrap();
    state["LastRunDay"] = json!(n(&state, "LastRunDay") - days);
    for part in ["Done", "Seen", "Enabled"] {
        let keys: Vec<String> = state[part].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
        for k in keys { state[part][&k] = json!(n(&state[part], &k) - days); }
    }
    crate::api::extensions::put(&mut db, a, KIND, 0, &state).await.unwrap();
    crate::db::query("UPDATE attendance_calendar_state SET last_day=date('now',$1) WHERE account_id=$2")
        .bind(format!("-{days} days")).bind(a).execute(&mut *db).await.unwrap();
}
/// Daily missions "log in" and "buy in a shop" (Achievements, Type 2).
const LOGIN_MISSION: i64 = 1101;
const SHOP_MISSION: i64 = 1104;
async fn claimed(s: &AppState, a: i64, mission: i64) -> i64 {
    scalar(s, &format!("SELECT count(*) FROM progression_claims WHERE account_id=$1 AND family='achievement' AND idx={mission} AND period=date('now')"), a).await
}
fn status<'a>(summary: &'a Value, key: &str) -> &'a str {
    summary["Tasks"].as_array().unwrap().iter().find(|t| t["Key"] == key).and_then(|t| t["Status"].as_str()).unwrap_or("")
}

#[tokio::test]
async fn assistant_runs_only_ticked_tasks_once_a_day() {
    let s = setup().await;
    let u = login(&s, "assistant-once").await;
    let a = n(&u["UserInfo"], "AccountId");
    let day = today();
    // Start from an empty inbox and room below the gold cap.
    crate::db::query("UPDATE mails SET is_received=1 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    crate::db::query("UPDATE user_info SET gold=1000000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    mail(&s, a, 1000).await;
    mail(&s, a, 2000).await;
    let (g0, r0) = (gold(&s, a).await, gem(&s, a).await);

    // Nothing ticked: nothing happens.
    let summary = run_for(&s, a, day).await.unwrap();
    assert!(summary["Tasks"].as_array().unwrap().is_empty(), "{summary}");
    assert_eq!((pending(&s, a).await, gold(&s, a).await, claims(&s, a).await), (2, g0, 0));

    // Only the ticked task runs; the unavailable ruby-only task cannot be ticked.
    tick(&s, a, json!({"mail": true, "guild_gold": true})).await;
    let saved = view(&mut s.db.acquire().await.unwrap(), a).await.unwrap();
    let gg = saved["Tasks"].as_array().unwrap().iter().find(|t| t["Key"] == "guild_gold").unwrap();
    assert_eq!((gg["Checked"].clone(), gg["Available"].clone()), (json!(false), json!(false)));
    let summary = run_for(&s, a, day).await.unwrap();
    assert_eq!(status(&summary, "mail"), "done", "{summary}");
    assert_eq!(summary["Gold"], 3000);
    assert_eq!((pending(&s, a).await, gold(&s, a).await), (0, g0 + 3000));
    assert_eq!(claims(&s, a).await, 0, "attendance ran without being ticked");

    // The same day again: nothing twice.
    let summary = run_for(&s, a, day).await.unwrap();
    assert_eq!(status(&summary, "mail"), "already", "{summary}");
    assert_eq!(gold(&s, a).await, g0 + 3000);
    // A run that found nothing keeps the day's useful summary.
    let kept = view(&mut s.db.acquire().await.unwrap(), a).await.unwrap();
    assert_eq!(kept["Summary"]["Gold"], 3000, "{kept}");
    // New mail the same day is received by the next run, once.
    mail(&s, a, 500).await;
    let summary = run_for(&s, a, day).await.unwrap();
    assert_eq!((status(&summary, "mail"), summary["Gold"].clone()), ("done", json!(500)), "{summary}");
    run_for(&s, a, day).await.unwrap();
    assert_eq!((pending(&s, a).await, gold(&s, a).await), (0, g0 + 3500));

    // Unticked: stays off.
    mail(&s, a, 500).await;
    tick(&s, a, json!({"mail": false})).await;
    age(&s, a, 1).await;
    run_for(&s, a, day).await.unwrap();
    assert_eq!(pending(&s, a).await, 1);
    assert_eq!(gem(&s, a).await, r0, "the assistant changed ruby");
}

#[tokio::test]
async fn assistant_catches_up_attendance_for_days_away() {
    let s = setup().await;
    let u = login(&s, "assistant-away").await;
    let a = n(&u["UserInfo"], "AccountId");
    let day = today();
    let reward = |k: usize| s.tables.progression.calendars[0]["Reward"][k]["Reward"][0].clone();
    let item = n(&reward(0), "Value");
    let count = |s: AppState| async move {
        scalar(&s, &format!("SELECT COALESCE((SELECT count FROM items WHERE account_id=$1 AND item_index={item}),0)"), a).await
    };

    tick(&s, a, json!({"attendance": true})).await;
    let summary = run_for(&s, a, day).await.unwrap();
    assert_eq!(status(&summary, "attendance"), "done", "{summary}");
    assert_eq!((claims(&s, a).await, summary["AbsentDays"].clone()), (1, json!(0)), "{summary}");
    run_for(&s, a, day).await.unwrap();
    assert_eq!(claims(&s, a).await, 1, "claimed twice the same day");

    // Away two days (last run three days ago): days 2 and 3 caught up, plus today.
    age(&s, a, 3).await;
    let before = count(s.clone()).await;
    let summary = run_for(&s, a, day).await.unwrap();
    assert_eq!(summary["AbsentDays"], 2, "{summary}");
    assert_eq!(claims(&s, a).await, 4, "{summary}");
    let expected: i64 = (1..4).map(|k| reward(k)).filter(|r| n(r, "Value") == item).map(|r| n(&r, "Count")).sum();
    assert_eq!(count(s.clone()).await - before, expected);
    run_for(&s, a, day).await.unwrap();
    assert_eq!(claims(&s, a).await, 4, "caught up twice");

    // At most seven days are caught up.
    age(&s, a, 20).await;
    let summary = run_for(&s, a, day).await.unwrap();
    assert_eq!(summary["AbsentDays"], 7);
    assert_eq!(claims(&s, a).await, 4 + 7 + 1);

    // A task ticked today never catches up the days before it.
    let v = login(&s, "assistant-late").await;
    let b = n(&v["UserInfo"], "AccountId");
    tick(&s, b, json!({"mail": true})).await;
    run_for(&s, b, day).await.unwrap();
    age(&s, b, 5).await;
    tick(&s, b, json!({"mail": true, "attendance": true})).await;
    run_for(&s, b, day).await.unwrap();
    assert_eq!(claims(&s, b).await, 1, "attendance caught up days before it was ticked");
}

#[tokio::test]
async fn assistant_shop_and_guild_stay_within_their_rules() {
    let s = setup().await;
    let u = login(&s, "assistant-shop").await;
    let a = n(&u["UserInfo"], "AccountId");
    crate::db::query("UPDATE user_info SET gold=5000000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let (r0, e0) = (gem(&s, a).await, scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id=$1", a).await);
    tick(&s, a, json!({"shop": true, "guild": true, "daily": true, "weekly": true, "dispatch": true})).await;
    let summary = run_for(&s, a, today()).await.unwrap();
    assert_eq!(status(&summary, "shop"), "done", "{summary}");
    let spent = 5_000_000 - gold(&s, a).await + n(&summary, "Gold");
    assert!(spent <= SHOP_DAILY_GOLD && n(&summary, "GoldSpent") <= SHOP_DAILY_GOLD, "{summary}");
    assert!(gold(&s, a).await >= SHOP_GOLD_RESERVE);
    // Ruby only ever grows (mission rewards), and only by what the summary reports.
    assert_eq!(gem(&s, a).await, r0 + n(&summary, "Gem"), "{summary}");
    assert!(n(&summary, "Gem") >= 0);
    let bought = scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id=$1", a).await - e0;
    assert_eq!(bought, n(&summary, "Equipment"), "equipment not from rewards: {summary}");
    // No guild: skipped with a reason, not an error.
    assert_eq!(status(&summary, "guild"), "skipped", "{summary}");
    // Buying in the shop completes the daily shop mission, claimed in the same run.
    assert_eq!(status(&summary, "daily"), "done", "{summary}");
    // Nothing to collect is not a completed task.
    assert_eq!(status(&summary, "dispatch"), "nothing", "{summary}");
    let state = load(&mut s.db.acquire().await.unwrap(), a).await.unwrap();
    assert_eq!((n(&state["Done"], "dispatch"), n(&state["Done"], "guild")), (0, 0), "{state}");
    assert_eq!(claimed(&s, a, SHOP_MISSION).await, 1, "shop mission left unclaimed: {summary}");
    // Same day: the shop does not buy again.
    let g = gold(&s, a).await;
    let summary = run_for(&s, a, today()).await.unwrap();
    assert_eq!(status(&summary, "shop"), "already");
    assert_eq!(gold(&s, a).await, g);
}

#[tokio::test]
async fn assistant_runs_at_login_before_the_snapshot() {
    let s = setup().await;
    let u = login(&s, "assistant-login").await;
    let a = n(&u["UserInfo"], "AccountId");
    crate::db::query("UPDATE mails SET is_received=1 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    crate::db::query("UPDATE user_info SET gold=1000000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    tick(&s, a, json!({"mail": true})).await;
    mail(&s, a, 4000).await;
    let again = login(&s, "assistant-login").await;
    assert_eq!(pending(&s, a).await, 0);
    assert_eq!(n(&again["UserInfo"], "Gold"), 1_004_000, "login snapshot predates the assistant");
    let summary = crate::api::extensions::get(&mut s.db.acquire().await.unwrap(), a, KIND, 1).await.unwrap();
    assert_eq!(status(&summary, "mail"), "done", "{summary}");
}

#[tokio::test]
async fn assistant_claims_the_login_mission_on_the_first_login_of_the_day() {
    let s = setup().await;
    let u = login(&s, "assistant-first-login").await;
    let a = n(&u["UserInfo"], "AccountId");
    tick(&s, a, json!({"daily": true})).await;
    // As on the next day: today's login is not counted yet.
    crate::db::query("UPDATE progression_login SET last_day=date('now','-1 day') WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    crate::db::query("DELETE FROM progression_metrics WHERE account_id=$1 AND kind='LoginDaily'").bind(a).execute(&s.db).await.unwrap();
    let again = login(&s, "assistant-first-login").await;
    assert_eq!(claimed(&s, a, LOGIN_MISSION).await, 1, "the login mission was not complete when the assistant ran");
    let info = again["AchievementInfos"].as_array().unwrap().iter().find(|m| m["AchievementIndex"] == LOGIN_MISSION).unwrap();
    assert_eq!(info["LastStep"], 1, "{info}");
    let days = scalar(&s, "SELECT days FROM progression_login WHERE account_id=$1", a).await;
    assert_eq!(days, 2, "the login was counted twice");
}

#[tokio::test]
async fn assistant_claims_missions_completed_after_its_first_run() {
    let s = setup().await;
    let u = login(&s, "assistant-again").await;
    let a = n(&u["UserInfo"], "AccountId");
    tick(&s, a, json!({"daily": true})).await;
    assert_eq!(status(&run_for(&s, a, today()).await.unwrap(), "daily"), "done");
    assert_eq!(claimed(&s, a, SHOP_MISSION).await, 0);
    let again = run_for(&s, a, today()).await.unwrap();
    assert_eq!(status(&again, "daily"), "already", "{again}");
    // The player buys something later the same day, then presses Run.
    tick(&s, a, json!({"daily": true, "shop": true})).await;
    crate::db::query("UPDATE user_info SET gold=5000000 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let key = u["UserInfo"]["SessionKey"].as_str().unwrap();
    let reply = run(State(s.clone()), Bytes::from(format!("SessionKey={key}"))).await.unwrap().0;
    assert_eq!(status(&reply["RunSummary"], "daily"), "done", "{}", reply["RunSummary"]);
    assert_eq!(claimed(&s, a, SHOP_MISSION).await, 1);
    // The reply carries the refreshed missions for the client's screens.
    let info = reply["AchievementInfos"].as_array().unwrap().iter().find(|m| m["AchievementIndex"] == SHOP_MISSION).unwrap();
    assert_eq!(info["LastStep"], 1, "{info}");
    assert_eq!(reply["BaseResult"], "Success");
}

/// The client's reward screen needs every reward by id, not only totals.
#[test]
fn assistant_summary_lists_each_item_and_equipment() {
    let (mut items, mut equips, mut other) = Default::default();
    collect(&json!({"ItemResults": [{"ItemIndex": 7, "AddCount": 2}, {"ItemIndex": 7, "AddCount": 3}],
        "EquipItemResults": [{"ItemIndex": 9, "Star": 4}, {"ItemIndex": 9, "Star": 4}],
        "Nested": {"equipItemInfos": [{"ItemIndex": 9, "Star": 5}]},
        "CurrencyResults": [{"CurrencyType": "PvpCoin", "AddValue": 3300}, {"CurrencyType": "Gold", "AddValue": 5}]}),
        &mut items, &mut equips, &mut other);
    assert_eq!(items.into_iter().collect::<Vec<(i64, i64)>>(), vec![(7, 5)]);
    assert_eq!(equips.into_iter().collect::<Vec<((i64, i64), i64)>>(), vec![((9, 4), 2), ((9, 5), 1)]);
    assert_eq!(other.into_iter().collect::<Vec<(String, i64)>>(), vec![("PvpCoin".to_owned(), 3300)]);
}
