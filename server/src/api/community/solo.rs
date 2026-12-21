//! SPRK Solo 1v1 (Arena select card "Solo 1v1"): one of the player's Heroes
//! against the strongest Hero of one of the 99 bots, fought on the device like
//! an offline Victory match.
//!
//! `/sprk/solo/match` picks the opponent and remembers the pending match;
//! `/sprk/solo/result` settles it once. `/sprk/solo/info` shows the standing,
//! `/sprk/solo/ranking` the board.
//!
//! Rules:
//! - Exactly one Hero, owned by the player. The opponent's tier is drawn
//!   weak 10% / medium 30% / strong 40% / elite 20%; inside the tier the bot
//!   whose best Hero is nearest the player's Hero in power is preferred.
//! - Rewards (gold and Solo points) for the first `DAILY_REWARDS` results of
//!   each UTC day; later matches still count wins and losses but pay nothing.
//! - A result is settled only for the pending match it names: a repeated or
//!   stale result pays nothing.
//! - Solo runs on the Arena's weekly calendar: when a season closes the player
//!   gets the reward of their final rank (`rank100` brackets, same table as the
//!   Arena) by mail once, and starts again at `START_SCORE`.
//! - Solo has its own score and ranking: Victory, Honor and Guild Arena scores,
//!   tickets and tiers are never read or written.
use super::*;
use crate::api::community::{arena, bot_gear};
use crate::database::DbConn;

const KIND: &str = "sprk_solo";
/// `community_claims` kind of the season reward.
pub(crate) const SEASON_REWARD: &str = "solo_season_reward";
/// Board rows per page: five pages for 100 players.
const PAGE: i64 = 20;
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

/// A bot's Solo score: steady per tier, a little spread per bot, week and day.
pub(crate) fn bot_score(tier: &str, account: i64, day: i64) -> i64 {
    let base = match tier { "weak" => 900, "medium" => 1050, "strong" => 1200, _ => 1400 };
    let week = (day + 3).div_euclid(7); // weeks start on Monday, like the seasons
    base + (account * 37).rem_euclid(160) + (week * 29 + account * 13).rem_euclid(9) * 7 + (day + account).rem_euclid(7) * 5
}

/// A bot's Solo record (wins, losses) this week, shown on the VS screen: more
/// matches as the week goes on, a better win rate the higher its score.
pub(crate) fn bot_record(score: i64, account: i64, day: i64) -> (i64, i64) {
    let matches = 8 + account.rem_euclid(5) + (day + 3).rem_euclid(7) * 6;
    let rate = (30 + (score - 900) / 13).clamp(30, 85);
    let wins = matches * rate / 100;
    (wins, matches - wins)
}

/// The Solo figures of one side of the VS screen, over its Arena account info.
fn show_solo(info: &mut Value, rank: i64, score: i64, wins: i64, losses: i64) {
    // Native ranks are zero-based.
    info["Rank"] = json!(rank - 1);
    let battle = &mut info["BattleInfo"];
    battle["Rank"] = json!(rank - 1);
    battle["MatchScore"] = json!(score);
    battle["SeasonWin"] = json!(wins);
    battle["SeasonLose"] = json!(losses);
}

/// Levels above this add nothing to Solo strength (bots stop at 100).
const SOLO_LEVEL_CAP: i64 = 160;

/// Hero strength, the same measure the bots use for their teams.
async fn hero_power(db: &mut DbConn, gear: &bot_gear::Gear, a: i64, hero: i64) -> Result<Option<f64>> {
    let row: Option<(i64, i64, i64)> = crate::db::query_as("SELECT level,star,transcend FROM heroes WHERE account_id=$1 AND hero_index=$2")
        .bind(a).bind(hero).fetch_optional(&mut *db).await?;
    let Some((level, star, transcend)) = row else { return Ok(None) };
    let worn = bot_gear::hero_score(db, gear, a, hero).await?;
    Ok(Some(((level.min(SOLO_LEVEL_CAP) as f64) * (star + 2 * transcend).max(1) as f64 * (1.0 + worn / 60.0)).max(1.0)))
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

/// The strongest Hero of a bot's pool, with its power. Strong and elite bots
/// pass over Heroes weak in PvP while the pool has another.
async fn best_hero(db: &mut DbConn, gear: &bot_gear::Gear, bot: i64, tier: &str, pool: Vec<i64>) -> Result<Option<(i64, f64)>> {
    let tier = super::bots::Tier::parse(tier);
    let mut best: Option<(bool, i64, f64)> = None;
    for hero in pool {
        if let Some(p) = hero_power(db, gear, bot, hero).await? {
            let fit = !bot_gear::avoids(tier, hero);
            if best.map_or(true, |(f, _, b)| (fit, p) > (f, b)) { best = Some((fit, hero, p)); }
        }
    }
    Ok(best.map(|(_, hero, p)| (hero, p)))
}

/// (bot, its best Hero, that Hero's power) for every bot of `tier`.
async fn candidates(db: &mut DbConn, gear: &bot_gear::Gear, tier: &str) -> Result<Vec<(i64, i64, f64)>> {
    let bots: Vec<(i64, String)> = crate::db::query_as("SELECT account_id,pool FROM bot_accounts WHERE tier=$1 ORDER BY slot")
        .bind(tier).fetch_all(&mut *db).await?;
    let mut out = vec![];
    for (bot, pool) in bots {
        let pool: Vec<i64> = serde_json::from_str(&pool).unwrap_or_default();
        if let Some((hero, p)) = best_hero(db, gear, bot, tier, pool).await? { out.push((bot, hero, p)); }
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

/// A player's figures in `season` from their stored state: the running season,
/// the one before it (`Prev`), or a fresh start.
fn in_season(state: &Value, season: i64) -> (i64, i64, i64, i64) {
    let of = |v: &Value| (n(v, "Score"), n(v, "Wins"), n(v, "Losses"), n(v, "Hero"));
    // A state from before Solo seasons has no Season: it counts as running.
    if n(state, "Season") == 0 || n(state, "Season") == season { return of(state); }
    if n(&state["Prev"], "Season") == season { return of(&state["Prev"]); }
    (START_SCORE, 0, 0, n(state, "Hero"))
}

/// The day the bots' scores of `season` are read on: today, or its last day.
fn board_day(s: &AppState, season: i64, day: i64) -> i64 {
    if season == arena::season(s).0 { day } else { (arena::season_end(s, season) - 1).div_euclid(86400) }
}

struct Entry { account: i64, score: i64, bot: bool, hero: i64 }

/// The whole board of a season, best first: every bot and every Solo player.
async fn board(db: &mut DbConn, a: i64, state: &Value, season: i64, day: i64) -> Result<Vec<Entry>> {
    let bots: Vec<(i64, String)> = crate::db::query_as("SELECT account_id,tier FROM bot_accounts")
        .fetch_all(&mut *db).await?;
    let mut out: Vec<Entry> = bots.into_iter()
        .map(|(bot, tier)| Entry { account: bot, score: bot_score(&tier, bot, day), bot: true, hero: 0 }).collect();
    let players: Vec<(i64, String)> = crate::db::query_as("SELECT account_id,data FROM extension_state WHERE kind=$1 AND idx=0 AND account_id<>$2 AND account_id NOT IN (SELECT account_id FROM bot_accounts)")
        .bind(KIND).bind(a).fetch_all(&mut *db).await?;
    for (account, data) in players {
        let (score, _, _, hero) = in_season(&serde_json::from_str(&data).unwrap_or(Value::Null), season);
        out.push(Entry { account, score, bot: false, hero });
    }
    let (score, _, _, hero) = in_season(state, season);
    out.push(Entry { account: a, score, bot: false, hero });
    out.sort_by(|x, y| y.score.cmp(&x.score).then(x.account.cmp(&y.account)));
    Ok(out)
}

fn rank_of(board: &[Entry], a: i64) -> i64 {
    board.iter().position(|e| e.account == a).map_or(0, |i| i as i64 + 1)
}

/// Solo standing: score, record, today's rewards, rank among players and bots.
async fn standing(db: &mut DbConn, s: &AppState, a: i64, state: &Value, top: usize, day: i64) -> Result<Value> {
    let board = board(db, a, state, arena::season(s).0, day).await?;
    let mut rows = vec![];
    for (i, e) in board.iter().take(top).enumerate() {
        let nick: Option<String> = crate::db::query_scalar("SELECT COALESCE(nick,'') FROM accounts WHERE account_id=$1").bind(e.account).fetch_optional(&mut *db).await?;
        rows.push(json!({"Rank": i + 1, "AccountId": e.account, "Nick": nick.unwrap_or_default(), "Score": e.score, "IsBot": e.bot}));
    }
    Ok(json!({
        "Score": n(state, "Score"), "Wins": n(state, "Wins"), "Losses": n(state, "Losses"),
        "Streak": n(state, "Streak"), "Hero": n(state, "Hero"),
        "RewardedToday": rewarded_today(state, day), "RewardLimit": DAILY_REWARDS,
        "Rank": rank_of(&board, a), "Entries": board.len(), "Top": rows,
    }))
}

/// Whether `settle` has anything to do. Read-only (mailbox polls run it on a reader).
pub(super) async fn pending(db: &mut DbConn, s: &AppState, a: i64) -> Result<bool> {
    Ok(crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM extension_state WHERE account_id=$1 AND kind=$2 AND idx=0 AND COALESCE(json_extract(data,'$.Season'),0)<$3)")
        .bind(a).bind(KIND).bind(arena::season(s).0).fetch_one(&mut *db).await?)
}

/// Close the player's finished Solo season: mail the reward of its final rank
/// (only when they fought in it), keep the result as `Prev` and start the new
/// season at `START_SCORE`, like the Arena. Solo follows the Arena's calendar.
pub(super) async fn settle(db: &mut DbConn, s: &AppState, a: i64) -> Result<()> {
    if !pending(db, s, a).await? { return Ok(()); }
    let mut state = load(db, a).await?;
    let (current, old) = (arena::season(s).0, n(&state, "Season"));
    if old > 0 {
        let (score, wins, losses, hero) = in_season(&state, old);
        let board = board(db, a, &state, old, board_day(s, old, 0)).await?;
        let rank = rank_of(&board, a);
        if wins + losses > 0 {
            arena::rank_mail(db, s, a, rank, SEASON_REWARD, &old.to_string()).await?;
        }
        state["Prev"] = json!({"Season": old, "Score": score, "Wins": wins, "Losses": losses, "Hero": hero, "Rank": rank});
        state["Score"] = json!(START_SCORE);
        state["Wins"] = json!(0);
        state["Losses"] = json!(0);
        state["Streak"] = json!(0);
    }
    state["Season"] = json!(current);
    crate::api::extensions::put(db, a, KIND, 0, &state).await
}

/// The one Hero shown for a board entry: the bot's strongest, or the Hero the
/// player last registered for Solo (their strongest before a first match).
async fn representative(db: &mut DbConn, gear: &bot_gear::Gear, e: &Entry) -> Result<Value> {
    let hero = if e.bot {
        let row: Option<(String, String)> = crate::db::query_as("SELECT tier,pool FROM bot_accounts WHERE account_id=$1").bind(e.account).fetch_optional(&mut *db).await?;
        let (tier, pool) = row.unwrap_or_default();
        let pool: Vec<i64> = serde_json::from_str(&pool).unwrap_or_default();
        best_hero(db, gear, e.account, &tier, pool).await?.map_or(0, |h| h.0)
    } else { e.hero };
    let row: Option<(i64, i64, i64)> = crate::db::query_as("SELECT hero_index,star,level FROM heroes WHERE account_id=$1 ORDER BY hero_index=$2 DESC,MIN(level,$3)*(star+2*transcend) DESC,hero_index LIMIT 1")
        .bind(e.account).bind(hero).bind(SOLO_LEVEL_CAP).fetch_optional(&mut *db).await?;
    Ok(row.map_or(json!([]), |(index, star, level)| json!([{"Index": index, "Star": star, "Level": level}])))
}

/// One page of the Solo board in the shape of the Arena's ranker rows, plus the
/// player's own standing and the season clock. `prev`: last season's final board.
pub(crate) async fn ranking_for(s: &AppState, a: i64, prev: bool, page: i64, day: i64) -> Result<Value> {
    if pending(&mut *s.reads.acquire().await?, s, a).await? {
        let mut tx = crate::database::begin(&s.db).await?;
        crate::postgres::lock_account(&mut *tx, a).await?;
        settle(&mut tx, s, a).await?;
        tx.commit().await?;
    }
    let mut db = s.reads.acquire().await?;
    let state = load(&mut db, a).await?;
    let (current, begin, end) = arena::season(s);
    let season = if prev { current - 1 } else { current };
    let rows = board(&mut db, a, &state, season, board_day(s, season, day)).await?;
    let pages = (rows.len() as i64 + PAGE - 1) / PAGE;
    let my_rank = rank_of(&rows, a);
    // Page -1: the page the player is on.
    let page = if page < 0 { (my_rank - 1) / PAGE } else { page }.clamp(0, (pages - 1).max(0));
    let gear = bot_gear::Gear::load(s);
    let mut rankers = vec![];
    for (i, e) in rows.iter().enumerate().skip((page * PAGE) as usize).take(PAGE as usize) {
        let mut row = user(&mut db, e.account).await?;
        row["MatchScore"] = json!(e.score);
        // Native ranker rows are zero-based.
        rankers.push(json!({"Rank": i, "MatchScore": e.score, "CountryCode": "US", "IsBot": e.bot, "IsMe": e.account == a,
            "UserInfo": row, "HeroInfos": representative(&mut db, &gear, e).await?}));
    }
    let now = crate::clock::now().timestamp();
    let mine = Entry { account: a, score: 0, bot: false, hero: n(&state, "Hero") };
    let mut out = standing(&mut db, s, a, &state, 0, day).await?;
    out["BaseResult"] = json!("Success");
    out["Result"] = json!("Success");
    out["SprkSolo"] = json!(1);
    out["MyHero"] = representative(&mut db, &gear, &mine).await?;
    out["Rankers"] = json!(rankers);
    out["Prev"] = json!(prev);
    out["Page"] = json!(page);
    out["Pages"] = json!(pages);
    out["BoardRank"] = json!(my_rank);
    out["BoardEntries"] = json!(rows.len());
    out["Season"] = json!(current);
    out["SeasonLength"] = json!(end - begin);
    out["SeasonRemain"] = json!((end - now).max(0));
    Ok(out)
}

/// `Prev` (1: last season), `Page` (zero-based; -1: the player's own page).
pub async fn ranking(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    Ok(Json(ranking_for(&s, a, req.number("Prev", 0)? != 0, req.number("Page", 0)?, today()).await?))
}

pub async fn info(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let mut db = s.db.acquire().await?;
    let state = load(&mut db, a).await?;
    let mut out = standing(&mut db, &s, a, &state, 10, today()).await?;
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
    let Some((bot, mut bot_hero, tier)) = pick(&mut tx, s, mine, roll, near).await? else { return Err(rule("SoloNoOpponent")) };
    // The bot may field a counter to the player's Hero (it remembers losing)
    // or one of its favourite classes, never one much weaker than its best.
    if let Some(best) = hero_power(&mut tx, &gear, bot, bot_hero).await? {
        for hero in super::bot_mind::solo_choices(&mut tx, bot, a, hero, roll.rotate_left(7)).await? {
            if let Some(p) = hero_power(&mut tx, &gear, bot, hero).await? {
                if p >= best * 0.85 && hero != bot_hero { bot_hero = hero; break; }
            }
        }
    }
    let mut npc = arena::account(&mut tx, bot, &[bot_hero], true).await?;
    let battle = arena::battle_info(&mut tx, s, bot).await?;
    npc["TierIndex"] = battle["TierIndex"].clone();
    npc["BattleInfo"] = battle;
    // The battle screens want an Arena tier; the figures shown are Solo's.
    let mut me = arena::account(&mut tx, a, &[hero], false).await?;
    // (inspection_info never enrolls the player in the Arena season.)
    let mut mine_battle = arena::inspection_info(&mut tx, s, a).await?;
    mine_battle["WorldTierIndex"] = mine_battle["TierIndex"].clone();
    me["TierIndex"] = mine_battle["TierIndex"].clone();
    me["BattleInfo"] = mine_battle;
    settle(&mut tx, s, a).await?;
    let mut state = load(&mut tx, a).await?;
    state["Season"] = json!(arena::season(s).0);
    state["Hero"] = json!(hero);
    let uid = n(&state, "NextUid").max(1);
    state["NextUid"] = json!(uid + 1);
    state["Pending"] = json!({"MatchUid": uid, "Opponent": bot, "OpponentHero": bot_hero, "Tier": tier, "Hero": hero, "Started": crate::clock::now().timestamp()});
    crate::api::extensions::put(&mut tx, a, KIND, 0, &state).await?;
    let day = today();
    let board = board(&mut tx, a, &state, arena::season(s).0, day).await?;
    show_solo(&mut me, rank_of(&board, a), n(&state, "Score"), n(&state, "Wins"), n(&state, "Losses"));
    let bot_points = board.iter().find(|e| e.account == bot).map_or(0, |e| e.score);
    let (wins, losses) = bot_record(bot_points, bot, day);
    show_solo(&mut npc, rank_of(&board, bot), bot_points, wins, losses);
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
    // A match fought over the season change counts for the new season.
    settle(&mut tx, s, a).await?;
    let mut state = load(&mut tx, a).await?;
    if uid <= 0 || n(&state["Pending"], "MatchUid") != uid {
        let mut out = standing(&mut tx, s, a, &state, 10, day).await?;
        out["BaseResult"] = json!("Success");
        out["Result"] = json!("AlreadySettled");
        out["SprkSolo"] = json!(1);
        tx.commit().await?;
        return Ok(out);
    }
    let prev_score = n(&state, "Score");
    let prev_rank = rank_of(&board(&mut tx, a, &state, arena::season(s).0, day).await?, a);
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
    state["Streak"] = json!(if win { n(&state, "Streak") + 1 } else { 0 });
    state["Last"] = json!({"MatchUid": uid, "Win": win, "Gold": gold, "Points": points, "Opponent": state["Pending"]["Opponent"].clone()});
    let (rival, fielded) = (state["Pending"]["Opponent"].as_i64().unwrap_or(0), n(&state["Pending"], "Hero"));
    state["Pending"] = Value::Null;
    crate::api::extensions::put(&mut tx, a, KIND, 0, &state).await?;
    if rival > 0 { super::bot_mind::after_match_quiet(&mut tx, s, a, rival, super::bot_mind::Mode::Solo, win, &[fielded]).await; }
    let balance: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *tx).await?;
    let mut out = standing(&mut tx, s, a, &state, 10, day).await?;
    tx.commit().await?;
    out["BaseResult"] = json!("Success");
    out["Result"] = json!("Success");
    out["SprkSolo"] = json!(1);
    out["Win"] = json!(win);
    out["Rewarded"] = json!(rewarded);
    out["Gold"] = json!(gold);
    out["Points"] = json!(points);
    out["GoldBalance"] = json!(balance);
    out["PrevScore"] = json!(prev_score);
    out["PrevRank"] = json!(prev_rank);
    Ok(out)
}

#[cfg(test)]
#[path = "solo_tests.rs"]
mod tests;
