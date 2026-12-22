use super::*;
use crate::api::community::bot_max;
use crate::api::community::tests::{call, login, setup};

async fn scalar(s: &AppState, sql: &str) -> i64 {
    crate::db::query_scalar::<i64>(sqlx::AssertSqlSafe(sql)).fetch_one(&s.db).await.unwrap()
}

/// The player's rows the bots must never change.
async fn player_rows(s: &AppState, a: i64) -> String {
    let heroes: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT hero_index,level,star,transcend FROM heroes WHERE account_id=$1 ORDER BY hero_index")
        .bind(a).fetch_all(&s.db).await.unwrap();
    let user: (i64, i64, i64) = crate::db::query_as("SELECT team_level,gold,gem FROM user_info WHERE account_id=$1")
        .bind(a).fetch_one(&s.db).await.unwrap();
    let scores: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT kind,score,wins,losses FROM arena_scores WHERE account=$1 ORDER BY kind")
        .bind(a).fetch_all(&s.db).await.unwrap();
    let costumes: i64 = crate::db::query_scalar("SELECT count(*) FROM costumes WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
    let gear: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT slot_index,item_index,star,level FROM equip_items WHERE account_id=$1 ORDER BY slot_index")
        .bind(a).fetch_all(&s.db).await.unwrap();
    let worn: Vec<(i64, i64, i64, i64, i64)> = crate::db::query_as("SELECT hero_index,equip_item_slot_index_1,equip_item_slot_index_2,equip_item_slot_index_3,equip_item_slot_index_4 FROM heroes WHERE account_id=$1 ORDER BY hero_index")
        .bind(a).fetch_all(&s.db).await.unwrap();
    format!("{heroes:?}{user:?}{scores:?}{costumes}{gear:?}{worn:?}")
}

async fn player(s: &AppState, name: &str, heroes: i64, level: i64) -> (Value, i64) {
    let u = login(s, name).await;
    let a = n(&u["UserInfo"], "AccountId");
    for hero in 2..=heroes {
        crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,star,level) VALUES($1,$2,$3,5,$4) ON CONFLICT DO NOTHING")
            .bind(a).bind(hero).bind(hero).bind(level).execute(&s.db).await.unwrap();
    }
    crate::db::query("UPDATE heroes SET level=$1,star=5 WHERE account_id=$2").bind(level).bind(a).execute(&s.db).await.unwrap();
    (u, a)
}

#[tokio::test]
async fn daily_seeds_ninety_nine_bots_guilds_and_rankings_without_touching_the_player() {
    let s = setup().await;
    let (_, a) = player(&s, "bots-player", 6, 50).await;
    let before = player_rows(&s, a).await;
    assert_eq!(daily(&s).await.unwrap(), 99);
    assert_eq!(player_rows(&s, a).await, before, "bots changed the player's data");

    // Tiers 29/35/26/9, pools 12/13/14/16, unique nicknames.
    for (tier, count, pool) in [("weak", 29, 12), ("medium", 35, 13), ("strong", 26, 14), ("elite", 9, 16)] {
        let rows: Vec<String> = crate::db::query_scalar("SELECT pool FROM bot_accounts WHERE tier=$1").bind(tier).fetch_all(&s.db).await.unwrap();
        assert_eq!(rows.len(), count, "{tier}");
        assert!(rows.iter().all(|p| parse::<Vec<i64>>(p).unwrap().len() == pool), "{tier} pool");
    }
    assert_eq!(scalar(&s, "SELECT count(DISTINCT nick) FROM accounts WHERE account_id BETWEEN 900001 AND 900099").await, 99);
    assert_eq!(scalar(&s, "SELECT count(*) FROM heroes h JOIN bot_accounts b ON b.account_id=h.account_id").await,
        scalar(&s, "SELECT sum(json_array_length(pool)) FROM bot_accounts").await);

    // Elite bots outclass the player; weak ones do not.
    let elite = scalar(&s, "SELECT min(level) FROM heroes WHERE account_id IN (SELECT account_id FROM bot_accounts WHERE tier='elite')").await;
    let weak = scalar(&s, "SELECT max(level) FROM heroes WHERE account_id IN (SELECT account_id FROM bot_accounts WHERE tier='weak')").await;
    assert!(elite > 50 && weak < 50, "elite {elite}, weak {weak}");

    // Costumes: from the verified catalog, owned, and on their own Hero.
    let catalog = catalog().unwrap();
    let worn: Vec<(i64, i64, String)> = crate::db::query_as("SELECT d.account_id,d.hero_index,d.data FROM hero_details d JOIN bot_accounts b ON b.account_id=d.account_id")
        .fetch_all(&s.db).await.unwrap();
    let mut dressed = 0;
    for (account, hero, data) in worn {
        let id = n(&parse::<Value>(&data).unwrap(), "CostumeIndex");
        if id == 0 { continue; }
        dressed += 1;
        assert!(catalog.costumes[&hero].iter().any(|c| c.0 == id), "costume {id} not verified for hero {hero}");
        assert_eq!(n(&s.tables.hero_shop.costumes[&(id as i32)], "HeroIndex"), hero);
        let owned: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM costumes WHERE account_id=$1 AND costume_index=$2)")
            .bind(account).bind(id).fetch_one(&s.db).await.unwrap();
        assert!(owned);
    }
    assert!(dressed > 300, "only {dressed} dressed Heroes");

    // Guilds: see bot_guilds_tests.
    assert_eq!(scalar(&s, "SELECT count(DISTINCT account) FROM guild_arena_decks").await, 99);

    // Every bot has today's Victory and Honor formations and a played record.
    for kind in [0, 1] {
        assert_eq!(scalar(&s, &format!("SELECT count(DISTINCT account) FROM arena_runs WHERE kind={kind} AND status='complete' AND squad=1 AND account>=900001")).await, 99);
        assert_eq!(scalar(&s, &format!("SELECT count(*) FROM arena_scores WHERE kind={kind} AND account>=900001 AND wins+losses>0")).await, 99);
    }
    assert!(scalar(&s, "SELECT count(DISTINCT score) FROM arena_scores WHERE kind=0 AND account>=900001").await > 3);
    assert_eq!(scalar(&s, "SELECT count(DISTINCT account) FROM battle_scores WHERE family='world_boss' AND account>=900001").await, 99);

    // Bots and player fill the top 100 of every board, and the player can climb.
    assert_eq!(scalar(&s, "SELECT count(DISTINCT account) FROM challenge_results WHERE account>=900001").await, 99);
    for kind in [0, 1] {
        assert!(scalar(&s, &format!("SELECT count(*) FROM arena_scores WHERE kind={kind} AND score<1000 AND account>=900001")).await > 0);
        assert!(scalar(&s, &format!("SELECT count(*) FROM arena_scores WHERE kind={kind} AND score>1000 AND account>=900001")).await > 0);
    }

    // Same day again: nothing to do, nothing written.
    let runs = scalar(&s, "SELECT count(*) FROM arena_runs").await;
    assert_eq!(daily(&s).await.unwrap(), 0);
    assert_eq!(scalar(&s, "SELECT count(*) FROM arena_runs").await, runs);
    assert_eq!(player_rows(&s, a).await, before);
}

#[tokio::test]
async fn bots_grow_rotate_teams_and_play_on_a_new_day() {
    let s = setup().await;
    let (_, a) = player(&s, "bots-days", 4, 40).await;
    daily(&s).await.unwrap();
    let before = player_rows(&s, a).await;
    let levels = scalar(&s, "SELECT sum(level) FROM heroes WHERE account_id>=900001").await;
    let games = scalar(&s, "SELECT sum(wins+losses) FROM arena_scores WHERE account>=900001").await;
    let decks: Vec<String> = crate::db::query_scalar("SELECT json_extract(data,'$.Heroes') FROM arena_runs WHERE kind=0 AND status='complete' AND account>=900001 ORDER BY account")
        .fetch_all(&s.db).await.unwrap();
    // Pretend the bots were made ten days ago and last updated yesterday.
    let day = today();
    crate::db::query("UPDATE bot_accounts SET born_day=$1,last_day=$2").bind(day - 10).bind(day - 1).execute(&s.db).await.unwrap();
    assert_eq!(daily(&s).await.unwrap(), 99);
    assert!(scalar(&s, "SELECT sum(level) FROM heroes WHERE account_id>=900001").await > levels);
    assert_eq!(scalar(&s, "SELECT count(*) FROM heroes h JOIN bot_accounts b ON b.account_id=h.account_id AND h.hero_index IN (SELECT value FROM json_each(b.pool)) WHERE h.star<>5 OR h.transcend<>5").await, 0);
    assert!(scalar(&s, "SELECT sum(wins+losses) FROM arena_scores WHERE account>=900001").await > games);
    // Teams are drawn per calendar day: register tomorrow's.
    let list = { let mut db = s.db.acquire().await.unwrap(); bots(&mut db).await.unwrap() };
    for bot in &list {
        let mut tx = crate::database::begin(&s.db).await.unwrap();
        rotate(&mut tx, &s, bot, day + 1).await.unwrap();
        tx.commit().await.unwrap();
    }
    let rotated: Vec<String> = crate::db::query_scalar("SELECT json_extract(data,'$.Heroes') FROM (SELECT account,data,ROW_NUMBER() OVER (PARTITION BY account ORDER BY id DESC) r FROM arena_runs WHERE kind=0 AND status='complete' AND account>=900001) WHERE r=1 ORDER BY account")
        .fetch_all(&s.db).await.unwrap();
    let changed = rotated.iter().zip(&decks).filter(|(x, y)| x != y).count();
    assert!(changed > 75, "only {changed} of 99 bots changed their Victory team");
    // Levels never exceed 100 and never go down; the player is untouched.
    assert!(scalar(&s, "SELECT max(level) FROM heroes WHERE account_id>=900001").await <= 100);
    assert_eq!(player_rows(&s, a).await, before);
}

/// Every equipped bot piece: (account, tier, hero, hero level, part, item, star).
async fn bot_gear_rows(s: &AppState) -> Vec<(i64, String, i64, i64, i64, i64, i64)> {
    let mut out = vec![];
    for part in 1..=4 {
        let rows: Vec<(i64, String, i64, i64, i64, i64)> = crate::db::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT h.account_id,b.tier,h.hero_index,h.level,e.item_index,e.star FROM heroes h JOIN bot_accounts b ON b.account_id=h.account_id \
             JOIN equip_items e ON e.account_id=h.account_id AND e.slot_index=h.equip_item_slot_index_{part}")))
            .fetch_all(&s.db).await.unwrap();
        out.extend(rows.into_iter().map(|(a, t, h, l, i, st)| (a, t, h, l, part, i, st)));
    }
    out.sort();
    out
}

#[tokio::test]
async fn bots_wear_class_gear_by_tier_without_duplicates() {
    let s = setup().await;
    let (_, a) = player(&s, "bots-gear", 6, 50).await;
    let before = player_rows(&s, a).await;
    daily(&s).await.unwrap();
    assert_eq!(player_rows(&s, a).await, before, "bot gear changed the player's data");

    // Four ordinary pieces on every pool Hero (and the artifact and four
    // Unique Treasures of `bot_max`), and no loose bot equipment.
    let worn = bot_gear_rows(&s).await;
    let pool = scalar(&s, "SELECT sum(json_array_length(pool)) FROM bot_accounts").await;
    assert_eq!(worn.len() as i64, pool * 4);
    assert_eq!(scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pool * 9);

    // Right class, wearable at the Hero's level; unique weapons on their own Hero.
    for (_, tier, hero, level, part, item, _) in &worn {
        let row = s.tables.extensions.rows("EquipItem").iter().find(|r| n(r, "ItemIndex") == *item).unwrap();
        assert_eq!(n(row, "PartType"), *part, "item {item}");
        let creatures: Vec<i64> = row["CreatureIndex"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        if creatures.is_empty() {
            let class = n(&s.tables.hero_shop.heroes[&(*hero as i32)], "TagType");
            assert!(row["TagType"].as_array().unwrap().contains(&json!(class)), "item {item} not for class {class}");
            assert!(n(row, "ReqLevel") <= *level, "item {item} needs {} > {level}", n(row, "ReqLevel"));
        } else {
            assert!(creatures.contains(hero), "unique {item} on {hero} ({tier})");
        }
    }

    // Stronger tiers wear clearly better gear; elite gear is fully awakened.
    let gear = bot_gear::Gear::load(&s);
    let mut by_tier: HashMap<&str, (f64, usize)> = HashMap::new();
    for (_, tier, _, _, _, item, star) in &worn {
        let e = by_tier.entry(tier.as_str()).or_default();
        e.0 += gear.score(*item, *star);
        e.1 += 1;
    }
    let avg = |t: &str| by_tier[t].0 / by_tier[t].1 as f64;
    assert!(avg("weak") < avg("medium") && avg("medium") < avg("strong") && avg("strong") < avg("elite"),
        "weak {} medium {} strong {} elite {}", avg("weak"), avg("medium"), avg("strong"), avg("elite"));
    assert!(avg("elite") > 2.0 * avg("weak"));
    assert!(worn.iter().filter(|w| w.1 == "elite").all(|w| w.6 == 5));

    // Running again the same day (or a forced re-check) changes nothing.
    assert_eq!(daily(&s).await.unwrap(), 0);
    let mut db = s.db.acquire().await.unwrap();
    for account in 900_001..=900_099 { put(&mut db, account, "bot_gear", 0, &json!({"Day": 0, "Version": 0})).await.unwrap(); }
    drop(db);
    daily(&s).await.unwrap();
    assert_eq!(bot_gear_rows(&s).await, worn, "a re-check replaced gear");
    assert_eq!(scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pool * 9);

    // Twenty days later: better gear, old pieces gone, never more pieces.
    let day = today();
    crate::db::query("UPDATE bot_accounts SET born_day=$1,last_day=$2").bind(day - 20).bind(day - 1).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    for account in 900_001..=900_099 { put(&mut db, account, "bot_gear", 0, &json!({"Day": day - 1, "Version": bot_gear::GEAR_VERSION})).await.unwrap(); }
    drop(db);
    daily(&s).await.unwrap();
    let later = bot_gear_rows(&s).await;
    let total = |rows: &[(i64, String, i64, i64, i64, i64, i64)]| rows.iter().map(|w| gear.score(w.5, w.6)).sum::<f64>();
    assert!(total(&later) > total(&worn), "gear did not improve");
    assert_eq!(later.len() as i64, pool * 4);
    assert_eq!(scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pool * 9);
    assert_eq!(player_rows(&s, a).await, before);
}

/// Every bot's newest Victory and Honor team has a Knight, a Priest and two
/// damage dealers, and every pool keeps its size.
async fn assert_roles(s: &AppState) {
    use bot_mind::{Class, Role};
    let class = |h: i64| bot_mind::metas()[&h].class;
    for kind in [0, 1] {
        let teams: Vec<(i64, String)> = crate::db::query_as("SELECT account,json_extract(data,'$.Heroes') FROM (SELECT account,data,ROW_NUMBER() OVER (PARTITION BY account ORDER BY id DESC) r FROM arena_runs WHERE kind=$1 AND status='complete' AND account>=900001) WHERE r=1")
            .bind(kind).fetch_all(&s.db).await.unwrap();
        assert_eq!(teams.len(), 99);
        for (account, raw) in teams {
            let team: Vec<i64> = parse(&raw).unwrap();
            assert_eq!(team.len(), 4, "bot {account} kind {kind}");
            assert!(team.iter().any(|h| class(*h) == Class::Knight), "no Knight: bot {account} kind {kind} {team:?}");
            assert!(team.iter().any(|h| class(*h) == Class::Priest), "no Priest: bot {account} kind {kind} {team:?}");
            assert!(team.iter().filter(|h| matches!(bot_mind::metas()[h].role, Role::Dps | Role::SubDps)).count() >= 2, "bot {account} kind {kind} {team:?}");
        }
    }
    let list = { let mut db = s.db.acquire().await.unwrap(); bots(&mut db).await.unwrap() };
    for bot in list {
        assert_eq!(bot.pool.len(), match bot.tier { Tier::Weak => 12, Tier::Medium => 13, Tier::Strong => 14, Tier::Elite => 16 });
        assert_eq!(bot.pool.iter().collect::<std::collections::HashSet<_>>().len(), bot.pool.len());
    }
}

#[tokio::test]
async fn pools_without_a_knight_or_priest_get_one_once() {
    use bot_mind::Class;
    let s = setup().await;
    let (_, a) = player(&s, "bots-roles", 6, 50).await;
    let before = player_rows(&s, a).await;
    daily(&s).await.unwrap();
    assert_roles(&s).await;

    // An older database: a bot without a Knight or a Priest, gear at version 1
    // and teams that were never checked.
    let list = { let mut db = s.db.acquire().await.unwrap(); bots(&mut db).await.unwrap() };
    let bot = &list[0];
    let class = |h: i64| bot_mind::metas()[&h].class;
    let mut others: Vec<i64> = bot_mind::metas().keys().copied().filter(|h| !bot.pool.contains(h) && !matches!(class(*h), Class::Knight | Class::Priest)).collect();
    others.sort();
    let mut broken = bot.pool.clone();
    for slot in broken.iter_mut().filter(|h| matches!(class(**h), Class::Knight | Class::Priest)) {
        let new = others.pop().unwrap();
        crate::db::query("UPDATE heroes SET hero_index=$1 WHERE account_id=$2 AND hero_index=$3").bind(new).bind(bot.account).bind(*slot).execute(&s.db).await.unwrap();
        *slot = new;
    }
    crate::db::query("UPDATE bot_accounts SET pool=$1 WHERE account_id=$2").bind(json!(broken).to_string()).bind(bot.account).execute(&s.db).await.unwrap();
    crate::db::query("DELETE FROM community_state WHERE kind IN ('bot_roster','bot_gear') AND owner>=900001").execute(&s.db).await.unwrap();
    let pieces = scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await;

    daily(&s).await.unwrap();
    assert_roles(&s).await;
    let fixed = { let mut db = s.db.acquire().await.unwrap(); bots(&mut db).await.unwrap() };
    let changed = fixed[0].pool.iter().zip(&broken).filter(|(x, y)| x != y).count();
    assert_eq!(changed, 2, "one Knight and one Priest");
    // The two new Heroes are dressed (four ordinary pieces, artifact and four
    // treasures each); nothing else gained a piece.
    assert_eq!(scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pieces + 18);
    assert_eq!(player_rows(&s, a).await, before);

    // Again: nothing to replace and nothing to register.
    let runs = scalar(&s, "SELECT count(*) FROM arena_runs").await;
    let worn = bot_gear_rows(&s).await;
    assert_eq!(daily(&s).await.unwrap(), 0);
    assert_eq!(scalar(&s, "SELECT count(*) FROM arena_runs").await, runs);
    assert_eq!(bot_gear_rows(&s).await, worn);
    assert_eq!(player_rows(&s, a).await, before);
}

#[tokio::test]
async fn offline_arena_and_honor_match_bots_near_the_player() {
    let s = setup().await.with_offline_mode(true);
    let (u, a) = player(&s, "bots-honor", 14, 60).await;
    daily(&s).await.unwrap();

    // Victory: the offline opponent is a bot with a registered team.
    let entry = "ArenaType=Normal&HeroIndices=[1,2,3,4]&LeaderHeroIndex=1";
    assert_eq!(call(&s, &u, "match/register_match", entry).await["Result"], "Success");
    let wait = call(&s, &u, "match/wait_match", "PlayOfflineMatch=true").await;
    let bot = n(&wait["MatchedNpcInfo"]["UserInfo"], "AccountId");
    assert!((900_001..=900_099).contains(&bot), "{wait}");
    assert_eq!(wait["MatchedNpcInfo"]["HeroInfos"].as_object().unwrap().len(), 4);
    // The VS screen shows the bot's own rank (zero-based) and record.
    let npc = &wait["MatchedNpcInfo"];
    assert_eq!(npc["Rank"], npc["BattleInfo"]["Rank"], "{npc}");
    assert!((0..100).contains(&n(npc, "Rank")), "{npc}");
    let won = call(&s, &u, "match/set_offline_match_result", "Win=1&PlayTime=30&AliveHeroIndices=[1]").await;
    assert_eq!(won["Result"], "Success", "{won}");

    // Honor: register the collection; the client asks for an offline match.
    let mut db = s.db.acquire().await.unwrap();
    arena::match_tickets(&mut db, &s, a, 1, 1).await.unwrap();
    drop(db);
    let heroes: Vec<i64> = (1..=14).collect();
    let entry = format!("ArenaType=BanPick&DuelType=0&HeroIndices={}&LeaderHeroIndex=1", json!(heroes));
    assert_eq!(call(&s, &u, "match/register_match", &entry).await["Result"], "Success");
    assert_eq!(call(&s, &u, "match/wait_match", "").await["Result"], "WaitMore");
    let wait = call(&s, &u, "match/wait_match", "PlayOfflineMatch=true").await;
    assert_eq!(wait["Result"], "WaitMore", "{wait}");
    let bot = n(&wait["MatchedNpcInfo"]["UserInfo"], "AccountId");
    assert!((900_001..=900_099).contains(&bot), "{wait}");
    assert_eq!(wait["MatchedNpcInfo"]["ArenaType"], "BanPick");
    let npc = &wait["MatchedNpcInfo"];
    assert_eq!(npc["Rank"], npc["BattleInfo"]["Rank"], "{npc}");
    assert!((0..100).contains(&n(npc, "Rank")), "{npc}");
    assert_eq!(wait["SwordResult"]["AddValue"], -1, "{wait}");
    // Same stats: the four lowest indices.
    let deck = [1, 2, 3, 4];
    let alive = "Win=1&PlayTime=40&AliveHeroIndices=[1,2]";
    let won = call(&s, &u, "match/set_offline_match_result", alive).await;
    assert_eq!(won["Result"], "Success", "{won}");
    assert_eq!(won["MatchResult"]["ArenaType"], "BanPick");
    assert_eq!(won["MatchResult"]["GainedMatchScore"], 20);
    let saved: String = crate::db::query_scalar("SELECT json_extract(data,'$.Heroes') FROM arena_runs WHERE account=$1 AND kind=1 AND status='complete' ORDER BY id DESC LIMIT 1")
        .bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(parse::<Vec<i64>>(&saved).unwrap(), deck);
    // Online servers keep Honor waiting for a real opponent.
    let online = setup().await;
    let (v, b) = player(&online, "bots-honor-online", 14, 60).await;
    let mut db = online.db.acquire().await.unwrap();
    arena::match_tickets(&mut db, &online, b, 1, 1).await.unwrap();
    drop(db);
    assert_eq!(call(&online, &v, "match/register_match", &entry).await["Result"], "Success");
    let wait = call(&online, &v, "match/wait_match", "PlayOfflineMatch=true").await;
    assert_eq!(wait["Result"], "WaitMore");
    assert!(wait["MatchedNpcInfo"].is_null());
}

#[test]
fn offline_honor_deck_prefers_star_then_level_then_index() {
    let registered = json!({"HeroInfos":{
        "7":{"Star":5,"Level":60},"3":{"Star":5,"Level":70},"9":{"Star":4,"Level":99},
        "2":{"Star":5,"Level":60},"5":{"Star":3,"Level":100}}});
    assert_eq!(arena::offline_honor_deck(&registered, &[7, 3, 9, 2, 5]), vec![3, 2, 7, 9]);
}

/// Manual: upgrade a COPY of a real database in place and time the bots.
/// SPRK_BOTS_UPGRADE_DB=<copy.db> cargo test -p sprk-server --lib upgrade_copy -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn upgrade_copy_of_existing_database() {
    use crate::api::community::bot_guilds::tests::owned_rows;
    let Ok(path) = std::env::var("SPRK_BOTS_UPGRADE_DB") else { return };
    let db = crate::database::init_database_at(&format!("sqlite://{}", path.replace('\\', "/"))).await.unwrap();
    let s = AppState::new(db, crate::tables::test_tables()).with_offline_mode(true);
    let players: Vec<i64> = crate::db::query_scalar("SELECT a.account_id FROM accounts a JOIN user_info USING(account_id) WHERE a.account_id NOT IN (SELECT account_id FROM bot_accounts)").fetch_all(&s.db).await.unwrap();
    let mut before = vec![];
    for a in &players { before.push(owned_rows(&s, *a).await); }
    for name in ["first run", "same day"] {
        let start = std::time::Instant::now();
        let updated = daily(&s).await.unwrap();
        let grown = start.elapsed();
        tick(&s).await.unwrap();
        println!("{name}: {updated} bots, daily {grown:?}, with guild duties {:?}", start.elapsed());
        let (heroes, ok) = maxed(&s).await;
        let pieces = scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await;
        let souls = scalar(&s, "SELECT count(*) FROM extension_state WHERE kind='soul' AND account_id>=900001").await;
        println!("{name}: maxed {ok}/{heroes} pool Heroes, bot equipment {pieces}, Soul Weapons {souls}");
        assert_eq!(ok, heroes);
    }
    // A forced re-check adds and changes nothing.
    let bot_rows = "SELECT group_concat(x) FROM (SELECT account_id||':'||slot_index||':'||item_index||':'||star||':'||level AS x FROM equip_items WHERE account_id>=900001 ORDER BY slot_index)";
    let first: String = crate::db::query_scalar(bot_rows).fetch_one(&s.db).await.unwrap();
    {
        let mut db = s.db.acquire().await.unwrap();
        for account in 900_001..=900_099 { put(&mut db, account, "bot_gear", 0, &json!({"Day": 0, "Version": 3})).await.unwrap(); }
    }
    daily(&s).await.unwrap();
    let again: String = crate::db::query_scalar(bot_rows).fetch_one(&s.db).await.unwrap();
    assert_eq!(first, again, "a re-check changed bot equipment");
    for (a, rows) in players.iter().zip(&before) { assert_eq!(&owned_rows(&s, *a).await, rows, "player {a} changed"); }
    println!("unchanged players: {players:?}");
    // Simulated PvE: the gear multiplier per tier, on the player's World Boss
    // record (jitter left out, so only the multiplier differs).
    {
        let gear = bot_gear::Gear::load(&s);
        let mut db = s.db.acquire().await.unwrap();
        let pve = bot_gear::pve_factors(&mut db, &gear).await.unwrap();
        let best = match players.first() { Some(&p) => crate::api::battle::world_boss_target(&mut db, &s, p).await.map_or(0, |t| t.2), None => 0 };
        for tier in ["weak", "medium", "strong", "elite"] {
            let list: Vec<i64> = crate::db::query_scalar("SELECT account_id FROM bot_accounts WHERE tier=$1").bind(tier).fetch_all(&mut *db).await.unwrap();
            let f: Vec<f64> = list.iter().map(|a| bot_gear::pve_factor(&pve, *a)).collect();
            assert!(f.iter().all(|x| x.is_finite() && *x > 0.0), "{tier} {f:?}");
            let (mean, min, max) = (f.iter().sum::<f64>() / f.len() as f64, f.iter().copied().fold(f64::MAX, f64::min), f.iter().copied().fold(0.0, f64::max));
            let base = best as f64 * Tier::parse(tier).boss();
            println!("pve {tier}: bots {} factor mean {mean:.4} min {min:.4} max {max:.4}; World Boss base {base:.0} -> mean {:.0}, {:.0}..{:.0}", f.len(), base * mean, base * min, base * max);
        }
    }
    for sql in ["SELECT name||' L'||level||' '||member_count||'/'||max_members||' exp '||exp FROM guilds ORDER BY guild_id",
        "SELECT kind||' s'||season||' guild '||guild_id||' '||SUM(score) FROM guild_battle_scores GROUP BY kind,season,guild_id",
        "SELECT 'event_group '||idx||' '||data FROM extension_state WHERE kind='event_group'",
        "SELECT 'arena '||kind||' s'||season||' '||count(*)||' ranked '||min(score)||'..'||max(score) FROM arena_scores GROUP BY kind,season",
        "SELECT 'new bot '||a.nick||' '||b.tier||' '||group_concat(q.kind||':'||q.score) FROM bot_accounts b JOIN accounts a USING(account_id) JOIN arena_scores q ON q.account=b.account_id WHERE b.slot>80 GROUP BY b.slot",
        "SELECT 'player mail '||title||' '||count(*) FROM mails WHERE account_id<900001 GROUP BY title",
        "SELECT 'bot gear '||b.tier||' '||count(e.slot_index) FROM bot_accounts b JOIN equip_items e USING(account_id) GROUP BY b.tier"] {
        for line in crate::db::query_scalar::<String>(sqlx::AssertSqlSafe(sql)).fetch_all(&s.db).await.unwrap() { println!("{line}"); }
    }
}

/// Hero Info 3B: bot gear works on positions 1-4 only; a piece in position
/// 11 is neither replaced nor deleted, and the gear score ignores it.
#[tokio::test]
async fn bot_gear_leaves_ring_slot_eleven_alone() {
    let s = setup().await;
    player(&s, "bots-ring", 6, 50).await;
    daily(&s).await.unwrap();
    let (a, hero): (i64, i64) = crate::db::query_as("SELECT h.account_id,h.hero_index FROM heroes h JOIN bot_accounts b ON b.account_id=h.account_id ORDER BY h.account_id,h.hero_index LIMIT 1")
        .fetch_one(&s.db).await.unwrap();
    let ring = crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES($1,50001) RETURNING slot_index").bind(a).fetch_one(&s.db).await.unwrap();
    crate::db::query("UPDATE heroes SET equip_item_slot_index_11=$1 WHERE account_id=$2 AND hero_index=$3").bind(ring).bind(a).bind(hero).execute(&s.db).await.unwrap();
    let worn = bot_gear_rows(&s).await;
    let gear = bot_gear::Gear::load(&s);
    let mut db = s.db.acquire().await.unwrap();
    let score = bot_gear::hero_score(&mut db, &gear, a, hero).await.unwrap();
    for account in 900_001..=900_099 { put(&mut db, account, "bot_gear", 0, &json!({"Day": 0, "Version": 0})).await.unwrap(); }
    drop(db);
    daily(&s).await.unwrap();
    assert_eq!(bot_gear_rows(&s).await, worn);
    let mut db = s.db.acquire().await.unwrap();
    assert_eq!(bot_gear::hero_score(&mut db, &gear, a, hero).await.unwrap(), score);
    let slot: i64 = crate::db::query_scalar("SELECT equip_item_slot_index_11 FROM heroes WHERE account_id=$1 AND hero_index=$2")
        .bind(a).bind(hero).fetch_one(&mut *db).await.unwrap();
    assert_eq!(slot, ring);
    drop(db);
    assert_eq!(scalar(&s, &format!("SELECT count(*) FROM equip_items WHERE slot_index={ring}")).await, 1);
}

/// PvP builds: at a level 100 player, medium and better wear the four pieces of
/// their build's set with the tier's right lines and stars; weak bots none.
#[tokio::test]
async fn bots_wear_technomagic_builds_by_tier() {
    let s = setup().await;
    let (_, a) = player(&s, "bots-tm", 6, 100).await;
    let before = player_rows(&s, a).await;
    daily(&s).await.unwrap();
    let rows = tm_rows(&s).await;
    assert!(!rows.is_empty());
    let gear = bot_gear::Gear::load(&s);
    let item = |id: i64| s.tables.extensions.rows("EquipItem").iter().find(|r| n(r, "ItemIndex") == id).unwrap().clone();

    let mut worn: HashMap<(i64, i64), Vec<&TmRow>> = HashMap::new();
    for row in &rows { worn.entry((row.account, row.hero)).or_default().push(row); }
    let mut expected = 0;
    let pools: Vec<(i64, String, String)> = crate::db::query_as("SELECT account_id,tier,pool FROM bot_accounts").fetch_all(&s.db).await.unwrap();
    for (account, tier, pool) in pools {
        let tier_ = Tier::parse(&tier);
        for hero in parse::<Vec<i64>>(&pool).unwrap() {
            let level: i64 = crate::db::query_scalar("SELECT level FROM heroes WHERE account_id=$1 AND hero_index=$2").bind(account).bind(hero).fetch_one(&s.db).await.unwrap();
            let plan = bot_gear::tm_plan(tier_, account, hero).filter(|_| level >= 91);
            let have = worn.get(&(account, hero));
            let Some(plan) = plan else { assert!(have.is_none(), "{tier} hero {hero} wears Technomagic"); continue };
            expected += 4;
            let have = have.unwrap_or_else(|| panic!("{tier} hero {hero} level {level} has no Technomagic"));
            assert_eq!(have.len(), 4, "{tier} hero {hero}");
            let class = n(&s.tables.hero_shop.heroes[&(hero as i32)], "TagType");
            let mut named = plan.wanted.to_vec();
            let mut right = 0;
            for row in have {
                let data = item(row.item);
                assert_eq!((n(&data, "SetGroupType"), n(&data, "EquipType"), n(&data, "PartType")), (plan.set, 1, row.part));
                assert!(data["TagType"].as_array().unwrap().contains(&json!(class)));
                let base = match row.part { 2 => 8100, 4 => 8200, 3 => 8300, _ => 8400 };
                if let Some(i) = named.iter().position(|l| base + l == row.line) { named.remove(i); right += 1; }
                assert!(row.line > base && row.line <= base + 47);
                assert!(row.option_1 >= 8001 && row.option_2 >= 8001 && row.option_1 <= 8020);
                let cap = match tier_ { Tier::Medium => 2, Tier::Strong => 4, _ => 5 };
                assert!(row.star <= cap && (tier_ != Tier::Elite || row.star == 5), "{tier} star {}", row.star);
            }
            match tier_ {
                Tier::Medium => assert_eq!(right, 2),
                Tier::Strong => assert!(right == 3 || right == 4),
                _ => assert_eq!(right, 4),
            }
        }
    }
    assert_eq!(rows.len(), expected);
    // Orbs are Technomagic only.
    assert_eq!(scalar(&s, "SELECT count(*) FROM heroes WHERE account_id>=900001 AND equip_item_slot_index_6>0").await, rows.len() as i64 / 4);

    // Registered teams carry the gear: the newest Victory snapshot of an elite
    // bot holds the orb and its line.
    let (elite, hero): (i64, i64) = crate::db::query_as("SELECT h.account_id,h.hero_index FROM heroes h JOIN bot_accounts b ON b.account_id=h.account_id WHERE b.tier='elite' AND h.equip_item_slot_index_6>0 AND EXISTS(SELECT 1 FROM arena_runs r,json_each(json_extract(r.data,'$.Heroes')) j WHERE r.account=h.account_id AND r.kind=0 AND r.squad=1 AND r.status='complete' AND j.value=h.hero_index) LIMIT 1")
        .fetch_one(&s.db).await.unwrap();
    let raw: String = crate::db::query_scalar("SELECT data FROM arena_runs WHERE account=$1 AND kind=0 AND status='complete' AND squad=1 ORDER BY id DESC LIMIT 1").bind(elite).fetch_one(&s.db).await.unwrap();
    let snapshot = &parse::<Value>(&raw).unwrap()["Register"]["AccountInfo"]["HeroInfos"][hero.to_string()];
    assert!(n(&snapshot["EquipItemInfo6"], "ExtraOptionIndex1") > 8400, "{snapshot}");

    // Solo: a strong or elite opponent never fields a Hero weak in PvP.
    let mut db = s.db.acquire().await.unwrap();
    let mut seen = 0;
    for roll in 0..100 {
        for near in 0..3 {
            for mine in [1.0, 5_000.0, 1_000_000.0] {
                let (_, hero, tier) = super::super::solo::pick(&mut db, &s, mine, roll, near).await.unwrap().unwrap();
                assert!(!bot_gear::avoids(Tier::parse(&tier), hero), "{tier} fields weak hero {hero}");
                seen += usize::from(matches!(tier.as_str(), "strong" | "elite"));
            }
        }
    }
    assert!(seen > 0);
    drop(db);

    // Running again, even forced, adds, replaces and registers nothing.
    let runs = scalar(&s, "SELECT count(*) FROM arena_runs").await;
    let pieces = scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await;
    let mut db = s.db.acquire().await.unwrap();
    for account in 900_001..=900_099 { put(&mut db, account, "bot_gear", 0, &json!({"Day": 0, "Version": 0})).await.unwrap(); }
    drop(db);
    daily(&s).await.unwrap();
    assert_eq!(tm_rows(&s).await, rows);
    assert_eq!(scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pieces);
    assert_eq!(scalar(&s, "SELECT count(*) FROM arena_runs").await, runs);

    // A later day raises stars in place (lines kept) and never past the cap;
    // the hourly awakening leaves Technomagic alone.
    let day = today();
    let mut list_db = s.db.acquire().await.unwrap();
    let list = bots(&mut list_db).await.unwrap();
    for bot in &list { bot_gear::equip(&mut list_db, &s, &gear, bot, day + 60).await.unwrap(); }
    drop(list_db);
    let later = tm_rows(&s).await;
    assert_eq!(later.len(), rows.len());
    for (old, new) in rows.iter().zip(&later) {
        assert_eq!((old.account, old.hero, old.part, old.slot, old.item, old.line), (new.account, new.hero, new.part, new.slot, new.item, new.line));
        let cap = match old.tier.as_str() { "medium" => 2, "strong" => 4, _ => 5 };
        assert_eq!(new.star, cap, "{}", old.tier);
    }
    assert_eq!(player_rows(&s, a).await, before);
}

#[derive(Debug, PartialEq, Eq)]
struct TmRow { account: i64, hero: i64, part: i64, tier: String, slot: i64, item: i64, star: i64, line: i64, option_1: i64, option_2: i64 }

/// Every Technomagic piece a bot Hero wears.
async fn tm_rows(s: &AppState) -> Vec<TmRow> {
    let mut out = vec![];
    for part in [2, 3, 4, 6] {
        let rows: Vec<(i64, i64, String, i64, i64, i64, i64, i64, i64)> = crate::db::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT h.account_id,h.hero_index,b.tier,e.slot_index,e.item_index,e.star,e.extra_option_index_1,e.option_index_1,e.option_index_2 FROM heroes h JOIN bot_accounts b ON b.account_id=h.account_id \
             JOIN equip_items e ON e.account_id=h.account_id AND e.slot_index=h.equip_item_slot_index_{part} WHERE e.extra_option_index_1>0")))
            .fetch_all(&s.db).await.unwrap();
        out.extend(rows.into_iter().map(|(account, hero, tier, slot, item, star, line, option_1, option_2)| TmRow { account, hero, part, tier, slot, item, star, line, option_1, option_2 }));
    }
    out.sort_by_key(|r| (r.account, r.hero, r.part));
    out
}

/// Strong and elite bots keep the Heroes weak in PvP out of their teams while
/// the role has another Hero; a counter never brings one in.
#[test]
fn teams_put_weak_pvp_heroes_last() {
    use super::super::bot_mind::{metas, team_avoiding, Role};
    let pick = |role: Role, weak: bool| metas().iter().filter(|(h, m)| m.role == role && bot_gear::weak_pvp(**h) == weak).map(|(h, _)| *h).min();
    let (tank, healer) = (pick(Role::Tank, false).unwrap(), pick(Role::Healer, false).unwrap());
    let weak_healer = pick(Role::Healer, true).unwrap();
    let mut dps: Vec<i64> = metas().iter().filter(|(h, m)| m.role == Role::Dps && !bot_gear::weak_pvp(**h)).map(|(h, _)| *h).collect();
    dps.sort_unstable();
    let weak_dps = pick(Role::Dps, true).unwrap();
    let order = [weak_healer, weak_dps, tank, healer, dps[0], dps[1]];
    let avoid = |h| bot_gear::avoids(Tier::Elite, h);
    assert_eq!(team_avoiding(&order, None, avoid), vec![tank, healer, dps[0], dps[1]]);
    // Weak and medium bots use them.
    let team = team_avoiding(&order, None, |h| bot_gear::avoids(Tier::Medium, h));
    assert!(team.contains(&weak_healer) && team.contains(&weak_dps));
    // The only healer is used, weak or not.
    assert!(team_avoiding(&[weak_healer, tank, dps[0], dps[1]], None, avoid).contains(&weak_healer));
}

/// Simulated PvE results take the bot's gear against its tier's average, once;
/// a rerun of the day adds nothing.
#[tokio::test]
async fn simulated_boss_scores_follow_gear_within_the_tier() {
    let s = setup().await;
    let (_, a) = player(&s, "bots-pve", 6, 100).await;
    daily(&s).await.unwrap();
    let before = player_rows(&s, a).await;
    let gear = bot_gear::Gear::load(&s);
    let mut db = s.db.acquire().await.unwrap();
    // One elite bot loses all its gear: it falls behind its tier.
    let bare: i64 = crate::db::query_scalar("SELECT account_id FROM bot_accounts WHERE tier='elite' ORDER BY slot LIMIT 1").fetch_one(&mut *db).await.unwrap();
    crate::db::query("UPDATE heroes SET equip_item_slot_index_1=0,equip_item_slot_index_2=0,equip_item_slot_index_3=0,equip_item_slot_index_4=0,equip_item_slot_index_6=0 WHERE account_id=$1")
        .bind(bare).execute(&mut *db).await.unwrap();
    let pve = bot_gear::pve_factors(&mut db, &gear).await.unwrap();
    assert_eq!(pve.len(), 99);
    assert!(pve.values().all(|f| f.is_finite() && *f > 0.0));
    for tier in ["weak", "medium", "strong", "elite"] {
        let list: Vec<i64> = crate::db::query_scalar("SELECT account_id FROM bot_accounts WHERE tier=$1").bind(tier).fetch_all(&mut *db).await.unwrap();
        let mean = list.iter().map(|b| pve[b]).sum::<f64>() / list.len() as f64;
        assert!((mean - 1.0).abs() < 1e-9, "{tier} {mean}");
        if tier == "elite" { assert!(list.iter().all(|b| *b == bare || pve[b] > pve[&bare])); }
    }
    // The player's record on the running boss.
    let (boss, season, _) = crate::api::battle::world_boss_target(&mut db, &s, a).await.unwrap();
    crate::api::battle::bot_world_boss_score(&mut db, boss, season, a, 10_000_000, 90).await.unwrap();
    crate::db::query("DELETE FROM battle_scores WHERE family='world_boss' AND account IN (SELECT account_id FROM bot_accounts)").execute(&mut *db).await.unwrap();
    let day = today();
    let list = bots(&mut db).await.unwrap();
    let due: Vec<&Bot> = list.iter().collect();
    let mut runs = vec![];
    for _ in 0..2 {
        bosses(&mut db, &s, &gear, &due, a, day).await.unwrap();
        let scores: Vec<(i64, i64)> = crate::db::query_as("SELECT account,score FROM battle_scores WHERE family='world_boss' AND account IN (SELECT account_id FROM bot_accounts) ORDER BY account").fetch_all(&mut *db).await.unwrap();
        runs.push(scores);
    }
    assert_eq!(runs[0], runs[1], "a rerun added score");
    assert_eq!(runs[0].len(), 99);
    for (account, score) in &runs[0] {
        let bot = list.iter().find(|b| b.account == *account).unwrap();
        let jitter = 0.85 + Rng::new(bot.account, day, 0xB055).unit() * 0.3;
        let expected = (10_000_000.0 * bot.tier.boss() * pve[account] * jitter) as i64;
        assert_eq!(*score, expected, "bot {account}");
    }
    drop(db);
    assert_eq!(player_rows(&s, a).await, before);
}

/// Every value `bot_max` sets, over all pool Heroes: (heroes, ok heroes).
async fn maxed(s: &AppState) -> (i64, i64) {
    let pool = "heroes h JOIN bot_accounts b ON b.account_id=h.account_id AND h.hero_index IN (SELECT value FROM json_each(b.pool))";
    let piece = |p: i64| format!("EXISTS(SELECT 1 FROM equip_items e WHERE e.account_id=h.account_id AND e.slot_index=h.equip_item_slot_index_{p} AND e.star=5 AND e.level={})", if p == 5 { "0" } else { "h.level" });
    let pieces = [1, 5, 7, 8, 9, 10].map(piece).join(" AND ");
    let ok = format!("SELECT count(*) FROM {pool} WHERE h.star=5 AND h.transcend=5 AND min(h.skill_level_1,h.skill_level_2,h.skill_level_3,h.skill_level_4)>=min(h.level,91) AND {pieces} \
        AND EXISTS(SELECT 1 FROM hero_details d WHERE d.account_id=h.account_id AND d.hero_index=h.hero_index AND json_extract(d.data,'$.SkillExtend1')=3 AND json_extract(d.data,'$.SkillExtend4')=3 AND json_extract(d.data,'$.TranscendPoint')=15 AND json_array_length(json_extract(d.data,'$.TranscendSkillPage1'))=7) \
        AND EXISTS(SELECT 1 FROM extension_state x WHERE x.account_id=h.account_id AND x.kind='soul' AND x.idx=h.equip_item_slot_index_1 AND json_extract(x.data,'$.Grade')=2 AND json_extract(x.data,'$.ReinforceLevel')=20 AND json_extract(x.data,'$.OptionBonusRatio1')=200)");
    (scalar(s, &format!("SELECT count(*) FROM {pool}")).await, scalar(s, &ok).await)
}

/// Every Hero of every tier is maxed once; a unique weapon gains its stars in
/// place (its Soul Weapon stays), and running again changes nothing.
#[tokio::test]
async fn every_bot_tier_is_maxed_once() {
    let s = setup().await;
    let (_, a) = player(&s, "bots-max", 6, 50).await;
    let before = player_rows(&s, a).await;
    daily(&s).await.unwrap();
    let (heroes, ok) = maxed(&s).await;
    assert_eq!(ok, heroes, "not maxed");
    assert_eq!(player_rows(&s, a).await, before);
    assert_eq!(scalar(&s, "SELECT count(*) FROM extension_state WHERE kind='soul' AND account_id<900001").await, 0);

    // The main treasure is the one the table names; the others are the Hero's too.
    for (hero, build) in &bot_max::builds().heroes {
        let all = bot_max::treasures(*hero, build.ut);
        assert_eq!(all[0], bot_max::treasure(*hero, build.ut));
        for item in all.into_iter().chain([build.artifact]) {
            let row = s.tables.extensions.rows("EquipItem").iter().find(|r| n(r, "ItemIndex") == item).unwrap_or_else(|| panic!("item {item}"));
            assert!(s.tables.inventory.equipment.contains_key(&(item as i32)), "item {item}");
            if item != build.artifact { assert_eq!(row["CreatureIndex"][0], json!(hero)); }
        }
    }

    // A registered team carries the artifact, the treasures and the Soul Weapon.
    let (bot, raw): (i64, String) = crate::db::query_as("SELECT account,data FROM arena_runs WHERE account>=900001 AND kind=0 AND status='complete' AND squad=1 ORDER BY id DESC LIMIT 1").fetch_one(&s.db).await.unwrap();
    let register = parse::<Value>(&raw).unwrap();
    for (_, hero) in register["Register"]["AccountInfo"]["HeroInfos"].as_object().unwrap() {
        assert_eq!(n(&hero["EquipItemInfo1"]["SoulWeaponInfo"], "ReinforceLevel"), 20, "bot {bot}");
        assert!(n(&hero["EquipItemInfo5"], "ItemIndex") > 0 && n(&hero["EquipItemInfo7"], "ItemIndex") > 100_000);
        assert_eq!(n(hero, "Transcended"), 5);
    }

    // As before this change: an unraised unique weapon with its old Soul Weapon.
    let rows = |sql: &'static str| { let s = s.clone(); async move { scalar(&s, sql).await } };
    let pieces = rows("SELECT count(*) FROM equip_items WHERE account_id>=900001").await;
    let souls = rows("SELECT count(*) FROM extension_state WHERE kind='soul'").await;
    let weapons: Vec<i64> = crate::db::query_scalar("SELECT equip_item_slot_index_1 FROM heroes WHERE account_id>=900001 AND equip_item_slot_index_1>0 ORDER BY account_id,hero_index").fetch_all(&s.db).await.unwrap();
    crate::db::query("UPDATE equip_items SET star=2 WHERE slot_index IN (SELECT equip_item_slot_index_1 FROM heroes WHERE account_id>=900001)").execute(&s.db).await.unwrap();
    crate::db::query("UPDATE heroes SET star=3,transcend=0 WHERE account_id>=900001").execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    for account in 900_001..=900_099 { put(&mut db, account, "bot_gear", 0, &json!({"Day": 0, "Version": 3})).await.unwrap(); }
    drop(db);
    daily(&s).await.unwrap();
    assert_eq!(maxed(&s).await, (heroes, heroes));
    let after: Vec<i64> = crate::db::query_scalar("SELECT equip_item_slot_index_1 FROM heroes WHERE account_id>=900001 AND equip_item_slot_index_1>0 ORDER BY account_id,hero_index").fetch_all(&s.db).await.unwrap();
    assert_eq!(after, weapons, "a unique weapon was replaced, not raised");
    assert_eq!(rows("SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pieces);
    assert_eq!(rows("SELECT count(*) FROM extension_state WHERE kind='soul'").await, souls);

    // Forced again: no new row and no new registration.
    let runs = rows("SELECT count(*) FROM arena_runs").await;
    let mut db = s.db.acquire().await.unwrap();
    for account in 900_001..=900_099 { put(&mut db, account, "bot_gear", 0, &json!({"Day": 0, "Version": 3})).await.unwrap(); }
    drop(db);
    daily(&s).await.unwrap();
    assert_eq!(rows("SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pieces);
    assert_eq!(rows("SELECT count(*) FROM arena_runs").await, runs);
    assert_eq!(player_rows(&s, a).await, before);
}
