//! SPRK offline bots (F4.2, F6). 99 accounts (ids 900001-900099, planned by
//! migrations 0003 and 0004, created here) stand in for other players when the
//! server runs offline, so the player and the bots make a top 100: Arena/Honor
//! opponents, World Boss / Challenge Raid rankers, four living guilds
//! (`bot_guilds`) and community-event contributors (`bot_events`).
//!
//! Everything goes through the server's own code: Heroes are recruited with
//! `recruit_at`, costumes pass `check_costume`, Arena teams are registered with `register_match`,
//! Guild Arena decks with `set_guild_arena_deck`, boss scores through the
//! ranking ledgers. Only bot rows are written; player accounts are read to
//! scale the bots and are never changed.
//!
//! `daily` runs once when the server starts and again whenever the UTC day
//! changes. A bot catches up at most `MAX_CATCH_UP_DAYS` of PvP at once.
use super::*;
use super::{bot_events, bot_gear, bot_guilds, bot_life, bot_mind};

const MAX_CATCH_UP_DAYS: i64 = 7;
const PVP_ROUNDS_PER_DAY: usize = 3;
const MAX_LEVEL: i64 = 100;
/// Raise to register every bot's teams again on the next start, without
/// waiting for the next day.
pub(super) const ROSTER_VERSION: i64 = 1;
/// Heroes and costumes verified against table data and the Android bundles
/// (server/scripts/bots/build_bot_catalog.py).
const CATALOG: &str = include_str!("../../../tables/BotCatalog.json");
const NICK_HEAD: [&str; 20] = ["Kael", "Mira", "Dorn", "Lysa", "Vex", "Tora", "Ryn", "Sela", "Brak", "Isol", "Zeph", "Nara", "Galen", "Ivy", "Orik", "Faye", "Juno", "Taro", "Elow", "Quin"];
const NICK_TAIL: [&str; 16] = ["blade", "frost", "wind", "fang", "storm", "light", "shade", "heart", "flare", "dawn", "veil", "thorn", "crest", "song", "rune", "spark"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tier { Weak, Medium, Strong, Elite }
impl Tier {
    pub(super) fn parse(v: &str) -> Tier {
        match v { "medium" => Tier::Medium, "strong" => Tier::Strong, "elite" => Tier::Elite, _ => Tier::Weak }
    }
    fn pool(self) -> usize { match self { Tier::Weak => 12, Tier::Medium => 13, Tier::Strong => 14, Tier::Elite => 16 } }
    /// Highest Hero level: relative to the player's best Hero.
    pub(super) fn level_cap(self, player: i64) -> i64 {
        match self {
            Tier::Weak => player - 8,
            Tier::Medium => player,
            Tier::Strong => player + 4,
            // Early game the elite is not out of reach: 1.5x the player, up to 70.
            Tier::Elite => (player + 15).max((player * 3 / 2).min(70)),
        }.clamp(1, MAX_LEVEL)
    }
    /// Levels gained per day until the cap (a new bot starts 6 below it).
    fn growth(self) -> i64 { if self == Tier::Elite { 2 } else { 1 } }
    fn star(self, age: i64) -> i64 {
        match self {
            Tier::Weak => if age >= 14 { 4 } else { 3 },
            Tier::Medium => if age >= 10 { 5 } else { 4 },
            Tier::Strong | Tier::Elite => 5,
        }
    }
    fn transcend(self, age: i64) -> i64 {
        match self {
            Tier::Weak | Tier::Medium => 0,
            Tier::Strong => (age / 7).min(2),
            Tier::Elite => (1 + age / 4).min(5),
        }
    }
    fn team_level(self, player: i64) -> i64 {
        // Guilds need team level 25; Arena needs 10.
        (player + match self { Tier::Weak => -5, Tier::Medium => 0, Tier::Strong => 3, Tier::Elite => 10 }).clamp(25, 99)
    }
    /// Chance a Hero wears a costume, and that it is a rare one.
    fn costume(self) -> (f64, f64) {
        match self { Tier::Weak => (0.4, 0.1), Tier::Medium => (0.6, 0.25), Tier::Strong => (0.85, 0.7), Tier::Elite => (1.0, 0.95) }
    }
    /// Boss score relative to the player's best.
    pub(super) fn boss(self) -> f64 { match self { Tier::Weak => 0.45, Tier::Medium => 0.8, Tier::Strong => 1.1, Tier::Elite => 1.8 } }
}

/// splitmix64: deterministic per bot and day, so a day's teams are stable.
pub(super) struct Rng(u64);
impl Rng {
    pub(super) fn new(a: i64, day: i64, salt: u64) -> Self {
        Rng((a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (day as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ salt)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(super) fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
    pub(super) fn unit(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 }
    pub(super) fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() { let j = self.below(i + 1); v.swap(i, j); }
    }
}

struct Catalog { heroes: Vec<i64>, costumes: HashMap<i64, Vec<(i64, bool)>> }
fn catalog() -> Result<Catalog> {
    let v: Value = parse(CATALOG)?;
    let heroes = v["Heroes"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let mut costumes = HashMap::new();
    for (hero, list) in v["Costumes"].as_object().into_iter().flatten() {
        let Ok(hero) = hero.parse::<i64>() else { continue };
        costumes.insert(hero, list.as_array().into_iter().flatten()
            .filter_map(|c| Some((c["Index"].as_i64()?, c["Rare"] == true))).collect());
    }
    Ok(Catalog { heroes, costumes })
}
use std::collections::HashMap;

pub(super) struct Bot { pub(super) account: i64, pub(super) slot: i64, pub(super) tier: Tier, pub(super) guild_slot: i64, pub(super) pool: Vec<i64>, pub(super) born: i64, last: i64 }
pub(super) async fn bots(db: &mut DbConn) -> Result<Vec<Bot>> {
    let rows: Vec<(i64, i64, String, i64, String, i64, i64)> = crate::db::query_as("SELECT account_id,slot,tier,guild_slot,pool,born_day,last_day FROM bot_accounts ORDER BY slot")
        .fetch_all(&mut *db).await?;
    rows.into_iter().map(|(account, slot, tier, guild_slot, pool, born, last)| Ok(Bot {
        account, slot, tier: Tier::parse(&tier), guild_slot, pool: parse(&pool)?, born, last,
    })).collect()
}

/// The player the bots measure themselves against: the non-bot account with
/// the highest team level. (level of best Hero, team level, account)
pub(super) async fn player(db: &mut DbConn) -> Result<(i64, i64, i64)> {
    let row: Option<(i64, i64)> = crate::db::query_as("SELECT account_id,team_level FROM user_info WHERE account_id NOT IN (SELECT account_id FROM bot_accounts) ORDER BY team_level DESC,account_id LIMIT 1")
        .fetch_optional(&mut *db).await?;
    let Some((account, team)) = row else { return Ok((1, 1, 0)); };
    let best: Option<i64> = crate::db::query_scalar("SELECT MAX(level) FROM heroes WHERE account_id=$1")
        .bind(account).fetch_one(&mut *db).await?;
    Ok((best.unwrap_or(1).max(1), team.max(1), account))
}

pub(super) fn today() -> i64 { now() / 86400 }

/// Seed new bots, then run the day's update once per UTC day. Errors are
/// logged by the caller; a failed bot is retried on the next run.
pub(crate) async fn daily(s: &AppState) -> Result<usize> {
    let catalog = catalog()?;
    let day = today();
    {
        // Accounts for the planned bots (the migrations). Bots never log in.
        let mut tx = crate::database::begin(&s.db).await?;
        let plan: Vec<(i64, i64)> = crate::db::query_as("SELECT account_id,slot FROM bot_accounts WHERE account_id NOT IN (SELECT account_id FROM accounts) ORDER BY slot")
            .fetch_all(&mut *tx).await?;
        for (account, slot) in plan {
            crate::db::query("INSERT INTO accounts(account_id,login_id,login_method,nick) VALUES($1,$2,99,$3)")
                .bind(account).bind(format!("sprk-bot-{account}")).bind(nick(slot)).execute(&mut *tx).await?;
            crate::db::query("INSERT OR IGNORE INTO user_info(account_id,gold,gem,stamina,team_level) VALUES($1,0,0,200,25)")
                .bind(account).execute(&mut *tx).await?;
        }
        tx.commit().await?;
    }
    let list = { let mut db = s.db.acquire().await?; bots(&mut db).await? };
    if list.is_empty() { return Ok(0); }
    let (level, team, account) = { let mut db = s.db.acquire().await?; player(&mut db).await? };
    for bot in list.iter().filter(|b| b.pool.is_empty()) {
        let mut tx = crate::database::begin(&s.db).await?;
        seed(&mut tx, s, &catalog, bot, level, day).await?;
        tx.commit().await?;
    }
    let list = { let mut db = s.db.acquire().await?; bots(&mut db).await? };
    let moved = {
        let mut tx = crate::database::begin(&s.db).await?;
        let moved = bot_guilds::settle(&mut tx, s, &list).await?;
        tx.commit().await?;
        moved
    };
    // Every pool holds a Knight and a Priest; one seeded without them takes
    // one in the place of another Hero.
    for bot in list.iter().filter(|b| !b.pool.is_empty()) {
        let mut tx = crate::database::begin(&s.db).await?;
        complete_roles(&mut tx, s, &catalog, bot).await?;
        tx.commit().await?;
    }
    let list = { let mut db = s.db.acquire().await?; bots(&mut db).await? };
    for bot in list.iter().filter(|b| b.last < day || moved.contains(&b.account)) {
        let mut tx = crate::database::begin(&s.db).await?;
        grow(&mut tx, s, &catalog, bot, level, team, day).await?;
        tx.commit().await?;
    }
    // Gear after growth: once a day, and again when GEAR_VERSION changes
    // (an upgraded phone database gets its bots dressed on the first start).
    // A registered team keeps the gear it was registered with, so a bot whose
    // gear changed registers again below.
    let gear = bot_gear::Gear::load(s);
    for bot in list.iter().filter(|b| !b.pool.is_empty()) {
        let mut tx = crate::database::begin(&s.db).await?;
        let mark = get(&mut tx, bot.account, "bot_gear", 0).await?;
        if n(&mark, "Day") >= day && n(&mark, "Version") >= bot_gear::GEAR_VERSION { continue; }
        let worn = bot_gear::equip(&mut tx, s, &gear, bot, day).await?;
        super::bot_life::gear_news(&mut tx, bot, &worn, day).await?;
        put(&mut tx, bot.account, "bot_gear", 0, &json!({"Day": day, "Version": bot_gear::GEAR_VERSION})).await?;
        if !worn.is_empty() { put(&mut tx, bot.account, "bot_roster", 0, &json!({"Version": 0})).await?; }
        tx.commit().await?;
    }
    // Teams of an older roster or gear are registered again (once), with today's.
    let mut stale = vec![];
    {
        let mut db = s.db.acquire().await?;
        for bot in &list {
            if n(&get(&mut db, bot.account, "bot_roster", 0).await?, "Version") < ROSTER_VERSION { stale.push(bot.account); }
        }
    }
    // Today's bots; one that only changed guild, roster or gear registers its decks again.
    let due: Vec<&Bot> = list.iter().filter(|b| b.last < day || moved.contains(&b.account) || stale.contains(&b.account)).collect();
    for bot in &due {
        let mut tx = crate::database::begin(&s.db).await?;
        crate::postgres::lock_arena_queue(&mut tx).await?;
        rotate(&mut tx, s, bot, day).await?;
        if stale.contains(&bot.account) { put(&mut tx, bot.account, "bot_roster", 0, &json!({"Version": ROSTER_VERSION})).await?; }
        tx.commit().await?;
    }
    let due: Vec<&Bot> = due.into_iter().filter(|b| b.last < day).collect();
    if due.is_empty() { return Ok(0); }
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_arena_queue(&mut tx).await?;
    catch_up_scores(&mut tx, s, &list, day).await?;
    let days = due.iter().map(|b| if b.last == 0 { 1 } else { (day - b.last).clamp(1, MAX_CATCH_UP_DAYS) }).max().unwrap_or(1);
    pvp(&mut tx, s, &gear, &due, day, days).await?;
    bosses(&mut tx, s, &gear, &due, account, day).await?;
    crate::db::query("UPDATE bot_accounts SET last_day=$1 WHERE last_day<$2").bind(day).bind(day).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(due.len())
}

/// What the bots do between daily updates: guild events and duties, and
/// community events. Both do nothing once the day's work is done.
async fn tick(s: &AppState) -> Result<()> {
    let list = { let mut db = s.db.acquire().await?; bots(&mut db).await? };
    let played = bot_guilds::run(s, &list, today()).await?;
    let points = bot_events::run(s, &list, today()).await?;
    let said = bot_life::run(s, &list).await?;
    if played > 0 || points > 0 || said > 0 { tracing::info!(played, points, said, "SPRK bots: guild duties, event contributions and chat"); }
    Ok(())
}

/// Run `daily` at start and whenever the UTC day changes, then `tick` (an
/// hourly check).
pub(crate) fn spawn(s: AppState) {
    // A bot that lost to the player answers with a new team within a minute.
    let quick = s.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            if let Err(e) = bot_mind::refresh(&quick).await { tracing::warn!(error = %e, "SPRK bots: new team after a defeat failed"); }
        }
    });
    tokio::spawn(async move {
        let mut done = -1;
        loop {
            if today() != done {
                match daily(&s).await {
                    Ok(n) => { tracing::info!(updated = n, "SPRK bots: daily update"); done = today(); }
                    Err(e) => tracing::warn!(error = %e, "SPRK bots: daily update failed"),
                }
            }
            if let Err(e) = tick(&s).await { tracing::warn!(error = %e, "SPRK bots: hourly tick failed"); }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });
}

fn nick(slot: i64) -> String {
    // (7·slot mod 20, 11·slot mod 16) is unique for 80 consecutive slots and
    // always has head ≡ tail (mod 4); each further 80 shift the tail by one.
    let head = NICK_HEAD[(slot * 7).rem_euclid(20) as usize];
    let tail = NICK_TAIL[(slot * 11 + (slot - 1) / 80).rem_euclid(16) as usize];
    format!("{head}{tail}")
}

async fn seed(db: &mut DbConn, s: &AppState, catalog: &Catalog, bot: &Bot, player_level: i64, day: i64) -> Result<()> {
    let mut rng = Rng::new(bot.account, 0, 0x5EED);
    let mut heroes = catalog.heroes.clone();
    rng.shuffle(&mut heroes);
    let pool = with_roles(s, catalog, bot, heroes.into_iter().take(bot.tier.pool()).collect());
    let cap = bot.tier.level_cap(player_level);
    let (star, transcend) = (bot.tier.star(0), bot.tier.transcend(0));
    for &hero in &pool {
        let start = n(s.tables.hero_shop.heroes.get(&(hero as i32)).ok_or_else(|| rule("HeroDataNotFound"))?, "StartHeroStar");
        let star = star.max(start);
        let level = (cap - 6 - rng.below(3) as i64).max(1);
        hero::recruit_at(db, s, bot.account, hero as i32, star, level, if star == 5 { transcend } else { 0 }).await?;
        dress(db, s, catalog, bot, hero, &mut rng).await?;
    }
    crate::db::query("UPDATE accounts SET nick=$1 WHERE account_id=$2").bind(nick(bot.slot)).bind(bot.account).execute(&mut *db).await?;
    crate::db::query("UPDATE bot_accounts SET pool=$1,born_day=$2,last_day=0 WHERE account_id=$3")
        .bind(json!(pool).to_string()).bind(day).bind(bot.account).execute(&mut *db).await?;
    Ok(())
}

/// `pool` with at least one Knight and one Priest of the catalog: a missing
/// class takes the place of one other Hero, the same choice for this bot every
/// time. The size stays. The newcomer starts at no more stars than the bot's
/// tier gives, so the tier's strength stays.
fn with_roles(s: &AppState, catalog: &Catalog, bot: &Bot, mut pool: Vec<i64>) -> Vec<i64> {
    let class = |h: i64| bot_mind::metas().get(&h).map(|m| m.class);
    let start = |h: i64| s.tables.hero_shop.heroes.get(&(h as i32)).map_or(i64::MAX, |v| n(v, "StartHeroStar"));
    let mut rng = Rng::new(bot.account, 0, 0xC1A5);
    for want in [bot_mind::Class::Knight, bot_mind::Class::Priest] {
        if pool.iter().any(|h| class(*h) == Some(want)) { continue; }
        let spare: Vec<usize> = (0..pool.len())
            .filter(|i| !matches!(class(pool[*i]), Some(bot_mind::Class::Knight | bot_mind::Class::Priest))).collect();
        let mut incoming: Vec<i64> = catalog.heroes.iter().copied().filter(|h| class(*h) == Some(want)).collect();
        if incoming.iter().any(|h| start(*h) <= bot.tier.star(0)) { incoming.retain(|h| start(*h) <= bot.tier.star(0)); }
        if spare.is_empty() || incoming.is_empty() { continue; }
        pool[spare[rng.below(spare.len())]] = incoming[rng.below(incoming.len())];
    }
    pool
}

/// Apply `with_roles` to a seeded bot. A new Hero takes the level, star and
/// transcendence of the one it replaces; that Hero stays owned, with its gear,
/// outside the pool.
async fn complete_roles(db: &mut DbConn, s: &AppState, catalog: &Catalog, bot: &Bot) -> Result<()> {
    let pool = with_roles(s, catalog, bot, bot.pool.clone());
    if pool == bot.pool { return Ok(()); }
    for (&old, &new) in bot.pool.iter().zip(&pool).filter(|(old, new)| old != new) {
        let (level, star, transcend): (i64, i64, i64) = crate::db::query_as("SELECT level,star,transcend FROM heroes WHERE account_id=$1 AND hero_index=$2")
            .bind(bot.account).bind(old).fetch_one(&mut *db).await?;
        let owned: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND hero_index=$2)")
            .bind(bot.account).bind(new).fetch_one(&mut *db).await?;
        if owned { continue; }
        let start = n(s.tables.hero_shop.heroes.get(&(new as i32)).ok_or_else(|| rule("HeroDataNotFound"))?, "StartHeroStar");
        let star = star.max(start);
        hero::recruit_at(db, s, bot.account, new as i32, star, level, if star == 5 { transcend } else { 0 }).await?;
        dress(db, s, catalog, bot, new, &mut Rng::new(bot.account, new, 0xD3E55)).await?;
    }
    crate::db::query("UPDATE bot_accounts SET pool=$1 WHERE account_id=$2").bind(json!(pool).to_string()).bind(bot.account).execute(&mut *db).await?;
    Ok(())
}

/// Put a costume from the verified catalog on `hero`, through the same
/// ownership row and `check_costume` rule the costume shop uses.
async fn dress(db: &mut DbConn, s: &AppState, catalog: &Catalog, bot: &Bot, hero: i64, rng: &mut Rng) -> Result<()> {
    let (wear, rare) = bot.tier.costume();
    let Some(list) = catalog.costumes.get(&hero).filter(|l| !l.is_empty()) else { return Ok(()); };
    if rng.unit() >= wear { return Ok(()); }
    let rares: Vec<i64> = list.iter().filter(|c| c.1).map(|c| c.0).collect();
    let all: Vec<i64> = list.iter().map(|c| c.0).collect();
    let choice = if !rares.is_empty() && rng.unit() < rare { &rares } else { &all };
    let id = choice[rng.below(choice.len())];
    if !s.tables.hero_shop.costumes.contains_key(&(id as i32)) { return Ok(()); }
    crate::db::query("INSERT INTO costumes(account_id,costume_index) VALUES($1,$2) ON CONFLICT DO NOTHING")
        .bind(bot.account).bind(id).execute(&mut *db).await?;
    let h = hero::info(db, bot.account, hero as i32).await?;
    if hero::check_costume(db, s, bot.account, &h, id as i32).await.is_err() { return Ok(()); }
    let mut details = hero::details(db, bot.account, hero as i32).await?;
    details["CostumeIndex"] = json!(id);
    hero::save_details(db, bot.account, hero as i32, &details).await?;
    Ok(())
}

/// Daily growth: level toward the tier's cap (which follows the player),
/// star and transcendence by age, team level, and a fresh costume for a few
/// Heroes. Never lowers anything.
async fn grow(db: &mut DbConn, s: &AppState, catalog: &Catalog, bot: &Bot, player_level: i64, player_team: i64, day: i64) -> Result<()> {
    let age = (day - bot.born).max(0);
    let cap = bot.tier.level_cap(player_level);
    let trait_ = bot_mind::trait_for(bot);
    // Personality sets the pace; a bot that fell behind catches up, one far
    // ahead of the player slows down (see bot_mind::adjusted_pace).
    let best: Option<i64> = crate::db::query_scalar("SELECT MAX(level) FROM heroes WHERE account_id=$1").bind(bot.account).fetch_one(&mut *db).await?;
    let pace = bot_mind::adjusted_pace(bot.tier, trait_, best.unwrap_or(0), player_level);
    let transcend_cap = bot_mind::transcend_limit(player_level);
    let mut rng = Rng::new(bot.account, day, 0x6E0);
    for &hero in &bot.pool {
        let start = n(s.tables.hero_shop.heroes.get(&(hero as i32)).ok_or_else(|| rule("HeroDataNotFound"))?, "StartHeroStar");
        let star = bot.tier.star(age).max(start);
        let transcend = if star == 5 { bot.tier.transcend(age).min(transcend_cap.max(1)) } else { 0 };
        let level = bot_mind::target_level(cap, bot.tier.growth(), age, pace, hero);
        crate::db::query("UPDATE heroes SET level=MAX(level,$1),star=MAX(star,$2),transcend=CASE WHEN MAX(star,$3)=5 THEN MAX(transcend,$4) ELSE transcend END WHERE account_id=$5 AND hero_index=$6")
            .bind(level).bind(star).bind(star).bind(transcend).bind(bot.account).bind(hero).execute(&mut *db).await?;
        if rng.unit() < bot_mind::costume_rate(trait_) { dress(db, s, catalog, bot, hero, &mut rng).await?; }
    }
    let lead: Option<(i64, i64)> = crate::db::query_as("SELECT hero_index,star FROM heroes WHERE account_id=$1 ORDER BY level DESC,star DESC,hero_index LIMIT 1")
        .bind(bot.account).fetch_optional(&mut *db).await?;
    let avatar = lead.map(|(h, st)| h * 10 + st).unwrap_or(0);
    crate::db::query("UPDATE user_info SET team_level=MAX(team_level,$1),avatar_hero_index=$2 WHERE account_id=$3")
        .bind(bot.tier.team_level(player_team)).bind(avatar).bind(bot.account).execute(&mut *db).await?;
    Ok(())
}

/// A costume a Hero of the bot does not wear yet, from the verified catalog,
/// put on through the same ownership row and `check_costume` rule as `dress`.
/// Returns (Hero, costume).
pub(super) async fn new_costume(db: &mut DbConn, s: &AppState, bot: &Bot, rng: &mut Rng) -> Result<Option<(i64, i64)>> {
    static CATALOG_CACHE: std::sync::OnceLock<Catalog> = std::sync::OnceLock::new();
    let catalog = CATALOG_CACHE.get_or_init(|| catalog().unwrap_or(Catalog { heroes: vec![], costumes: HashMap::new() }));
    let mut heroes = bot.pool.clone();
    rng.shuffle(&mut heroes);
    for hero in heroes {
        let Some(list) = catalog.costumes.get(&hero) else { continue };
        let mut details = hero::details(db, bot.account, hero as i32).await?;
        let current = details["CostumeIndex"].as_i64().unwrap_or(0);
        let options: Vec<i64> = list.iter().map(|c| c.0).filter(|id| *id != current && s.tables.hero_shop.costumes.contains_key(&(*id as i32))).collect();
        if options.is_empty() { continue; }
        let id = options[rng.below(options.len())];
        crate::db::query("INSERT INTO costumes(account_id,costume_index) VALUES($1,$2) ON CONFLICT DO NOTHING").bind(bot.account).bind(id).execute(&mut *db).await?;
        let h = hero::info(db, bot.account, hero as i32).await?;
        if hero::check_costume(db, s, bot.account, &h, id as i32).await.is_err() { continue; }
        details["CostumeIndex"] = json!(id);
        hero::save_details(db, bot.account, hero as i32, &details).await?;
        return Ok(Some((hero, id)));
    }
    Ok(None)
}

/// The day's teams: Victory and Honor formations and Guild Arena decks are
/// drawn from the bot's pool, so they change every day.
pub(super) async fn rotate(db: &mut DbConn, s: &AppState, bot: &Bot, day: i64) -> Result<()> {
    // The bot's own memory of the player may add a counter to the standard
    // team; a new revision (after a defeat) draws the order again.
    let (rev, counter) = bot_mind::plan(db, bot, day).await?;
    let mut rng = Rng::new(bot.account, day, 0x7EA ^ rev.wrapping_mul(0x2545_F491));
    let mut order = bot.pool.clone();
    rng.shuffle(&mut order);
    // Standard teams (front line, healer, two damage dealers), one after the
    // other from what is left of the pool; the first two take the counter.
    let mut left = order.clone();
    let mut teams: Vec<Vec<i64>> = vec![];
    for i in 0..3 {
        if left.len() < 4 { break; }
        let team = bot_mind::team_avoiding(&left, if i < 2 { counter.as_ref() } else { None }, |h| bot_gear::avoids(bot.tier, h));
        left.retain(|h| !team.contains(h));
        teams.push(team);
    }
    let victory: Vec<i64> = teams.first().cloned().unwrap_or_default();
    // Honor is its own league: its team takes what Victory left first, and
    // Victory's Knight or Priest again when there is no other.
    let spare: Vec<i64> = order.iter().copied().filter(|h| !victory.contains(h)).chain(victory.iter().copied()).collect();
    let honor = bot_mind::team_avoiding(&spare, counter.as_ref(), |h| bot_gear::avoids(bot.tier, h));
    arena::bot_register(db, s, bot.account, 0, &victory, &victory).await?;
    if bot.pool.len() >= constant(s, "MatchingBanPickHeroCountMin", 12) as usize {
        arena::bot_register(db, s, bot.account, 1, &bot.pool, &honor).await?;
    }
    if guild::membership(db, bot.account).await.is_ok() {
        let mut fields = HashMap::new();
        fields.insert("SeasonIndex".to_owned(), "0".to_owned());
        for (i, team) in teams.iter().enumerate() {
            fields.insert(format!("HeroIndices{}", i + 1), json!(team).to_string());
        }
        // Decks are fixed once the guild is paired for the season.
        match warfare::execute(db, s, bot.account, &Request(fields), "guild_arena/set_guild_arena_deck").await {
            Ok(_) => {}
            Err(ServerError::InvalidRequest(code)) if code == "GuildArenaNotApplySetDeck" => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Team strength: level × (star + 2·transcendence), raised by worn gear.
fn power(rows: &[(i64, i64, i64, f64)]) -> f64 {
    rows.iter().map(|(level, star, transcend, gear)| (*level as f64) * (*star + 2 * *transcend) as f64 * (1.0 + gear / 60.0)).sum::<f64>().max(1.0)
}

pub(super) async fn team_power(db: &mut DbConn, gear: &bot_gear::Gear, a: i64, kind: i64) -> Result<f64> {
    let deck = arena::defense_heroes_kind(db, a, kind).await?;
    heroes_power(db, gear, a, &deck).await
}

pub(super) async fn heroes_power(db: &mut DbConn, gear: &bot_gear::Gear, a: i64, deck: &[i64]) -> Result<f64> {
    let rows: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT hero_index,level,star,transcend FROM heroes WHERE account_id=$1 AND hero_index IN (SELECT value FROM json_each($2))")
        .bind(a).bind(json!(deck).to_string()).fetch_all(&mut *db).await?;
    let mut out = vec![];
    for (hero, level, star, transcend) in rows {
        out.push((level, star, transcend, bot_gear::hero_score(db, gear, a, hero).await?));
    }
    Ok(power(&out))
}

/// A bot that arrives mid-season gets the record of a member who played it
/// from the start: as many matches as the other bots have, won at its tier's
/// rate. New seasons start everyone, player and bots, at the same score.
async fn catch_up_scores(db: &mut DbConn, s: &AppState, list: &[Bot], day: i64) -> Result<()> {
    let season = arena::season(s).0;
    let (win, loss) = (settings(s, "ArenaWinScore", 20), settings(s, "ArenaLossScore", 10));
    let veterans: Vec<i64> = list.iter().filter(|b| b.last > 0).map(|b| b.account).collect();
    for kind in [0, 1] {
        let games: Option<f64> = crate::db::query_scalar("SELECT AVG(CAST(wins+losses AS REAL)) FROM arena_scores WHERE kind=$1 AND season=$2 AND account IN (SELECT value FROM json_each($3))")
            .bind(kind).bind(season).bind(json!(veterans).to_string()).fetch_one(&mut *db).await?;
        let games = games.unwrap_or(0.0).round() as i64;
        for bot in list.iter().filter(|b| b.last == 0 && games > 0) {
            let mut rng = Rng::new(bot.account, day, 0x5C0 + kind as u64);
            let rate = match bot.tier { Tier::Weak => 0.3, Tier::Medium => 0.48, Tier::Strong => 0.62, Tier::Elite => 0.8 };
            let wins = (0..games).filter(|_| rng.unit() < rate).count() as i64;
            crate::db::query("UPDATE arena_scores SET score=MAX(0,score+$1),wins=$2,losses=$3 WHERE account=$4 AND kind=$5 AND season=$6 AND wins+losses=0")
                .bind(wins * win - (games - wins) * loss).bind(wins).bind(games - wins).bind(bot.account).bind(kind).bind(season).execute(&mut *db).await?;
        }
    }
    Ok(())
}

/// Bots fight each other: PVP_ROUNDS_PER_DAY matches per bot and day for
/// Victory and Honor, won with probability p²/(p²+q²) by team power, scored
/// like a player's match. One update per bot and league.
async fn pvp(db: &mut DbConn, s: &AppState, gear: &bot_gear::Gear, list: &[&Bot], day: i64, days: i64) -> Result<()> {
    let season = arena::season(s).0;
    let (win, loss) = (settings(s, "ArenaWinScore", 20), settings(s, "ArenaLossScore", 10));
    for kind in [0, 1] {
        let mut players = vec![];
        for bot in list.iter().filter(|b| !b.pool.is_empty()) {
            let exists: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM arena_scores WHERE account=$1 AND kind=$2 AND season=$3)")
                .bind(bot.account).bind(kind).bind(season).fetch_one(&mut *db).await?;
            if exists { players.push((bot.account, team_power(db, gear, bot.account, kind).await?)); }
        }
        let mut tally: HashMap<i64, (i64, i64, i64)> = HashMap::new();
        for d in 0..days {
            let mut rng = Rng::new(kind, day * 16 + d, 0xB077);
            for _ in 0..PVP_ROUNDS_PER_DAY {
                rng.shuffle(&mut players);
                for pair in players.chunks(2) {
                    let [(a, pa), (b, pb)] = pair else { continue };
                    let p = pa * pa / (pa * pa + pb * pb);
                    let (winner, loser) = if rng.unit() < p { (*a, *b) } else { (*b, *a) };
                    let w = tally.entry(winner).or_default(); w.0 += win; w.1 += 1;
                    let l = tally.entry(loser).or_default(); l.0 -= loss; l.2 += 1;
                }
            }
        }
        for (account, (delta, wins, losses)) in tally {
            crate::db::query("UPDATE arena_scores SET score=MAX(0,score+$1),wins=wins+$2,losses=losses+$3 WHERE account=$4 AND kind=$5 AND season=$6")
                .bind(delta).bind(wins).bind(losses).bind(account).bind(kind).bind(season).execute(&mut *db).await?;
        }
    }
    Ok(())
}

/// World Boss and Challenge Raid: one result per bot and day, scaled to the
/// player's best this season (or to team power before the player has one).
async fn bosses(db: &mut DbConn, s: &AppState, gear: &bot_gear::Gear, list: &[&Bot], player: i64, day: i64) -> Result<()> {
    let boss = crate::api::battle::world_boss_target(db, s, player).await.ok();
    let raid = crate::api::battle::challenge::bot_target(db, s, player).await.ok().flatten();
    let pve = bot_gear::pve_factors(db, gear).await?;
    for bot in list.iter().filter(|b| !b.pool.is_empty()) {
        let mut rng = Rng::new(bot.account, day, 0xB055);
        let power = team_power(db, gear, bot.account, 0).await?;
        let jitter = 0.85 + rng.unit() * 0.3;
        if let Some((id, season, best)) = boss {
            // Team power already counts gear; the player's record does not.
            let base = if best > 0 { best as f64 * bot.tier.boss() * bot_gear::pve_factor(&pve, bot.account) } else { power * 2500.0 };
            let seconds = 60 + rng.below(120) as i64;
            crate::api::battle::bot_world_boss_score(db, id, season, bot.account, (base * jitter) as i64, seconds).await?;
        }
        if let Some((id, season, best)) = raid {
            let base = if best > 0 { best as f64 * bot.tier.boss() * bot_gear::pve_factor(&pve, bot.account) } else { power / 4.0 };
            let millis = 120_000 + rng.below(480_000) as i64;
            crate::api::battle::challenge::bot_record(db, id, season, bot.account, (base * jitter).max(1.0) as i64, millis).await?;
        }
    }
    Ok(())
}

/// An Arena opponent for a player: a bot with a registered formation in this
/// league and season, picked at random among the eight closest in score.
pub(super) async fn opponent(db: &mut DbConn, s: &AppState, a: i64, kind: i64) -> Result<Option<i64>> {
    let season = arena::season(s).0;
    let mine: Option<i64> = crate::db::query_scalar("SELECT score FROM arena_scores WHERE account=$1 AND kind=$2 AND season=$3")
        .bind(a).bind(kind).bind(season).fetch_optional(&mut *db).await?;
    let mine = mine.unwrap_or_else(|| constant(s, "InitialMatchScore", 1000));
    let near: Vec<i64> = crate::db::query_scalar("SELECT b.account_id FROM bot_accounts b JOIN arena_scores q ON q.account=b.account_id AND q.kind=$1 AND q.season=$2 WHERE b.account_id!=$3 AND EXISTS(SELECT 1 FROM arena_runs r WHERE r.account=b.account_id AND r.kind=$4 AND r.status='complete' AND r.season=$5 AND r.squad=1) ORDER BY ABS(q.score-$6),b.slot LIMIT 8")
        .bind(kind).bind(season).bind(a).bind(kind).bind(season).bind(mine).fetch_all(&mut *db).await?;
    if near.is_empty() { return Ok(None); }
    Ok(Some(near[rand::random::<u32>() as usize % near.len()]))
}

#[cfg(test)]
#[path = "bots_tests.rs"]
mod tests;
