use super::*;
use crate::api::community::bots::{bots as bot_list, daily};
use crate::api::community::tests::{call, login, setup};

async fn scalar(s: &AppState, sql: &str) -> i64 {
    crate::db::query_scalar::<i64>(sqlx::AssertSqlSafe(sql)).fetch_one(&s.db).await.unwrap()
}

/// The player's rows bot memory must never change (mails and rewards aside).
async fn player_rows(s: &AppState, a: i64) -> String {
    let heroes: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT hero_index,level,star,transcend FROM heroes WHERE account_id=$1 ORDER BY hero_index").bind(a).fetch_all(&s.db).await.unwrap();
    let user: (i64, i64, i64) = crate::db::query_as("SELECT team_level,gold,gem FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
    let scores: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT kind,score,wins,losses FROM arena_scores WHERE account=$1 ORDER BY kind").bind(a).fetch_all(&s.db).await.unwrap();
    let gear: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT slot_index,item_index,star,level FROM equip_items WHERE account_id=$1 ORDER BY slot_index").bind(a).fetch_all(&s.db).await.unwrap();
    format!("{heroes:?}{user:?}{scores:?}{gear:?}")
}

/// Seeded bots and a player with a few Heroes.
async fn world(name: &str, level: i64) -> (AppState, Value, i64, Vec<Bot>) {
    let s = setup().await;
    let u = login(&s, name).await;
    let a = n(&u["UserInfo"], "AccountId");
    for hero in 2..=14 {
        crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,star,level) VALUES($1,$2,$3,5,$4) ON CONFLICT DO NOTHING").bind(a).bind(hero).bind(hero).bind(level).execute(&s.db).await.unwrap();
    }
    crate::db::query("UPDATE heroes SET level=$1,star=5 WHERE account_id=$2").bind(level).bind(a).execute(&s.db).await.unwrap();
    daily(&s).await.unwrap();
    let list = { let mut db = s.db.acquire().await.unwrap(); bot_list(&mut db).await.unwrap() };
    (s, u, a, list)
}

fn trait_of_bot(b: &Bot) -> Trait { bot_life::life().profiles[&b.slot].trait_ }

async fn memory(s: &AppState, bot: i64, player: i64) -> Value {
    let mut db = s.db.acquire().await.unwrap();
    recall(&mut db, bot, player).await.unwrap()
}

async fn finish(s: &AppState, player: i64, bot: i64, mode: Mode, won: bool, team: &[i64]) {
    let mut db = s.db.acquire().await.unwrap();
    after_match(&mut db, s, player, bot, mode, won, team).await.unwrap();
}

async fn team_of(s: &AppState, bot: i64) -> Vec<i64> {
    let raw: String = crate::db::query_scalar("SELECT data FROM arena_runs WHERE account=$1 AND kind=0 AND status='complete' ORDER BY id DESC LIMIT 1").bind(bot).fetch_one(&s.db).await.unwrap();
    parse::<Value>(&raw).unwrap()["Heroes"].as_array().unwrap().iter().filter_map(Value::as_i64).collect()
}

#[test]
fn hero_meta_covers_the_catalog_with_every_role() {
    let metas = metas();
    let catalog: Value = parse(include_str!("../../../tables/BotCatalog.json")).unwrap();
    for h in catalog["Heroes"].as_array().unwrap() { assert!(metas.contains_key(&h.as_i64().unwrap()), "hero {h} has no meta"); }
    assert_eq!(metas.len(), 98);
    for role in [Role::Tank, Role::Healer, Role::Dps, Role::SubDps] { assert!(metas.values().any(|m| m.role == role), "{role:?}"); }
    for pos in [Position::Forward, Position::Middle, Position::Rear] { assert!(metas.values().any(|m| m.position == pos), "{pos:?}"); }
    assert!(metas.values().any(|m| m.magic) && metas.values().any(|m| !m.magic));
    // Knights stand in front, Priests heal.
    assert!(metas.values().filter(|m| m.class == Class::Knight).all(|m| m.role == Role::Tank && m.position == Position::Forward));
    assert!(metas.values().filter(|m| m.class == Class::Priest).all(|m| m.role == Role::Healer));
}

/// The class names must follow the game's `CreatureTagType`, the tag the
/// equipment tables use: 1 Warrior … 7 Mechanic.
#[tokio::test]
async fn hero_meta_classes_are_the_games_classes() {
    let s = setup().await;
    let classes = [Class::Warrior, Class::Archer, Class::Knight, Class::Wizard, Class::Priest, Class::Assassin, Class::Mechanic];
    for (hero, meta) in metas() {
        let tag = n(&s.tables.hero_shop.heroes[&(*hero as i32)], "TagType");
        assert_eq!(meta.class, classes[tag as usize - 1], "hero {hero}");
    }
}

#[test]
fn a_standard_team_is_front_healer_and_two_damage_dealers() {
    let by = |f: &dyn Fn(&Meta) -> bool| -> Vec<i64> { let mut v: Vec<i64> = metas().iter().filter(|(_, m)| f(m)).map(|(h, _)| *h).collect(); v.sort(); v };
    let knights = by(&|m| m.class == Class::Knight);
    let priests = by(&|m| m.role == Role::Healer);
    let damage = by(&|m| deals_damage(m) && m.class != Class::Warrior);
    let pool: Vec<i64> = [damage[0], priests[0], damage[1], knights[0], damage[2]].to_vec();
    let team = standard_team(&pool, None);
    assert_eq!(team.len(), 4);
    assert_eq!(meta(team[0]).unwrap().role, Role::Tank);
    assert_eq!(meta(team[1]).unwrap().role, Role::Healer);
    assert!(team[2..].iter().all(|h| deals_damage(&meta(*h).unwrap())));
    // Without a Knight a Warrior holds the front; without a healer the next Hero fills in.
    let warrior = by(&|m| m.class == Class::Warrior)[0];
    let team = standard_team(&[damage[0], warrior, damage[1], damage[2], damage[3]], None);
    assert_eq!(team[0], warrior);
    assert_eq!(team.len(), 4);
    assert!(standard_team(&[], None).is_empty());
}

#[test]
fn counter_classes_follow_the_leaning_of_the_players_team() {
    let pick = |f: &dyn Fn(&Meta) -> bool, count: usize| -> Vec<i64> { let mut v: Vec<i64> = metas().iter().filter(|(_, m)| f(m)).map(|(h, _)| *h).collect(); v.sort(); v.truncate(count); v };
    let magic = pick(&|m| m.magic, 4);
    assert_eq!(counter_classes(&magic), Some(vec![Class::Assassin, Class::Archer]));
    let melee = pick(&|m| m.class.melee() && !m.magic, 4);
    assert_eq!(counter_classes(&melee), Some(vec![Class::Archer, Class::Wizard, Class::Mechanic]));
    assert_eq!(counter_classes(&[]), None);
    assert_eq!(counter_classes(&[melee[0]]), None);
    // A counter puts up to two matching damage dealers in the team, never a healer's place.
    let archers = pick(&|m| m.class == Class::Archer, 3);
    let knight = pick(&|m| m.class == Class::Knight, 1)[0];
    let priest = pick(&|m| m.role == Role::Healer, 1)[0];
    let other = pick(&|m| m.class == Class::Wizard, 1)[0];
    let counter = Counter { classes: vec![Class::Archer], swaps: 2 };
    let team = standard_team(&[other, knight, priest, archers[0], archers[1], archers[2]], Some(&counter));
    assert_eq!(team.iter().filter(|h| meta(**h).unwrap().class == Class::Archer).count(), 2, "{team:?}");
    assert!(team.contains(&knight) && team.contains(&priest));
    let one = Counter { classes: vec![Class::Archer], swaps: 1 };
    let team = standard_team(&[other, knight, priest, archers[0], archers[1]], Some(&one));
    assert_eq!(team.iter().filter(|h| meta(**h).unwrap().class == Class::Archer).count(), 1, "{team:?}");
    assert!(team.contains(&other));
}

#[test]
fn only_strong_elite_or_fighting_bots_counter() {
    for tier in [Tier::Weak, Tier::Medium] {
        for t in [Trait::Diligent, Trait::Lazy, Trait::Friendly, Trait::Collector, Trait::GuildLover, Trait::MapFarmer] {
            assert_eq!(counter_chance(tier, t), 0.0, "{tier:?} {t:?}");
        }
        for t in [Trait::PvpLover, Trait::Hothead, Trait::TrashTalker] { assert!((0.4..=0.7).contains(&counter_chance(tier, t)), "{tier:?} {t:?}"); }
    }
    for t in [Trait::Diligent, Trait::Friendly] {
        assert!((0.4..=0.7).contains(&counter_chance(Tier::Strong, t)));
        assert!((0.4..=0.7).contains(&counter_chance(Tier::Elite, t)));
    }
}

#[tokio::test]
async fn memory_records_arena_and_solo_results_of_the_player() {
    let (s, u, a, _) = world("mind-memory", 60).await;
    let before = player_rows(&s, a).await;
    // A real Victory match through the API.
    let entry = "ArenaType=Normal&HeroIndices=[1,2,3,4]&LeaderHeroIndex=1";
    assert_eq!(call(&s, &u, "match/register_match", entry).await["Result"], "Success");
    let wait = call(&s, &u, "match/wait_match", "PlayOfflineMatch=true").await;
    let bot = n(&wait["MatchedNpcInfo"]["UserInfo"], "AccountId");
    assert!((900_001..=900_099).contains(&bot), "{wait}");
    assert_eq!(memory(&s, bot, a).await, json!({}), "nothing is remembered before the match");
    let won = call(&s, &u, "match/set_offline_match_result", "Win=1&PlayTime=30&AliveHeroIndices=[1]").await;
    assert_eq!(won["Result"], "Success", "{won}");
    let mem = memory(&s, bot, a).await;
    assert_eq!(mem["Arena"], json!([1, 0]), "{mem}");
    assert_eq!(mem["Team"], json!([1, 2, 3, 4]));
    assert_eq!(mem["Streak"], json!(1));
    assert_eq!(mem["Last"]["Win"], json!(true));
    assert_eq!(mem["Seen"], json!(day_of(now())));
    let best: i64 = crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1 ORDER BY level DESC,star DESC,transcend DESC,hero_index LIMIT 1").bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(mem["Best"], json!(best));

    // The same bot again, lost this time: the record and the streak follow.
    finish(&s, a, bot, Mode::Arena(0), false, &[1, 2, 3, 4]).await;
    let mem = memory(&s, bot, a).await;
    assert_eq!(mem["Arena"], json!([1, 1]));
    assert_eq!(mem["Streak"], json!(-1));
    assert_eq!(mem["Last"]["Win"], json!(false));

    // Solo is its own record, with the one Hero fielded.
    let solo = super::super::solo::start_for(&s, a, 2, 50, 0).await.unwrap();
    let rival = n(&solo["MatchedNpcInfo"]["UserInfo"], "AccountId");
    super::super::solo::result_for(&s, a, n(&solo, "MatchUid"), true, 30_000).await.unwrap();
    let mem = memory(&s, rival, a).await;
    assert_eq!(mem["Solo"], json!([1, 0]), "{mem}");
    assert_eq!(mem["Team"], json!([2]));
    assert_eq!(mem["Last"]["Mode"], json!("Solo"));

    // The player's Heroes and gear are untouched (the matches paid their usual rewards).
    let after = player_rows(&s, a).await;
    assert_eq!(after.split("](").next(), before.split("](").next(), "Heroes changed");
}

#[tokio::test]
async fn an_opponent_that_is_not_a_bot_is_not_remembered() {
    let (s, _, a, _) = world("mind-human", 60).await;
    let other = login(&s, "mind-human-2").await;
    let b = n(&other["UserInfo"], "AccountId");
    finish(&s, a, b, Mode::Arena(0), true, &[1, 2, 3, 4]).await;
    assert_eq!(scalar(&s, "SELECT count(*) FROM extension_state WHERE kind='bot_memory' AND idx>0").await, 0);
    assert_eq!(scalar(&s, "SELECT count(*) FROM mails WHERE sender IN (SELECT nick FROM accounts WHERE account_id>=900001)").await, 0);
}

#[tokio::test]
async fn bot_mails_are_few_real_and_expire_after_seven_days() {
    let (s, _, a, list) = world("mind-mail", 60).await;
    let before = player_rows(&s, a).await;
    let nick: String = crate::db::query_scalar("SELECT nick FROM accounts WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
    let best: i64 = crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1 ORDER BY level DESC,star DESC,transcend DESC,hero_index LIMIT 1").bind(a).fetch_one(&s.db).await.unwrap();
    let hero = bot_life::hero_name(bot_life::life(), best);
    // Thirty different bots that love to talk lose and win against the player in a row.
    let talkers: Vec<&Bot> = list.iter().filter(|b| matches!(trait_of_bot(b), Trait::Hothead | Trait::TrashTalker | Trait::PvpLover | Trait::Friendly)).take(30).collect();
    assert!(talkers.len() >= 20);
    for (i, b) in talkers.iter().enumerate() {
        finish(&s, a, b.account, Mode::Arena(0), i % 3 != 0, &[1, 2, 3, 4]).await;
    }
    let mails: Vec<(String, String, String, String, String)> = crate::db::query_as("SELECT sender,title,content,created_at,expires_at FROM mails WHERE account_id=$1 AND sender IN (SELECT nick FROM accounts WHERE account_id>=900001)")
        .bind(a).fetch_all(&s.db).await.unwrap();
    assert_eq!(mails.len() as i64, MAX_MAILS_PER_DAY, "the day's quota, not more: {mails:?}");
    for (sender, title, content, created, expires) in &mails {
        assert!(!title.contains('{') && !content.contains('{'), "{title} / {content}");
        assert!(content.contains(&nick), "the player's name is missing: {content}");
        assert!(content.contains("Đấu Trường"), "the real mode is missing: {content}");
        let _ = &hero;
        let c = chrono::NaiveDateTime::parse_from_str(created, "%Y-%m-%d %H:%M:%S").unwrap();
        let e = chrono::NaiveDateTime::parse_from_str(expires, "%Y-%m-%d %H:%M:%S").unwrap();
        assert_eq!((e - c).num_days(), MAIL_DAYS);
        assert!(!sender.is_empty());
    }
    let rich: i64 = crate::db::query_scalar("SELECT count(*) FROM mails WHERE account_id=$1 AND sender IN (SELECT nick FROM accounts WHERE account_id>=900001) AND (reward_items!='[]' OR reward_currencies!='[]' OR reward_gold>0 OR reward_gem>0)").bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(rich, 0, "bot mails carry no gift");

    // The next day the quota is fresh again, the mailbox stays modest.
    crate::api::extensions::put(&mut s.db.acquire().await.unwrap(), 0, "bot_mail", a, &json!({"Day": day_of(now()) - 1, "Count": 2})).await.unwrap();
    for b in talkers.iter().skip(10) { finish(&s, a, b.account, Mode::Arena(0), false, &[1, 2, 3, 4]).await; }
    let total = scalar(&s, "SELECT count(*) FROM mails WHERE sender IN (SELECT nick FROM accounts WHERE account_id>=900001)").await;
    assert!(total <= 2 * MAX_MAILS_PER_DAY && total > MAX_MAILS_PER_DAY, "{total}");

    // Beyond the mails and nothing else, the player's data is as it was.
    assert_eq!(player_rows(&s, a).await, before);
}

#[tokio::test]
async fn one_bot_writes_at_most_once_in_two_days_and_never_repeats_a_line() {
    let (s, _, a, list) = world("mind-gap", 60).await;
    let bot = list.iter().find(|b| trait_of_bot(b) == Trait::Hothead).unwrap();
    let mut mails = 0;
    for _ in 0..12 {
        finish(&s, a, bot.account, Mode::Arena(0), true, &[1, 2, 3, 4]).await;
        let sent = scalar(&s, &format!("SELECT count(*) FROM mails WHERE account_id={a} AND sender=(SELECT nick FROM accounts WHERE account_id={})", bot.account)).await;
        assert!(sent <= 1, "the same bot wrote {sent} times in one day");
        mails = sent;
        // Let the quota be fresh so only the bot's own rest holds it back.
        crate::api::extensions::put(&mut s.db.acquire().await.unwrap(), 0, "bot_mail", a, &json!({"Day": 0, "Count": 0})).await.unwrap();
    }
    assert!(mails <= 1);
    let mem = memory(&s, bot.account, a).await;
    assert!(mem["Lines"].as_array().map_or(0, Vec::len) <= REMEMBER_LINES, "{mem}");

    // After a rest of two days it may write again, and a different line.
    let mut m = mem.clone();
    let first_lines: Vec<i64> = m["Lines"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    m["MailDay"] = json!(day_of(now()) - BOT_GAP_DAYS);
    {
        let mut db = s.db.acquire().await.unwrap();
        store(&mut db, bot.account, a, &m).await.unwrap();
    }
    let mut wrote = false;
    for _ in 0..15 {
        finish(&s, a, bot.account, Mode::Arena(0), true, &[1, 2, 3, 4]).await;
        if scalar(&s, &format!("SELECT count(*) FROM mails WHERE account_id={a} AND sender=(SELECT nick FROM accounts WHERE account_id={})", bot.account)).await > mails { wrote = true; break; }
    }
    assert!(wrote, "a rested bot writes again");
    let now_lines: Vec<i64> = memory(&s, bot.account, a).await["Lines"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    if first_lines.len() >= 2 { assert_ne!(now_lines.last(), first_lines.last(), "a line from the last mail came back"); }
}

#[tokio::test]
async fn a_full_mailbox_stops_the_bots() {
    let (s, _, a, list) = world("mind-full", 60).await;
    let bot = list.iter().find(|b| trait_of_bot(b) == Trait::Hothead).unwrap();
    let nick: String = crate::db::query_scalar("SELECT nick FROM accounts WHERE account_id=$1").bind(bot.account).fetch_one(&s.db).await.unwrap();
    for _ in 0..MAX_WAITING {
        crate::db::query("INSERT INTO mails(account_id,sender,title,content,reward_items,reward_currencies,created_at,expires_at) VALUES($1,$2,'x','y','[]','[]',$3,$4)")
            .bind(a).bind(&nick).bind(time(now())).bind(time(now() + 86400)).execute(&s.db).await.unwrap();
    }
    for _ in 0..8 { finish(&s, a, bot.account, Mode::Arena(0), true, &[1, 2, 3, 4]).await; }
    assert_eq!(scalar(&s, &format!("SELECT count(*) FROM mails WHERE account_id={a} AND sender IN (SELECT nick FROM accounts WHERE account_id>=900001)")).await, MAX_WAITING);
}

#[tokio::test]
async fn memory_of_ninety_nine_bots_stays_small() {
    let (s, _, a, list) = world("mind-size", 60).await;
    for round in 0..8 {
        for b in &list { finish(&s, a, b.account, if round % 2 == 0 { Mode::Arena(0) } else { Mode::Solo }, round % 3 != 0, &[2, 3, 4, 5]).await; }
    }
    let bytes = scalar(&s, "SELECT sum(length(data)) FROM extension_state WHERE kind='bot_memory' AND idx>0").await;
    assert!(bytes < 100_000, "{bytes} bytes");
    assert_eq!(scalar(&s, "SELECT count(*) FROM extension_state WHERE kind='bot_memory' AND idx>0").await, 99);
    assert!(scalar(&s, &format!("SELECT count(*) FROM mails WHERE account_id={a} AND sender IN (SELECT nick FROM accounts WHERE account_id>=900001)")).await <= MAX_MAILS_PER_DAY);
}

#[tokio::test]
async fn rotation_gives_every_bot_a_standard_team() {
    let (s, _, _, list) = world("mind-teams", 60).await;
    let mut full = 0;
    for b in &list {
        let team = team_of(&s, b.account).await;
        assert_eq!(team.len(), 4, "bot {}", b.account);
        assert!(team.iter().all(|h| b.pool.contains(h)), "a Hero outside the pool");
        let metas: Vec<Meta> = team.iter().filter_map(|h| meta(*h)).collect();
        let pool_has = |f: &dyn Fn(&Meta) -> bool| b.pool.iter().filter_map(|h| meta(*h)).any(|m| f(&m));
        if pool_has(&|m| m.role == Role::Healer) { assert!(metas.iter().any(|m| m.role == Role::Healer), "no healer: bot {} {team:?}", b.account); }
        if pool_has(&|m| m.role == Role::Tank || m.class == Class::Warrior) {
            assert!(metas.iter().any(|m| m.role == Role::Tank || m.class == Class::Warrior), "no front line: bot {}", b.account);
        }
        assert!(metas.iter().filter(|m| deals_damage(m)).count() >= 2, "no damage: bot {}", b.account);
        if metas.iter().any(|m| m.role == Role::Healer) && metas.iter().any(|m| m.role == Role::Tank || m.class == Class::Warrior) { full += 1; }
    }
    assert!(full >= 60, "only {full} bots have a front line and a healer");
}

#[tokio::test]
async fn a_strong_bot_that_lost_answers_with_a_counter_team() {
    let (s, _, a, list) = world("mind-counter", 60).await;
    let bot = list.iter().find(|b| b.tier == Tier::Elite).unwrap();
    let magic: Vec<i64> = { let mut v: Vec<i64> = metas().iter().filter(|(_, m)| m.magic).map(|(h, _)| *h).collect(); v.sort(); v.truncate(4); v };
    let first = team_of(&s, bot.account).await;
    let mut changed = false;
    let mut countered = false;
    for round in 0..14 {
        finish(&s, a, bot.account, Mode::Arena(0), true, &magic).await;
        let mem = memory(&s, bot.account, a).await;
        assert_eq!(mem["Rotate"], json!(true), "round {round}");
        assert_eq!(refresh(&s).await.unwrap(), 1);
        assert_eq!(memory(&s, bot.account, a).await["Rotate"], json!(false));
        assert_eq!(refresh(&s).await.unwrap(), 0, "a bot answers once");
        let team = team_of(&s, bot.account).await;
        assert_eq!(team.len(), 4);
        changed |= team != first;
        // Assassins and archers hit the soft back line of a magic team.
        countered |= team.iter().any(|h| matches!(meta(*h).unwrap().class, Class::Assassin | Class::Archer))
            && !first.iter().all(|h| team.contains(h));
    }
    assert!(changed, "the team never changed");
    assert!(countered, "the team never countered");
    // A bot that won leaves its team as it is.
    let rev = memory(&s, bot.account, a).await["Rev"].clone();
    finish(&s, a, bot.account, Mode::Arena(0), false, &magic).await;
    assert_eq!(memory(&s, bot.account, a).await["Rev"], rev);
}

#[tokio::test]
async fn weak_bots_without_a_fighting_trait_never_counter() {
    let (s, _, a, list) = world("mind-nocounter", 60).await;
    let bot = list.iter().find(|b| b.tier == Tier::Weak && !matches!(trait_of_bot(b), Trait::PvpLover | Trait::Hothead | Trait::TrashTalker)).unwrap();
    let magic: Vec<i64> = { let mut v: Vec<i64> = metas().iter().filter(|(_, m)| m.magic).map(|(h, _)| *h).collect(); v.sort(); v.truncate(4); v };
    for _ in 0..6 {
        finish(&s, a, bot.account, Mode::Arena(0), true, &magic).await;
        assert!(memory(&s, bot.account, a).await["Rotate"].is_null(), "no need to answer");
    }
    let mut db = s.db.acquire().await.unwrap();
    assert!(plan(&mut db, bot, today()).await.unwrap().1.is_none());
    drop(db);
    assert_eq!(refresh(&s).await.unwrap(), 0);
}

fn today() -> i64 { super::super::bots::today() }

#[test]
fn growth_follows_the_personality_with_catch_up_and_brake() {
    assert!(pace(Trait::Diligent) > pace(Trait::Friendly) && pace(Trait::Friendly) > pace(Trait::Lazy));
    assert!(costume_rate(Trait::Collector) > costume_rate(Trait::Friendly) && costume_rate(Trait::Friendly) > costume_rate(Trait::Lazy));
    // Same age: a diligent bot is further along than a lazy one, never past the cap.
    let (diligent, lazy) = (target_level(60, 1, 4, pace(Trait::Diligent), 3), target_level(60, 1, 4, pace(Trait::Lazy), 3));
    assert!(diligent > lazy, "{diligent} {lazy}");
    assert!(target_level(60, 1, 400, pace(Trait::Diligent), 3) <= 60);
    assert_eq!(target_level(60, 1, 0, 100, 0), 54);
    // Catch-up: a weak bot far under its tier grows faster than one in place.
    let normal = adjusted_pace(Tier::Weak, Trait::Friendly, 40, 50);
    let behind = adjusted_pace(Tier::Weak, Trait::Friendly, 30, 50);
    assert_eq!(normal, 100);
    assert!(behind > normal, "{behind}");
    assert!(adjusted_pace(Tier::Elite, Trait::Friendly, 50, 80) > 100);
    // Brake: a bot far ahead of the player slows down to a quarter.
    assert_eq!(adjusted_pace(Tier::Elite, Trait::Friendly, 90, 40), 25);
    assert_eq!(adjusted_pace(Tier::Strong, Trait::Diligent, 70, 40), pace(Trait::Diligent) / 4);
    assert_eq!(adjusted_pace(Tier::Strong, Trait::Friendly, 52, 50), 100);
    // The tier caps follow the player; the elite does not run off early on.
    assert_eq!(Tier::Elite.level_cap(10), 25);
    assert_eq!(Tier::Elite.level_cap(20), 35);
    assert_eq!(Tier::Elite.level_cap(50), 70);
    assert_eq!(Tier::Elite.level_cap(90), 100);
    assert_eq!(Tier::Strong.level_cap(20), 24);
    assert_eq!(Tier::Weak.level_cap(20), 12);
    assert!(transcend_limit(10) == 0 && transcend_limit(60) == 5);
}

#[tokio::test]
async fn bots_of_every_tier_start_close_to_an_early_player() {
    let (s, _, a, _) = world("mind-early", 12).await;
    let top = scalar(&s, "SELECT max(level) FROM heroes WHERE account_id IN (SELECT account_id FROM bot_accounts)").await;
    assert!(top <= 12 + 15, "an elite bot is {top} levels high against a level 12 player");
    let weak = scalar(&s, "SELECT max(level) FROM heroes WHERE account_id IN (SELECT account_id FROM bot_accounts WHERE tier='weak')").await;
    assert!(weak < 12, "{weak}");
    let _ = a;
}
