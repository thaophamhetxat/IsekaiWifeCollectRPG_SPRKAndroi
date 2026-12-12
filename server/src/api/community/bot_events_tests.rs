use super::*;
use crate::api::community::bot_guilds::tests::owned_rows;
use crate::api::community::bots::{bots, daily, today};
use crate::api::community::tests::{login, setup};

const STEPS: [i64; 12] = [22_000, 52_000, 89_000, 134_000, 186_000, 246_000, 314_000, 389_000, 464_000, 554_000, 644_000, 749_000];
fn step(total: i64) -> usize { STEPS.iter().filter(|t| **t <= total).count() }

/// Bot totals at the end of each event day, for bots that start on `first`
/// and are offline on `missed`.
fn season(first: i64, missed: &[i64]) -> Vec<i64> {
    let mut given = 0;
    (1..=20).map(|d| {
        if d >= first && !missed.contains(&d) { given += goal(749_000, given, 0, 20 * DAY, (d - 1) * DAY + 3600) / 1000 * 1000; }
        given
    }).collect()
}

#[test]
fn world_tree_grows_evenly_and_leaves_the_last_step_to_the_player() {
    let full = season(1, &[]);
    assert_eq!(step(full[0]), 1);
    assert!(full.windows(2).all(|w| (30_000..=40_000).contains(&(w[1] - w[0]))), "{full:?}");
    assert_eq!(step(full[19]), 11);
    // Six full player days (10,000 a day) reach step 12.
    assert!((689_000 - 1_000..=689_080).contains(&full[19]), "{full:?}");
    assert_eq!(step(full[19] + 70_000), 12);

    // Bots that arrive on December 12 catch up over the nine days left.
    let late = season(12, &[]);
    assert_eq!(late[10], 0);
    assert!(late.windows(2).all(|w| w[1] - w[0] <= 80_000), "{late:?}");
    assert_eq!((step(late[11]), step(late[19])), (2, 11), "{late:?}");
    // Days without the app are made up, and even a very late start never jumps.
    assert_eq!(step(season(1, &[5, 6, 7, 13])[19]), 11);
    assert!(season(19, &[]).windows(2).all(|w| w[1] - w[0] <= 3 * 34_454));
}

#[tokio::test]
async fn bots_contribute_to_the_open_event_once_a_day_by_tier() {
    let s = setup().await;
    let u = login(&s, "tree-player").await;
    let a = n(&u["UserInfo"], "AccountId");
    daily(&s).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    crate::api::festivals::set_override(&mut db, &s, "world-tree", "Closed", 2).await.unwrap();
    let list = bots(&mut db).await.unwrap();
    drop(db);
    assert_eq!(run(&s, &list, today()).await.unwrap(), 0, "the event is closed");

    let mut db = s.db.acquire().await.unwrap();
    crate::api::festivals::set_override(&mut db, &s, "world-tree", "Open", 2).await.unwrap();
    let season = crate::api::festivals::Calendar::load(&mut db, &s).await.unwrap().world_tree().unwrap();
    drop(db);
    // A bot that took part last year: its old run's points expire first.
    crate::db::query("INSERT INTO extension_state(account_id,kind,idx,data) VALUES(900099,'festival_expiry',0,'{\"GrowWorldTreePoint\":1}') ON CONFLICT DO NOTHING").execute(&s.db).await.unwrap();
    let before = owned_rows(&s, a).await;
    let added = run(&s, &list, today()).await.unwrap();
    assert!(added > 0 && added % 1000 == 0, "{added}");
    let mut db = s.db.acquire().await.unwrap();
    let total = n(&crate::api::extensions::get(&mut db, 0, "event_group", season).await.unwrap(), "Total");
    drop(db);
    assert_eq!(total, added);
    // By tier, within the daily limit, and nothing left over on the bots.
    let rows: Vec<(String, i64)> = crate::db::query_as("SELECT b.tier,SUM(json_extract(e.data,'$.TotalCount'))/COUNT(*) FROM extension_state e JOIN bot_accounts b ON b.account_id=e.account_id WHERE e.kind='event_step' GROUP BY b.tier")
        .fetch_all(&s.db).await.unwrap();
    let of = |tier: &str| rows.iter().find(|r| r.0 == tier).map_or(0, |r| r.1);
    assert!(of("elite") > of("medium") && of("strong") > of("weak"), "{rows:?}");
    let top: i64 = crate::db::query_scalar("SELECT MAX(json_extract(data,'$.DailyCount')) FROM extension_state WHERE kind='event_step'").fetch_one(&s.db).await.unwrap();
    assert!(top <= 10_000, "{top}");
    let left: i64 = crate::db::query_scalar("SELECT COALESCE(SUM(value),0) FROM battle_currencies WHERE kind='GrowWorldTreePoint'").fetch_one(&s.db).await.unwrap();
    assert_eq!(left, 0);

    // Again on the same day: nothing. The player's data never changed.
    assert_eq!(run(&s, &list, today()).await.unwrap(), 0);
    assert_eq!(owned_rows(&s, a).await, before);

    // Group steps pay only a player who contributed, one step at a time.
    let key = u["UserInfo"]["SessionKey"].as_str().unwrap().to_owned();
    let ask = |path: &'static str, args: &str| {
        let (s, body) = (s.clone(), Bytes::from(format!("SessionKey={key}&{args}")));
        async move { crate::api::live::execute_request(&s, path, body).await.unwrap() }
    };
    let shown = ask("event_step/get_event_step_info", "").await;
    assert_eq!(n(&shown["EventStepInfo"], "GroupTotalCount"), added, "{shown}");
    assert_ne!(ask("event_step/get_event_step_reward", "EventStepType=2").await["Result"], "Success");
    let mut db = s.db.acquire().await.unwrap();
    hero::currency(&mut db, a, "GrowWorldTreePoint", 1000).await.unwrap();
    drop(db);
    assert_eq!(ask("event_step/put_event_step", "").await["Result"], "Success");
    let paid = ask("event_step/get_event_step_reward", "EventStepType=2").await;
    assert_eq!((paid["Result"].as_str(), n(&paid, "RewardStep")), (Some("Success"), 1), "{paid}");
}
