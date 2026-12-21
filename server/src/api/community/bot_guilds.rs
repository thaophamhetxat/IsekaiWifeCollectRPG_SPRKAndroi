//! SPRK offline bots: guild life (F6). The bots fill four guilds (slot 0 is
//! the open guild A with a seat for the player); each guild's master and vice
//! masters are bots.
//!
//! - `settle` creates the guilds, merges the eight guilds of F4.2 into four on
//!   an existing database, and appoints officers. A guild with a player in it
//!   is never disbanded, and a guild already paired for this Guild War season
//!   is merged only after the season.
//! - `run` is the hourly tick. Officers keep the events on schedule (Conquest
//!   and Guild War registration, the season's raid bosses). Once a day each
//!   bot checks in, contributes, spends its raid tickets, and, while those
//!   battles are open, its Conquest keys and Guild War attacks. Officers then
//!   spend the guild's points on its level, buildings and skills.
//!
//! Everything goes through the guild requests a player uses, so tickets,
//! claims and schedules limit the bots too. Bots are given the rubies they
//! contribute; no player account is charged, and bots never attack a player's
//! Guild War decks. Members of a guild (the player too) get the mail the game
//! sends every member when the guild defeats a raid boss.
use super::*;
use super::bot_gear::Gear;
use super::bots::{Bot, Rng, Tier};
use std::collections::HashMap;

pub(super) const GUILDS: i64 = 4;
/// Guild slots used by F4.2; 4-7 are merged away.
const OLD_GUILDS: i64 = 8;
const NAMES: [&str; GUILDS as usize] = ["Aurora", "Ironveil", "Ashen Crown", "Silverwing"];
const VICE_MASTERS: i64 = 2;
/// Officers raise the guild level only while its members fill this share of
/// the next level's seats, so guilds stay close to full.
const SEATS_FILLED_PERCENT: i64 = 80;
const GUILD_RAID_TICKETS: usize = 2;
const CONQUEST_KEYS: usize = 2;

fn form(fields: &[(&str, String)]) -> Request {
    Request(fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<HashMap<_, _>>())
}
/// A refused request (no ticket, already done, closed) is a normal outcome.
fn refused<T>(r: Result<T>) -> Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(ServerError::InvalidRequest(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

impl Tier {
    /// Chance the bot plays its guild on a given day.
    fn active(self) -> f64 {
        match self { Tier::Weak => 0.85, Tier::Medium => 0.92, Tier::Strong => 0.97, Tier::Elite => 1.0 }
    }
    fn contributions(self, rng: &mut Rng) -> usize {
        match self { Tier::Weak => rng.below(2), Tier::Medium => 1, Tier::Strong => 2, Tier::Elite => 3 }
    }
    /// One attack's damage, as a share of a first-step raid boss. A guild of
    /// 25 defeats about two such bosses a day.
    fn damage(self) -> f64 {
        match self { Tier::Weak => 0.02, Tier::Medium => 0.04, Tier::Strong => 0.07, Tier::Elite => 0.12 }
    }
}
/// Bots hit harder as they age: doubled after sixty days.
/// `gear` is the bot's `bot_gear::pve_factors` multiplier.
fn damage(bot: &Bot, day: i64, rng: &mut Rng, boss: i64, gear: f64) -> i64 {
    let age = (day - bot.born).clamp(0, 60) as f64 / 60.0;
    ((boss as f64) * bot.tier.damage() * (1.0 + age) * (0.8 + rng.unit() * 0.4) * gear) as i64
}

async fn guild_of_slot(db: &mut DbConn, slot: i64) -> Result<i64> {
    let g = n(&get(db, 0, "bot_guild", slot).await?, "GuildId");
    let exists: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM guilds WHERE guild_id=$1)").bind(g).fetch_one(db).await?;
    Ok(if exists { g } else { 0 })
}
/// The live guilds of the bots, by slot.
pub(super) async fn guilds(db: &mut DbConn) -> Result<Vec<i64>> {
    let mut out = vec![];
    for slot in 0..GUILDS {
        let g = guild_of_slot(db, slot).await?;
        if g > 0 { out.push(g); }
    }
    Ok(out)
}
async fn has_player(db: &mut DbConn, g: i64) -> Result<bool> {
    Ok(crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM guild_members WHERE guild_id=$1 AND account_id NOT IN (SELECT account_id FROM bot_accounts))")
        .bind(g).fetch_one(db).await?)
}
async fn paired(db: &mut DbConn, s: &AppState, g: i64) -> Result<bool> {
    Ok(n(&get(db, g, "guild_arena", arena::season(s).0).await?, "Peer") > 0)
}
/// The bot that acts for the guild: its master, else a vice master.
async fn officer(db: &mut DbConn, g: i64) -> Result<Option<i64>> {
    Ok(crate::db::query_scalar("SELECT m.account_id FROM guild_members m JOIN bot_accounts b ON b.account_id=m.account_id WHERE m.guild_id=$1 AND m.role>=1 ORDER BY m.role DESC,b.slot DESC LIMIT 1")
        .bind(g).fetch_optional(db).await?)
}
/// A bot changing guilds has no rejoin or contents penalty.
async fn forget_withdrawal(db: &mut DbConn, bot: i64) -> Result<()> {
    crate::db::query("DELETE FROM community_state WHERE owner=$1 AND kind='withdraw' AND idx=0").bind(bot).execute(db).await?;
    Ok(())
}

async fn create(db: &mut DbConn, s: &AppState, slot: i64, master: i64) -> Result<i64> {
    hero::currency(db, master, "Gold", constant(s, "GuildCreateGold", 3_000_000)).await?;
    let name = NAMES[slot as usize];
    let mut taken = 0;
    loop {
        let title = if taken == 0 { name.to_owned() } else { format!("{name}{taken}") };
        let request = form(&[("name", title), ("logo", (slot % 10 + 1).to_string()), ("logoBackground", (slot % 9 + 1).to_string()),
            ("joinWay", "1".into()), ("reqTeamLevel", "1".into()), ("countryCode", "VESPA".into())]);
        match guild::execute(db, s, master, &request, "create_guild").await {
            Ok(v) => return Ok(n(&v, "GuildId")),
            Err(ServerError::InvalidRequest(code)) if code == "AlreadyExistName" && taken < 9 => taken += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Raise a bot guild until it has a free seat. The points for these levels
/// are granted to the guild; what its members earned stays.
async fn make_room(db: &mut DbConn, s: &AppState, g: i64) -> Result<bool> {
    let Some(officer) = officer(db, g).await? else { return Ok(false); };
    loop {
        let mut info = guild::state(db, s, g).await?;
        let level = n(&info, "Level");
        let def = row(s, "GuildLevel", &[("Level", level)])?;
        if n(&info, "CurMember") < n(def, "MaxMember") { return Ok(true); }
        if s.tables.arena_guild.find("GuildLevel", &[("Level", level + 1)]).is_none() { return Ok(false); }
        info["ActivityPoint"] = json!(n(&info, "ActivityPoint") + n(def, "ActivityPoint"));
        guild::save(db, g, &info).await?;
        guild::execute(db, s, officer, &form(&[("Level", (level + 1).to_string())]), "level_up_guild").await?;
    }
}

async fn join(db: &mut DbConn, s: &AppState, bot: i64, g: i64) -> Result<bool> {
    if !make_room(db, s, g).await? { return Ok(false); }
    forget_withdrawal(db, bot).await?;
    guild::execute(db, s, bot, &form(&[("GuildId", g.to_string())]), "request_join_guild").await?;
    if guild::membership(db, bot).await.is_err() {
        let Some(officer) = officer(db, g).await? else { return Ok(false); };
        guild::execute(db, s, officer, &form(&[("AccountId", bot.to_string())]), "accept_join_request").await?;
    }
    Ok(true)
}

/// Put every bot in its guild. Returns the bots that changed guild: they need
/// new Guild War decks.
pub(super) async fn settle(db: &mut DbConn, s: &AppState, list: &[Bot]) -> Result<BTreeSet<i64>> {
    let mut moved = BTreeSet::new();
    // Merge the old slots. A player in one keeps that guild: it takes the
    // place of the guild it would have merged into.
    for slot in GUILDS..OLD_GUILDS {
        let g = guild_of_slot(db, slot).await?;
        if g == 0 { continue; }
        let target = guild_of_slot(db, slot - GUILDS).await?;
        let mut old = g;
        if has_player(db, g).await? {
            if target > 0 && has_player(db, target).await? { continue; }
            put(db, 0, "bot_guild", slot - GUILDS, &json!({"GuildId": g})).await?;
            put(db, 0, "bot_guild", slot, &json!({"GuildId": target})).await?;
            old = target;
        }
        if old == 0 || paired(db, s, old).await? { continue; }
        let members: Vec<(i64, i64)> = crate::db::query_as("SELECT account_id,role FROM guild_members WHERE guild_id=$1 ORDER BY role,account_id")
            .bind(old).fetch_all(&mut *db).await?;
        for (bot, role) in members {
            guild::execute(db, s, bot, &form(&[]), if role == 2 { "destroy_guild" } else { "withdraw_guild" }).await?;
            forget_withdrawal(db, bot).await?;
        }
        crate::db::query("DELETE FROM community_state WHERE owner=0 AND kind='bot_guild' AND idx=$1").bind(slot).execute(&mut *db).await?;
    }
    for slot in 0..GUILDS {
        let mut members: Vec<&Bot> = list.iter().filter(|b| b.guild_slot == slot && !b.pool.is_empty()).collect();
        members.sort_by_key(|b| std::cmp::Reverse(b.slot));
        let mut g = guild_of_slot(db, slot).await?;
        if g == 0 {
            let mut master = None;
            for bot in &members {
                if guild::membership(db, bot.account).await.is_err() { master = Some(bot.account); break; }
            }
            let Some(master) = master else { continue };
            forget_withdrawal(db, master).await?;
            g = create(db, s, slot, master).await?;
            put(db, 0, "bot_guild", slot, &json!({"GuildId": g})).await?;
            moved.insert(master);
        }
        for bot in &members {
            // Members of a guild that could not be merged yet stay there.
            if guild::membership(db, bot.account).await.is_ok() { continue; }
            if join(db, s, bot.account, g).await? { moved.insert(bot.account); }
        }
        appoint(db, s, g, slot).await?;
    }
    Ok(moved)
}

/// Vice masters (the strongest members), automatic event registration, and
/// requests only for every guild but A.
async fn appoint(db: &mut DbConn, s: &AppState, g: i64, slot: i64) -> Result<()> {
    let master: Option<i64> = crate::db::query_scalar("SELECT m.account_id FROM guild_members m JOIN bot_accounts b ON b.account_id=m.account_id WHERE m.guild_id=$1 AND m.role=2")
        .bind(g).fetch_optional(&mut *db).await?;
    let Some(master) = master else { return Ok(()); };
    let info = guild::state(db, s, g).await?;
    let seats = VICE_MASTERS.min(n(row(s, "GuildLevel", &[("Level", n(&info, "Level"))])?, "MaxAdmin"));
    let filled: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM guild_members WHERE guild_id=$1 AND role=1").bind(g).fetch_one(&mut *db).await?;
    let next: Vec<i64> = crate::db::query_scalar("SELECT m.account_id FROM guild_members m JOIN bot_accounts b ON b.account_id=m.account_id WHERE m.guild_id=$1 AND m.role=0 ORDER BY CASE b.tier WHEN 'elite' THEN 0 WHEN 'strong' THEN 1 WHEN 'medium' THEN 2 ELSE 3 END,b.slot LIMIT $2")
        .bind(g).bind((seats - filled).max(0)).fetch_all(&mut *db).await?;
    for bot in next {
        guild::execute(db, s, master, &form(&[("AccountId", bot.to_string()), ("GuildRank", "2".into())]), "set_guild_admin_rank").await?;
    }
    let on = || form(&[("IsApply", "1".into())]);
    if n(&info, "AutoApply") == 0 {
        warfare::execute(db, s, master, &on(), "guild_arena/auto_apply_guild_arena").await?;
    }
    if n(&info, "AutoApplySuppress") == 0 {
        warfare::execute(db, s, master, &on(), "guild_suppress/auto_apply_guild_suppress").await?;
    }
    if slot > 0 && n(&info, "JoinWay") == 1 {
        let text = |k: &str| info[k].as_str().unwrap_or("").to_owned();
        let number = |k: &str| n(&info, k).to_string();
        // Refused while join requests wait: tried again the next day.
        refused(guild::execute(db, s, master, &form(&[("Logo", number("Logo")), ("Back", number("Back")), ("JoinWay", "2".into()),
            ("TeamLevel", number("ReqTeamLevel")), ("CountryCode", text("CountryCode")), ("Flag", number("Flag")),
            ("Introduce", text("Introduce")), ("Notice", text("Notice"))]), "apply_guild_setting_change").await)?;
    }
    Ok(())
}

/// Registration and bosses for the current schedule. Cheap when nothing is
/// due, so it runs on every tick: an event opens within the hour.
async fn open_events(db: &mut DbConn, s: &AppState, g: i64) -> Result<()> {
    let Some(officer) = officer(db, g).await? else { return Ok(()); };
    // Conquest: registers while Apply or Battle is open, settles past rounds.
    refused(warfare::execute(db, s, officer, &form(&[]), "guild_suppress/get_guild_suppress_session_info").await)?;
    // Guild War of the running season, and this season's raid bosses.
    warfare::registration(db, s, g, "guild_arena").await?;
    warfare::raid_list(db, s, g).await?;
    Ok(())
}

/// One gem contribution to the guild fund, paid for by the bot itself; false
/// when the guild refuses it (daily limit reached).
pub(super) async fn contribute_once(db: &mut DbConn, s: &AppState, bot: &Bot) -> Result<bool> {
    let cost = constant(s, "ReqGemContributeGuild", 100);
    hero::currency(db, bot.account, "Gem", cost).await?;
    if refused(guild::execute(db, s, bot.account, &form(&[]), "contribute_guild").await)?.is_none() {
        hero::currency(db, bot.account, "Gem", -cost).await?;
        return Ok(false);
    }
    Ok(true)
}

async fn check_in(db: &mut DbConn, s: &AppState, bot: &Bot, rng: &mut Rng) -> Result<()> {
    refused(guild::execute(db, s, bot.account, &form(&[]), "set_guild_attendance").await)?;
    let cost = constant(s, "ReqGemContributeGuild", 100);
    for _ in 0..bot.tier.contributions(rng) {
        hero::currency(db, bot.account, "Gem", cost).await?;
        if refused(guild::execute(db, s, bot.account, &form(&[]), "contribute_guild").await)?.is_none() {
            hero::currency(db, bot.account, "Gem", -cost).await?;
            break;
        }
    }
    Ok(())
}

/// The guild concentrates on one raid boss: the lowest step open, and there
/// the one with the least HP left.
pub(super) async fn raid(db: &mut DbConn, s: &AppState, bot: &Bot, g: i64, day: i64, rng: &mut Rng, gear: f64) -> Result<i64> {
    let mut hits = 0;
    for _ in 0..GUILD_RAID_TICKETS {
        if n(&super::guild_ticket(db, s, bot.account, 0).await?, "NewValue") < 1 { break; }
        let bosses = warfare::raid_list(db, s, g).await?;
        let Some(boss) = bosses.iter().filter(|v| n(v, "IsOngoing") == 1 && n(v, "MonsterHp0") > 0)
            .min_by_key(|v| (n(v, "Step"), n(v, "MonsterHp0"))) else { break };
        let (chapter, dungeon) = (n(boss, "ChapterIndex"), n(boss, "DungeonIndex"));
        let first = s.tables.arena_guild.rows("GuildRaidBoss").iter().filter(|v| n(v, "ChapterIndex") == chapter)
            .map(|v| n(v, "MaxHp")).min().unwrap_or(0);
        let hit = damage(bot, day, rng, first, gear).clamp(0, n(boss, "MonsterHp0"));
        let request = form(&[("ChapterIndex", chapter.to_string()), ("DungeonIndex", dungeon.to_string()), ("TotalDamage", hit.to_string())]);
        warfare::raid_validate(db, s, bot.account, &request).await?;
        let mut entry = json!({"ChapterIndex": chapter, "DungeonIndex": dungeon});
        let mut out = json!({});
        warfare::raid_enter(db, s, bot.account, &request, &mut entry, &mut out).await?;
        warfare::raid_finish(db, s, bot.account, &request, &entry, &mut out).await?;
        hits += 1;
    }
    Ok(hits)
}

async fn conquest_attacks(db: &mut DbConn, s: &AppState, bot: &Bot, g: i64, day: i64, rng: &mut Rng, gear: f64) -> Result<()> {
    let first = n(row(s, "GuildSuppressBoss", &[("Level", 1)])?, "MaxHp");
    for _ in 0..CONQUEST_KEYS {
        if n(&conquest::tickets(db, s, bot.account, 0).await?, "NewValue") < 1 { break; }
        let plays = conquest::plays(db, s, g, conquest::session_index(s)).await?;
        let level = plays.iter().find(|v| n(v, "Level") < 3 && n(v, "MonsterHp0") > 0).map_or(3, |v| n(v, "Level"));
        let heroes: Vec<i64> = bot.pool.iter().take(3).copied().collect();
        let request = form(&[("RaidIndex", "90001".into()), ("ChapterIndex", "9900".into()), ("DungeonIndex", level.to_string()),
            ("RaidLevel", level.to_string()), ("HeroIndices", json!(heroes).to_string())]);
        if refused(conquest::validate(db, s, bot.account, &request).await)?.is_none() { break; }
        conquest::tickets(db, s, bot.account, 1).await?;
        let mut entry = json!({"Heroes": heroes});
        let mut out = json!({});
        conquest::enter(db, s, bot.account, &request, &mut entry, &mut out).await?;
        // A tenth of a raid hit: a guild needs most of the week for boss one.
        let hp = n(&entry, "ConquestBossHp");
        let hit = damage(bot, day, rng, first / 10, gear).clamp(0, hp);
        let left = if level == 3 { hp } else { hp - hit };
        let mut creatures = vec![json!({"TeamId": 1, "Index": n(&entry, "ConquestBossIndex"), "Hp": left, "GivedDamage": hit})];
        creatures.extend(heroes.iter().map(|h| json!({"TeamId": 0, "Index": h, "Hp": 1, "GivedDamage": hit / heroes.len() as i64})));
        let end = form(&[("CreatureInfoString", json!(creatures).to_string())]);
        conquest::finish(db, s, bot.account, &end, &entry, &mut out).await?;
    }
    Ok(())
}

/// About every other day a bot attacks one deck of another bot in the paired
/// guild with four Heroes it has not used this season.
async fn war(db: &mut DbConn, s: &AppState, gear: &Gear, bot: &Bot, g: i64, rng: &mut Rng) -> Result<()> {
    if rng.unit() >= 0.5 { return Ok(()); }
    let Some(peer) = refused(warfare::pair(db, s, g).await)? else { return Ok(()); };
    let season = arena::season(s).0;
    let used = get(db, bot.account, "guild_arena_used", season).await?;
    let heroes: Vec<i64> = bot.pool.iter().filter(|h| !used.as_array().is_some_and(|v| v.contains(&json!(h)))).take(4).copied().collect();
    if heroes.len() < 4 { return Ok(()); }
    let targets: Vec<(i64, i64, String)> = crate::db::query_as("SELECT d.account,d.deck,json_extract(d.data,'$.HeroIndices') FROM guild_arena_decks d JOIN guild_members m ON m.account_id=d.account AND m.guild_id=d.guild_id JOIN bot_accounts b ON b.account_id=d.account WHERE d.guild_id=$1 AND d.season=$2 AND COALESCE(json_extract(d.data,'$.IsLose'),0)=0 AND COALESCE(json_extract(d.data,'$.LockedUntil'),0)<=$3 ORDER BY d.account,d.deck")
        .bind(peer).bind(season).bind(now()).fetch_all(&mut *db).await?;
    if targets.is_empty() { return Ok(()); }
    let (enemy, deck, defense) = &targets[rng.below(targets.len())];
    let mine = super::bots::heroes_power(db, gear, bot.account, &heroes).await?;
    let theirs = super::bots::heroes_power(db, gear, *enemy, &parse::<Vec<i64>>(defense)?).await?;
    let start = form(&[("EnemyGuildId", peer.to_string()), ("EnemyAccountId", enemy.to_string()), ("EnemyDeckIndex", deck.to_string()),
        ("HeroIndices", json!(heroes).to_string())]);
    if refused(warfare::execute(db, s, bot.account, &start, "guild_arena/match_guild_arena").await)?.is_none() { return Ok(()); }
    let win = rng.unit() < mine * mine / (mine * mine + theirs * theirs);
    let alive = if win { json!(heroes).to_string() } else { "[]".to_owned() };
    let end = form(&[("Win", i64::from(win).to_string()), ("PlayTime", "60".into()), ("AliveHeroIndices", alive)]);
    warfare::execute(db, s, bot.account, &end, "guild_arena/set_guild_arena_match_result").await?;
    Ok(())
}

/// The day's spending: one guild level when its seats would stay filled, one
/// building, and one skill (most requested first) once no level is left to
/// save for.
async fn invest(db: &mut DbConn, s: &AppState, g: i64) -> Result<()> {
    let Some(officer) = officer(db, g).await? else { return Ok(()); };
    let info = guild::state(db, s, g).await?;
    let level = n(&info, "Level");
    let wants_level = s.tables.arena_guild.find("GuildLevel", &[("Level", level + 1)])
        .is_some_and(|next| n(&info, "CurMember") * 100 >= n(next, "MaxMember") * SEATS_FILLED_PERCENT);
    if wants_level {
        refused(guild::execute(db, s, officer, &form(&[("Level", (level + 1).to_string())]), "level_up_guild").await)?;
    }
    let mut buildings: Vec<(i64, i64)> = info["GuildBuildingInfos"].as_array().into_iter().flatten()
        .filter(|v| n(v, "BuildingIndex") != 1).map(|v| (n(v, "BuildingLevel"), n(v, "BuildingIndex"))).collect();
    buildings.sort();
    for (level, id) in buildings {
        let request = form(&[("BuildingIndex", id.to_string()), ("BuildingLevel", (level + 1).to_string())]);
        if refused(guild::execute(db, s, officer, &request, "level_up_guild_building").await)?.is_some() { break; }
    }
    if wants_level { return Ok(()); }
    let mut skills: Vec<(i64, i64, i64)> = info["SkillInfos"].as_array().into_iter().flatten()
        .map(|v| (-n(v, "ReqCount"), n(v, "SkillLevel"), n(v, "SkillIndex"))).collect();
    skills.sort();
    for (_, level, id) in skills {
        let request = form(&[("SkillIndex", id.to_string()), ("SkillLevel", (level + 1).to_string())]);
        if refused(guild::execute(db, s, officer, &request, "level_up_guild_skill").await)?.is_some() { break; }
    }
    Ok(())
}

/// Bots never open mail, and their old claims serve nothing: drop them so the
/// phone's database does not grow with them.
async fn tidy(db: &mut DbConn, s: &AppState) -> Result<()> {
    crate::db::query("DELETE FROM mail_notifications WHERE account_id IN (SELECT account_id FROM bot_accounts)").execute(&mut *db).await?;
    crate::db::query("DELETE FROM mails WHERE account_id IN (SELECT account_id FROM bot_accounts)").execute(&mut *db).await?;
    crate::db::query("DELETE FROM community_claims WHERE account IN (SELECT account_id FROM bot_accounts) AND ((kind='guild_raid_kill' AND CAST(period AS INTEGER)<$1) OR (kind IN ('guild_attend','guild_attend_total','guild_attendance_reward') AND period!='all' AND period<$2))")
        .bind(arena::season(s).0 - 1).bind(time(now() - 14 * 86400)[..10].to_owned()).execute(&mut *db).await?;
    crate::db::query("DELETE FROM community_state WHERE kind='guild_conquest_history' AND json_extract(data,'$.SessionIndex')<$1 AND json_extract(data,'$.AccountId') IN (SELECT account_id FROM bot_accounts)")
        .bind(conquest::session_index(s)).execute(&mut *db).await?;
    Ok(())
}

/// The hourly tick. Each bot's marks (`bot_duty`: last day played, last day of
/// Conquest and of Guild War) make it safe to run at any time. One bot's
/// failure is logged and retried on the next tick.
pub(super) async fn run(s: &AppState, list: &[Bot], day: i64) -> Result<usize> {
    let guilds = { let mut db = s.db.acquire().await?; guilds(&mut db).await? };
    for g in &guilds {
        let mut tx = crate::database::begin(&s.db).await?;
        crate::postgres::lock_guild(&mut tx, *g).await?;
        open_events(&mut tx, s, *g).await?;
        tx.commit().await?;
    }
    let (conquest_open, war_open) = (conquest::in_battle(s), warfare::in_battle(s));
    let rows: Vec<(i64, String)> = {
        let mut db = s.db.acquire().await?;
        crate::db::query_as("SELECT owner,data FROM community_state WHERE kind='bot_duty' AND idx=0").fetch_all(&mut *db).await?
    };
    let mut marks: HashMap<i64, Value> = HashMap::new();
    for (owner, data) in rows { marks.insert(owner, parse(&data)?); }
    let mut gear = None;
    let mut played = 0;
    for bot in list.iter().filter(|b| !b.pool.is_empty()) {
        let mark = marks.remove(&bot.account).unwrap_or_else(|| json!({}));
        let due = |key: &str, open: bool| open && n(&mark, key) < day;
        let what = Due { daily: due("Day", true), conquest: due("Conquest", conquest_open), war: due("War", war_open) };
        if !(what.daily || what.conquest || what.war) { continue; }
        if gear.is_none() {
            let loaded = Gear::load(s);
            let mut db = s.db.acquire().await?;
            let pve = super::bot_gear::pve_factors(&mut db, &loaded).await?;
            gear = Some((loaded, pve));
        }
        let Some((gear, pve)) = gear.as_ref() else { continue };
        match duties(s, gear, super::bot_gear::pve_factor(pve, bot.account), bot, mark, day, what).await {
            Ok(()) => played += 1,
            Err(e) => tracing::warn!(error = %e, bot = bot.account, "SPRK bots: guild duties failed"),
        }
    }
    for g in guilds {
        let mut tx = crate::database::begin(&s.db).await?;
        crate::postgres::lock_guild(&mut tx, g).await?;
        if n(&get(&mut tx, g, "bot_guild_day", 0).await?, "Day") >= day { continue; }
        invest(&mut tx, s, g).await?;
        put(&mut tx, g, "bot_guild_day", 0, &json!({"Day": day})).await?;
        tx.commit().await?;
    }
    if played > 0 {
        let mut tx = crate::database::begin(&s.db).await?;
        tidy(&mut tx, s).await?;
        tx.commit().await?;
    }
    Ok(played)
}

struct Due { daily: bool, conquest: bool, war: bool }

async fn duties(s: &AppState, gear: &Gear, pve: f64, bot: &Bot, mut mark: Value, day: i64, due: Due) -> Result<()> {
    let mut tx = crate::database::begin(&s.db).await?;
    let Ok((g, _)) = guild::membership(&mut tx, bot.account).await else { return Ok(()); };
    crate::postgres::lock_guild(&mut tx, g).await?;
    let active = Rng::new(bot.account, day, 0xAC7).unit() < bot.tier.active();
    if due.daily {
        if active {
            let mut rng = Rng::new(bot.account, day, 0x6011D);
            check_in(&mut tx, s, bot, &mut rng).await?;
            raid(&mut tx, s, bot, g, day, &mut rng, pve).await?;
        }
        mark["Day"] = json!(day);
    }
    if due.conquest {
        if active { conquest_attacks(&mut tx, s, bot, g, day, &mut Rng::new(bot.account, day, 0xC09), pve).await?; }
        mark["Conquest"] = json!(day);
    }
    if due.war {
        if active { war(&mut tx, s, gear, bot, g, &mut Rng::new(bot.account, day, 0x3A2)).await?; }
        mark["War"] = json!(day);
    }
    put(&mut tx, bot.account, "bot_duty", 0, &mark).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
#[path = "bot_guilds_tests.rs"]
pub(super) mod tests;
