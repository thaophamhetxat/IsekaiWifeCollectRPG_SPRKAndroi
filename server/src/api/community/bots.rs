//! SPRK offline bots (F4.2). Eighty accounts (ids 900001-900080, planned by
//! migration 0003, created here) stand in for other players when the server runs offline:
//! Arena/Honor opponents, eight guilds (A open to join, B-H Guild Arena
//! rivals), and World Boss / Challenge Raid rankers.
//!
//! Everything goes through the server's own code: Heroes are recruited with
//! `recruit_at`, costumes pass `check_costume`, guilds are created and joined
//! with the guild requests, Arena teams are registered with `register_match`,
//! Guild Arena decks with `set_guild_arena_deck`, boss scores through the
//! ranking ledgers. Only bot rows are written; player accounts are read to
//! scale the bots and are never changed.
//!
//! `daily` runs once when the server starts and again whenever the UTC day
//! changes. A bot catches up at most `MAX_CATCH_UP_DAYS` of PvP at once.
use super::*;
use super::bot_gear;

const MAX_CATCH_UP_DAYS: i64 = 7;
const PVP_ROUNDS_PER_DAY: usize = 3;
const MAX_LEVEL: i64 = 100;
/// Heroes and costumes verified against table data and the Android bundles
/// (server/scripts/bots/build_bot_catalog.py).
const CATALOG: &str = include_str!("../../../tables/BotCatalog.json");
const GUILD_NAMES: [&str; 8] = ["Aurora", "Ironveil", "Ashen Crown", "Silverwing", "Duskblade", "Stormhold", "Emberfall", "Frostmere"];
const NICK_HEAD: [&str; 20] = ["Kael", "Mira", "Dorn", "Lysa", "Vex", "Tora", "Ryn", "Sela", "Brak", "Isol", "Zeph", "Nara", "Galen", "Ivy", "Orik", "Faye", "Juno", "Taro", "Elow", "Quin"];
const NICK_TAIL: [&str; 16] = ["blade", "frost", "wind", "fang", "storm", "light", "shade", "heart", "flare", "dawn", "veil", "thorn", "crest", "song", "rune", "spark"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tier { Weak, Medium, Strong, Elite }
impl Tier {
    fn parse(v: &str) -> Tier {
        match v { "medium" => Tier::Medium, "strong" => Tier::Strong, "elite" => Tier::Elite, _ => Tier::Weak }
    }
    fn pool(self) -> usize { match self { Tier::Weak => 12, Tier::Medium => 13, Tier::Strong => 14, Tier::Elite => 16 } }
    /// Highest Hero level: relative to the player's best Hero.
    fn level_cap(self, player: i64) -> i64 {
        match self {
            Tier::Weak => player - 8,
            Tier::Medium => player,
            Tier::Strong => player + 4,
            Tier::Elite => (player + 15).max(70),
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
    fn boss(self) -> f64 { match self { Tier::Weak => 0.45, Tier::Medium => 0.8, Tier::Strong => 1.1, Tier::Elite => 1.8 } }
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
    fn unit(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 }
    fn shuffle<T>(&mut self, v: &mut [T]) {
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

pub(super) struct Bot { pub(super) account: i64, slot: i64, pub(super) tier: Tier, guild_slot: i64, pub(super) pool: Vec<i64>, pub(super) born: i64, last: i64 }
async fn bots(db: &mut DbConn) -> Result<Vec<Bot>> {
    let rows: Vec<(i64, i64, String, i64, String, i64, i64)> = crate::db::query_as("SELECT account_id,slot,tier,guild_slot,pool,born_day,last_day FROM bot_accounts ORDER BY slot")
        .fetch_all(&mut *db).await?;
    rows.into_iter().map(|(account, slot, tier, guild_slot, pool, born, last)| Ok(Bot {
        account, slot, tier: Tier::parse(&tier), guild_slot, pool: parse(&pool)?, born, last,
    })).collect()
}

/// The player the bots measure themselves against: the non-bot account with
/// the highest team level. (level of best Hero, team level, account)
async fn player(db: &mut DbConn) -> Result<(i64, i64, i64)> {
    let row: Option<(i64, i64)> = crate::db::query_as("SELECT account_id,team_level FROM user_info WHERE account_id NOT IN (SELECT account_id FROM bot_accounts) ORDER BY team_level DESC,account_id LIMIT 1")
        .fetch_optional(&mut *db).await?;
    let Some((account, team)) = row else { return Ok((1, 1, 0)); };
    let best: Option<i64> = crate::db::query_scalar("SELECT MAX(level) FROM heroes WHERE account_id=$1")
        .bind(account).fetch_one(&mut *db).await?;
    Ok((best.unwrap_or(1).max(1), team.max(1), account))
}

fn today() -> i64 { now() / 86400 }

/// Seed new bots, then run the day's update once per UTC day. Errors are
/// logged by the caller; a failed bot is retried on the next run.
pub(crate) async fn daily(s: &AppState) -> Result<usize> {
    let catalog = catalog()?;
    let day = today();
    {
        // Accounts for the planned bots (migration 0003). Bots never log in.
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
    {
        let mut tx = crate::database::begin(&s.db).await?;
        guilds(&mut tx, s, &list).await?;
        tx.commit().await?;
    }
    let due: Vec<&Bot> = list.iter().filter(|b| b.last < day).collect();
    for bot in &due {
        let mut tx = crate::database::begin(&s.db).await?;
        crate::postgres::lock_arena_queue(&mut tx).await?;
        grow(&mut tx, s, &catalog, bot, level, team, day).await?;
        rotate(&mut tx, s, bot, day).await?;
        tx.commit().await?;
    }
    // Gear after growth: once a day, and again when GEAR_VERSION changes
    // (an upgraded phone database gets its bots dressed on the first start).
    let gear = bot_gear::Gear::load(s);
    for bot in list.iter().filter(|b| !b.pool.is_empty()) {
        let mut tx = crate::database::begin(&s.db).await?;
        let mark = get(&mut tx, bot.account, "bot_gear", 0).await?;
        if n(&mark, "Day") >= day && n(&mark, "Version") >= bot_gear::GEAR_VERSION { continue; }
        bot_gear::equip(&mut tx, s, &gear, bot, day).await?;
        put(&mut tx, bot.account, "bot_gear", 0, &json!({"Day": day, "Version": bot_gear::GEAR_VERSION})).await?;
        tx.commit().await?;
    }
    if due.is_empty() { return Ok(0); }
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_arena_queue(&mut tx).await?;
    let days = due.iter().map(|b| if b.last == 0 { 1 } else { (day - b.last).clamp(1, MAX_CATCH_UP_DAYS) }).max().unwrap_or(1);
    pvp(&mut tx, s, &gear, &list, day, days).await?;
    bosses(&mut tx, s, &gear, &list, account, day).await?;
    crate::db::query("UPDATE bot_accounts SET last_day=$1 WHERE last_day<$2").bind(day).bind(day).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(due.len())
}

/// Run `daily` at start and whenever the UTC day changes (an hourly check).
pub(crate) fn spawn(s: AppState) {
    tokio::spawn(async move {
        let mut done = -1;
        loop {
            if today() != done {
                match daily(&s).await {
                    Ok(n) => { tracing::info!(updated = n, "SPRK bots: daily update"); done = today(); }
                    Err(e) => tracing::warn!(error = %e, "SPRK bots: daily update failed"),
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });
}

fn nick(slot: i64) -> String {
    // (7·slot mod 20, 11·slot mod 16) is unique for 80 consecutive slots.
    let head = NICK_HEAD[(slot * 7).rem_euclid(20) as usize];
    let tail = NICK_TAIL[(slot * 11).rem_euclid(16) as usize];
    format!("{head}{tail}")
}

async fn seed(db: &mut DbConn, s: &AppState, catalog: &Catalog, bot: &Bot, player_level: i64, day: i64) -> Result<()> {
    let mut rng = Rng::new(bot.account, 0, 0x5EED);
    let mut heroes = catalog.heroes.clone();
    rng.shuffle(&mut heroes);
    let pool: Vec<i64> = heroes.into_iter().take(bot.tier.pool()).collect();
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
    let mut rng = Rng::new(bot.account, day, 0x6E0);
    for &hero in &bot.pool {
        let start = n(s.tables.hero_shop.heroes.get(&(hero as i32)).ok_or_else(|| rule("HeroDataNotFound"))?, "StartHeroStar");
        let star = bot.tier.star(age).max(start);
        let transcend = if star == 5 { bot.tier.transcend(age) } else { 0 };
        let level = (cap - 6 + age * bot.tier.growth() - (hero % 3)).clamp(1, cap);
        crate::db::query("UPDATE heroes SET level=MAX(level,$1),star=MAX(star,$2),transcend=CASE WHEN MAX(star,$3)=5 THEN MAX(transcend,$4) ELSE transcend END WHERE account_id=$5 AND hero_index=$6")
            .bind(level).bind(star).bind(star).bind(transcend).bind(bot.account).bind(hero).execute(&mut *db).await?;
        if rng.unit() < 0.15 { dress(db, s, catalog, bot, hero, &mut rng).await?; }
    }
    let lead: Option<(i64, i64)> = crate::db::query_as("SELECT hero_index,star FROM heroes WHERE account_id=$1 ORDER BY level DESC,star DESC,hero_index LIMIT 1")
        .bind(bot.account).fetch_optional(&mut *db).await?;
    let avatar = lead.map(|(h, st)| h * 10 + st).unwrap_or(0);
    crate::db::query("UPDATE user_info SET team_level=MAX(team_level,$1),avatar_hero_index=$2 WHERE account_id=$3")
        .bind(bot.tier.team_level(player_team)).bind(avatar).bind(bot.account).execute(&mut *db).await?;
    Ok(())
}

/// The day's teams: Victory and Honor formations and Guild Arena decks are
/// drawn from the bot's pool, so they change every day.
async fn rotate(db: &mut DbConn, s: &AppState, bot: &Bot, day: i64) -> Result<()> {
    let mut rng = Rng::new(bot.account, day, 0x7EA);
    let mut order = bot.pool.clone();
    rng.shuffle(&mut order);
    let victory: Vec<i64> = order.iter().take(4).copied().collect();
    let honor: Vec<i64> = order.iter().skip(4).take(4).copied().collect();
    arena::bot_register(db, s, bot.account, 0, &victory, &victory).await?;
    if bot.pool.len() >= constant(s, "MatchingBanPickHeroCountMin", 12) as usize {
        arena::bot_register(db, s, bot.account, 1, &bot.pool, &honor).await?;
    }
    if guild::membership(db, bot.account).await.is_ok() {
        let mut fields = HashMap::new();
        fields.insert("SeasonIndex".to_owned(), "0".to_owned());
        for (i, team) in order.chunks(4).take(3).enumerate() {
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

async fn team_power(db: &mut DbConn, gear: &bot_gear::Gear, a: i64, kind: i64) -> Result<f64> {
    let deck = arena::defense_heroes_kind(db, a, kind).await?;
    let rows: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT hero_index,level,star,transcend FROM heroes WHERE account_id=$1 AND hero_index IN (SELECT value FROM json_each($2))")
        .bind(a).bind(json!(deck).to_string()).fetch_all(&mut *db).await?;
    let mut out = vec![];
    for (hero, level, star, transcend) in rows {
        out.push((level, star, transcend, bot_gear::hero_score(db, gear, a, hero).await?));
    }
    Ok(power(&out))
}

/// Bots fight each other: PVP_ROUNDS_PER_DAY matches per bot and day for
/// Victory and Honor, won with probability p²/(p²+q²) by team power, scored
/// like a player's match. One update per bot and league.
async fn pvp(db: &mut DbConn, s: &AppState, gear: &bot_gear::Gear, list: &[Bot], day: i64, days: i64) -> Result<()> {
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
async fn bosses(db: &mut DbConn, s: &AppState, gear: &bot_gear::Gear, list: &[Bot], player: i64, day: i64) -> Result<()> {
    let boss = crate::api::battle::world_boss_target(db, s, player).await.ok();
    let raid = crate::api::battle::challenge::bot_target(db, s, player).await.ok().flatten();
    for bot in list.iter().filter(|b| !b.pool.is_empty()) {
        let mut rng = Rng::new(bot.account, day, 0xB055);
        let power = team_power(db, gear, bot.account, 0).await?;
        let jitter = 0.85 + rng.unit() * 0.3;
        if let Some((id, season, best)) = boss {
            let base = if best > 0 { best as f64 * bot.tier.boss() } else { power * 2500.0 };
            let seconds = 60 + rng.below(120) as i64;
            crate::api::battle::bot_world_boss_score(db, id, season, bot.account, (base * jitter) as i64, seconds).await?;
        }
        if let Some((id, season, best)) = raid {
            let base = if best > 0 { best as f64 * bot.tier.boss() } else { power / 4.0 };
            let millis = 120_000 + rng.below(480_000) as i64;
            crate::api::battle::challenge::bot_record(db, id, season, bot.account, (base * jitter).max(1.0) as i64, millis).await?;
        }
    }
    Ok(())
}

/// Eight guilds, created once by their strongest bot. Guild A (slot 0) is
/// open (JoinWay 1); B-H take requests only and enter Guild Arena by
/// auto-apply. Their ids are kept in community_state (owner 0, 'bot_guild').
async fn guilds(db: &mut DbConn, s: &AppState, list: &[Bot]) -> Result<()> {
    for (slot, name) in GUILD_NAMES.iter().enumerate() {
        let slot = slot as i64;
        let stored = get(db, 0, "bot_guild", slot).await?;
        let known = n(&stored, "GuildId");
        if known > 0 && crate::db::query_scalar::<bool>("SELECT EXISTS(SELECT 1 FROM guilds WHERE guild_id=$1)").bind(known).fetch_one(&mut *db).await? {
            continue;
        }
        let mut members: Vec<&Bot> = list.iter().filter(|b| b.guild_slot == slot && !b.pool.is_empty()).collect();
        members.sort_by_key(|b| std::cmp::Reverse(b.slot));
        let Some(master) = members.first() else { continue };
        if guild::membership(db, master.account).await.is_ok() { continue; }
        hero::currency(db, master.account, "Gold", constant(s, "GuildCreateGold", 3_000_000)).await?;
        let mut taken = 0;
        let g = loop {
            let title = if taken == 0 { name.to_string() } else { format!("{name}{taken}") };
            let request = Request(HashMap::from([
                ("name".to_owned(), title), ("logo".to_owned(), ((slot % 10) + 1).to_string()),
                ("logoBackground".to_owned(), (slot % 9 + 1).to_string()), ("joinWay".to_owned(), "1".to_owned()),
                ("reqTeamLevel".to_owned(), "1".to_owned()), ("countryCode".to_owned(), "VESPA".to_owned()),
            ]));
            match guild::execute(db, s, master.account, &request, "create_guild").await {
                Ok(v) => break n(&v, "GuildId"),
                Err(ServerError::InvalidRequest(code)) if code == "AlreadyExistName" && taken < 9 => taken += 1,
                Err(e) => return Err(e),
            }
        };
        for m in members.iter().skip(1) {
            if guild::membership(db, m.account).await.is_ok() { continue; }
            guild::execute(db, s, m.account, &Request(HashMap::from([("GuildId".to_owned(), g.to_string())])), "request_join_guild").await?;
        }
        warfare::execute(db, s, master.account, &Request(HashMap::from([("IsApply".to_owned(), "1".to_owned())])), "guild_arena/auto_apply_guild_arena").await?;
        if slot > 0 {
            let info = guild::state(db, s, g).await?;
            let request = Request(HashMap::from([
                ("Logo".to_owned(), n(&info, "Logo").to_string()), ("Back".to_owned(), n(&info, "Back").to_string()),
                ("JoinWay".to_owned(), "2".to_owned()), ("TeamLevel".to_owned(), "1".to_owned()),
                ("CountryCode".to_owned(), "VESPA".to_owned()), ("Flag".to_owned(), n(&info, "Flag").to_string()),
            ]));
            guild::execute(db, s, master.account, &request, "apply_guild_setting_change").await?;
        }
        put(db, 0, "bot_guild", slot, &json!({"GuildId": g})).await?;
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
