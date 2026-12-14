//! SPRK smart bots: what a bot's own tower and story-map progress records
//! (`api::community::bot_life`). The rows are the ones a player's clears write
//! (`battle_state` kind `tower`, `campaign_progress`, the wallet), written only
//! for the bot account that is passed in.
use super::*;
use std::collections::BTreeSet;

/// The tower floors a bot may climb from `done`: up to `steps` floors, never
/// above `cap`, the tower's last floor, or a floor the bot's team level does
/// not reach. Returns (floor before, floor after) when the bot climbed.
pub(crate) async fn bot_tower_climb(db: &mut DbConn, s: &AppState, a: i64, tower_id: i64, steps: i64, cap: i64) -> Result<Option<(i64, i64)>> {
    let mut t = dungeons::tower(db, s, a, tower_id).await?;
    let done = n(&t, "CompletedFloor");
    let team: i64 = crate::db::query_scalar("SELECT team_level FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *db).await?;
    let mut floors: Vec<(i64, i64)> = s.tables.battle.rows("TowerFloor").iter()
        .filter(|f| n(f, "TowerIndex") == tower_id && n(f, "Floor") > done)
        .map(|f| (n(f, "Floor"), n(f, "ReqTeamLevel"))).collect();
    floors.sort_unstable();
    let mut to = done;
    for (floor, req) in floors {
        if floor != to + 1 || floor > done + steps || floor > cap || req > team { break; }
        to = floor;
    }
    if to <= done { return Ok(None); }
    t["CompletedFloor"] = json!(to);
    t["CompletedTime"] = json!(time(now()));
    put(db, a, "tower", tower_id, &t).await?;
    Ok(Some((done, to)))
}

/// A story stage a bot cleared: (chapter, dungeon, gold, first clear).
pub(crate) struct MapClear { pub chapter: i64, pub dungeon: i64, pub gold: i64, pub first: bool }

/// One clear of a story stage (normal difficulty, chapters up to `ceiling`): the
/// first stage the bot has not cleared, or, with all of them cleared, one of
/// the last five (picked by `pick`). The stage's drop table pays gold into the
/// bot's wallet, as a player's clear does.
pub(crate) async fn bot_map_clear(db: &mut DbConn, s: &AppState, a: i64, ceiling: i64, pick: usize) -> Result<Option<MapClear>> {
    let mut stages: Vec<(i64, i64, i64)> = s.tables.battle.rows("CampaignDungeon").iter()
        .filter(|d| n(d, "BattleType") == 1 && (1..=ceiling).contains(&n(d, "ChapterIndex")) && n(d, "DropRewardIndex_Normal") > 0)
        .map(|d| (n(d, "ChapterIndex"), n(d, "DungeonIndex"), n(d, "DropRewardIndex_Normal"))).collect();
    stages.sort_unstable();
    if stages.is_empty() { return Ok(None); }
    let cleared: BTreeSet<(i64, i64)> = crate::db::query_as("SELECT chapter_id,dungeon_id FROM campaign_progress WHERE account_id=$1 AND clear_count>0")
        .bind(a).fetch_all(&mut *db).await?.into_iter().collect();
    let (chapter, dungeon, drop, first) = match stages.iter().find(|x| !cleared.contains(&(x.0, x.1))) {
        Some(x) => (x.0, x.1, x.2, true),
        None => {
            let tail = &stages[stages.len().saturating_sub(5)..];
            let x = tail[pick % tail.len()];
            (x.0, x.1, x.2, false)
        }
    };
    let gold = s.tables.get_reward(drop as i32).map_or(0, |r| r.roll_gold());
    crate::db::query("INSERT INTO campaign_progress(account_id,chapter_id,dungeon_id,clear_count,best_star,is_unlocked,completed_time) VALUES($1,$2,$3,1,3,1,$4) ON CONFLICT(account_id,chapter_id,dungeon_id) DO UPDATE SET clear_count=campaign_progress.clear_count+1,best_star=MAX(campaign_progress.best_star,3),completed_time=excluded.completed_time")
        .bind(a).bind(chapter).bind(dungeon).bind(time(now())).execute(&mut *db).await?;
    if gold > 0 { crate::api::heroes::currency(db, a, "Gold", gold).await?; }
    Ok(Some(MapClear { chapter, dungeon, gold, first }))
}
