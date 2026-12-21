//! SPRK smart bots (B2+B3): memory of the player, mails after real matches,
//! role-based teams with light counter-picking, and growth by personality.
//!
//! * **Memory.** After every real Arena / Solo match of the player against a
//!   bot, the bot's memory of that player is updated in `extension_state`
//!   (`account_id` = the bot, `kind` = `bot_memory`, `idx` = the player's
//!   account; the bot's own memory of itself is `idx` 0, see `bot_life`).
//!   Nothing is invented: the numbers are the real results.
//! * **Mail.** A memorable result may make the bot mail the player (a few
//!   lines about the real result and the player's strongest Hero). At most
//!   `MAX_MAILS_PER_DAY` bot mails a day reach the player, each expires after
//!   `MAIL_DAYS` days, and none carries a gift.
//! * **Teams.** `HeroMeta.json` gives each Hero a class, damage type, position
//!   and role. A bot's Arena formation is a standard team (front line,
//!   healer, two damage dealers) drawn from its own pool. A bot that remembers
//!   losing to the player may swap one or two damage dealers for a class that
//!   counters the player's team, if its pool has one: strong and elite bots
//!   and the fighting personalities only. Nobody gets stronger for it.
//! * **Growth.** The pace of levels follows the personality; weak bots catch
//!   up when they fall behind, and bots far ahead of the player slow down.
use super::*;
use super::bot_life::{self, Trait};
use super::bots::{Bot, Rng, Tier};
use std::collections::HashMap;
use std::sync::OnceLock;

const HERO_META: &str = include_str!("../../../tables/HeroMeta.json");
const KIND: &str = "bot_memory";
const MAX_MAILS_PER_DAY: i64 = 2;
const MAIL_DAYS: i64 = 7;
/// Unread bot mails a player may have waiting before bots stop writing.
const MAX_WAITING: i64 = 4;
/// A bot writes to the same player at most once in this many days.
const BOT_GAP_DAYS: i64 = 2;
const REMEMBER_LINES: usize = 6;

// ---- Hero metadata -------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Class { Knight, Warrior, Assassin, Archer, Wizard, Mechanic, Priest }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Role { Tank, Healer, Dps, SubDps }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Position { Forward, Middle, Rear }
#[derive(Clone, Copy, Debug)]
pub(super) struct Meta {
    pub(super) class: Class,
    pub(super) magic: bool,
    /// Read by the tests; kept with the table's other columns.
    #[allow(dead_code)]
    pub(super) position: Position,
    pub(super) role: Role,
}

impl Class {
    fn parse(v: &str) -> Option<Class> {
        Some(match v {
            "Knight" => Class::Knight, "Warrior" => Class::Warrior, "Assassin" => Class::Assassin, "Archer" => Class::Archer,
            "Wizard" => Class::Wizard, "Mechanic" => Class::Mechanic, "Priest" => Class::Priest, _ => return None,
        })
    }
    fn melee(self) -> bool { matches!(self, Class::Knight | Class::Warrior | Class::Assassin) }
}

pub(super) fn metas() -> &'static HashMap<i64, Meta> {
    static META: OnceLock<HashMap<i64, Meta>> = OnceLock::new();
    META.get_or_init(|| {
        let v: Value = serde_json::from_str(HERO_META).expect("HeroMeta.json is valid");
        v["Heroes"].as_object().into_iter().flatten().filter_map(|(k, m)| {
            let position = match m["Position"].as_str()? { "Forward" => Position::Forward, "Middle" => Position::Middle, "Rear" => Position::Rear, _ => return None };
            let role = match m["Role"].as_str()? { "Tank" => Role::Tank, "Healer" => Role::Healer, "Dps" => Role::Dps, "SubDps" => Role::SubDps, _ => return None };
            Some((k.parse().ok()?, Meta { class: Class::parse(m["Class"].as_str()?)?, magic: m["Damage"] == "Magic", position, role }))
        }).collect()
    })
}
fn meta(hero: i64) -> Option<Meta> { metas().get(&hero).copied() }
fn deals_damage(m: &Meta) -> bool { matches!(m.role, Role::Dps | Role::SubDps) }

// ---- teams ---------------------------------------------------------------

/// What a bot swaps in against the player's team.
#[derive(Clone, Debug)]
pub(super) struct Counter { pub(super) classes: Vec<Class>, pub(super) swaps: usize }

/// How the team leans: mostly magic damage, or mostly melee classes.
pub(super) fn counter_classes(team: &[i64]) -> Option<Vec<Class>> {
    let metas: Vec<Meta> = team.iter().filter_map(|h| meta(*h)).collect();
    if metas.len() < 2 { return None; }
    let magic = metas.iter().filter(|m| m.magic).count();
    let melee = metas.iter().filter(|m| m.class.melee()).count();
    if magic >= 3 || (magic >= 2 && magic >= melee) {
        // Magic damage: strike its soft back line.
        Some(vec![Class::Assassin, Class::Archer])
    } else if melee >= 3 {
        // Melee classes: stay out of reach.
        Some(vec![Class::Archer, Class::Wizard, Class::Mechanic])
    } else {
        None
    }
}

/// A standard team from `order` (the bot's pool, in the day's order): a front
/// liner (Knight, else Warrior), a healer and two damage dealers; `counter`
/// puts up to `swaps` damage dealers of the wanted classes first. Short of a
/// role the next Heroes of the pool fill the team.
#[cfg(test)]
pub(super) fn standard_team(order: &[i64], counter: Option<&Counter>) -> Vec<i64> {
    team_avoiding(order, counter, |_| false)
}

/// `standard_team` for a bot that keeps the `avoid` Heroes out when it can:
/// they come last for every role and never come in as a counter.
pub(super) fn team_avoiding(order: &[i64], counter: Option<&Counter>, avoid: impl Fn(i64) -> bool) -> Vec<i64> {
    let mut left: Vec<i64> = order.to_vec();
    left.sort_by_key(|h| avoid(*h));
    let mut team = vec![];
    fn take(left: &mut Vec<i64>, team: &mut Vec<i64>, want: impl Fn(&Meta) -> bool) -> bool {
        take_unless(left, team, want, |_| false)
    }
    fn take_unless(left: &mut Vec<i64>, team: &mut Vec<i64>, want: impl Fn(&Meta) -> bool, skip: impl Fn(i64) -> bool) -> bool {
        let Some(i) = left.iter().position(|h| !skip(*h) && meta(*h).is_some_and(|m| want(&m))) else { return false };
        team.push(left.remove(i));
        true
    }
    if !take(&mut left, &mut team, |m| m.role == Role::Tank) {
        take(&mut left, &mut team, |m| m.class == Class::Warrior);
    }
    take(&mut left, &mut team, |m| m.role == Role::Healer);
    let mut damage = 0;
    if let Some(c) = counter {
        for _ in 0..c.swaps.min(2) {
            if take_unless(&mut left, &mut team, |m| deals_damage(m) && c.classes.contains(&m.class), &avoid) { damage += 1; }
        }
    }
    while damage < 2 && take(&mut left, &mut team, deals_damage) { damage += 1; }
    while team.len() < 4 && !left.is_empty() { team.push(left.remove(0)); }
    team.truncate(4);
    team
}

// ---- memory ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode { Arena(i64), Solo }
impl Mode {
    fn text(self) -> &'static str { match self { Mode::Arena(0) => "Đấu Trường", Mode::Arena(_) => "Danh Dự", Mode::Solo => "Solo" } }
}

fn day_of(ts: i64) -> i64 { ts.div_euclid(86400) }

/// What a bot remembers of one player (`idx` = the player's account).
pub(super) async fn recall(db: &mut DbConn, bot: i64, player: i64) -> Result<Value> {
    let v = crate::api::extensions::get(db, bot, KIND, player).await?;
    Ok(if v.is_object() { v } else { json!({}) })
}
async fn store(db: &mut DbConn, bot: i64, player: i64, v: &Value) -> Result<()> { crate::api::extensions::put(db, bot, KIND, player, v).await }

fn pair(v: &Value, key: &str) -> (i64, i64) { (v[key][0].as_i64().unwrap_or(0), v[key][1].as_i64().unwrap_or(0)) }

/// The player's strongest Hero: highest level, then star, then transcendence.
async fn strongest(db: &mut DbConn, player: i64) -> Result<i64> {
    let hero: Option<i64> = crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1 ORDER BY level DESC,star DESC,transcend DESC,hero_index LIMIT 1")
        .bind(player).fetch_optional(&mut *db).await?;
    Ok(hero.unwrap_or(0))
}

fn fnv(text: &str) -> i64 {
    let mut h: u32 = 0x811C_9DC5;
    for b in text.bytes() { h = (h ^ b as u32).wrapping_mul(0x0100_0193); }
    h as i64
}

/// A Hero list the bot will counter, if the bot has reason and nerve: it
/// remembers losing to the player, and is strong or elite or a fighter.
pub(super) fn counter_chance(tier: Tier, trait_: Trait) -> f64 {
    let by_tier = match tier { Tier::Elite => 0.55, Tier::Strong => 0.45, _ => 0.0 };
    let by_trait = match trait_ { Trait::PvpLover | Trait::Hothead => 0.7, Trait::TrashTalker => 0.6, _ => 0.0 };
    f64::max(by_tier, by_trait)
}
fn beaten_by_player(mem: &Value) -> bool {
    let (aw, al) = pair(mem, "Arena");
    let (sw, sl) = pair(mem, "Solo");
    mem["Streak"].as_i64().unwrap_or(0) > 0 || (aw + sw > al + sl && mem["Team"].as_array().is_some_and(|t| !t.is_empty()))
}

fn trait_of(bot: &Bot) -> Trait {
    bot_life::life().profiles.get(&bot.slot).map_or(Trait::Diligent, |p| p.trait_)
}

/// Probability a bot of this personality writes after a result.
fn mail_chance(trait_: Trait, player_won: bool, streak: i64, games: i64) -> f64 {
    let (lost, won): (f64, f64) = match trait_ {
        Trait::Hothead => (0.8, 0.6),
        Trait::TrashTalker => (0.6, 0.7),
        Trait::PvpLover => (0.6, 0.5),
        Trait::Friendly => (0.6, 0.4),
        _ => (0.2, 0.2),
    };
    let base = if player_won { lost } else { won };
    let memorable = if streak.abs() >= 3 { 0.3 } else if streak.abs() == 2 { 0.2 } else if games <= 1 { 0.15 } else { 0.0 };
    (base + memorable).min(0.95)
}

struct Rematch { titles: Vec<String>, common: Vec<String>, traits: HashMap<String, Vec<String>> }
fn rematch(player_won: bool) -> &'static Rematch {
    static R: OnceLock<[Rematch; 2]> = OnceLock::new();
    let both = R.get_or_init(|| {
        let v: Value = serde_json::from_str(bot_life::DIALOGUES).expect("BotDialogues.json is valid");
        let strings = |x: &Value| -> Vec<String> { x.as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_owned)).collect() };
        let side = |k: &str| Rematch {
            titles: strings(&v["Rematch"][k]["titles"]),
            common: strings(&v["Rematch"][k]["bodies"]["common"]),
            traits: v["Rematch"][k]["bodies"]["traits"].as_object().into_iter().flatten().map(|(t, l)| (t.clone(), strings(l))).collect(),
        };
        [side("bot_won"), side("player_won")]
    });
    &both[usize::from(player_won)]
}

/// The player has bot mails waiting: the bots' senders are their nicks.
async fn waiting(db: &mut DbConn, player: i64, now_ts: i64) -> Result<i64> {
    Ok(crate::db::query_scalar("SELECT COUNT(*) FROM mails WHERE account_id=$1 AND is_received=0 AND expires_at>$2 AND sender IN (SELECT nick FROM accounts WHERE account_id IN (SELECT account_id FROM bot_accounts))")
        .bind(player).bind(time(now_ts)).fetch_one(&mut *db).await?)
}

/// One bot mail to the player after a memorable result; false when the day's
/// quota, the mailbox or the bot's own rest forbids it.
async fn send_mail(db: &mut DbConn, bot: &Bot, player: i64, mem: &mut Value, mode: Mode, player_won: bool, now_ts: i64, rng: &mut Rng) -> Result<bool> {
    let day = day_of(now_ts);
    let quota = crate::api::extensions::get(db, 0, "bot_mail", player).await?;
    let sent = if n(&quota, "Day") == day { n(&quota, "Count") } else { 0 };
    if sent >= MAX_MAILS_PER_DAY { return Ok(false); }
    if mem["MailDay"].as_i64().is_some_and(|d| day - d < BOT_GAP_DAYS) { return Ok(false); }
    if waiting(db, player, now_ts).await? >= MAX_WAITING { return Ok(false); }
    let life = bot_life::life();
    let trait_ = trait_of(bot);
    let side = rematch(player_won);
    if side.titles.is_empty() || side.common.is_empty() { return Ok(false); }
    let nick: String = crate::db::query_scalar("SELECT nick FROM accounts WHERE account_id=$1").bind(bot.account).fetch_one(&mut *db).await?;
    let player_nick: String = crate::db::query_scalar("SELECT nick FROM accounts WHERE account_id=$1").bind(player).fetch_one(&mut *db).await?;
    let hero = bot_life::hero_name(life, mem["Best"].as_i64().unwrap_or(0));
    let vars: bot_life::Vars = vec![("nick", nick.clone()), ("player", player_nick), ("hero", hero), ("mode", mode.text().to_owned())];
    let recent: Vec<i64> = mem["Lines"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    // Its own lines count three times, common ones once; lines it wrote lately wait.
    let mut pool: Vec<(&String, usize)> = side.common.iter().map(|t| (t, 1)).collect();
    pool.extend(side.traits.get(trait_.key()).into_iter().flatten().map(|t| (t, 3)));
    let fresh: Vec<(&String, usize)> = pool.iter().copied().filter(|(t, _)| !recent.contains(&fnv(t))).collect();
    if !fresh.is_empty() { pool = fresh; }
    let total: usize = pool.iter().map(|p| p.1).sum();
    let mut roll = rng.below(total.max(1));
    let mut template = pool[0].0;
    for &(t, w) in &pool { if roll < w { template = t; break; } roll -= w; }
    let title_fresh: Vec<&String> = side.titles.iter().filter(|t| !recent.contains(&fnv(t))).collect();
    let titles: Vec<&String> = if title_fresh.is_empty() { side.titles.iter().collect() } else { title_fresh };
    let title_template = titles[rng.below(titles.len())];
    let (Some(title), Some(body)) = (bot_life::fill(title_template, &vars), bot_life::fill(template, &vars)) else { return Ok(false) };
    let voice = life.profiles.get(&bot.slot).map_or("dieu_dam", |p| p.voice.as_str());
    let body = bot_life::style(life, voice, body, rng);
    crate::db::query("INSERT INTO mails(account_id,sender,title,content,reward_items,reward_currencies,created_at,expires_at) VALUES($1,$2,$3,$4,'[]','[]',$5,$6)")
        .bind(player).bind(nick).bind(title).bind(body).bind(time(now_ts)).bind(time(now_ts + MAIL_DAYS * 86400)).execute(&mut *db).await?;
    let mut lines: Vec<i64> = recent;
    lines.push(fnv(template));
    lines.push(fnv(title_template));
    let keep = lines.len().saturating_sub(REMEMBER_LINES);
    mem["Lines"] = json!(lines.split_off(keep));
    mem["MailDay"] = json!(day);
    crate::api::extensions::put(db, 0, "bot_mail", player, &json!({"Day": day, "Count": sent + 1})).await?;
    Ok(true)
}

/// The player played `mode` against `bot` and the match ended: remember it,
/// maybe write a mail, and mark a bot that wants to answer with a counter team
/// for a fresh rotation. Does nothing for an opponent that is not a bot.
pub(crate) async fn after_match(db: &mut DbConn, s: &AppState, player: i64, bot: i64, mode: Mode, player_won: bool, team: &[i64]) -> Result<()> {
    let list = super::bots::bots(db).await?;
    let Some(bot) = list.into_iter().find(|b| b.account == bot) else { return Ok(()) };
    if bot.pool.is_empty() { return Ok(()); }
    let now_ts = now();
    let mut mem = recall(db, bot.account, player).await?;
    let key = if matches!(mode, Mode::Solo) { "Solo" } else { "Arena" };
    let (w, l) = pair(&mem, key);
    mem[key] = json!([w + i64::from(player_won), l + i64::from(!player_won)]);
    let streak = mem["Streak"].as_i64().unwrap_or(0);
    let streak = if player_won { streak.max(0) + 1 } else { streak.min(0) - 1 };
    mem["Streak"] = json!(streak);
    mem["Seen"] = json!(day_of(now_ts));
    mem["Team"] = json!(team.iter().take(4).collect::<Vec<_>>());
    mem["Best"] = json!(strongest(db, player).await?);
    mem["Last"] = json!({"Mode": key, "Win": player_won, "At": now_ts});
    let games = n(&mem, "Games") + 1;
    mem["Games"] = json!(games);
    let trait_ = trait_of(&bot);
    let mut rng = Rng::new(bot.account, day_of(now_ts), 0x3A11 ^ (games as u64).wrapping_mul(0x9E37));
    if rng.unit() < mail_chance(trait_, player_won, streak, games) {
        send_mail(db, &bot, player, &mut mem, mode, player_won, now_ts, &mut rng).await?;
    }
    // A bot that may counter answers with a new team soon (see `refresh`).
    if player_won && counter_chance(bot.tier, trait_) > 0.0 {
        mem["Rev"] = json!(n(&mem, "Rev") + 1);
        mem["Rotate"] = json!(true);
    }
    store(db, bot.account, player, &mem).await?;
    let _ = s;
    Ok(())
}

/// Run `after_match` for a result that must never fail the match.
pub(crate) async fn after_match_quiet(db: &mut DbConn, s: &AppState, player: i64, bot: i64, mode: Mode, player_won: bool, team: &[i64]) {
    if let Err(e) = after_match(db, s, player, bot, mode, player_won, team).await {
        tracing::warn!(error = %e, "SPRK bots: memory of a match not saved");
    }
}

// ---- teams of the day -------------------------------------------------------

/// The counter a bot plays today, if it has reason, nerve and a pool for it.
pub(super) async fn plan(db: &mut DbConn, bot: &Bot, day: i64) -> Result<(u64, Option<Counter>)> {
    let (_, _, player) = super::bots::player(db).await?;
    if player == 0 { return Ok((0, None)); }
    let mem = recall(db, bot.account, player).await?;
    let rev = n(&mem, "Rev").max(0) as u64;
    let chance = counter_chance(bot.tier, trait_of(bot));
    if chance <= 0.0 || !beaten_by_player(&mem) { return Ok((rev, None)); }
    let mut rng = Rng::new(bot.account, day, 0xC0DE ^ rev.wrapping_mul(0x51ED));
    if rng.unit() >= chance { return Ok((rev, None)); }
    let team: Vec<i64> = mem["Team"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let Some(classes) = counter_classes(&team) else { return Ok((rev, None)) };
    Ok((rev, Some(Counter { classes, swaps: 1 + rng.below(2) })))
}

/// Bots that answered a defeat: draw their formations again (once each).
pub(crate) async fn refresh(s: &AppState) -> Result<usize> {
    let rows: Vec<(i64, i64, String)> = {
        let mut db = s.db.acquire().await?;
        crate::db::query_as("SELECT account_id,idx,data FROM extension_state WHERE kind=$1 AND idx>0 AND account_id IN (SELECT account_id FROM bot_accounts)")
            .bind(KIND).fetch_all(&mut *db).await?
    };
    let flagged: Vec<(i64, i64)> = rows.into_iter().filter(|(_, _, d)| d.contains("\"Rotate\":true")).map(|(b, p, _)| (b, p)).collect();
    if flagged.is_empty() { return Ok(0); }
    let list = { let mut db = s.db.acquire().await?; super::bots::bots(&mut db).await? };
    let mut done = 0;
    for (account, player) in flagged {
        let Some(bot) = list.iter().find(|b| b.account == account) else { continue };
        let mut tx = crate::database::begin(&s.db).await?;
        crate::postgres::lock_arena_queue(&mut tx).await?;
        super::bots::rotate(&mut tx, s, bot, super::bots::today()).await?;
        let mut mem = recall(&mut tx, account, player).await?;
        mem["Rotate"] = json!(false);
        store(&mut tx, account, player, &mem).await?;
        tx.commit().await?;
        done += 1;
    }
    Ok(done)
}

// ---- Solo ----------------------------------------------------------------

/// Heroes of a bot's pool a Solo opponent may be swapped to: counters to the
/// player's Hero when the bot remembers losing to it and dares, else a Hero
/// of the bot's favourite classes now and then. The caller keeps the best of
/// them that is not much weaker than the bot's usual pick.
pub(super) async fn solo_choices(db: &mut DbConn, bot: i64, player: i64, player_hero: i64, roll: u32) -> Result<Vec<i64>> {
    let list = super::bots::bots(db).await?;
    let Some(bot) = list.into_iter().find(|b| b.account == bot) else { return Ok(vec![]) };
    let mem = recall(db, bot.account, player).await?;
    let trait_ = trait_of(&bot);
    let unit = f64::from(roll % 1000) / 1000.0;
    let chance = counter_chance(bot.tier, trait_);
    if chance > 0.0 && beaten_by_player(&mem) && unit < chance {
        let team: Vec<i64> = mem["Team"].as_array().into_iter().flatten().filter_map(Value::as_i64).chain([player_hero]).collect();
        if let Some(classes) = counter_classes(&team) {
            let found: Vec<i64> = bot.pool.iter().copied().filter(|h| !super::bot_gear::avoids(bot.tier, *h) && meta(*h).is_some_and(|m| classes.contains(&m.class))).collect();
            if !found.is_empty() { return Ok(found); }
        }
    }
    let favourite: &[Class] = match trait_ {
        Trait::Hothead => &[Class::Warrior, Class::Assassin],
        Trait::TrashTalker => &[Class::Assassin, Class::Wizard],
        Trait::PvpLover => &[Class::Knight, Class::Archer],
        Trait::Diligent => &[Class::Knight, Class::Priest],
        Trait::Lazy => &[Class::Priest],
        _ => &[],
    };
    // Only a bot that has met the player picks by taste.
    if favourite.is_empty() || unit < 0.5 || n(&mem, "Games") == 0 { return Ok(vec![]); }
    Ok(bot.pool.iter().copied().filter(|h| !super::bot_gear::avoids(bot.tier, *h) && meta(*h).is_some_and(|m| favourite.contains(&m.class))).collect())
}

// ---- growth --------------------------------------------------------------

/// Pace of a personality's growth, in percent of a normal day.
pub(super) fn pace(trait_: Trait) -> i64 {
    match trait_ { Trait::Diligent => 150, Trait::Lazy => 60, Trait::PvpLover | Trait::GearLover | Trait::Enhancer => 110, _ => 100 }
}
/// Chance a growth day puts a new costume on a Hero.
pub(super) fn costume_rate(trait_: Trait) -> f64 {
    match trait_ { Trait::Collector => 0.3, Trait::Lazy => 0.08, _ => 0.15 }
}
/// How far ahead of the player's best Hero a tier may be before it slows down.
pub(super) fn lead_limit(tier: Tier) -> i64 {
    match tier { Tier::Weak => -2, Tier::Medium => 4, Tier::Strong => 10, Tier::Elite => 22 }
}
/// Pace in percent after the catch-up and the brake: a bot that fell more than
/// 12 levels short of where its tier stands (the player levelled up) grows
/// faster (weak and medium 1.75x, strong and elite 1.5x), and one that is more
/// than `lead_limit` ahead of the player grows at a quarter of the pace.
pub(super) fn adjusted_pace(tier: Tier, trait_: Trait, bot_best: i64, player_level: i64) -> i64 {
    let lead = bot_best - player_level;
    let limit = lead_limit(tier);
    let base = pace(trait_);
    if lead > limit { return base / 4; }
    if lead < limit - 12 {
        return base * if matches!(tier, Tier::Weak | Tier::Medium) { 175 } else { 150 } / 100;
    }
    base
}
/// A Hero's level target: the tier's cap (which follows the player) minus a
/// margin that closes by `pace` percent of a day per day of age.
pub(super) fn target_level(cap: i64, growth: i64, age: i64, pace_pct: i64, hero: i64) -> i64 {
    let days = age * growth * pace_pct / 100;
    (cap - 6 + days - (hero % 3)).clamp(1, cap)
}
/// Transcendence an early player cannot yet have chased: one step per 12 levels.
pub(super) fn transcend_limit(player_level: i64) -> i64 { (player_level / 12).max(0) }

pub(super) fn trait_for(bot: &Bot) -> Trait { trait_of(bot) }

#[cfg(test)]
#[path = "bot_mind_tests.rs"]
mod tests;
