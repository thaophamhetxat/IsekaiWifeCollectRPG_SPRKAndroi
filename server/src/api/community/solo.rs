//! SPRK Solo 1v1 (Arena select card "Solo 1v1"): one of the player's Heroes
//! against the strongest Hero of one of the 80 bots, fought on the device like
//! an offline Victory match.
//!
//! `/sprk/solo/match` picks the opponent and remembers the pending match;
//! `/sprk/solo/result` settles it once. `/sprk/solo/info` shows the standing.
//!
//! Rules:
//! - Exactly one Hero, owned by the player. The opponent's tier is drawn
//!   weak 10% / medium 30% / strong 40% / elite 20%; inside the tier the bot
//!   whose best Hero is nearest the player's Hero in power is preferred.
//! - Rewards (gold and Solo points) for the first `DAILY_REWARDS` results of
//!   each UTC day; later matches still count wins and losses but pay nothing.
//! - A result is settled only for the pending match it names: a repeated or
//!   stale result pays nothing.
//! - Solo has its own score and ranking: Victory, Honor and Guild Arena scores,
//!   tickets and tiers are never read or written.
use super::*;
use crate::api::community::{arena, bot_gear};
use crate::database::DbConn;

const KIND: &str = "sprk_solo";
pub(crate) const DAILY_REWARDS: i64 = 10;
pub(crate) const START_SCORE: i64 = 1000;
pub(crate) const WIN_GOLD: i64 = 30_000;
pub(crate) const LOSS_GOLD: i64 = 10_000;
pub(crate) const WIN_POINTS: i64 = 20;
/// Tier draw weights (percent): weak, medium, strong, elite.
pub(crate) const TIER_WEIGHTS: [(&str, u32); 4] = [("weak", 10), ("medium", 30), ("strong", 40), ("elite", 20)];
/// The native Victory battlefield the offline match is fought on.
const CHAPTER: i64 = 1000;
const DUNGEON: i64 = 1;

fn today() -> i64 {
    crate::clock::now().timestamp().div_euclid(86400)
}

async fn load(db: &mut DbConn, a: i64) -> Result<Value> {
    let v = crate::api::extensions::get(db, a, KIND, 0).await?;
    Ok(if v.is_object() { v } else { json!({"Score": START_SCORE, "Wins": 0, "Losses": 0, "Day": 0, "Rewarded": 0, "NextUid": 1, "Pending": null}) })
}

/// Rewards already paid today (0 on a new day).
fn rewarded_today(state: &Value, day: i64) -> i64 {
    if n(state, "Day") == day { n(state, "Rewarded") } else { 0 }
}

/// A bot's Solo score: steady per tier, a little spread per bot and day.
pub(crate) fn bot_score(tier: &str, account: i64, day: i64) -> i64 {
    let base = match tier { "weak" => 900, "medium" => 1050, "strong" => 1200, _ => 1400 };
    base + (account * 37).rem_euclid(160) + (day + account).rem_euclid(7) * 5
}

/// Hero strength, the same measure the bots use for their teams.
async fn hero_power(db: &mut DbConn, gear: &bot_gear::Gear, a: i64, hero: i64) -> Result<Option<f64>> {
    let row: Option<(i64, i64, i64)> = crate::db::query_as("SELECT level,star,transcend FROM heroes WHERE account_id=$1 AND hero_index=$2")
        .bind(a).bind(hero).fetch_optional(&mut *db).await?;
    let Some((level, star, transcend)) = row else { return Ok(None) };
    let worn = bot_gear::hero_score(db, gear, a, hero).await?;
    Ok(Some(((level as f64) * (star + 2 * transcend).max(1) as f64 * (1.0 + worn / 60.0)).max(1.0)))
}

/// Draw a tier by `TIER_WEIGHTS` from a roll in 0..100.
pub(crate) fn tier_for(roll: u32) -> &'static str {
    let mut left = roll % 100;
    for (tier, weight) in TIER_WEIGHTS {
        if left < weight { return tier; }
        left -= weight;
    }
    "elite"
}

/// (bot, its best Hero, that Hero's power) for every bot of `tier`.
async fn candidates(db: &mut DbConn, gear: &bot_gear::Gear, tier: &str) -> Result<Vec<(i64, i64, f64)>> {
    let bots: Vec<(i64, String)> = crate::db::query_as("SELECT account_id,pool FROM bot_accounts WHERE tier=$1 ORDER BY slot")
        .bind(tier).fetch_all(&mut *db).await?;
    let mut out = vec![];
    for (bot, pool) in bots {
        let pool: Vec<i64> = serde_json::from_str(&pool).unwrap_or_default();
        let mut best: Option<(i64, f64)> = None;
        for hero in pool {
            if let Some(p) = hero_power(db, gear, bot, hero).await? {
                if best.map_or(true, |(_, b)| p > b) { best = Some((hero, p)); }
            }
        }
        if let Some((hero, p)) = best { out.push((bot, hero, p)); }
    }
    Ok(out)
}

/// The opponent for `mine` power: a weighted tier (falling back to any tier
/// with bots), then one of the three bots nearest in power.
pub(crate) async fn pick(db: &mut DbConn, s: &AppState, mine: f64, roll: u32, near: u32) -> Result<Option<(i64, i64, String)>> {
    let gear = bot_gear::Gear::load(s);
    let first = tier_for(roll);
    let mut order = vec![first];
    order.extend(TIER_WEIGHTS.iter().map(|t| t.0).filter(|t| *t != first));
    for tier in order {
        let mut list = candidates(db, &gear, tier).await?;
        if list.is_empty() { continue; }
        list.sort_by(|x, y| (x.2 - mine).abs().total_cmp(&(y.2 - mine).abs()).then(x.0.cmp(&y.0)));
        let (bot, hero, _) = list[(near as usize) % list.len().min(3)];
        return Ok(Some((bot, hero, tier.to_owned())));
    }
    Ok(None)
}

/// Solo standing: score, record, today's rewards, rank among players and bots.
async fn standing(db: &mut DbConn, a: i64, state: &Value, top: usize, day: i64) -> Result<Value> {
    let mut board: Vec<(i64, i64, String, bool)> = vec![];
    let bots: Vec<(i64, String, String)> = crate::db::query_as("SELECT b.account_id,b.tier,COALESCE(c.nick,'') FROM bot_accounts b LEFT JOIN accounts c ON c.account_id=b.account_id")
        .fetch_all(&mut *db).await?;
    for (bot, tier, nick) in bots {
        board.push((bot_score(&tier, bot, day), bot, nick, true));
    }
    let players: Vec<(i64, String, String)> = crate::db::query_as("SELECT e.account_id,e.data,COALESCE(c.nick,'') FROM extension_state e LEFT JOIN accounts c ON c.account_id=e.account_id WHERE e.kind=$1 AND e.idx=0 AND e.account_id NOT IN (SELECT account_id FROM bot_accounts)")
        .bind(KIND).fetch_all(&mut *db).await?;
    let mut seen = false;
    for (p, data, nick) in players {
        let score = if p == a { seen = true; n(state, "Score") } else { serde_json::from_str::<Value>(&data).map(|v| n(&v, "Score")).unwrap_or(START_SCORE) };
        board.push((score, p, nick, false));
    }
    if !seen {
        let nick: Option<String> = crate::db::query_scalar("SELECT nick FROM accounts WHERE account_id=$1").bind(a).fetch_optional(&mut *db).await?;
        board.push((n(state, "Score"), a, nick.unwrap_or_default(), false));
    }
    board.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
    let rank = board.iter().position(|e| e.1 == a).map_or(0, |i| i + 1);
    let top: Vec<Value> = board.iter().take(top).enumerate()
        .map(|(i, (score, id, nick, bot))| json!({"Rank": i + 1, "AccountId": id, "Nick": nick, "Score": score, "IsBot": bot}))
        .collect();
    Ok(json!({
        "Score": n(state, "Score"), "Wins": n(state, "Wins"), "Losses": n(state, "Losses"),
        "RewardedToday": rewarded_today(state, day), "RewardLimit": DAILY_REWARDS,
        "Rank": rank, "Entries": board.len(), "Top": top,
    }))
}

pub async fn info(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let mut db = s.db.acquire().await?;
    let state = load(&mut db, a).await?;
    let mut out = standing(&mut db, a, &state, 10, today()).await?;
    out["BaseResult"] = json!("Success");
    out["Result"] = json!("Success");
    out["SprkSolo"] = json!(1);
    Ok(Json(out))
}

/// `HeroIndex`: the one Hero the player fields.
pub async fn start(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let hero = req.number("HeroIndex", 0)?;
    Ok(Json(start_for(&s, a, hero, rand::random::<u32>(), rand::random::<u32>()).await?))
}

pub(crate) async fn start_for(s: &AppState, a: i64, hero: i64, roll: u32, near: u32) -> Result<Value> {
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let gear = bot_gear::Gear::load(s);
    let Some(mine) = hero_power(&mut tx, &gear, a, hero).await? else { return Err(rule("HeroDataNotFound")) };
    let Some((bot, bot_hero, tier)) = pick(&mut tx, s, mine, roll, near).await? else { return Err(rule("SoloNoOpponent")) };
    let mut npc = arena::account(&mut tx, bot, &[bot_hero], true).await?;
    let battle = arena::battle_info(&mut tx, s, bot).await?;
    npc["TierIndex"] = battle["TierIndex"].clone();
    npc["BattleInfo"] = battle;
    // The VS screen shows the player's Victory record (read only).
    let mut me = arena::account(&mut tx, a, &[hero], false).await?;
    // (inspection_info never enrolls the player in the Arena season.)
    let mut mine_battle = arena::inspection_info(&mut tx, s, a).await?;
    mine_battle["WorldTierIndex"] = mine_battle["TierIndex"].clone();
    me["TierIndex"] = mine_battle["TierIndex"].clone();
    me["BattleInfo"] = mine_battle;
    let mut state = load(&mut tx, a).await?;
    let uid = n(&state, "NextUid").max(1);
    state["NextUid"] = json!(uid + 1);
    state["Pending"] = json!({"MatchUid": uid, "Opponent": bot, "OpponentHero": bot_hero, "Tier": tier, "Hero": hero, "Started": crate::clock::now().timestamp()});
    crate::api::extensions::put(&mut tx, a, KIND, 0, &state).await?;
    tx.commit().await?;
    Ok(json!({
        "BaseResult": "Success", "Result": "Success", "SprkSolo": 1,
        "MatchUid": uid, "OpponentTier": tier, "ChapterIndex": CHAPTER, "DungeonIndex": DUNGEON,
        "MatchedNpcInfo": npc, "MyInfo": me,
    }))
}

/// `MatchUid`, `Win` (1/0).
pub async fn result(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let uid = req.number("MatchUid", 0)?;
    let win = req.number("Win", 0)? != 0;
    Ok(Json(result_for(&s, a, uid, win, today()).await?))
}

pub(crate) async fn result_for(s: &AppState, a: i64, uid: i64, win: bool, day: i64) -> Result<Value> {
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let mut state = load(&mut tx, a).await?;
    if uid <= 0 || n(&state["Pending"], "MatchUid") != uid {
        let mut out = standing(&mut tx, a, &state, 10, day).await?;
        out["BaseResult"] = json!("Success");
        out["Result"] = json!("AlreadySettled");
        out["SprkSolo"] = json!(1);
        return Ok(out);
    }
    let paid = rewarded_today(&state, day);
    let rewarded = paid < DAILY_REWARDS;
    let (gold, points) = match (rewarded, win) {
        (false, _) => (0, 0),
        (true, true) => (WIN_GOLD, WIN_POINTS),
        (true, false) => (LOSS_GOLD, 0),
    };
    if gold > 0 {
        crate::api::inventory::item::money(&mut tx, a, "Gold", gold).await?;
    }
    state["Day"] = json!(day);
    state["Rewarded"] = json!(paid + i64::from(rewarded));
    state["Score"] = json!(n(&state, "Score") + points);
    if win { state["Wins"] = json!(n(&state, "Wins") + 1); } else { state["Losses"] = json!(n(&state, "Losses") + 1); }
    state["Last"] = json!({"MatchUid": uid, "Win": win, "Gold": gold, "Points": points, "Opponent": state["Pending"]["Opponent"].clone()});
    state["Pending"] = Value::Null;
    crate::api::extensions::put(&mut tx, a, KIND, 0, &state).await?;
    let balance: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *tx).await?;
    let mut out = standing(&mut tx, a, &state, 10, day).await?;
    tx.commit().await?;
    out["BaseResult"] = json!("Success");
    out["Result"] = json!("Success");
    out["SprkSolo"] = json!(1);
    out["Win"] = json!(win);
    out["Rewarded"] = json!(rewarded);
    out["Gold"] = json!(gold);
    out["Points"] = json!(points);
    out["GoldBalance"] = json!(balance);
    Ok(out)
}

#[cfg(test)]
#[path = "solo_tests.rs"]
mod tests;
