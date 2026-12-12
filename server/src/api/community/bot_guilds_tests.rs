use super::*;
use crate::api::community::bots::{bots, daily, today};
use crate::api::community::tests::{call, login, setup};

async fn scalar(s: &AppState, sql: &str) -> i64 {
    crate::db::query_scalar::<i64>(sqlx::AssertSqlSafe(sql)).fetch_one(&s.db).await.unwrap()
}
async fn plan(s: &AppState) -> Vec<Bot> {
    let mut db = s.db.acquire().await.unwrap();
    bots(&mut db).await.unwrap()
}
async fn guild_ids(s: &AppState) -> Vec<i64> {
    let mut db = s.db.acquire().await.unwrap();
    guilds(&mut db).await.unwrap()
}
async fn info(s: &AppState, g: i64) -> Value {
    let mut db = s.db.acquire().await.unwrap();
    guild::state(&mut db, s, g).await.unwrap()
}

/// Wednesday of a Guild War season, and Conquest in its battle days, whatever
/// day the tests run on.
fn battle_days(s: &mut AppState) {
    let rules = &mut std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut s.tables).arena_guild).rules;
    rules["SeasonEpoch"] = json!(time(now().div_euclid(86400) * 86400 - 3 * 86400));
    rules["GuildConquestTestTime"] = json!(1767628800 + 41 * 604800 + 3 * 86400);
}

/// Every row the account owns, in full. Only what the game itself sends all
/// guild members when a raid boss falls (a mail and its claim) is left out.
pub(in crate::api::community) async fn owned_rows(s: &AppState, a: i64) -> String {
    let mut out = String::new();
    for (table, key) in [("accounts", "account_id"), ("user_info", "account_id"), ("heroes", "account_id"), ("hero_details", "account_id"),
        ("equip_items", "account_id"), ("items", "account_id"), ("costumes", "account_id"), ("extension_state", "account_id"),
        ("battle_currencies", "account"), ("arena_scores", "account"), ("arena_runs", "account"), ("battle_scores", "account"),
        ("challenge_results", "account"), ("guild_members", "account_id"), ("guild_arena_decks", "account"), ("guild_battle_scores", "account"),
        ("campaign_progress", "account_id"), ("shop_purchase_ledger", "account_id")] {
        let columns: Vec<String> = crate::db::query_scalar("SELECT name FROM pragma_table_info($1) ORDER BY cid").bind(table).fetch_all(&s.db).await.unwrap();
        let row = columns.iter().map(|c| format!("quote(\"{c}\")")).collect::<Vec<_>>().join("||','||");
        let rows: Vec<String> = crate::db::query_scalar(sqlx::AssertSqlSafe(format!("SELECT {row} FROM {table} WHERE {key}={a} ORDER BY 1"))).fetch_all(&s.db).await.unwrap();
        out += &format!("{table}:{rows:?}\n");
    }
    for (what, sql) in [("claims", format!("SELECT kind||target||period FROM community_claims WHERE account={a} AND kind!='guild_raid_kill' ORDER BY 1")),
        ("state", format!("SELECT kind||idx||data FROM community_state WHERE owner={a} AND kind NOT IN ('guild','guild_raid','guild_booty','guild_arena','guild_conquest','guild_conquest_play','guild_conquest_history','bot_guild_day') ORDER BY 1")),
        ("mails", format!("SELECT title FROM mails WHERE account_id={a} AND title!='Guild raid boss defeated' ORDER BY 1"))] {
        let rows: Vec<String> = crate::db::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_all(&s.db).await.unwrap();
        out += &format!("{what}:{rows:?}\n");
    }
    out
}

#[tokio::test]
async fn bots_fill_four_guilds_led_by_bots() {
    let s = setup().await;
    let u = login(&s, "guild-seats").await;
    let a = n(&u["UserInfo"], "AccountId");
    assert_eq!(daily(&s).await.unwrap(), 99);
    let guilds = guild_ids(&s).await;
    assert_eq!(guilds.len(), 4);
    assert_eq!(scalar(&s, "SELECT count(*) FROM guilds").await, 4);
    // The player takes the seat kept in guild A.
    let joined = call(&s, &u, "guild/request_join_guild", &format!("GuildId={}", guilds[0])).await;
    assert_eq!((joined["Result"].as_str(), n(&joined, "JoinWay")), (Some("Success"), 1), "{joined}");
    assert!(scalar(&s, &format!("SELECT count(*) FROM guild_members WHERE account_id={a}")).await == 1);

    for (slot, g) in guilds.iter().enumerate() {
        let v = info(&s, *g).await;
        let seats = n(row(&s, "GuildLevel", &[("Level", n(&v, "Level"))]).unwrap(), "MaxMember");
        assert_eq!(n(&v, "CurMember"), 25, "{}", v["Name"]);
        assert!(seats - 25 <= 1, "{} has {seats} seats", v["Name"]);
        assert_eq!(n(&v, "JoinWay"), if slot == 0 { 1 } else { 2 });
        assert_eq!((n(&v, "AutoApply"), n(&v, "AutoApplySuppress")), (1, 1));
        // One master and two vice masters, all bots; every tier is present.
        assert_eq!(scalar(&s, &format!("SELECT count(*) FROM guild_members WHERE guild_id={g} AND role=2 AND account_id>=900001")).await, 1);
        assert_eq!(scalar(&s, &format!("SELECT count(*) FROM guild_members WHERE guild_id={g} AND role=1 AND account_id>=900001")).await, 2);
        assert_eq!(scalar(&s, &format!("SELECT count(DISTINCT tier) FROM guild_members m JOIN bot_accounts b USING(account_id) WHERE guild_id={g}")).await, 4);
    }
    assert_eq!(scalar(&s, "SELECT count(*) FROM guild_members WHERE account_id>=900001").await, 99);
}

/// The F4.2 layout: eighty bots in eight guilds of ten.
async fn old_layout(s: &AppState) -> Vec<i64> {
    crate::db::query("DELETE FROM bot_accounts WHERE slot>80").execute(&s.db).await.unwrap();
    daily(s).await.unwrap();
    let mut tx = crate::database::begin(&s.db).await.unwrap();
    for slot in GUILDS..OLD_GUILDS {
        let members: Vec<i64> = crate::db::query_scalar("SELECT account_id FROM bot_accounts WHERE (slot-1)%8=$1 ORDER BY slot DESC")
            .bind(slot).fetch_all(&mut *tx).await.unwrap();
        for bot in &members {
            let (g, role) = guild::membership(&mut tx, *bot).await.unwrap();
            if role == 2 {
                let heir: i64 = crate::db::query_scalar("SELECT m.account_id FROM guild_members m JOIN bot_accounts b USING(account_id) WHERE m.guild_id=$1 AND (b.slot-1)%8<4 ORDER BY b.slot DESC LIMIT 1")
                    .bind(g).fetch_one(&mut *tx).await.unwrap();
                guild::execute(&mut tx, s, *bot, &form(&[("DelegateAccountId", heir.to_string())]), "delegate_master").await.unwrap();
            }
            guild::execute(&mut tx, s, *bot, &form(&[]), "withdraw_guild").await.unwrap();
            forget_withdrawal(&mut tx, *bot).await.unwrap();
        }
        hero::currency(&mut tx, members[0], "Gold", 3_000_000).await.unwrap();
        let made = guild::execute(&mut tx, s, members[0], &form(&[("name", format!("Old guild {slot}")), ("joinWay", "1".into()), ("countryCode", "VESPA".into())]), "create_guild").await.unwrap();
        let g = n(&made, "GuildId");
        for bot in &members[1..] {
            guild::execute(&mut tx, s, *bot, &form(&[("GuildId", g.to_string())]), "request_join_guild").await.unwrap();
        }
        put(&mut tx, 0, "bot_guild", slot, &json!({"GuildId": g})).await.unwrap();
    }
    for bot in bots(&mut tx).await.unwrap().iter().filter(|b| (b.slot - 1) % 8 >= GUILDS) {
        crate::api::community::bots::rotate(&mut tx, s, bot, today()).await.unwrap();
    }
    tx.commit().await.unwrap();
    assert_eq!(scalar(s, "SELECT count(*) FROM guilds").await, 8);
    let mut db = s.db.acquire().await.unwrap();
    let mut out = vec![];
    for slot in 0..OLD_GUILDS { out.push(guild_of_slot(&mut db, slot).await.unwrap()); }
    out
}
/// Migration 0004's new rows, for a plan cut back to eighty bots.
async fn add_new_bots(s: &AppState) {
    let sql = include_str!("../../../migrations_sqlite/0004_bots_100.sql");
    let sql = sql.lines().filter(|l| !l.starts_with("--")).collect::<Vec<_>>().join("\n");
    for statement in sql.split(';').filter(|v| !v.trim().is_empty()) {
        crate::db::query(sqlx::AssertSqlSafe(statement.to_owned())).execute(&s.db).await.unwrap();
    }
}

#[tokio::test]
async fn eight_guilds_merge_into_four_around_the_player() {
    // The player sits in guild A (as on the phone), then in a retired guild.
    for home in [0usize, 5] {
        let s = setup().await;
        let u = login(&s, &format!("guild-merge-{home}")).await;
        let a = n(&u["UserInfo"], "AccountId");
        let old = old_layout(&s).await;
        assert_eq!(call(&s, &u, "guild/request_join_guild", &format!("GuildId={}", old[home])).await["Result"], "Success");
        assert_eq!(call(&s, &u, "guild/contribute_guild", "").await["Result"], "Success");
        let points = n(&info(&s, old[home]).await, "ActivityPoint");
        let before = owned_rows(&s, a).await;

        add_new_bots(&s).await;
        assert_eq!(daily(&s).await.unwrap(), 19, "only the new bots have a day to play");
        let guilds = guild_ids(&s).await;
        assert_eq!(scalar(&s, "SELECT count(*) FROM guilds").await, 4);
        assert!(guilds.contains(&old[home]), "the player's guild was disbanded");
        assert_eq!(owned_rows(&s, a).await, before, "the merge changed the player's data");
        assert!(n(&info(&s, old[home]).await, "ActivityPoint") >= points, "the guild lost points");
        let mut members = vec![];
        for g in &guilds { members.push(n(&info(&s, *g).await, "CurMember")); }
        members.sort();
        assert_eq!(members, if home == 0 { vec![25, 25, 25, 25] } else { vec![24, 25, 25, 26] });
        assert_eq!(scalar(&s, "SELECT count(*) FROM guild_members WHERE account_id>=900001").await, 99);
        // Moved and new bots have decks in their new guild.
        assert_eq!(scalar(&s, "SELECT count(DISTINCT d.account) FROM guild_arena_decks d JOIN guild_members m ON m.account_id=d.account AND m.guild_id=d.guild_id WHERE d.account>=900001").await, 99);
        // Newcomers have a played record by tier; everyone else's is as it was.
        let average = |tier: &str| format!("SELECT CAST(avg(q.score) AS INTEGER) FROM arena_scores q JOIN bot_accounts b ON b.account_id=q.account WHERE b.slot>80 AND b.tier='{tier}'");
        assert!(scalar(&s, &average("elite")).await > scalar(&s, &average("weak")).await);
        assert_eq!(scalar(&s, "SELECT min(wins+losses) FROM arena_scores WHERE account>900080").await.min(1), 1);
        assert_eq!(daily(&s).await.unwrap(), 0);
    }
}

#[tokio::test]
async fn a_paired_guild_is_merged_only_after_its_season() {
    let mut s = setup().await;
    battle_days(&mut s);
    let old = old_layout(&s).await;
    let season = arena::season(&s).0;
    let mut db = s.db.acquire().await.unwrap();
    for (g, peer) in [(old[0], old[6]), (old[6], old[0])] {
        put(&mut db, g, "guild_arena", season, &json!({"Applied": true, "Peer": peer, "AppliedTime": null})).await.unwrap();
    }
    drop(db);
    add_new_bots(&s).await;
    daily(&s).await.unwrap();
    assert_eq!(scalar(&s, "SELECT count(*) FROM guilds").await, 5);
    assert_eq!(n(&info(&s, old[6]).await, "CurMember"), 10);
    let mut db = s.db.acquire().await.unwrap();
    crate::db::query("DELETE FROM community_state WHERE kind='guild_arena' AND owner IN ($1,$2)").bind(old[0]).bind(old[6]).execute(&mut *db).await.unwrap();
    drop(db);
    daily(&s).await.unwrap();
    assert_eq!(scalar(&s, "SELECT count(*) FROM guilds").await, 4);
    assert_eq!(scalar(&s, "SELECT count(*) FROM guild_members WHERE account_id>=900001").await, 99);
}

#[tokio::test]
async fn officers_open_events_and_members_play_them_every_day() {
    let mut s = setup().await;
    battle_days(&mut s);
    let u = login(&s, "guild-days").await;
    let a = n(&u["UserInfo"], "AccountId");
    for hero in 2..=4 {
        crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,star,level) VALUES($1,$2,$2,5,60) ON CONFLICT DO NOTHING").bind(a).bind(hero).execute(&s.db).await.unwrap();
    }
    daily(&s).await.unwrap();
    let guilds = guild_ids(&s).await;
    let g = guilds[0];
    assert_eq!(call(&s, &u, "guild/request_join_guild", &format!("GuildId={g}")).await["Result"], "Success");
    assert_eq!(call(&s, &u, "guild_arena/set_guild_arena_deck", "HeroIndices1=[2,3,4]").await["Result"], "Success");
    let before = owned_rows(&s, a).await;
    let mut start = vec![];
    for g in &guilds { start.push(n(&info(&s, *g).await, "ActivityPoint")); }

    let list = plan(&s).await;
    let day = today();
    assert_eq!(run(&s, &list, day).await.unwrap(), 99);
    assert_eq!(owned_rows(&s, a).await, before, "guild duties changed the player's data");

    let (season, session) = (arena::season(&s).0, conquest::session_index(&s));
    for (i, g) in guilds.iter().enumerate() {
        // Events: registered for Conquest (one group of four) and Guild War, raid bosses up.
        assert_eq!(scalar(&s, &format!("SELECT count(*) FROM community_state WHERE owner={g} AND kind='guild_conquest' AND idx={session} AND json_extract(data,'$.Applied')=1 AND json_extract(data,'$.GroupIndex')=1")).await, 1);
        assert_eq!(scalar(&s, &format!("SELECT count(*) FROM community_state WHERE owner={g} AND kind='guild_arena' AND idx={season} AND json_extract(data,'$.Applied')=1 AND json_extract(data,'$.Peer')>0")).await, 1);
        assert!(scalar(&s, &format!("SELECT count(*) FROM community_state WHERE owner={g} AND kind='guild_raid'")).await > 0);
        // Members: most checked in, attacked the raid and Conquest bosses.
        assert!(scalar(&s, &format!("SELECT count(*) FROM community_claims WHERE kind='guild_attend_total' AND target={g} AND account>=900001")).await >= 18);
        for (kind, period) in [("raid", season), ("suppress", session)] {
            let attackers = scalar(&s, &format!("SELECT count(DISTINCT account) FROM guild_battle_scores WHERE guild_id={g} AND kind='{kind}' AND season={period} AND score>0 AND account>=900001")).await;
            assert!(attackers >= 18, "{kind}: {attackers} attackers in guild {i}");
        }
        assert!(n(&info(&s, *g).await, "ActivityPoint") > start[i], "guild {i} earned nothing");
    }
    // Tickets were spent, and bot rubies paid for bot contributions.
    assert!(scalar(&s, "SELECT min(guild_raid_ticket) FROM user_info WHERE account_id>=900001").await == 0);
    assert_eq!(scalar(&s, "SELECT max(gem) FROM user_info WHERE account_id>=900001").await, 0);
    // Guild War: bots fought bots; the player's decks stand.
    assert!(scalar(&s, "SELECT count(*) FROM guild_arena_records").await > 10);
    assert_eq!(scalar(&s, &format!("SELECT count(*) FROM guild_arena_records WHERE account={a} OR enemy={a}")).await, 0);
    assert_eq!(scalar(&s, "SELECT count(*) FROM mails WHERE account_id>=900001").await, 0);

    // The ranking board lists all four guilds with scores.
    let board = call(&s, &u, "guild_ranking_board/get_guild_ranking_board_ranker_list", "BoardType=1&PageNo=0").await;
    let ranks = board["RankerInfos"].as_array().unwrap();
    assert!(ranks.len() == 4 && ranks.iter().all(|v| n(v, "Score") > 0), "{board}");

    // The same day again does nothing.
    let damage = scalar(&s, "SELECT sum(score) FROM guild_battle_scores").await;
    assert_eq!(run(&s, &list, day).await.unwrap(), 0);
    assert_eq!(scalar(&s, "SELECT sum(score) FROM guild_battle_scores").await, damage);

    // The next day (its recharge and check-in included) everything goes on.
    let raised: Vec<i64> = { let mut v = vec![]; for g in &guilds { v.push(scalar(&s, &format!("SELECT sum(contribution) FROM guild_members WHERE guild_id={g}")).await); } v };
    crate::db::query("UPDATE user_info SET guild_raid_ticket=2 WHERE account_id>=900001").execute(&s.db).await.unwrap();
    crate::db::query("DELETE FROM community_state WHERE owner>=900001 AND kind IN ('guild_ticket','guild_conquest_keys','guild_contribution')").execute(&s.db).await.unwrap();
    crate::db::query("DELETE FROM community_claims WHERE account>=900001 AND kind IN ('guild_attend','guild_attend_total','guild_attendance_reward')").execute(&s.db).await.unwrap();
    assert_eq!(run(&s, &list, day + 1).await.unwrap(), 99);
    assert!(scalar(&s, "SELECT sum(score) FROM guild_battle_scores").await > damage);
    for (i, g) in guilds.iter().enumerate() {
        assert!(scalar(&s, &format!("SELECT sum(contribution) FROM guild_members WHERE guild_id={g}")).await > raised[i]);
    }
    assert_eq!(owned_rows(&s, a).await, before, "the second day changed the player's data");
}

#[tokio::test]
async fn closed_events_wait_for_their_schedule() {
    let mut s = setup().await;
    battle_days(&mut s);
    {
        // First day of both: registration only.
        let rules = &mut std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut s.tables).arena_guild).rules;
        rules["SeasonEpoch"] = json!(time(now().div_euclid(86400) * 86400));
        rules["GuildConquestTestTime"] = json!(1767628800 + 41 * 604800 + 3600);
    }
    daily(&s).await.unwrap();
    let list = plan(&s).await;
    run(&s, &list, today()).await.unwrap();
    assert_eq!(scalar(&s, "SELECT count(*) FROM community_state WHERE kind='guild_conquest' AND json_extract(data,'$.Applied')=1").await, 4);
    assert_eq!(scalar(&s, "SELECT count(*) FROM community_state WHERE kind='guild_arena' AND json_extract(data,'$.Applied')=1 AND COALESCE(json_extract(data,'$.Peer'),0)=0").await, 4);
    assert_eq!(scalar(&s, "SELECT count(*) FROM guild_battle_scores WHERE kind='suppress'").await, 0);
    assert_eq!(scalar(&s, "SELECT count(*) FROM guild_arena_records").await, 0);
    // Later the same day the battles open, and the next tick plays them.
    battle_days(&mut s);
    assert_eq!(run(&s, &list, today()).await.unwrap(), 99);
    assert!(scalar(&s, "SELECT count(*) FROM guild_battle_scores WHERE kind='suppress'").await > 0);
    assert!(scalar(&s, "SELECT count(*) FROM guild_arena_records").await > 0);
}

#[tokio::test]
async fn officers_spend_points_but_keep_the_guild_nearly_full() {
    let s = setup().await;
    daily(&s).await.unwrap();
    let g = guild_ids(&s).await[1];
    let mut db = s.db.acquire().await.unwrap();
    for _ in 0..12 {
        let mut v = guild::state(&mut db, &s, g).await.unwrap();
        for kind in ["ActivityPoint", "Wood", "Stone", "Metal"] { v[kind] = json!(n(&v, kind) + 500_000); }
        guild::save(&mut db, g, &v).await.unwrap();
        invest(&mut db, &s, g).await.unwrap();
    }
    let v = guild::state(&mut db, &s, g).await.unwrap();
    // 25 members fill 86% of level 3's 29 seats, but not 80% of level 4's 32.
    assert_eq!(n(&v, "Level"), 3);
    assert!(v["GuildBuildingInfos"].as_array().unwrap().iter().any(|b| n(b, "BuildingIndex") != 1 && n(b, "BuildingLevel") > 1), "{v}");
    assert!(v["SkillInfos"].as_array().unwrap().iter().any(|k| n(k, "SkillLevel") > 1), "{v}");
}
