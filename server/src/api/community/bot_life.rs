//! SPRK smart bots (B1): personalities, play schedule and Guild chat.
//!
//! Every bot has a profile (`BotProfiles.json`: trait, play hours in Vietnam
//! time, voice) and plays in its hours. A "session" picks one action by the
//! trait's weights (never the same as the last one, redrawn when it cannot be
//! done) and does it for real, through the server's own rules; only after it
//! succeeded may the bot say something about it (`BotDialogues.json`, with
//! the real item, floor, stage, boss, rank filled in).
//!
//! | Action  | What really happens                                                  |
//! |---------|----------------------------------------------------------------------|
//! | Tower   | 1-3 floors more in the bot's own tower record, under a tier ceiling  |
//! | Map     | one story-stage clear in `campaign_progress`, the stage's gold paid  |
//! | Enhance | an awakening roll (`EquipAwakenRatio`): one worn piece gains a star  |
//! | Duel    | one Arena match against another bot, scored like a player's match    |
//! | Boss    | a World Boss attempt; spoken of only when it beat the bot's best     |
//! | Gear    | tells of a piece the daily gear update really put on                 |
//! | Costume | a catalog costume put on a Hero through `check_costume`              |
//! | Guild   | a fund contribution and/or a Raid hit through the guild's own code   |
//! | Greet   | says hello (nothing claimed)                                         |
//! | Mail    | a friendly bot mails the player a greeting, no gift, once a week     |
//!
//! Time runs by Vietnam hours (UTC+7): `bot_sim` (account 0) keeps the last
//! simulated hour. A start catches up the hours since, at most seven days;
//! only the newest `MAX_LINES` lines are written to the Guild chat, stamped
//! with the hour the bot played, and each guild keeps its newest
//! `KEEP_CHAT` lines (a bot's older lines go, a member's never).
//! Everything is stored in existing tables (`extension_state`, `battle_state`,
//! `campaign_progress`, `arena_scores`, `chat_messages`, `mails`); no hidden
//! stats are given to bots.
use super::*;
use super::bots::{Bot, Rng, Tier};
use super::{bot_gear, bot_guilds};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const PROFILES: &str = include_str!("../../../tables/BotProfiles.json");
pub(super) const DIALOGUES: &str = include_str!("../../../tables/BotDialogues.json");
const NAMES: &str = include_str!("../../../tables/BotNames.json");

const VN_OFFSET: i64 = 7 * 3600;
const FIRST_RUN_HOURS: i64 = 24;
const MAX_CATCH_UP_HOURS: i64 = 7 * 24;
const MAX_LINES: usize = 15;
const KEEP_CHAT: i64 = 50;
const REMEMBER_LINES: usize = 8;
const MAX_NEWS: usize = 3;
/// The 80-floor tower the bots climb (Tower table row 21).
const TOWER: i64 = 21;
const MAIL_GAP_DAYS: i64 = 7;
const MAX_STAR: i64 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(super) enum Trait {
    Diligent, Lazy, PvpLover, GuildLover, Collector, Hothead, Friendly, GearLover, Enhancer, TrashTalker, WorldBossLover, TowerClimber, MapFarmer,
}
impl Trait {
    fn parse(v: &str) -> Option<Trait> {
        Some(match v {
            "diligent" => Trait::Diligent, "lazy" => Trait::Lazy, "pvp_lover" => Trait::PvpLover, "guild_lover" => Trait::GuildLover,
            "collector" => Trait::Collector, "hothead" => Trait::Hothead, "friendly" => Trait::Friendly, "gear_lover" => Trait::GearLover,
            "enhancer" => Trait::Enhancer, "trash_talker" => Trait::TrashTalker, "world_boss_lover" => Trait::WorldBossLover,
            "tower_climber" => Trait::TowerClimber, "map_farmer" => Trait::MapFarmer,
            _ => return None,
        })
    }
    pub(super) fn key(self) -> &'static str {
        match self {
            Trait::Diligent => "diligent", Trait::Lazy => "lazy", Trait::PvpLover => "pvp_lover", Trait::GuildLover => "guild_lover",
            Trait::Collector => "collector", Trait::Hothead => "hothead", Trait::Friendly => "friendly", Trait::GearLover => "gear_lover",
            Trait::Enhancer => "enhancer", Trait::TrashTalker => "trash_talker", Trait::WorldBossLover => "world_boss_lover",
            Trait::TowerClimber => "tower_climber", Trait::MapFarmer => "map_farmer",
        }
    }
    /// Chance that an hour inside a play window is really played.
    fn session_chance(self) -> f64 {
        match self { Trait::Lazy => 0.4, Trait::Diligent => 0.95, _ => 0.75 }
    }
    fn actions_per_session(self) -> usize { if self == Trait::Diligent { 2 } else { 1 } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(super) enum Action { Tower, Map, Enhance, Duel, Boss, Gear, Costume, Guild, Greet, Mail, Rest }
const ACTIONS: [Action; 11] = [Action::Tower, Action::Map, Action::Enhance, Action::Duel, Action::Boss, Action::Gear, Action::Costume,
    Action::Guild, Action::Greet, Action::Mail, Action::Rest];
impl Action {
    fn key(self) -> &'static str {
        match self {
            Action::Tower => "tower", Action::Map => "map", Action::Enhance => "enhance", Action::Duel => "duel", Action::Boss => "boss",
            Action::Gear => "gear", Action::Costume => "costume", Action::Guild => "guild", Action::Greet => "greet", Action::Mail => "mail",
            Action::Rest => "rest",
        }
    }
}

/// Weights of the actions for a trait, in `ACTIONS` order. The trait's own
/// action dominates but never alone: every bot sometimes does something else.
pub(super) fn weights(t: Trait) -> [u32; 11] {
    //            Tower Map Enh Duel Boss Gear Cost Guild Greet Mail Rest
    let mut w = [6, 6, 5, 6, 6, 3, 3, 6, 6, 0, 12];
    let set = |w: &mut [u32; 11], a: Action, v: u32| { w[ACTIONS.iter().position(|x| *x == a).unwrap()] = v; };
    match t {
        Trait::Diligent => w = [10, 10, 8, 9, 9, 5, 4, 12, 6, 0, 3],
        Trait::Lazy => w = [3, 3, 2, 3, 3, 2, 2, 3, 8, 0, 45],
        Trait::PvpLover => set(&mut w, Action::Duel, 45),
        Trait::GuildLover => set(&mut w, Action::Guild, 42),
        Trait::Collector => set(&mut w, Action::Costume, 40),
        Trait::Hothead => set(&mut w, Action::Duel, 38),
        Trait::Friendly => { set(&mut w, Action::Guild, 22); set(&mut w, Action::Greet, 22); set(&mut w, Action::Mail, 8); }
        Trait::GearLover => set(&mut w, Action::Gear, 42),
        Trait::Enhancer => set(&mut w, Action::Enhance, 42),
        Trait::TrashTalker => { set(&mut w, Action::Duel, 34); set(&mut w, Action::Greet, 12); }
        Trait::WorldBossLover => set(&mut w, Action::Boss, 45),
        Trait::TowerClimber => set(&mut w, Action::Tower, 45),
        Trait::MapFarmer => set(&mut w, Action::Map, 45),
    }
    w
}

pub(super) struct Profile { pub(super) trait_: Trait, pub(super) hours: Vec<(i64, i64)>, pub(super) voice: String, pub(super) class: i64 }

#[derive(Default)]
struct Block { common: Vec<String>, traits: HashMap<String, Vec<String>> }
struct Situation { said: Block, lost: Block }
struct Dialogues { situations: HashMap<String, Situation>, endings: HashMap<String, Vec<String>>, mail_titles: Vec<String>, mail_bodies: Vec<String> }
#[derive(Default)]
struct Names { heroes: HashMap<i64, String>, items: HashMap<i64, String>, bosses: HashMap<i64, String>, chapters: HashMap<i64, String> }
pub(super) struct Life { pub(super) profiles: HashMap<i64, Profile>, dialogues: Dialogues, names: Names }

fn strings(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect() }
fn block(v: &Value) -> Block {
    Block {
        common: strings(&v["common"]),
        traits: v["traits"].as_object().into_iter().flatten().map(|(k, l)| (k.clone(), strings(l))).collect(),
    }
}
fn names_of(v: &Value) -> HashMap<i64, String> {
    v.as_object().into_iter().flatten().filter_map(|(k, t)| Some((k.parse().ok()?, t.as_str()?.to_owned()))).collect()
}

fn load() -> Result<Life> {
    let profiles = parse::<Value>(PROFILES)?["Profiles"].as_array().into_iter().flatten().filter_map(|p| {
        let hours = p["play_hours"].as_array()?.iter().filter_map(|w| Some((w[0].as_i64()?, w[1].as_i64()?))).collect();
        Some((p["slot"].as_i64()?, Profile {
            trait_: Trait::parse(p["trait"].as_str()?)?, hours,
            voice: p["voice_style"].as_str().unwrap_or("dieu_dam").to_owned(), class: p["preferred_archetype"].as_i64().unwrap_or(0),
        }))
    }).collect();
    let d: Value = parse(DIALOGUES)?;
    let situations = d["Situations"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), Situation { said: block(v), lost: block(&v["lost"]) })).collect();
    let endings = d["Endings"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), strings(v))).collect();
    let dialogues = Dialogues { situations, endings, mail_titles: strings(&d["Mail"]["titles"]), mail_bodies: strings(&d["Mail"]["bodies"]) };
    let nm: Value = parse(NAMES)?;
    let names = Names { heroes: names_of(&nm["heroes"]), items: names_of(&nm["items"]), bosses: names_of(&nm["bosses"]), chapters: names_of(&nm["chapters"]) };
    Ok(Life { profiles, dialogues, names })
}

pub(super) fn life() -> &'static Life {
    static LIFE: OnceLock<Life> = OnceLock::new();
    LIFE.get_or_init(|| load().expect("BotProfiles.json, BotDialogues.json and BotNames.json are valid"))
}

// ---- time --------------------------------------------------------------

/// Hours since the epoch in Vietnam time (UTC+7).
pub(super) fn hour_index(ts: i64) -> i64 { (ts + VN_OFFSET).div_euclid(3600) }
fn hour_start(h: i64) -> i64 { h * 3600 - VN_OFFSET }
/// Hour of the Vietnamese day, 0-23.
pub(super) fn hour_of_day(h: i64) -> i64 { h.rem_euclid(24) }

pub(super) fn plays(profile: &Profile, hour: i64) -> bool {
    let hod = hour_of_day(hour);
    profile.hours.iter().any(|(a, b)| (*a..*b).contains(&hod))
}

// ---- memory ------------------------------------------------------------

async fn memory(db: &mut DbConn, bot: i64) -> Result<Value> {
    let v = crate::api::extensions::get(db, bot, "bot_memory", 0).await?;
    Ok(if v.is_object() { v } else { json!({}) })
}
async fn remember(db: &mut DbConn, bot: i64, v: &Value) -> Result<()> { crate::api::extensions::put(db, bot, "bot_memory", 0, v).await }

/// The daily gear update put `worn` on `bot`: keep the best pieces to tell
/// about (a gear lover does, later, when it plays).
pub(super) async fn gear_news(db: &mut DbConn, bot: &Bot, worn: &[bot_gear::Worn], day: i64) -> Result<()> {
    if worn.is_empty() { return Ok(()); }
    let mut mem = memory(db, bot.account).await?;
    let mut news: Vec<Value> = mem["News"].as_array().cloned().unwrap_or_default();
    for w in worn {
        news.push(json!({"Hero": w.hero, "Item": w.item, "Star": w.star, "Tier": w.tier, "Grade": w.grade, "Day": day}));
    }
    // Best first (gear tier, grade, star), the newest among equals.
    news.sort_by_key(|v| std::cmp::Reverse((n(v, "Tier"), n(v, "Grade"), n(v, "Star"), n(v, "Day"))));
    news.truncate(MAX_NEWS);
    mem["News"] = json!(news);
    remember(db, bot.account, &mem).await
}

// ---- lines -------------------------------------------------------------

pub(super) type Vars = Vec<(&'static str, String)>;
struct Speech { situation: &'static str, lost: bool, vars: Vars }
/// An action that was really done; `speech` when it is worth telling.
struct Done { speech: Option<Speech> }
impl Done {
    fn quiet() -> Option<Done> { Some(Done { speech: None }) }
    fn says(situation: &'static str, vars: Vars) -> Option<Done> { Some(Done { speech: Some(Speech { situation, lost: false, vars }) }) }
}

/// A line to write in a guild's chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Line { pub(super) guild: i64, pub(super) sender: i64, pub(super) text: String, pub(super) at: i64 }

pub(super) fn fill(template: &str, vars: &Vars) -> Option<String> {
    let mut out = template.to_owned();
    for (k, v) in vars { out = out.replace(&format!("{{{k}}}"), v); }
    (!out.contains('{')).then_some(out)
}

/// Pick a line for `trait_`: its own lines count three times, common ones once;
/// lines the bot said lately (`recent`) and lines that need a value that is
/// missing are left out.
pub(super) fn choose(life: &Life, situation: &str, lost: bool, trait_: Trait, vars: &Vars, recent: &[String], rng: &mut Rng) -> Option<String> {
    let sit = life.dialogues.situations.get(situation)?;
    let block = if lost && !sit.lost.common.is_empty() { &sit.lost } else { &sit.said };
    let mut pool: Vec<(String, usize)> = vec![];
    for t in &block.common { pool.push((t.clone(), 1)); }
    for t in block.traits.get(trait_.key()).into_iter().flatten() { pool.push((t.clone(), 3)); }
    let mut filled: Vec<(String, usize)> = pool.into_iter().filter_map(|(t, w)| Some((fill(&t, vars)?, w))).collect();
    let fresh: Vec<(String, usize)> = filled.iter().filter(|(t, _)| !recent.contains(t)).cloned().collect();
    if !fresh.is_empty() { filled = fresh; }
    let total: usize = filled.iter().map(|(_, w)| w).sum();
    if total == 0 { return None; }
    let mut roll = rng.below(total);
    for (text, w) in filled {
        if roll < w { return Some(text); }
        roll -= w;
    }
    None
}

/// The voice of a bot: now and then the closing punctuation turns into its
/// own ending.
pub(super) fn style(life: &Life, voice: &str, text: String, rng: &mut Rng) -> String {
    let Some(ends) = life.dialogues.endings.get(voice).filter(|e| !e.is_empty()) else { return text };
    if rng.unit() >= 0.45 || !(text.ends_with('.') || text.ends_with('!')) { return text; }
    let mut text = text;
    text.pop();
    text.push_str(&ends[rng.below(ends.len())]);
    text
}

fn thousands(v: i64) -> String {
    let digits = v.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 { out.push('.'); }
        out.push(c);
    }
    if v < 0 { format!("-{out}") } else { out }
}

fn item_name(life: &Life, item: i64) -> String { life.names.items.get(&item).cloned().unwrap_or_else(|| "trang bị mới".to_owned()) }
pub(super) fn hero_name(life: &Life, hero: i64) -> String { life.names.heroes.get(&hero).cloned().unwrap_or_else(|| "anh hùng".to_owned()) }
fn stage_name(life: &Life, chapter: i64, dungeon: i64) -> String {
    match life.names.chapters.get(&chapter) {
        Some(name) => format!("{name} {chapter}-{dungeon}"),
        None => format!("Chương {chapter}-{dungeon}"),
    }
}
/// "bậc 7 3 sao": the gear tier and the awakening stars of a piece.
fn stat_text(tier: i64, star: i64) -> String {
    let base = if tier >= 10 { "vũ khí riêng".to_owned() } else { format!("bậc {tier}") };
    if star > 0 { format!("{base} {star} sao") } else { base }
}

// ---- actions -----------------------------------------------------------

struct Env<'a> {
    s: &'a AppState,
    life: &'static Life,
    gear: &'a bot_gear::Gear,
    /// `bot_gear::pve_factors` of the run.
    pve: &'a HashMap<i64, f64>,
    /// The player the bots address: account, nick, guild.
    player: Option<(i64, String, i64)>,
    day: i64,
    mail_ok: bool,
}

fn tier_ceiling_floor(t: Tier) -> i64 { match t { Tier::Weak => 20, Tier::Medium => 40, Tier::Strong => 60, Tier::Elite => 80 } }
fn tier_ceiling_chapter(t: Tier) -> i64 { match t { Tier::Weak => 3, Tier::Medium => 6, Tier::Strong => 9, Tier::Elite => 11 } }
fn tier_ceiling_star(t: Tier) -> i64 { match t { Tier::Weak => 2, Tier::Medium => 3, Tier::Strong | Tier::Elite => MAX_STAR } }

async fn guild_of(db: &mut DbConn, account: i64) -> Result<i64> {
    Ok(crate::db::query_scalar("SELECT guild_id FROM guild_members WHERE account_id=$1").bind(account).fetch_optional(&mut *db).await?.unwrap_or(0))
}
async fn guild_name(db: &mut DbConn, guild: i64) -> Result<String> {
    Ok(crate::db::query_scalar("SELECT name FROM guilds WHERE guild_id=$1").bind(guild).fetch_optional(&mut *db).await?.unwrap_or_else(|| "guild".to_owned()))
}

async fn tower(db: &mut DbConn, env: &Env<'_>, bot: &Bot, rng: &mut Rng) -> Result<Option<Done>> {
    let power = super::bots::team_power(db, env.gear, bot.account, 0).await.unwrap_or(1.0);
    let strength = power / (power + 3000.0);
    let steps = 1 + i64::from(rng.unit() < strength * 1.4) + i64::from(rng.unit() < strength * 0.7);
    let cap = (tier_ceiling_floor(bot.tier) + (env.day - bot.born).max(0) / 2).min(80);
    let Some((_, to)) = crate::api::battle::bot_tower_climb(db, env.s, bot.account, TOWER, steps, cap).await? else { return Ok(None) };
    Ok(Done::says("tower_climb", vec![("floor", to.to_string())]))
}

async fn map(db: &mut DbConn, env: &Env<'_>, bot: &Bot, rng: &mut Rng) -> Result<Option<Done>> {
    let ceiling = tier_ceiling_chapter(bot.tier);
    let Some(clear) = crate::api::battle::bot_map_clear(db, env.s, bot.account, ceiling, rng.below(5)).await? else { return Ok(None) };
    if clear.gold <= 0 { return Ok(Done::quiet()); }
    Ok(Done::says("map_farm", vec![("stage", stage_name(env.life, clear.chapter, clear.dungeon)), ("gold", thousands(clear.gold))]))
}

async fn enhance(db: &mut DbConn, env: &Env<'_>, bot: &Bot, rng: &mut Rng) -> Result<Option<Done>> {
    let cap = tier_ceiling_star(bot.tier);
    let rows: Vec<(i64, i64, i64, i64)> = crate::db::query_as("SELECT e.slot_index,e.item_index,e.star,COALESCE(e.upgrade_star_fail_bonus,0) FROM heroes h JOIN equip_items e ON e.account_id=h.account_id AND e.slot_index IN (h.equip_item_slot_index_1,h.equip_item_slot_index_2,h.equip_item_slot_index_3,h.equip_item_slot_index_4) WHERE h.account_id=$1 ORDER BY e.slot_index")
        .bind(bot.account).fetch_all(&mut *db).await?;
    // Ordinary gear only: a unique weapon follows its Hero's level.
    let fit: Vec<&(i64, i64, i64, i64)> = rows.iter().filter(|(_, item, star, _)| *star < cap && env.gear.is_ordinary(*item)).collect();
    if fit.is_empty() { return Ok(None); }
    let &(slot, item, star, bonus) = fit[rng.below(fit.len())];
    let ratios: Vec<&Value> = env.s.tables.extensions.rows("EquipAwakenRatio").iter().filter(|r| n(r, "Star") == star + 1).collect();
    let row = ratios.iter().filter(|r| n(r, "SuccessRatio") >= 50).min_by_key(|r| n(r, "AwakenPoint"))
        .or_else(|| ratios.iter().max_by_key(|r| n(r, "SuccessRatio")));
    let Some(row) = row else { return Ok(None) };
    if (rng.below(100) as i64) < n(row, "SuccessRatio") + bonus {
        crate::db::query("UPDATE equip_items SET star=star+1,upgrade_star_fail_bonus=0 WHERE account_id=$1 AND slot_index=$2")
            .bind(bot.account).bind(slot).execute(&mut *db).await?;
        let tier = env.gear.tier_of(item);
        return Ok(Done::says("enhance_success", vec![("item", item_name(env.life, item)), ("stat", stat_text(tier, star + 1))]));
    }
    crate::db::query("UPDATE equip_items SET upgrade_star_fail_bonus=upgrade_star_fail_bonus+$1 WHERE account_id=$2 AND slot_index=$3")
        .bind(n(row, "FailBonusRatio")).bind(bot.account).bind(slot).execute(&mut *db).await?;
    Ok(Done::quiet())
}

/// Position in a league: 1 + the accounts with a higher score.
async fn arena_rank(db: &mut DbConn, kind: i64, season: i64, score: i64) -> Result<i64> {
    let above: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM arena_scores WHERE kind=$1 AND season=$2 AND score>$3").bind(kind).bind(season).bind(score).fetch_one(&mut *db).await?;
    Ok(above + 1)
}

/// What a duel changed, for the bot that started it.
pub(super) struct Duel { pub(super) won: bool, pub(super) opponent: i64, pub(super) rank_before: i64, pub(super) rank_after: i64 }

/// One Arena (Victory league) match against another bot: won with probability
/// p²/(p²+q²) by team power, scored like a player's match. None when the bot
/// or every other bot has no formation or score this season.
pub(super) async fn duel_match(db: &mut DbConn, s: &AppState, gear: &bot_gear::Gear, bot: &Bot, rng: &mut Rng) -> Result<Option<Duel>> {
    let (kind, season) = (0, arena::season(s).0);
    let (win, loss) = (settings(s, "ArenaWinScore", 20), settings(s, "ArenaLossScore", 10));
    let mine: Option<i64> = crate::db::query_scalar("SELECT score FROM arena_scores WHERE account=$1 AND kind=$2 AND season=$3").bind(bot.account).bind(kind).bind(season).fetch_optional(&mut *db).await?;
    let Some(mine) = mine else { return Ok(None) };
    let near: Vec<i64> = crate::db::query_scalar("SELECT q.account FROM arena_scores q JOIN bot_accounts b ON b.account_id=q.account WHERE q.kind=$1 AND q.season=$2 AND q.account!=$3 ORDER BY ABS(q.score-$4),b.slot LIMIT 8")
        .bind(kind).bind(season).bind(bot.account).bind(mine).fetch_all(&mut *db).await?;
    if near.is_empty() { return Ok(None); }
    let opponent = near[rng.below(near.len())];
    let (Ok(pa), Ok(pb)) = (super::bots::team_power(db, gear, bot.account, kind).await, super::bots::team_power(db, gear, opponent, kind).await) else { return Ok(None) };
    let rank_before = arena_rank(db, kind, season, mine).await?;
    let won = rng.unit() < pa * pa / (pa * pa + pb * pb);
    for (account, delta, w, l) in [(bot.account, if won { win } else { -loss }, i64::from(won), i64::from(!won)),
                                   (opponent, if won { -loss } else { win }, i64::from(!won), i64::from(won))] {
        crate::db::query("UPDATE arena_scores SET score=MAX(0,score+$1),wins=wins+$2,losses=losses+$3 WHERE account=$4 AND kind=$5 AND season=$6")
            .bind(delta).bind(w).bind(l).bind(account).bind(kind).bind(season).execute(&mut *db).await?;
    }
    let after: i64 = crate::db::query_scalar("SELECT score FROM arena_scores WHERE account=$1 AND kind=$2 AND season=$3").bind(bot.account).bind(kind).bind(season).fetch_one(&mut *db).await?;
    let rank_after = arena_rank(db, kind, season, after).await?;
    Ok(Some(Duel { won, opponent, rank_before, rank_after }))
}

async fn duel(db: &mut DbConn, env: &Env<'_>, bot: &Bot, mem: &mut Value, rng: &mut Rng) -> Result<Option<Done>> {
    let Some(d) = duel_match(db, env.s, env.gear, bot, rng).await? else { return Ok(None) };
    mem["Lost"] = json!(!d.won);
    let player = env.player.as_ref().map(|p| p.1.clone()).unwrap_or_default();
    let mut vars: Vars = vec![("rank", d.rank_after.to_string())];
    if !player.is_empty() { vars.push(("player", player)); }
    if !d.won { return Ok(Some(Done { speech: Some(Speech { situation: "trash_talk", lost: true, vars }) })); }
    // Climbing says "rank up"; a win without climbing is a boast.
    let situation = if d.rank_after < d.rank_before { "rank_up" } else { "trash_talk" };
    Ok(Done::says(situation, vars))
}

async fn best_boss_score(db: &mut DbConn, id: i64, season: i64, account: i64) -> Result<i64> {
    Ok(crate::db::query_scalar("SELECT COALESCE(MAX(score),0) FROM battle_scores WHERE family='world_boss' AND boss=$1 AND season=$2 AND account=$3")
        .bind(id).bind(season).bind(account).fetch_one(&mut *db).await?)
}

async fn boss(db: &mut DbConn, env: &Env<'_>, bot: &Bot, rng: &mut Rng) -> Result<Option<Done>> {
    let Some((_, _, player)) = env.player else { return Ok(None) };
    let Ok((id, season, best)) = crate::api::battle::world_boss_target(db, env.s, player).await else { return Ok(None) };
    let before = best_boss_score(db, id, season, bot.account).await?;
    let power = super::bots::team_power(db, env.gear, bot.account, 0).await.unwrap_or(1.0);
    let base = if best > 0 { best as f64 * bot.tier.boss() * bot_gear::pve_factor(env.pve, bot.account) } else { power * 2500.0 };
    let damage = (base * (0.85 + rng.unit() * 0.45)) as i64;
    crate::api::battle::bot_world_boss_score(db, id, season, bot.account, damage, 60 + rng.below(120) as i64).await?;
    let after = best_boss_score(db, id, season, bot.account).await?;
    if after <= before { return Ok(Done::quiet()); }
    let above: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM (SELECT MAX(score) m FROM battle_scores WHERE family='world_boss' AND boss=$1 AND season=$2 GROUP BY account) WHERE m>$3")
        .bind(id).bind(season).bind(after).fetch_one(&mut *db).await?;
    let boss = env.life.names.bosses.get(&id).cloned().unwrap_or_else(|| "Boss Thế giới".to_owned());
    Ok(Done::says("world_boss", vec![("boss", boss), ("rank", (above + 1).to_string())]))
}

async fn gear_action(db: &mut DbConn, env: &Env<'_>, bot: &Bot, mem: &mut Value) -> Result<Option<Done>> {
    let mut news: Vec<Value> = mem["News"].as_array().cloned().unwrap_or_default();
    if news.is_empty() { return Ok(None); }
    let first = news.remove(0);
    mem["News"] = json!(news);
    // Still worn? The daily update may have replaced it by now.
    let worn: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM heroes h JOIN equip_items e ON e.account_id=h.account_id AND e.slot_index IN (h.equip_item_slot_index_1,h.equip_item_slot_index_2,h.equip_item_slot_index_3,h.equip_item_slot_index_4,h.equip_item_slot_index_6) WHERE h.account_id=$1 AND h.hero_index=$2 AND e.item_index=$3)")
        .bind(bot.account).bind(n(&first, "Hero")).bind(n(&first, "Item")).fetch_one(&mut *db).await?;
    if !worn { return Ok(None); }
    Ok(Done::says("vip_gear", vec![("item", item_name(env.life, n(&first, "Item"))), ("stat", stat_text(n(&first, "Tier"), n(&first, "Star"))),
        ("hero", hero_name(env.life, n(&first, "Hero")))]))
}

async fn costume(db: &mut DbConn, env: &Env<'_>, bot: &Bot, rng: &mut Rng) -> Result<Option<Done>> {
    let Some((hero, _)) = super::bots::new_costume(db, env.s, bot, rng).await? else { return Ok(None) };
    Ok(Done::says("new_costume", vec![("hero", hero_name(env.life, hero))]))
}

async fn guild_action(db: &mut DbConn, env: &Env<'_>, bot: &Bot, rng: &mut Rng) -> Result<Option<Done>> {
    let Ok((g, _)) = guild::membership(db, bot.account).await else { return Ok(None) };
    crate::postgres::lock_guild(db, g).await?;
    let hits = if rng.unit() < 0.6 { bot_guilds::raid(db, env.s, bot, g, env.day, rng, bot_gear::pve_factor(env.pve, bot.account)).await? } else { 0 };
    let gave = bot_guilds::contribute_once(db, env.s, bot).await?;
    let vars: Vars = vec![("guild", guild_name(db, g).await?)];
    if hits > 0 { return Ok(Done::says("guild_boss", vars)); }
    if gave { return Ok(Done::says("guild_donate", vars)); }
    Ok(None)
}

async fn greet(db: &mut DbConn, env: &Env<'_>, bot: &Bot) -> Result<Option<Done>> {
    let g = guild_of(db, bot.account).await?;
    if g == 0 { return Ok(None); }
    let mut vars: Vars = vec![("guild", guild_name(db, g).await?)];
    if let Some((_, nick, pg)) = &env.player { if *pg == g { vars.push(("player", nick.clone())); } }
    Ok(Done::says("guild_greet", vars))
}

/// A friendly bot mails the player in its guild a greeting: no gift, and the
/// whole bot population sends one at most every `MAIL_GAP_DAYS` days.
async fn mail(db: &mut DbConn, env: &Env<'_>, bot: &Bot, at: i64, rng: &mut Rng) -> Result<Option<Done>> {
    let Some((player, nick, pg)) = &env.player else { return Ok(None) };
    let g = guild_of(db, bot.account).await?;
    if !env.mail_ok || g == 0 || g != *pg { return Ok(None); }
    let d = &env.life.dialogues;
    if d.mail_titles.is_empty() || d.mail_bodies.is_empty() { return Ok(None); }
    let sender: String = crate::db::query_scalar("SELECT nick FROM accounts WHERE account_id=$1").bind(bot.account).fetch_one(&mut *db).await?;
    let vars: Vars = vec![("nick", sender.clone()), ("player", nick.clone()), ("guild", guild_name(db, g).await?)];
    let (Some(title), Some(body)) = (fill(&d.mail_titles[rng.below(d.mail_titles.len())], &vars), fill(&d.mail_bodies[rng.below(d.mail_bodies.len())], &vars)) else { return Ok(None) };
    crate::db::query("INSERT INTO mails(account_id,sender,title,content,reward_items,reward_currencies,created_at,expires_at) VALUES($1,$2,$3,$4,'[]','[]',$5,$6)")
        .bind(player).bind(sender).bind(title).bind(body).bind(time(at)).bind(time(at + 14 * 86400)).execute(&mut *db).await?;
    Ok(Done::quiet())
}

// ---- sessions ----------------------------------------------------------

/// Draw an action by weight, leaving out `skip` (the rest are weights of 0).
pub(super) fn pick(weights: &[u32; 11], rng: &mut Rng) -> Action {
    let total: u32 = weights.iter().sum();
    if total == 0 { return Action::Rest; }
    let mut roll = rng.below(total as usize) as u32;
    for (a, w) in ACTIONS.iter().zip(weights) {
        if roll < *w { return *a; }
        roll -= w;
    }
    Action::Rest
}

/// One play session of `bot` in hour `hour`: what it did (for tests) and the
/// line it wants to say.
pub(super) struct Played { pub(super) action: Action, pub(super) line: Option<Line> }

async fn do_action(db: &mut DbConn, env: &Env<'_>, bot: &Bot, action: Action, mem: &mut Value, at: i64, rng: &mut Rng) -> Result<Option<Done>> {
    match action {
        Action::Tower => tower(db, env, bot, rng).await,
        Action::Map => map(db, env, bot, rng).await,
        Action::Enhance => enhance(db, env, bot, rng).await,
        Action::Duel => duel(db, env, bot, mem, rng).await,
        Action::Boss => boss(db, env, bot, rng).await,
        Action::Gear => gear_action(db, env, bot, mem).await,
        Action::Costume => costume(db, env, bot, rng).await,
        Action::Guild => guild_action(db, env, bot, rng).await,
        Action::Greet => greet(db, env, bot).await,
        Action::Mail => mail(db, env, bot, at, rng).await,
        Action::Rest => Ok(Done::quiet()),
    }
}

/// The action an action's trait cares for most (what it brags about willingly).
fn favourite(t: Trait) -> Option<Action> {
    Some(match t {
        Trait::PvpLover | Trait::Hothead | Trait::TrashTalker => Action::Duel,
        Trait::GuildLover => Action::Guild, Trait::Collector => Action::Costume, Trait::Friendly => Action::Greet,
        Trait::GearLover => Action::Gear, Trait::Enhancer => Action::Enhance, Trait::WorldBossLover => Action::Boss,
        Trait::TowerClimber => Action::Tower, Trait::MapFarmer => Action::Map,
        Trait::Diligent | Trait::Lazy => return None,
    })
}

async fn session(db: &mut DbConn, env: &Env<'_>, bot: &Bot, profile: &Profile, at: i64, rng: &mut Rng) -> Result<Vec<Played>> {
    let mut mem = memory(db, bot.account).await?;
    let mut out = vec![];
    for _ in 0..profile.trait_.actions_per_session() {
        let mut w = weights(profile.trait_);
        let last = mem["Last"].as_str().unwrap_or("");
        // Not the same thing twice in a row; a bot that just lost wants a rematch.
        if let Some(i) = ACTIONS.iter().position(|a| a.key() == last) { if ACTIONS[i] != Action::Rest { w[i] = 0; } }
        let duel_slot = ACTIONS.iter().position(|a| *a == Action::Duel).unwrap();
        if mem["Lost"] == true && w[duel_slot] > 0 && profile.trait_ == Trait::Hothead { w[duel_slot] *= 4; }
        let gear_slot = ACTIONS.iter().position(|a| *a == Action::Gear).unwrap();
        if mem["News"].as_array().map_or(true, |n| n.is_empty()) { w[gear_slot] = 0; }
        let mail_slot = ACTIONS.iter().position(|a| *a == Action::Mail).unwrap();
        if !env.mail_ok { w[mail_slot] = 0; }
        let mut done = None;
        let mut action = Action::Rest;
        for _ in 0..4 {
            action = pick(&w, rng);
            if action == Action::Rest { break; }
            if let Some(d) = do_action(db, env, bot, action, &mut mem, at, rng).await? { done = Some(d); break; }
            // Could not be done now: draw something else.
            let i = ACTIONS.iter().position(|a| *a == action).unwrap();
            w[i] = 0;
        }
        if done.is_none() { action = Action::Rest; }
        mem["Last"] = json!(action.key());
        let mut line = None;
        if let Some(Done { speech: Some(sp) }) = done {
            let favourite = favourite(profile.trait_) == Some(action);
            if rng.unit() < if favourite { 0.9 } else { 0.55 } {
                let recent: Vec<String> = strings(&mem["Lines"]);
                if let Some(text) = choose(env.life, sp.situation, sp.lost, profile.trait_, &sp.vars, &recent, rng) {
                    let text = style(env.life, &profile.voice, text, rng);
                    let guild = guild_of(db, bot.account).await?;
                    if guild > 0 {
                        let mut lines = recent;
                        lines.push(text.clone());
                        if lines.len() > REMEMBER_LINES { lines.remove(0); }
                        mem["Lines"] = json!(lines);
                        line = Some(Line { guild, sender: bot.account, text, at });
                    }
                }
            }
        }
        if action == Action::Mail { mem["Mailed"] = json!(env.day); }
        out.push(Played { action, line });
    }
    remember(db, bot.account, &mem).await?;
    Ok(out)
}

// ---- the simulation ----------------------------------------------------

/// The player the bots speak to: the non-bot account with the highest team
/// level, its nick and guild.
async fn player_info(db: &mut DbConn) -> Result<Option<(i64, String, i64)>> {
    let (_, _, account) = super::bots::player(db).await?;
    if account == 0 { return Ok(None); }
    let nick: String = crate::db::query_scalar("SELECT nick FROM accounts WHERE account_id=$1").bind(account).fetch_one(&mut *db).await?;
    Ok(Some((account, nick, guild_of(db, account).await?)))
}

/// Simulate the Vietnam hours from `start` to `end` (inclusive) for `list`:
/// sessions run for real, one transaction per hour. Returns the lines the bots
/// wanted to say, oldest first.
pub(super) async fn simulate(s: &AppState, list: &[Bot], start: i64, end: i64, mut mail_ok: bool) -> Result<(Vec<Line>, bool)> {
    let life = life();
    let gear = bot_gear::Gear::load(s);
    let day = super::bots::today();
    let player = { let mut db = s.db.acquire().await?; player_info(&mut db).await? };
    let pve = { let mut db = s.db.acquire().await?; bot_gear::pve_factors(&mut db, &gear).await? };
    let mut lines = vec![];
    let now = now();
    for hour in start..=end {
        let mut tx = crate::database::begin(&s.db).await?;
        crate::postgres::lock_arena_queue(&mut tx).await?;
        for bot in list.iter().filter(|b| !b.pool.is_empty()) {
            let Some(profile) = life.profiles.get(&bot.slot) else { continue };
            let mut rng = Rng::new(bot.account, hour, 0x11FE);
            if !plays(profile, hour) || rng.unit() >= profile.trait_.session_chance() { continue; }
            let at = (hour_start(hour) + 60 + rng.below(3500) as i64).min(now);
            let env = Env { s, life, gear: &gear, pve: &pve, player: player.clone(), day, mail_ok };
            match session(&mut tx, &env, bot, profile, at, &mut rng).await {
                Ok(played) => for p in played {
                    if p.action == Action::Mail { mail_ok = false; }
                    lines.extend(p.line);
                },
                Err(e) => tracing::warn!(error = %e, bot = bot.account, "SPRK bots: session failed"),
            }
        }
        tx.commit().await?;
        // Let the game's own requests in between the hours of a long catch-up.
        if end > start { tokio::time::sleep(std::time::Duration::from_millis(15)).await; }
    }
    lines.sort_by_key(|l| l.at);
    Ok((lines, mail_ok))
}

/// Write `lines` into the guilds' chats and trim them to `KEEP_CHAT` lines
/// each. Returns the packets to push to connected members.
pub(super) async fn write_chat(db: &mut DbConn, lines: &[Line]) -> Result<Vec<(i64, Value)>> {
    let mut packets = vec![];
    let mut guilds = HashSet::new();
    for l in lines {
        let packet = chat::bot_guild_line(db, l.sender, l.guild, &l.text, &time(l.at)).await?;
        packets.push((l.guild, packet));
        guilds.insert(l.guild);
    }
    for g in guilds {
        crate::db::query("DELETE FROM chat_messages WHERE group_type='Guild' AND guild_id=$1 AND sender_id IN (SELECT account_id FROM bot_accounts) AND message_id NOT IN (SELECT message_id FROM chat_messages WHERE group_type='Guild' AND guild_id=$2 ORDER BY message_id DESC LIMIT $3)")
            .bind(g).bind(g).bind(KEEP_CHAT).execute(&mut *db).await?;
    }
    Ok(packets)
}

/// Catch up the bots' hours since the last run and write the newest lines to
/// the guild chats. Called from the hourly tick. Returns the lines written.
pub(super) async fn run(s: &AppState, list: &[Bot]) -> Result<usize> {
    let now_hour = hour_index(now());
    let mut sim = { let mut db = s.db.acquire().await?; crate::api::extensions::get(&mut db, 0, "bot_sim", 0).await? };
    let last = n(&sim, "LastHour");
    let start = if last == 0 { now_hour - FIRST_RUN_HOURS } else { (last + 1).max(now_hour - MAX_CATCH_UP_HOURS) };
    if start > now_hour { return Ok(0); }
    let mail_ok = super::bots::today() - n(&sim, "MailDay") >= MAIL_GAP_DAYS;
    let (mut lines, mail_ok_after) = simulate(s, list, start, now_hour, mail_ok).await?;
    let mut last: HashMap<i64, String> = HashMap::new();
    lines.retain(|l| last.insert(l.guild, l.text.clone()).as_deref() != Some(l.text.as_str()));
    if lines.len() > MAX_LINES { lines.drain(..lines.len() - MAX_LINES); }
    let mut tx = crate::database::begin(&s.db).await?;
    let packets = write_chat(&mut tx, &lines).await?;
    sim["LastHour"] = json!(now_hour);
    if mail_ok && !mail_ok_after { sim["MailDay"] = json!(super::bots::today()); }
    crate::api::extensions::put(&mut tx, 0, "bot_sim", 0, &sim).await?;
    tx.commit().await?;
    for (g, packet) in &packets { chat::push_guild(s, *g, packet).await; }
    Ok(lines.len())
}

#[cfg(test)]
#[path = "bot_life_tests.rs"]
mod tests;
