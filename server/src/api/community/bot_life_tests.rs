use super::*;
use crate::api::community::bots::{bots as bot_list, daily};
use crate::api::community::tests::{login, setup};

async fn scalar(s: &AppState, sql: &str) -> i64 {
    crate::db::query_scalar::<i64>(sqlx::AssertSqlSafe(sql)).fetch_one(&s.db).await.unwrap()
}

/// The player's rows the bots must never change.
async fn player_rows(s: &AppState, a: i64) -> String {
    let heroes: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT hero_index,level,star,transcend FROM heroes WHERE account_id=$1 ORDER BY hero_index").bind(a).fetch_all(&s.db).await.unwrap();
    let user: (i64, i64, i64) = crate::db::query_as("SELECT team_level,gold,gem FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
    let scores: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT kind,score,wins,losses FROM arena_scores WHERE account=$1 ORDER BY kind").bind(a).fetch_all(&s.db).await.unwrap();
    let gear: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT slot_index,item_index,star,level FROM equip_items WHERE account_id=$1 ORDER BY slot_index").bind(a).fetch_all(&s.db).await.unwrap();
    let progress = scalar(s, &format!("SELECT count(*) FROM campaign_progress WHERE account_id={a}")).await;
    let towers: Vec<String> = crate::db::query_scalar("SELECT data FROM battle_state WHERE account=$1 AND kind='tower' ORDER BY idx").bind(a).fetch_all(&s.db).await.unwrap();
    format!("{heroes:?}{user:?}{scores:?}{gear:?}{progress}{towers:?}")
}

/// Seeded bots and a player with a few Heroes.
async fn world(name: &str) -> (AppState, i64, Vec<Bot>) {
    let s = setup().await;
    let u = login(&s, name).await;
    let a = n(&u["UserInfo"], "AccountId");
    for hero in 2..=6 {
        crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,star,level) VALUES($1,$2,$3,5,$4) ON CONFLICT DO NOTHING").bind(a).bind(hero).bind(hero).bind(50).execute(&s.db).await.unwrap();
    }
    crate::db::query("UPDATE heroes SET level=50,star=5 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    daily(&s).await.unwrap();
    let list = { let mut db = s.db.acquire().await.unwrap(); bot_list(&mut db).await.unwrap() };
    (s, a, list)
}

fn bot_with(list: &[Bot], t: Trait, tier: Tier) -> &Bot {
    list.iter().find(|b| life().profiles[&b.slot].trait_ == t && b.tier == tier).unwrap_or_else(|| panic!("no {t:?} bot of tier {tier:?}"))
}
fn any_with(list: &[Bot], t: Trait) -> &Bot { list.iter().find(|b| life().profiles[&b.slot].trait_ == t).unwrap() }

fn env<'a>(s: &'a AppState, gear: &'a bot_gear::Gear, player: Option<(i64, String, i64)>) -> Env<'a> {
    // No multiplier: these tests do not measure PvE results.
    static NONE: std::sync::LazyLock<HashMap<i64, f64>> = std::sync::LazyLock::new(HashMap::new);
    Env { s, life: life(), gear, pve: &NONE, player, day: super::super::bots::today(), mail_ok: true }
}

fn all_vars() -> Vars {
    vec![("player", "Sư Huynh".into()), ("guild", "Aurora".into()), ("boss", "LuLu".into()), ("rank", "7".into()), ("item", "Kiếm thánh".into()),
        ("stat", "bậc 7 3 sao".into()), ("floor", "12".into()), ("stage", "Chương 3-5".into()), ("hero", "Kasel".into()), ("gold", "12.345".into())]
}

#[test]
fn ninety_nine_profiles_cover_every_trait_with_valid_hours() {
    let life = life();
    assert_eq!(life.profiles.len(), 99);
    assert!((1..=99).all(|slot| life.profiles.contains_key(&slot)));
    let traits: HashSet<&str> = life.profiles.values().map(|p| p.trait_.key()).collect();
    assert_eq!(traits.len(), 13);
    for p in life.profiles.values() {
        assert!((2..=3).contains(&p.hours.len()), "{:?}", p.hours);
        assert!(p.hours.iter().all(|(a, b)| 0 <= *a && a < b && *b <= 24));
        assert!((1..=7).contains(&p.class));
        assert!(life.dialogues.endings.contains_key(&p.voice), "{}", p.voice);
    }
    // No two profiles are the same (everything but the slot).
    let raw: Value = parse(PROFILES).unwrap();
    let mut seen = HashSet::new();
    for p in raw["Profiles"].as_array().unwrap() {
        let mut q = p.clone();
        q.as_object_mut().unwrap().remove("slot");
        assert!(seen.insert(q.to_string()), "duplicate profile {p}");
        assert!(!p["goal"].as_str().unwrap().is_empty());
    }
}

#[tokio::test]
async fn the_players_guild_seat_has_every_trait_and_enhancers_are_never_elite() {
    let (_, _, list) = world("life-traits").await;
    let life = life();
    let open: HashSet<Trait> = list.iter().filter(|b| b.guild_slot == 0).map(|b| life.profiles[&b.slot].trait_).collect();
    assert_eq!(open.len(), 13, "{open:?}");
    for b in &list {
        let t = life.profiles[&b.slot].trait_;
        assert!(!(b.tier == Tier::Elite && matches!(t, Trait::Enhancer | Trait::Lazy)), "slot {} {t:?}", b.slot);
    }
}

#[test]
fn hours_follow_vietnam_time() {
    // 17:00 UTC is midnight in Vietnam.
    let ts = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap().and_hms_opt(17, 0, 0).unwrap().and_utc().timestamp();
    assert_eq!(hour_of_day(hour_index(ts)), 0);
    assert_eq!(hour_of_day(hour_index(ts - 1)), 23);
    assert_eq!(hour_of_day(hour_index(ts + 20 * 3600)), 20);
    assert_eq!(hour_start(hour_index(ts)), ts);
    let p = Profile { trait_: Trait::Lazy, hours: vec![(20, 22), (6, 8)], voice: "vui_ve".into(), class: 1 };
    let at = |h: i64| plays(&p, hour_index(ts + h * 3600));
    assert!(at(20) && at(21) && at(6) && at(7));
    assert!(!at(22) && !at(5) && !at(0));
}

#[test]
fn weights_favour_the_trait_but_never_make_it_a_one_trick() {
    let favourites = [(Trait::PvpLover, Action::Duel), (Trait::GuildLover, Action::Guild), (Trait::Collector, Action::Costume), (Trait::Hothead, Action::Duel),
        (Trait::GearLover, Action::Gear), (Trait::Enhancer, Action::Enhance), (Trait::TrashTalker, Action::Duel), (Trait::WorldBossLover, Action::Boss),
        (Trait::TowerClimber, Action::Tower), (Trait::MapFarmer, Action::Map)];
    for (t, a) in favourites {
        let w = weights(t);
        let top = ACTIONS.iter().zip(w).max_by_key(|(_, w)| *w).unwrap().0;
        assert_eq!(*top, a, "{t:?}");
        assert!(w.iter().filter(|v| **v > 0).count() >= 8, "{t:?} does too little else: {w:?}");
        assert!(ACTIONS.iter().zip(w).find(|(x, _)| **x == a).map(|(_, w)| w).unwrap() < w.iter().sum::<u32>() * 6 / 10, "{t:?} is a one-trick");
    }
    // Lazy bots rest; diligent bots rarely do.
    let lazy = weights(Trait::Lazy);
    assert!(lazy[10] > lazy.iter().sum::<u32>() / 3);
    assert!(weights(Trait::Diligent)[10] < 5);
    assert!(weights(Trait::Friendly)[9] > 0 && weights(Trait::Diligent)[9] == 0, "only friendly bots mail");
    // A draw is spread over the weighted actions.
    let mut rng = Rng::new(1, 1, 7);
    let drawn: HashSet<usize> = (0..400).map(|_| { let a = pick(&weights(Trait::MapFarmer), &mut rng); ACTIONS.iter().position(|x| *x == a).unwrap() }).collect();
    assert!(drawn.len() >= 7, "{drawn:?}");
}

#[test]
fn lines_have_their_placeholders_filled_and_skip_recent_ones() {
    let life = life();
    let vars = all_vars();
    let mut rng = Rng::new(3, 3, 3);
    for situation in ["guild_greet", "guild_boss", "guild_donate", "new_costume", "rank_up", "vip_gear", "enhance_success", "trash_talk", "world_boss", "tower_climb", "map_farm"] {
        for t in [Trait::Diligent, Trait::Lazy, Trait::PvpLover, Trait::GuildLover, Trait::Collector, Trait::Hothead, Trait::Friendly, Trait::GearLover,
            Trait::Enhancer, Trait::TrashTalker, Trait::WorldBossLover, Trait::TowerClimber, Trait::MapFarmer] {
            for lost in [false, true] {
                let text = choose(life, situation, lost, t, &vars, &[], &mut rng).unwrap_or_else(|| panic!("{situation} {t:?}"));
                assert!(!text.contains('{') && !text.is_empty() && text.chars().count() < 200, "{text}");
            }
        }
    }
    // The trait's own lines turn up: a tower climber speaks of its floor.
    assert!((0..40).any(|_| choose(life, "tower_climb", false, Trait::TowerClimber, &vars, &[], &mut rng).unwrap().contains("12")));
    // A line used just now is not drawn again while others exist.
    let first = choose(life, "guild_greet", false, Trait::Friendly, &vars, &[], &mut rng).unwrap();
    for _ in 0..60 {
        let next = choose(life, "guild_greet", false, Trait::Friendly, &vars, &[first.clone()], &mut rng).unwrap();
        assert_ne!(next, first);
    }
    // A missing value drops the lines that need it.
    let no_player: Vars = vars.iter().filter(|(k, _)| *k != "player").cloned().collect();
    for _ in 0..60 {
        let text = choose(life, "guild_greet", false, Trait::Friendly, &no_player, &[], &mut rng).unwrap();
        assert!(!text.contains("Sư Huynh") && !text.contains('{'));
    }
    // No line names what the bots are.
    let all = format!("{DIALOGUES}");
    for word in ["online", "offline", "bot ", " AI ", "máy chủ"] {
        assert!(!all.to_lowercase().contains(&word.to_lowercase()) || word == " AI ", "{word}");
    }
}

#[test]
fn styled_lines_keep_their_meaning() {
    let life = life();
    let mut rng = Rng::new(5, 5, 5);
    for voice in ["vui_ve", "dieu_dam", "soi_noi", "lem_linh", "ngan_gon"] {
        for _ in 0..50 {
            let out = style(life, voice, "Vừa leo qua tầng 12 của tháp!".to_owned(), &mut rng);
            assert!(out.starts_with("Vừa leo qua tầng 12 của tháp"), "{out}");
            assert!(out.chars().count() < 200);
        }
    }
    assert_eq!(thousands(1234567), "1.234.567");
    assert_eq!(thousands(999), "999");
    assert_eq!(stat_text(7, 3), "bậc 7 3 sao");
    assert_eq!(stat_text(10, 0), "vũ khí riêng");
}

#[tokio::test]
async fn the_tower_climb_is_real_small_and_under_the_ceiling() {
    let (s, _, list) = world("life-tower").await;
    let gear = bot_gear::Gear::load(&s);
    let bot = bot_with(&list, Trait::TowerClimber, Tier::Weak);
    let e = env(&s, &gear, None);
    let mut rng = Rng::new(bot.account, 1, 1);
    let mut last = 0;
    let mut climbs = 0;
    for _ in 0..60 {
        let mut tx = crate::database::begin(&s.db).await.unwrap();
        let done = tower(&mut tx, &e, bot, &mut rng).await.unwrap();
        let floor = n(&crate::api::battle::get(&mut tx, bot.account, "tower", TOWER).await.unwrap(), "CompletedFloor");
        tx.commit().await.unwrap();
        match done {
            Some(d) => {
                let sp = d.speech.expect("a climb is told");
                assert_eq!(sp.situation, "tower_climb");
                assert_eq!(sp.vars[0].1, floor.to_string(), "the line names the real floor");
                assert!((1..=3).contains(&(floor - last)), "{last} -> {floor}");
                climbs += 1;
            }
            None => assert_eq!(floor, last, "nothing changed when nothing was done"),
        }
        last = floor;
    }
    let cap = tier_ceiling_floor(Tier::Weak) + (e.day - bot.born).max(0) / 2;
    assert!(climbs >= 8 && last <= cap.min(80), "{climbs} climbs, floor {last}, ceiling {cap}");
    // Elite bots go higher than weak ones, never past the last floor.
    let elite = bot_with(&list, Trait::TowerClimber, Tier::Elite);
    let mut tx = crate::database::begin(&s.db).await.unwrap();
    for _ in 0..80 { tower(&mut tx, &e, elite, &mut rng).await.unwrap(); }
    let top = n(&crate::api::battle::get(&mut tx, elite.account, "tower", TOWER).await.unwrap(), "CompletedFloor");
    tx.commit().await.unwrap();
    assert!(top > last && top <= 80, "{top}");
}

#[tokio::test]
async fn a_map_clear_is_recorded_and_pays_the_stages_gold() {
    let (s, _, list) = world("life-map").await;
    let gear = bot_gear::Gear::load(&s);
    let bot = bot_with(&list, Trait::MapFarmer, Tier::Weak);
    let e = env(&s, &gear, None);
    let mut rng = Rng::new(bot.account, 2, 2);
    let mut paid = 0;
    for i in 0..60 {
        let gold: i64 = scalar(&s, &format!("SELECT gold FROM user_info WHERE account_id={}", bot.account)).await;
        let clears: i64 = scalar(&s, &format!("SELECT COALESCE(SUM(clear_count),0) FROM campaign_progress WHERE account_id={}", bot.account)).await;
        let mut tx = crate::database::begin(&s.db).await.unwrap();
        let done = map(&mut tx, &e, bot, &mut rng).await.unwrap().expect("a stage can always be cleared");
        tx.commit().await.unwrap();
        assert_eq!(scalar(&s, &format!("SELECT SUM(clear_count) FROM campaign_progress WHERE account_id={}", bot.account)).await, clears + 1, "clear {i}");
        let gained = scalar(&s, &format!("SELECT gold FROM user_info WHERE account_id={}", bot.account)).await - gold;
        match done.speech {
            Some(sp) => {
                assert_eq!(sp.situation, "map_farm");
                assert!(gained > 0 && sp.vars[1].1 == thousands(gained), "told {:?}, paid {gained}", sp.vars);
                paid += 1;
            }
            None => assert_eq!(gained, 0),
        }
    }
    assert!(paid > 40);
    // A weak bot stays in the first chapters; its first stage is the first one.
    assert!(scalar(&s, &format!("SELECT MAX(chapter_id) FROM campaign_progress WHERE account_id={}", bot.account)).await <= tier_ceiling_chapter(Tier::Weak));
    assert_eq!(scalar(&s, &format!("SELECT chapter_id*1000+dungeon_id FROM campaign_progress WHERE account_id={} ORDER BY chapter_id,dungeon_id LIMIT 1", bot.account)).await / 1000, 1);
}

#[tokio::test]
async fn enhancing_raises_a_star_on_success_only_below_the_ceiling_and_spares_unique_weapons() {
    let (s, _, list) = world("life-enhance").await;
    let gear = bot_gear::Gear::load(&s);
    let e = env(&s, &gear, None);
    let stars = |s: &AppState, account: i64| {
        let s = s.clone();
        async move {
            let rows: Vec<(i64, i64, i64)> = crate::db::query_as("SELECT slot_index,item_index,star FROM equip_items WHERE account_id=$1 ORDER BY slot_index").bind(account).fetch_all(&s.db).await.unwrap();
            rows
        }
    };
    for tier in [Tier::Weak, Tier::Strong] {
        let bot = list.iter().find(|b| b.tier == tier).unwrap();
        let before = stars(&s, bot.account).await;
        let mut rng = Rng::new(bot.account, 3, 3);
        let mut told = 0;
        for _ in 0..300 {
            let was = stars(&s, bot.account).await;
            let mut tx = crate::database::begin(&s.db).await.unwrap();
            let done = enhance(&mut tx, &e, bot, &mut rng).await.unwrap();
            tx.commit().await.unwrap();
            let now = stars(&s, bot.account).await;
            let raised: i64 = now.iter().zip(&was).map(|(a, b)| a.2 - b.2).sum();
            match done {
                Some(Done { speech: Some(sp) }) => { assert_eq!(sp.situation, "enhance_success"); assert_eq!(raised, 1, "a told success raised exactly one star"); told += 1; }
                Some(_) => assert_eq!(raised, 0, "a failed roll changes no star"),
                None => assert_eq!(raised, 0),
            }
        }
        let after = stars(&s, bot.account).await;
        for ((slot, item, star0), (_, _, star1)) in before.iter().zip(&after) {
            assert!(star1 >= star0, "slot {slot}");
            if gear.is_ordinary(*item) { assert!(*star1 <= tier_ceiling_star(tier).max(*star0), "slot {slot}: {star1}"); } else { assert_eq!(star1, star0, "unique weapon {item}"); }
        }
        if tier == Tier::Weak { assert!(told >= 5, "only {told} successes"); }
    }
}

#[tokio::test]
async fn a_duel_is_scored_like_a_players_match_and_leaves_the_player_alone() {
    let (s, player, list) = world("life-duel").await;
    let gear = bot_gear::Gear::load(&s);
    let before = player_rows(&s, player).await;
    let (win, loss) = (settings(&s, "ArenaWinScore", 20), settings(&s, "ArenaLossScore", 10));
    let bot = bot_with(&list, Trait::TrashTalker, Tier::Medium);
    let season = arena::season(&s).0;
    let mut rng = Rng::new(bot.account, 4, 4);
    let (mut wins, mut losses) = (0, 0);
    for _ in 0..40 {
        let rows = |s: &AppState| {
            let s = s.clone();
            async move { crate::db::query_as::<(i64, i64, i64, i64)>("SELECT account,score,wins,losses FROM arena_scores WHERE kind=0 AND season=$1 AND account>=900001").bind(season).fetch_all(&s.db).await.unwrap() }
        };
        let was: HashMap<i64, (i64, i64, i64)> = rows(&s).await.into_iter().map(|r| (r.0, (r.1, r.2, r.3))).collect();
        let mut tx = crate::database::begin(&s.db).await.unwrap();
        let d = duel_match(&mut tx, &s, &gear, bot, &mut rng).await.unwrap().expect("a duel");
        tx.commit().await.unwrap();
        let now: HashMap<i64, (i64, i64, i64)> = rows(&s).await.into_iter().map(|r| (r.0, (r.1, r.2, r.3))).collect();
        let (a0, a1) = (was[&bot.account], now[&bot.account]);
        let (b0, b1) = (was[&d.opponent], now[&d.opponent]);
        if d.won {
            assert_eq!((a1.0, a1.1, a1.2), (a0.0 + win, a0.1 + 1, a0.2));
            assert_eq!((b1.0, b1.1, b1.2), ((b0.0 - loss).max(0), b0.1, b0.2 + 1));
            wins += 1;
        } else {
            assert_eq!((a1.0, a1.1, a1.2), ((a0.0 - loss).max(0), a0.1, a0.2 + 1));
            assert_eq!((b1.0, b1.1, b1.2), (b0.0 + win, b0.1 + 1, b0.2));
            losses += 1;
        }
        // Nobody else was touched.
        assert_eq!(now.iter().filter(|(k, v)| was[k] != **v).count(), 2);
    }
    assert!(wins > 0 && losses > 0, "{wins} wins, {losses} losses");
    assert_eq!(player_rows(&s, player).await, before, "the player's score and matches did not move");
}

#[tokio::test]
async fn duel_speech_matches_the_result_and_a_lost_hothead_wants_a_rematch() {
    let (s, _, list) = world("life-hothead").await;
    let gear = bot_gear::Gear::load(&s);
    let e = env(&s, &gear, Some((1, "Sư Huynh".into(), 0)));
    let bot = any_with(&list, Trait::Hothead);
    let mut rng = Rng::new(bot.account, 5, 5);
    let mut saw = (false, false);
    for _ in 0..40 {
        let mut mem = json!({});
        let mut tx = crate::database::begin(&s.db).await.unwrap();
        let done = duel(&mut tx, &e, bot, &mut mem, &mut rng).await.unwrap().unwrap();
        tx.commit().await.unwrap();
        let sp = done.speech.unwrap();
        if sp.lost { assert_eq!(mem["Lost"], true); assert_eq!(sp.situation, "trash_talk"); saw.0 = true; }
        else { assert_eq!(mem["Lost"], false); assert!(matches!(sp.situation, "trash_talk" | "rank_up")); saw.1 = true; }
        // The rank in the line is a real position.
        let rank: i64 = sp.vars.iter().find(|v| v.0 == "rank").unwrap().1.parse().unwrap();
        assert!((1..=100).contains(&rank));
    }
    assert!(saw.0 && saw.1);
    let mut rng = Rng::new(9, 9, 9);
    let w = weights(Trait::Hothead);
    let duel_slot = ACTIONS.iter().position(|a| *a == Action::Duel).unwrap();
    assert_eq!(pick(&{ let mut x = [0; 11]; x[duel_slot] = w[duel_slot]; x }, &mut rng), Action::Duel);
}

#[tokio::test]
async fn gear_is_told_only_when_it_is_really_worn_and_better() {
    let (s, _, list) = world("life-gear").await;
    let gear = bot_gear::Gear::load(&s);
    let e = env(&s, &gear, None);
    let bot = bot_with(&list, Trait::GearLover, Tier::Strong);
    let hero = bot.pool[0];
    let worn: Vec<(i64, i64)> = crate::db::query_as("SELECT e.item_index,e.star FROM heroes h JOIN equip_items e ON e.account_id=h.account_id AND e.slot_index=h.equip_item_slot_index_2 WHERE h.account_id=$1 AND h.hero_index=$2")
        .bind(bot.account).bind(hero).fetch_all(&s.db).await.unwrap();
    let (item, star) = worn[0];
    let mut tx = crate::database::begin(&s.db).await.unwrap();
    // No news (the daily update at seeding left some): nothing to tell.
    let mut mem = memory(&mut tx, bot.account).await.unwrap();
    mem["News"] = json!([]);
    remember(&mut tx, bot.account, &mem).await.unwrap();
    assert!(gear_action(&mut tx, &e, bot, &mut mem).await.unwrap().is_none());
    // News of a piece the bot wears: told with the real item and Hero.
    let piece = bot_gear::Worn { hero, item, star, tier: gear.tier_of(item), grade: 3 };
    gear_news(&mut tx, bot, &[piece], 1).await.unwrap();
    let mut mem = memory(&mut tx, bot.account).await.unwrap();
    assert_eq!(mem["News"].as_array().unwrap().len(), 1);
    let said = gear_action(&mut tx, &e, bot, &mut mem).await.unwrap().unwrap().speech.unwrap();
    assert_eq!(said.situation, "vip_gear");
    let vars: HashMap<_, _> = said.vars.iter().cloned().collect();
    assert_eq!(vars["item"], item_name(life(), item));
    assert_eq!(vars["hero"], hero_name(life(), hero));
    assert!(mem["News"].as_array().unwrap().is_empty(), "told once");
    // News of a piece that is not worn any more is not told.
    let gone = bot_gear::Worn { hero, item: 1, star: 0, tier: 8, grade: 6 };
    gear_news(&mut tx, bot, &[gone], 1).await.unwrap();
    let mut mem = memory(&mut tx, bot.account).await.unwrap();
    assert!(gear_action(&mut tx, &e, bot, &mut mem).await.unwrap().is_none());
    // At most three pieces are kept, the best first.
    let mut mem = memory(&mut tx, bot.account).await.unwrap();
    mem["News"] = json!([]);
    remember(&mut tx, bot.account, &mem).await.unwrap();
    let many: Vec<_> = (1..=5).map(|t| bot_gear::Worn { hero, item: 10 + t, star: 0, tier: t, grade: 1 }).collect();
    gear_news(&mut tx, bot, &many, 2).await.unwrap();
    let mem = memory(&mut tx, bot.account).await.unwrap();
    let tiers: Vec<i64> = mem["News"].as_array().unwrap().iter().map(|v| n(v, "Tier")).collect();
    assert_eq!(tiers, vec![5, 4, 3]);
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn the_daily_gear_update_leaves_news_for_gear_lovers() {
    let (s, _, list) = world("life-news").await;
    let gear = bot_gear::Gear::load(&s);
    let bot = &list[0];
    // Age the bot and level its Heroes up: the daily update puts better gear on.
    crate::db::query("UPDATE heroes SET level=MIN(100,level+30) WHERE account_id=$1").bind(bot.account).execute(&s.db).await.unwrap();
    let mut tx = crate::database::begin(&s.db).await.unwrap();
    let worn = bot_gear::equip(&mut tx, &s, &gear, bot, super::super::bots::today() + 20).await.unwrap();
    gear_news(&mut tx, bot, &worn, 1).await.unwrap();
    tx.commit().await.unwrap();
    assert!(!worn.is_empty());
    for w in &worn {
        let still: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM heroes h JOIN equip_items e ON e.account_id=h.account_id AND e.slot_index IN (h.equip_item_slot_index_1,h.equip_item_slot_index_2,h.equip_item_slot_index_3,h.equip_item_slot_index_4,h.equip_item_slot_index_6) WHERE h.account_id=$1 AND h.hero_index=$2 AND e.item_index=$3)")
            .bind(bot.account).bind(w.hero).bind(w.item).fetch_one(&s.db).await.unwrap();
        assert!(still, "{w:?} was reported but is not worn");
    }
}

#[tokio::test]
async fn a_new_costume_really_changes_a_hero() {
    let (s, _, list) = world("life-costume").await;
    let bot = bot_with(&list, Trait::Collector, Tier::Strong);
    let mut rng = Rng::new(bot.account, 6, 6);
    let mut tx = crate::database::begin(&s.db).await.unwrap();
    for _ in 0..5 {
        let before: HashMap<i64, i64> = {
            let mut m = HashMap::new();
            for h in &bot.pool { m.insert(*h, n(&hero::details(&mut tx, bot.account, *h as i32).await.unwrap(), "CostumeIndex")); }
            m
        };
        let Some((hero, id)) = super::super::bots::new_costume(&mut tx, &s, bot, &mut rng).await.unwrap() else { continue };
        let details = hero::details(&mut tx, bot.account, hero as i32).await.unwrap();
        assert_eq!(n(&details, "CostumeIndex"), id);
        assert_ne!(before[&hero], id, "a costume the Hero already wore is not new");
        let owned: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM costumes WHERE account_id=$1 AND costume_index=$2)").bind(bot.account).bind(id).fetch_one(&mut *tx).await.unwrap();
        assert!(owned);
    }
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn a_guild_session_gives_to_the_fund_or_hits_the_raid() {
    let (s, _, list) = world("life-guild").await;
    let gear = bot_gear::Gear::load(&s);
    let e = env(&s, &gear, None);
    let bot = bot_with(&list, Trait::GuildLover, Tier::Elite);
    let g = guild_of(&mut s.db.acquire().await.unwrap(), bot.account).await.unwrap();
    assert!(g > 0);
    let mut rng = Rng::new(bot.account, 7, 7);
    let mut seen = HashSet::new();
    for _ in 0..6 {
        let funds = scalar(&s, &format!("SELECT contribution FROM guild_members WHERE account_id={}", bot.account)).await;
        let mut tx = crate::database::begin(&s.db).await.unwrap();
        let done = guild_action(&mut tx, &e, bot, &mut rng).await.unwrap();
        tx.commit().await.unwrap();
        let after = scalar(&s, &format!("SELECT contribution FROM guild_members WHERE account_id={}", bot.account)).await;
        match done.and_then(|d| d.speech) {
            Some(sp) => { assert!(matches!(sp.situation, "guild_boss" | "guild_donate")); seen.insert(sp.situation); }
            None => assert_eq!(after, funds, "nothing told, nothing given"),
        }
    }
    assert!(!seen.is_empty(), "the guild action did something");
}

#[tokio::test]
async fn a_friendly_bot_mails_the_player_without_a_gift_and_only_once_a_week() {
    let (s, player, list) = world("life-mail").await;
    let gear = bot_gear::Gear::load(&s);
    let bot = any_with(&list, Trait::Friendly);
    let g = guild_of(&mut s.db.acquire().await.unwrap(), bot.account).await.unwrap();
    crate::db::query("DELETE FROM guild_members WHERE account_id=$1").bind(player).execute(&s.db).await.unwrap();
    crate::db::query("INSERT INTO guild_members(account_id,guild_id,role) VALUES($1,$2,0)").bind(player).bind(g).execute(&s.db).await.unwrap();
    let before = scalar(&s, &format!("SELECT count(*) FROM mails WHERE account_id={player}")).await;
    let mut e = env(&s, &gear, Some((player, "Sư Huynh".into(), g)));
    let mut rng = Rng::new(bot.account, 8, 8);
    let mut tx = crate::database::begin(&s.db).await.unwrap();
    // A bot of another guild does not mail.
    let other = list.iter().find(|b| b.guild_slot != bot.guild_slot).unwrap();
    assert!(mail(&mut tx, &e, other, now(), &mut rng).await.unwrap().is_none());
    assert!(mail(&mut tx, &e, bot, now(), &mut rng).await.unwrap().is_some());
    e.mail_ok = false;
    assert!(mail(&mut tx, &e, bot, now(), &mut rng).await.unwrap().is_none(), "once a week");
    tx.commit().await.unwrap();
    assert_eq!(scalar(&s, &format!("SELECT count(*) FROM mails WHERE account_id={player}")).await, before + 1);
    let m: (String, String, String, i64, i64, String) = crate::db::query_as("SELECT sender,title,COALESCE(content,''),reward_gold,reward_gem,COALESCE(reward_items,'[]') FROM mails WHERE account_id=$1 ORDER BY mail_id DESC LIMIT 1").bind(player).fetch_one(&s.db).await.unwrap();
    let nick: String = crate::db::query_scalar("SELECT nick FROM accounts WHERE account_id=$1").bind(bot.account).fetch_one(&s.db).await.unwrap();
    assert_eq!(m.0, nick);
    assert!(!m.1.contains('{') && !m.2.contains('{') && m.2.contains("Sư Huynh"));
    assert_eq!((m.3, m.4, m.5.as_str()), (0, 0, "[]"), "no gift");
}

#[tokio::test]
async fn offline_for_three_days_writes_a_few_true_lines_in_the_right_guilds_and_hours() {
    let (s, player, list) = world("life-catch-up").await;
    let before = player_rows(&s, player).await;
    let now_hour = hour_index(now());
    {
        let mut db = s.db.acquire().await.unwrap();
        crate::api::extensions::put(&mut db, 0, "bot_sim", 0, &json!({"LastHour": now_hour - 72, "MailDay": super::super::bots::today()})).await.unwrap();
    }
    let started = std::time::Instant::now();
    let said = run(&s, &list).await.unwrap();
    eprintln!("3 days of bot life took {:?}, {said} lines", started.elapsed());
    assert!(said > 0 && said <= MAX_LINES, "{said} lines");
    let rows: Vec<(i64, i64, String, String, String, i64)> = crate::db::query_as("SELECT message_id,sender_id,group_type,protocol,content,guild_id FROM chat_messages ORDER BY message_id").fetch_all(&s.db).await.unwrap();
    assert_eq!(rows.len(), said);
    let life = life();
    let mut last_at = 0;
    for (_, sender, group, protocol, content, guild_id) in &rows {
        assert_eq!((group.as_str(), protocol.as_str()), ("Guild", "GuildChat"));
        let bot = list.iter().find(|b| b.account == *sender).expect("sent by a bot");
        assert_eq!(*guild_id, guild_of(&mut s.db.acquire().await.unwrap(), *sender).await.unwrap(), "the bot's own guild");
        let v: Value = parse(content).unwrap();
        let text = v["Chat"].as_str().unwrap();
        assert!(!text.is_empty() && !text.contains('{') && text.chars().count() < 200);
        assert_eq!(v["SenderName"], json!(crate::db::query_scalar::<String>("SELECT nick FROM accounts WHERE account_id=$1").bind(sender).fetch_one(&s.db).await.unwrap()));
        let at = chrono::NaiveDateTime::parse_from_str(v["SendTime"].as_str().unwrap(), "%Y-%m-%d %H:%M:%S").unwrap().and_utc().timestamp();
        assert!(at >= last_at && at <= now() && at >= hour_start(now_hour - 72), "lines are in time order, inside the simulated span");
        last_at = at;
        assert!(plays(&life.profiles[&bot.slot], hour_index(at)), "slot {} spoke at VN hour {}", bot.slot, hour_of_day(hour_index(at)));
    }
    // The clock moved on: running again straight away adds nothing.
    assert_eq!(n(&{ let mut db = s.db.acquire().await.unwrap(); crate::api::extensions::get(&mut db, 0, "bot_sim", 0).await.unwrap() }, "LastHour"), now_hour);
    assert_eq!(run(&s, &list).await.unwrap(), 0);
    assert_eq!(scalar(&s, "SELECT count(*) FROM chat_messages").await as usize, said);
    assert_eq!(player_rows(&s, player).await, before, "the player's data did not change");
    // A bot's lines are not the same twice in a row.
    let mut per_bot: HashMap<i64, Vec<String>> = HashMap::new();
    for (_, sender, _, _, content, _) in &rows { per_bot.entry(*sender).or_default().push(parse::<Value>(content).unwrap()["Chat"].as_str().unwrap().to_owned()); }
    for lines in per_bot.values() { assert!(lines.windows(2).all(|w| w[0] != w[1])); }
}

#[tokio::test]
async fn a_week_offline_is_the_longest_catch_up_and_the_first_start_looks_a_day_back() {
    let (s, _, list) = world("life-week").await;
    let now_hour = hour_index(now());
    {
        let mut db = s.db.acquire().await.unwrap();
        crate::api::extensions::put(&mut db, 0, "bot_sim", 0, &json!({"LastHour": now_hour - 30 * 24, "MailDay": super::super::bots::today()})).await.unwrap();
    }
    let started = std::time::Instant::now();
    let said = run(&s, &list).await.unwrap();
    eprintln!("a week of bot life took {:?}, {said} lines", started.elapsed());
    assert!(said <= MAX_LINES);
    let oldest: Option<String> = crate::db::query_scalar("SELECT json_extract(content,'$.SendTime') FROM chat_messages ORDER BY message_id LIMIT 1").fetch_optional(&s.db).await.unwrap();
    let at = chrono::NaiveDateTime::parse_from_str(&oldest.unwrap(), "%Y-%m-%d %H:%M:%S").unwrap().and_utc().timestamp();
    assert!(at >= hour_start(now_hour - MAX_CATCH_UP_HOURS), "nothing older than seven days");
    // No state at all: a day back.
    let (s2, _, list2) = world("life-first").await;
    run(&s2, &list2).await.unwrap();
    let oldest: Option<String> = crate::db::query_scalar("SELECT json_extract(content,'$.SendTime') FROM chat_messages ORDER BY message_id LIMIT 1").fetch_optional(&s2.db).await.unwrap();
    if let Some(t) = oldest {
        let at = chrono::NaiveDateTime::parse_from_str(&t, "%Y-%m-%d %H:%M:%S").unwrap().and_utc().timestamp();
        assert!(at >= hour_start(hour_index(now()) - FIRST_RUN_HOURS));
    }
}

#[tokio::test]
async fn guild_chat_keeps_fifty_lines_and_never_deletes_a_members_line() {
    let (s, player, list) = world("life-trim").await;
    let bot = &list[0];
    let g = guild_of(&mut s.db.acquire().await.unwrap(), bot.account).await.unwrap();
    // The player's own, oldest line.
    crate::db::query("INSERT INTO chat_messages(sender_id,group_type,channel,guild_id,receiver_id,protocol,content) VALUES($1,'Guild',1,$2,0,'GuildChat','{\"Chat\":\"mine\"}')").bind(player).bind(g).execute(&s.db).await.unwrap();
    let lines: Vec<Line> = (0..70).map(|i| Line { guild: g, sender: bot.account, text: format!("dòng {i}"), at: now() - 1000 + i }).collect();
    let mut tx = crate::database::begin(&s.db).await.unwrap();
    let packets = write_chat(&mut tx, &lines).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(packets.len(), 70);
    assert!(packets.iter().all(|(guild, p)| *guild == g && p["Type"] == "GuildChat" && p["GroupType"] == "Guild"));
    assert_eq!(scalar(&s, &format!("SELECT count(*) FROM chat_messages WHERE guild_id={g} AND sender_id>=900001")).await, KEEP_CHAT, "the newest 50 of the bots");
    assert_eq!(scalar(&s, &format!("SELECT count(*) FROM chat_messages WHERE sender_id={player}")).await, 1, "the member's line stays");
    let first: String = crate::db::query_scalar::<String>("SELECT json_extract(content,'$.Chat') FROM chat_messages WHERE sender_id>=900001 ORDER BY message_id LIMIT 1").fetch_one(&s.db).await.unwrap();
    assert_eq!(first, "dòng 20");
}

#[tokio::test]
async fn sessions_vary_and_never_repeat_an_action_back_to_back() {
    let (s, player, list) = world("life-session").await;
    let gear = bot_gear::Gear::load(&s);
    let before = player_rows(&s, player).await;
    let e = env(&s, &gear, Some((player, "Sư Huynh".into(), 0)));
    let bot = bot_with(&list, Trait::MapFarmer, Tier::Medium);
    let profile = &life().profiles[&bot.slot];
    let mut actions = vec![];
    for i in 0..30 {
        let mut rng = Rng::new(bot.account, 100 + i, 0x11FE);
        let mut tx = crate::database::begin(&s.db).await.unwrap();
        let played = session(&mut tx, &e, bot, profile, now(), &mut rng).await.unwrap();
        tx.commit().await.unwrap();
        actions.extend(played.into_iter().map(|p| p.action));
    }
    for w in actions.windows(2) { if w[0] != Action::Rest { assert_ne!(w[0], w[1], "{actions:?}"); } }
    let kinds: HashSet<Action> = actions.iter().copied().collect();
    assert!(kinds.len() >= 4, "a map farmer does other things too: {kinds:?}");
    assert!(actions.iter().filter(|a| **a == Action::Map).count() > actions.len() / 4, "but mostly maps: {actions:?}");
    assert_eq!(player_rows(&s, player).await, before);
    // The memory holds what it said, at most REMEMBER_LINES.
    let mem = { let mut db = s.db.acquire().await.unwrap(); memory(&mut db, bot.account).await.unwrap() };
    assert!(strings(&mem["Lines"]).len() <= REMEMBER_LINES);
    assert!(mem["Last"].is_string());
}

#[tokio::test]
async fn bots_of_one_trait_do_not_all_do_the_same_thing_at_the_same_hour() {
    let (s, player, list) = world("life-spread").await;
    let gear = bot_gear::Gear::load(&s);
    let e = env(&s, &gear, Some((player, "Sư Huynh".into(), 0)));
    let hour = hour_index(now()) - 5;
    let same: Vec<&Bot> = list.iter().filter(|b| life().profiles[&b.slot].trait_ == Trait::TowerClimber).collect();
    assert!(same.len() >= 5);
    let mut seen = HashSet::new();
    for bot in same {
        let mut rng = Rng::new(bot.account, hour, 0x11FE);
        let mut tx = crate::database::begin(&s.db).await.unwrap();
        let played = session(&mut tx, &e, bot, &life().profiles[&bot.slot], now(), &mut rng).await.unwrap();
        tx.commit().await.unwrap();
        seen.extend(played.into_iter().map(|p| p.action));
    }
    assert!(seen.len() >= 2, "{seen:?}");
}
