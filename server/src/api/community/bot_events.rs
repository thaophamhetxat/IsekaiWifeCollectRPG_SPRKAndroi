//! SPRK offline bots: community events (F6). An event whose steps need the
//! whole server's points (`Calendar::group_events`; today the World Tree) gets
//! daily contributions from the bots, so its group steps can be reached
//! offline.
//!
//! By the last day the bots give `BOT_SHARE` percent of the top step, spread
//! evenly: each day's goal is what is left of the plan over the days left,
//! at most `MAX_PACE` times the even pace. A missed day, or bots that arrive
//! when the event has already begun, is made up over the remaining days and
//! never in one jump. The last step stays out of reach without the player, and
//! the game pays a group step only to accounts that contributed themselves.
//!
//! The goal is divided into single contributions drawn by tier, made through
//! `event_step/put_event_step` under its daily limit. The points a bot hands
//! in are granted to the bot; player rows are never written.
use super::*;
use super::bots::{Bot, Rng, Tier};
use crate::api::festivals::Calendar;
use std::collections::HashMap;

pub(super) const BOT_SHARE: i64 = 92;
const MAX_PACE: i64 = 3;
const DAY: i64 = 86400;

impl Tier {
    fn event_weight(self) -> usize {
        match self { Tier::Weak => 1, Tier::Medium => 2, Tier::Strong => 4, Tier::Elite => 8 }
    }
}

/// Points all bots give today. `given` is their total before today.
pub(super) fn goal(top: i64, given: i64, begin: i64, end: i64, now: i64) -> i64 {
    let plan = top * BOT_SHARE / 100;
    let length = ((end - begin) / DAY).max(1);
    let left = (end - now + DAY - 1).div_euclid(DAY).max(1);
    ((plan - given).max(0) / left).min(plan / length * MAX_PACE)
}

/// Today's contributions per bot, `units` in all, at most `limit` each.
fn share(list: &[&Bot], units: i64, limit: i64, season: i64, day: i64) -> HashMap<i64, i64> {
    let mut rng = Rng::new(season, day, 0x73EE);
    let mut tickets: Vec<i64> = list.iter().flat_map(|b| vec![b.account; b.tier.event_weight()]).collect();
    let mut out = HashMap::new();
    for _ in 0..units {
        if tickets.is_empty() { break; }
        let account = tickets[rng.below(tickets.len())];
        let count = out.entry(account).or_insert(0);
        *count += 1;
        if *count >= limit { tickets.retain(|a| *a != account); }
    }
    out
}

/// Bring every open community event to the goal of `today` (unix day, the same
/// day `event_step` resets its daily count on). Progress is read back
/// from the bots' own records, so running again adds nothing.
pub(super) async fn run(s: &AppState, list: &[Bot], today: i64) -> Result<i64> {
    let (runs, now) = {
        let mut db = s.db.acquire().await?;
        let calendar = Calendar::load(&mut db, s).await?;
        (calendar.group_events().iter().map(|o| (o.season(), o.begin, o.end)).collect::<Vec<_>>(), calendar.now)
    };
    let cfg = &s.tables.live.rules["Events"];
    let unit = n(cfg, "Contribution");
    let limit = if unit > 0 { n(cfg, "DailyContributionLimit") / unit } else { 0 };
    let top = s.tables.live.rows("EventStep").iter().filter(|r| n(r, "Type") == 2).map(|r| n(r, "TargetScore")).max().unwrap_or(0);
    let bots: Vec<&Bot> = list.iter().filter(|b| !b.pool.is_empty()).collect();
    if limit <= 0 || top <= 0 || bots.is_empty() { return Ok(0); }
    let mut added = 0;
    for (season, begin, end) in runs {
        let rows: Vec<(i64, String)> = {
            let mut db = s.db.acquire().await?;
            crate::db::query_as("SELECT account_id,data FROM extension_state WHERE kind='event_step' AND idx=$1 AND account_id IN (SELECT account_id FROM bot_accounts)")
                .bind(season).fetch_all(&mut *db).await?
        };
        let mut total = 0;
        let mut done: HashMap<i64, i64> = HashMap::new();
        for (account, data) in rows {
            let v: Value = parse(&data)?;
            total += n(&v, "TotalCount");
            if n(&v, "Day") == today { done.insert(account, n(&v, "DailyCount")); }
        }
        let given = total - done.values().sum::<i64>();
        for (account, units) in share(&bots, goal(top, given, begin, end, now) / unit, limit, season, today) {
            let missing = units - done.get(&account).copied().unwrap_or(0) / unit;
            if missing <= 0 { continue; }
            let mut tx = crate::database::begin(&s.db).await?;
            for _ in 0..missing { crate::api::live::bot_event_contribution(&mut tx, s, account).await?; }
            tx.commit().await?;
            added += missing * unit;
        }
    }
    Ok(added)
}

#[cfg(test)]
#[path = "bot_events_tests.rs"]
mod tests;
