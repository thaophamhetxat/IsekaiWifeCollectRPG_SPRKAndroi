use super::*;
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
async fn daily_seeds_eighty_bots_guilds_and_rankings_without_touching_the_player() {
    let s = setup().await;
    let (_, a) = player(&s, "bots-player", 6, 50).await;
    let before = player_rows(&s, a).await;
    assert_eq!(daily(&s).await.unwrap(), 80);
    assert_eq!(player_rows(&s, a).await, before, "bots changed the player's data");

    // Tiers 25/30/20/5, pools 12/13/14/16, unique nicknames.
    for (tier, count, pool) in [("weak", 25, 12), ("medium", 30, 13), ("strong", 20, 14), ("elite", 5, 16)] {
        let rows: Vec<String> = crate::db::query_scalar("SELECT pool FROM bot_accounts WHERE tier=$1").bind(tier).fetch_all(&s.db).await.unwrap();
        assert_eq!(rows.len(), count, "{tier}");
        assert!(rows.iter().all(|p| parse::<Vec<i64>>(p).unwrap().len() == pool), "{tier} pool");
    }
    assert_eq!(scalar(&s, "SELECT count(DISTINCT nick) FROM accounts WHERE account_id BETWEEN 900001 AND 900080").await, 80);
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

    // Eight guilds of ten; A is open, B-H take requests and auto-apply.
    let guilds: Vec<(i64, String)> = crate::db::query_as("SELECT guild_id,name FROM guilds ORDER BY guild_id").fetch_all(&s.db).await.unwrap();
    assert_eq!(guilds.len(), 8);
    let mut db = s.db.acquire().await.unwrap();
    for (i, (g, _)) in guilds.iter().enumerate() {
        let info = guild::state(&mut db, &s, *g).await.unwrap();
        assert_eq!(n(&info, "CurMember"), 10);
        assert_eq!(n(&info, "JoinWay"), if i == 0 { 1 } else { 2 });
        assert_eq!(n(&info, "AutoApply"), 1);
    }
    drop(db);
    assert_eq!(scalar(&s, "SELECT count(DISTINCT account) FROM guild_arena_decks").await, 80);

    // Every bot has today's Victory and Honor formations and a played record.
    for kind in [0, 1] {
        assert_eq!(scalar(&s, &format!("SELECT count(DISTINCT account) FROM arena_runs WHERE kind={kind} AND status='complete' AND squad=1 AND account>=900001")).await, 80);
        assert_eq!(scalar(&s, &format!("SELECT count(*) FROM arena_scores WHERE kind={kind} AND account>=900001 AND wins+losses>0")).await, 80);
    }
    assert!(scalar(&s, "SELECT count(DISTINCT score) FROM arena_scores WHERE kind=0 AND account>=900001").await > 3);
    assert_eq!(scalar(&s, "SELECT count(DISTINCT account) FROM battle_scores WHERE family='world_boss' AND account>=900001").await, 80);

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
    let transcend = scalar(&s, "SELECT sum(transcend) FROM heroes WHERE account_id>=900001").await;
    let games = scalar(&s, "SELECT sum(wins+losses) FROM arena_scores WHERE account>=900001").await;
    let decks: Vec<String> = crate::db::query_scalar("SELECT json_extract(data,'$.Heroes') FROM arena_runs WHERE kind=0 AND status='complete' AND account>=900001 ORDER BY account")
        .fetch_all(&s.db).await.unwrap();
    // Pretend the bots were made ten days ago and last updated yesterday.
    let day = today();
    crate::db::query("UPDATE bot_accounts SET born_day=$1,last_day=$2").bind(day - 10).bind(day - 1).execute(&s.db).await.unwrap();
    assert_eq!(daily(&s).await.unwrap(), 80);
    assert!(scalar(&s, "SELECT sum(level) FROM heroes WHERE account_id>=900001").await > levels);
    assert!(scalar(&s, "SELECT sum(transcend) FROM heroes WHERE account_id>=900001").await > transcend);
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
    assert!(changed > 60, "only {changed} of 80 bots changed their Victory team");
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

    // Four pieces on every pool Hero, and no loose bot equipment.
    let worn = bot_gear_rows(&s).await;
    let pool = scalar(&s, "SELECT sum(json_array_length(pool)) FROM bot_accounts").await;
    assert_eq!(worn.len() as i64, pool * 4);
    assert_eq!(scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pool * 4);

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
            assert!(creatures.contains(hero) && matches!(tier.as_str(), "strong" | "elite"), "unique {item} on {hero} ({tier})");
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
    for account in 900_001..=900_080 { put(&mut db, account, "bot_gear", 0, &json!({"Day": 0, "Version": 0})).await.unwrap(); }
    drop(db);
    daily(&s).await.unwrap();
    assert_eq!(bot_gear_rows(&s).await, worn, "a re-check replaced gear");
    assert_eq!(scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pool * 4);

    // Twenty days later: better gear, old pieces gone, never more pieces.
    let day = today();
    crate::db::query("UPDATE bot_accounts SET born_day=$1,last_day=$2").bind(day - 20).bind(day - 1).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    for account in 900_001..=900_080 { put(&mut db, account, "bot_gear", 0, &json!({"Day": day - 1, "Version": bot_gear::GEAR_VERSION})).await.unwrap(); }
    drop(db);
    daily(&s).await.unwrap();
    let later = bot_gear_rows(&s).await;
    let total = |rows: &[(i64, String, i64, i64, i64, i64, i64)]| rows.iter().map(|w| gear.score(w.5, w.6)).sum::<f64>();
    assert!(total(&later) > total(&worn), "gear did not improve");
    assert_eq!(later.len() as i64, pool * 4);
    assert_eq!(scalar(&s, "SELECT count(*) FROM equip_items WHERE account_id>=900001").await, pool * 4);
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
    assert!((900_001..=900_080).contains(&bot), "{wait}");
    assert_eq!(wait["MatchedNpcInfo"]["HeroInfos"].as_object().unwrap().len(), 4);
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
    assert!((900_001..=900_080).contains(&bot), "{wait}");
    assert_eq!(wait["MatchedNpcInfo"]["ArenaType"], "BanPick");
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
    let Ok(path) = std::env::var("SPRK_BOTS_UPGRADE_DB") else { return };
    let url = format!("sqlite://{}", path.replace('\\', "/"));
    let read = |sql: &'static str| sql;
    let before = {
        let pool = crate::sqlite::connect(&url).await.unwrap();
        let rows: Vec<(i64, String)> = crate::db::query_as(read("SELECT account_id,nick FROM accounts ORDER BY account_id")).fetch_all(&pool).await.unwrap();
        let heroes: Vec<(i64, i64, i64, i64)> = crate::db::query_as(read("SELECT account_id,hero_index,level,star FROM heroes ORDER BY account_id,hero_index")).fetch_all(&pool).await.unwrap();
        let gear: Vec<(i64, i64, i64, i64, i64)> = crate::db::query_as(read("SELECT slot_index,account_id,item_index,star,level FROM equip_items ORDER BY slot_index")).fetch_all(&pool).await.unwrap();
        pool.close().await;
        format!("{rows:?}{heroes:?}{gear:?}")
    };
    let db = crate::database::init_database_at(&url).await.unwrap();
    let s = AppState::new(db, crate::tables::test_tables()).with_offline_mode(true);
    let start = std::time::Instant::now();
    println!("first run: {} bots in {:?}", daily(&s).await.unwrap(), start.elapsed());
    let start = std::time::Instant::now();
    println!("same day: {} bots in {:?}", daily(&s).await.unwrap(), start.elapsed());
    crate::db::query("UPDATE bot_accounts SET last_day=last_day-1").execute(&s.db).await.unwrap();
    let start = std::time::Instant::now();
    println!("next day: {} bots in {:?}", daily(&s).await.unwrap(), start.elapsed());
    let rows: Vec<(i64, String)> = crate::db::query_as("SELECT account_id,nick FROM accounts WHERE account_id<900001 ORDER BY account_id").fetch_all(&s.db).await.unwrap();
    let heroes: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT account_id,hero_index,level,star FROM heroes WHERE account_id<900001 ORDER BY account_id,hero_index").fetch_all(&s.db).await.unwrap();
    let gear: Vec<(i64, i64, i64, i64, i64)> = crate::db::query_as("SELECT slot_index,account_id,item_index,star,level FROM equip_items WHERE account_id<900001 ORDER BY slot_index").fetch_all(&s.db).await.unwrap();
    assert_eq!(format!("{rows:?}{heroes:?}{gear:?}"), before, "player rows changed");
    println!("player rows unchanged: {} accounts, {} heroes, {} equipment", rows.len(), heroes.len(), gear.len());
    let tiers: Vec<(String, i64, i64, f64)> = crate::db::query_as("SELECT b.tier, COUNT(DISTINCT b.account_id), COUNT(e.slot_index), AVG(e.star) FROM bot_accounts b LEFT JOIN equip_items e ON e.account_id=b.account_id GROUP BY b.tier ORDER BY b.tier").fetch_all(&s.db).await.unwrap();
    println!("bot gear by tier (tier, bots, pieces, avg star): {tiers:?}");
}
