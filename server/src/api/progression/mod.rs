//! Persistent native attendance, achievements, and quest rewards.
use crate::models::item::ItemGrant;
use crate::api::{
    heroes as hero,
    inventory::item::{self, n, rule},
    system::request::Request,
    tutorial::Rewards,
};
use crate::{
    error::{Result, ServerError},
    state::AppState,
};
use axum::{body::Bytes, extract::State, Json};
use serde_json::{json, Value};
use crate::database::DbConn;
use std::collections::BTreeSet;
mod attendance;
pub mod notifications;
pub(crate) mod schema;
pub(crate) mod play_record;
mod state;
mod quest_scopes;
pub(crate) mod mission_history;
pub(crate) mod mission_history_sync;
pub(crate) use mission_history::worker_defeats;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod profile_tests;
#[cfg(test)]
mod mission_rule_tests;
#[cfg(test)]
mod mission_history_tests;
use state::{period, View};
pub(crate) use attendance::assistant_claim as assistant_attendance;

macro_rules! endpoints {($($name:ident),*)=>{$(pub async fn $name(State(state):State<AppState>,body:Bytes)->Result<Json<Value>>{handle(state,body,stringify!($name)).await})*};}
endpoints!(
    get_achievements,
    check_achievements,
    reward_achievement,
    get_attendance_reward,
    get_all_conditional_attendance_reward,
    get_logindaily_reward,
    get_clear_mission_reward,
    get_newbie_mission_reward,
    progress_client_main_quest,
    complete_sub_quest,
    complete_monthly_hero,
    reward_clear_chapter,
    receive_completed_reward,
    attendance_info
);
pub(super) async fn claim(
    db: &mut DbConn,
    account: i64,
    family: &str,
    id: i64,
    step: i64,
    p: &str,
) -> Result<()> {
    let changed=crate::db::query("INSERT INTO progression_claims(account_id,family,idx,step,period) VALUES($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING").bind(account).bind(family).bind(id).bind(step).bind(p).execute(db).await?.rows_affected();
    if changed != 1 {
        return Err(rule("AlreadyReceived"));
    }
    Ok(())
}
pub(crate) async fn record(
    db: &mut DbConn,
    account: i64,
    kind: &str,
    arg: i64,
    arg2: i64,
    value: i64,
) -> Result<()> {
    if value <= 0 {
        return Ok(());
    }
    crate::db::query("INSERT INTO progression_metrics(account_id,day,kind,arg,arg2,value) VALUES($1,date('now'),$2,$3,$4,$5) ON CONFLICT(account_id,day,kind,arg,arg2) DO UPDATE SET value=CASE WHEN progression_metrics.value > 9223372036854775807 - excluded.value THEN 9223372036854775807 ELSE progression_metrics.value + excluded.value END").bind(account).bind(kind).bind(arg).bind(arg2).bind(value).execute(db).await?;
    Ok(())
}
pub(crate) mod cache;

pub(crate) async fn login(state: &AppState, account: i64) -> Result<Value> {
    // Commit the initializers, then build the read-only snapshot on a reader
    // (it sees that commit) so the writer is held for milliseconds, not the
    // ~50 ms (~250 ms on the production host) the snapshot takes.
    let mut tx = crate::database::begin(&state.db).await?;
    item::init(&mut tx, state, account).await?;
    touch_day(&mut tx, account).await?;
    tx.commit().await?;
    let mut tx = state.reads.begin().await?;
    let out = snapshot(&mut tx, state, account).await?;
    tx.commit().await?;
    Ok(out)
}
/// SPRK assistant: count today's login before its tasks run, so the first run
/// of a day can claim the login missions (`login` counts it only afterwards).
pub(crate) async fn assistant_touch_login(state: &AppState, account: i64) -> Result<()> {
    let mut tx = crate::database::begin(&state.db).await?;
    crate::postgres::lock_account(&mut *tx, account).await?;
    item::init(&mut tx, state, account).await?;
    touch_day(&mut tx, account).await?;
    tx.commit().await?;
    Ok(())
}
/// Read-only: whether `touch_day` would write nothing (today is already counted).
async fn touch_day(db: &mut DbConn, account: i64) -> Result<()> {
    let changed=crate::db::query("INSERT INTO progression_login(account_id,days,last_day) VALUES($1,1,date('now')) ON CONFLICT(account_id) DO UPDATE SET days=progression_login.days+1,last_day=excluded.last_day WHERE progression_login.last_day!=excluded.last_day").bind(account).execute(&mut *db).await?.rows_affected();
    if changed > 0 {
        record(db, account, "LoginDaily", 0, 0, 1).await?;
        fold_old_metrics(db, account).await?;
    }
    Ok(())
}

/// Days of metric history kept per day. Older days only count toward "all"
/// periods (periods reach back at most 62 days, to a monthly reset), so they
/// are summed into one `METRIC_HISTORY_DAY` row per (kind, arg, arg2): every
/// full snapshot loads all of a player's metric rows, which otherwise grow by
/// hundreds a day. LoginDaily keeps its dates for login streaks.
pub(crate) const METRIC_DAYS_KEPT: i64 = 90;
/// Sorts before every period start, so `day >= period` never counts it.
pub(crate) const METRIC_HISTORY_DAY: &str = "0001-01-01";

/// Fold one account's metric days older than `METRIC_DAYS_KEPT` into
/// `METRIC_HISTORY_DAY`, keeping every sum. Runs on the first login of a day,
/// under the account lock, so usually one day crosses the limit at a time.
pub(crate) async fn fold_old_metrics(db: &mut DbConn, account: i64) -> Result<u64> {
    let cutoff = format!("-{METRIC_DAYS_KEPT} days");
    let folded = crate::db::query(
        "INSERT INTO progression_metrics(account_id,day,kind,arg,arg2,value) \
         SELECT $1,$3,kind,arg,arg2,CASE WHEN SUM(value) > 9223372036854775807 THEN 9223372036854775807 ELSE CAST(SUM(value) AS INTEGER) END \
         FROM progression_metrics WHERE account_id=$1 AND day < date('now',$2) AND day <> $3 AND kind <> 'LoginDaily' \
         GROUP BY kind,arg,arg2 \
         ON CONFLICT(account_id,day,kind,arg,arg2) DO UPDATE \
         SET value=CASE WHEN progression_metrics.value > 9223372036854775807 - excluded.value THEN 9223372036854775807 ELSE progression_metrics.value + excluded.value END"
    )
    .bind(account).bind(&cutoff).bind(METRIC_HISTORY_DAY)
    .execute(&mut *db).await?.rows_affected();
    if folded > 0 {
        crate::db::query(
            "DELETE FROM progression_metrics WHERE account_id=$1 AND day < date('now',$2) AND day <> $3 AND kind <> 'LoginDaily'"
        )
        .bind(account).bind(&cutoff).bind(METRIC_HISTORY_DAY)
        .execute(&mut *db).await?;
    }
    Ok(folded)
}
pub(crate) async fn snapshot(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
) -> Result<Value> {
    let view = View::load(db, account).await?;
    Ok(build(state, view, None).0)
}

/// A snapshot's view and what each of its sections read, kept by `cache` so
/// the next snapshot re-evaluates only sections whose inputs changed. The
/// section values themselves are the snapshot's (`AchievementInfos`,
/// `SubQuestInfos`, `PlayRecordInfos`, in the same order).
pub(crate) struct Built {
    view: View,
    sections: Sections,
}
pub(crate) struct Sections {
    achievements: Vec<(i64, state::Deps)>,
    subquests: Vec<(i64, state::Deps)>,
    play_records: state::Deps,
}

thread_local! {
    /// Sections evaluated (not reused) by `build` on this thread (tests and
    /// the incremental snapshot's debug trace).
    pub(super) static EVALUATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
fn evaluated() {
    EVALUATED.with(|c| c.set(c.get() + 1));
}
thread_local! {
    /// Why sections were re-evaluated (what they read that changed), counted
    /// per cause while the `sprk_progression` debug trace is on.
    pub(super) static CAUSES: std::cell::RefCell<std::collections::BTreeMap<String, usize>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// Evaluate a snapshot from `view`. With `previous` (built from the same
/// tables on the same day) and what changed since, sections whose recorded
/// inputs are unchanged are reused instead of evaluated again.
fn build(state: &AppState, view: View, previous: Option<(Sections, Value, &state::Deps)>) -> (Value, Built) {
    let groups = state::mission_groups(state);
    let tables = &state.tables.progression;
    let (old, mut old_value, changed) = match previous {
        Some((sections, value, changed)) => (Some(sections), value, Some(changed)),
        None => (None, Value::Null, None),
    };
    let mut take = |key: &str| match old_value[key].take() { Value::Array(values) => values, _ => vec![] };
    let (old_achievements, old_subquests, old_play) = match old {
        Some(Sections { achievements, subquests, play_records }) => (Some(achievements), Some(subquests), Some(play_records)),
        None => (None, None, None),
    };
    let (old_achievement_values, old_subquest_values, old_play_values) =
        (take("AchievementInfos"), take("SubQuestInfos"), take("PlayRecordInfos"));
    // Same tables, so the previous sections are in the same order: reuse a
    // section (moving its value) unless something it read changed.
    let sections = |groups: &[(i64, Vec<usize>)], old: Option<Vec<(i64, state::Deps)>>, values: Vec<Value>,
                    evaluate: &dyn Fn(i64, &[usize]) -> Value| {
        let mut previous = old.filter(|o| o.len() == groups.len() && values.len() == groups.len())
            .map(|o| o.into_iter().zip(values));
        let mut deps = Vec::with_capacity(groups.len());
        let mut out = Vec::with_capacity(groups.len());
        for (id, rows) in groups {
            match previous.as_mut().and_then(Iterator::next) {
                Some(((old_id, old_deps), value)) if old_id == *id && !changed.is_some_and(|c| old_deps.affected_by(c)) => {
                    deps.push((*id, old_deps));
                    out.push(value);
                }
                other => {
                    evaluated();
                    if let (Some(((_, old_deps), _)), Some(changed)) = (&other, changed) {
                        if tracing::enabled!(target: "sprk_progression", tracing::Level::DEBUG) {
                            CAUSES.with(|c| { let mut c = c.borrow_mut(); for cause in old_deps.causes(changed) { *c.entry(cause).or_default() += 1; } });
                        }
                    }
                    let (value, read) = state::tracked(|| evaluate(*id, rows));
                    deps.push((*id, read));
                    out.push(value);
                }
            }
        }
        (deps, out)
    };
    let (achievements, achievement_values) = sections(&groups.achievements, old_achievements, old_achievement_values,
        &|id, rows| view.achievement_info(state, id, &state::rows_of(&tables.achievements, rows)));
    let (subquests, subquest_values) = sections(&groups.sub_quests, old_subquests, old_subquest_values,
        &|id, rows| view.subquest_info(state, id, &state::rows_of(&tables.sub_quests, rows)));
    let play_records = match old_play {
        Some(deps) if !changed.is_some_and(|c| deps.affected_by(c)) => {
            let mut records = old_play_values;
            // UpdatedTime is the observation time, not an evaluated input.
            for record in &mut records { record["UpdatedTime"] = json!(state.server_time_str()); }
            (deps, records)
        }
        _ => { evaluated(); let (records, deps) = state::tracked(|| play_record::snapshot(state, &view)); (deps, records) }
    };
    let claims = view.claims_all();
    let mut chapter = std::collections::BTreeMap::<i64, i64>::new();
    for c in claims.iter().filter(|c| c.0 == "chapter") {
        *chapter.entry(c.1).or_default() |= 1 << c.2;
    }
    let mut out = json!({"AchievementInfos":achievement_values,
        "SubQuestInfos":subquest_values,
        "MainQuestInfo":{"Step":0,"Progress":0},"LoginDailyCount":view.login_days(),
        "LoginDailyInfos":claims.iter().filter(|c|c.0=="login").map(|c|json!({"LoginDailyIndex":c.1,"CompletedCount":1,"CompletedTime":c.4})).collect::<Vec<_>>(),
        "NewbieMissionInfos":claims.iter().filter(|c|c.0=="newbie").map(|c|json!({"MissionIndex":c.1,"UpdateTime":c.4})).collect::<Vec<_>>(),
        "ChapterRewardInfos":chapter.into_iter().map(|(id,mask)|json!({"ChapterIndex":id,"LastRewardDiff":mask})).collect::<Vec<_>>(),
        "ClearMissionInfos":state.tables.progression.clear_missions.iter().map(|r|json!({"MissionIndex":n(r,"Index"),"LastStep":view.last("clear",n(r,"Index"),"all"),"Progress":view.quest(state,r),"RewardedTime":claims.iter().find(|c|c.0=="clear"&&c.1==n(r,"Index")).map(|c|c.4.clone())})).collect::<Vec<_>>()});
    out["OpendMissionCategories"] = opened_mission_categories(state, &view);
    let (play_deps, play_values) = play_records;
    out["PlayRecordInfos"] = json!(play_values);
    if let Some((step, progress)) = view.main_quest() {
        out["MainQuestInfo"] = json!({"Step":step,"Progress":progress});
    }
    let (attendance_datas, attendance_infos) = attendance::from_view(state, &view);
    out["AttendanceDatas"] = json!(attendance_datas);
    out["PlayerProductPurchaseInfos"] = json!(view.entitlements().iter().map(|(id,time)| json!({"ProductIndex":id,"PurchasedCount":1,"PurchasedTime":time,"StartTime":time})).collect::<Vec<_>>());
    out["AttendanceInfos"] = json!(attendance_infos);
    out["WorldMapEventInfos"] = json!(view.world_events());
    (out, Built { view, sections: Sections { achievements, subquests, play_records: play_deps } })
}
pub(crate) async fn mission_categories(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
) -> Result<Value> {
    Ok(opened_mission_categories(state, &View::load(db, account).await?))
}

fn opened_mission_categories(state: &AppState, view: &View) -> Value {
    json!(state.tables.progression.mission_categories.iter().filter(|r| {
        r["OpenConditionName"].as_str().unwrap_or("").is_empty() ||
        (r["OpenConditionName"] == "ClearQuestIndex" && r["OpenConditionArgs"][0] == "SubQuest"
         && r["OpenConditionArgs"][1].as_str().and_then(|s| s.parse::<i64>().ok())
             .is_some_and(|id| view.category_subquest_complete(state, id)))
    }).map(|r| json!({"MainCategoryIndex":r["MainCategoryIndex"],"SubCategoryIndex":r["SubCategoryIndex"]})).collect::<Vec<_>>())
}

pub(super) async fn handle(state: AppState, body: Bytes, action: &str) -> Result<Json<Value>> {
    let req = Request::parse_with_arrays(&body, &["AchievementIndices", "Steps", "SubQuestIndices"])?;
    let account = req.account(&state)?;
    let mut tx = crate::database::begin(&state.db).await?;
    item::init(&mut tx, &state, account).await?;
    touch_day(&mut tx, account).await?;
    match execute(&mut tx, &state, account, &req, action).await {
        Ok(mut out) => {
            // Refresh the snapshot after commit on a reader (it sees the claim):
            // the session cache re-evaluates only the missions the claim changed.
            tx.commit().await?;
            let session_key = req.0.get("SessionKey").or(req.0.get("SessionId")).map(String::as_str).unwrap_or("");
            let snapshot = cache::get(&state, session_key, account).await?;
            for (wire, field) in [
                ("AchievementInfos", "AchievementInfos"),
                ("ReservedMainQuestInfo", "MainQuestInfo"),
                ("ReservedClearMissionInfos", "ClearMissionInfos"),
                ("ReservedPlayRecordInfos", "PlayRecordInfos"),
            ] {
                out[wire] = snapshot[field].clone();
            }
            out["ReservedSubQuestInfos"] = json!(notifications::subquest_updates(&state, session_key, &snapshot["SubQuestInfos"]));
            Ok(Json(out))
        }
        Err(ServerError::InvalidRequest(code)) => {
            tx.rollback().await?;
            Ok(Json(
                json!({"BaseResult":"Success","Result":state.tables.hero_shop.result(action,&code)}),
            ))
        }
        Err(e) => Err(e),
    }
}
pub(super) async fn db_reward(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    r: &Value,
    rewards: &mut Rewards,
) -> Result<()> {
    let kind = r["Type"].as_str().unwrap_or("");
    let id = n(r, "Value");
    let count = n(r, "Count");
    if kind == "None" || r["Type"] == 0 {
        return Ok(());
    }
    if kind == "Item" || r["Type"] == 1 {
        item::give(
            db,
            state,
            account,
            ItemGrant {
                index: i32::try_from(id).map_err(|_| rule("InvalidRewardData"))?,
                count: i32::try_from(count).map_err(|_| rule("InvalidRewardData"))?,
                star: n(r, "Star") as i32,
                custom: 0,
            },
            rewards,
        )
        .await?;
    } else {
        let kind = match (kind, n(r, "Type")) {
            ("Gold", _) | (_, 2) => "Gold",
            ("Gem", _) | (_, 3) => "Gem",
            ("PvpCoin", _) | (_, 4) => "PvpCoin",
            ("Mileage", _) | (_, 6) => "Mileage",
            ("RaidPoint", _) | (_, 12) => "RaidPoint",
            ("FriendshipPoint", _) | (_, 14) => "FriendshipPoint",
            _ => return Err(rule("InvalidRewardData")),
        };
        if id <= 0 {
            return Err(rule("InvalidRewardData"));
        }
        rewards
            .currencies
            .push(hero::currency(db, account, kind, id).await?);
    }
    Ok(())
}
async fn achievement_reward(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    row: &Value,
    rewards: &mut Rewards,
    booster: &mut Option<Value>,
) -> Result<Vec<Value>> {
    let level: i64 = crate::db::query_scalar("SELECT team_level FROM user_info WHERE account_id=$1")
        .bind(account)
        .fetch_one(&mut *db)
        .await?;
    let mut stamina = vec![];
    for prefix in ["Reward", "Reward2"] {
        let amount = n(row, &format!("{prefix}Value"));
        let kind = row[format!("{prefix}Kind")].as_str().unwrap_or("");
        if kind == "None" {
            continue;
        }
        if amount <= 0 && !matches!(kind, "GoldTeamLevel" | "StaminaTeamLevel") {
            return Err(rule("InvalidRewardData"));
        }
        match kind {
            "Booster" => {
                let id = state
                    .tables
                    .get_item_index(row[format!("{prefix}Code")].as_str().unwrap_or(""))
                    .ok_or_else(|| rule("InvalidBooster"))?;
                if booster
                    .as_ref()
                    .is_some_and(|b| n(b, "ItemIndex") != id as i64)
                {
                    return Err(rule("InvalidBooster"));
                }
                *booster = Some(
                    item::activate_booster(
                        db,
                        state,
                        account,
                        id,
                        i32::try_from(amount).map_err(|_| rule("InvalidBooster"))?,
                    )
                    .await?,
                );
            }
            "TeamExp" => rewards.team_exp_to_add += amount,
            "Item" => {
                let code = row[format!("{prefix}Code")].as_str().unwrap_or("");
                let id = state
                    .tables
                    .get_item_index(code)
                    .ok_or_else(|| rule("InvalidRewardData"))?;
                item::give(
                    db,
                    state,
                    account,
                    ItemGrant {
                        index: id,
                        count: i32::try_from(amount).map_err(|_| rule("InvalidRewardData"))?,
                        star: 0,
                        custom: 0,
                    },
                    rewards,
                )
                .await?;
            }
            "GoldTeamLevel" => {
                let data = state
                    .tables
                    .inventory
                    .team_levels
                    .iter()
                    .find(|r| n(r, "Level") == level)
                    .ok_or_else(|| rule("InvalidRewardData"))?;
                rewards
                    .currencies
                    .push(hero::currency(db, account, "Gold", n(data, "DailyGold")).await?);
            }
            "Stamina" | "StaminaTeamLevel" => {
                let count = if kind == "StaminaTeamLevel" {
                    let data = state
                        .tables
                        .inventory
                        .team_levels
                        .iter()
                        .find(|r| n(r, "Level") == level)
                        .ok_or_else(|| rule("InvalidRewardData"))?;
                    n(data, "DailyBonusStamina")
                } else {
                    amount
                };
                let value = crate::currency::user(db, account, "stamina", count, 0).await?;
                stamina.push(json!({"Type":"Chicken","AddValue":count,"NewValue":value,"StaminaRechargeTime":null,"NextRechargeRemainTime":0,"FullRechargeRemainTime":0,"RechargeCount":0,"IsHide":false}));
            }
            "Gold" | "Gem" | "PvpCoin" | "FriendshipPoint" | "RaidPoint" | "WorldBossPoint" => rewards
                .currencies
                .push(hero::currency(db, account, kind, amount).await?),
            _ => return Err(rule("InvalidRewardData")),
        }
    }
    Ok(stamina)
}
fn arrays(req: &Request, key: &str) -> Result<Vec<i64>> {
    let raw: Vec<Value> = serde_json::from_str(req.text(key)).map_err(|_| rule("InvalidStep"))?;
    let v: Vec<i64> = raw.iter().map(|v| v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .ok_or_else(|| rule("InvalidStep"))).collect::<Result<_>>()?;
    if v.is_empty() || v.len() > 100 {
        return Err(rule("InvalidStep"));
    }
    Ok(v)
}
async fn execute(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    if action == "complete_monthly_hero" {
        let id = req.number("MonthlyHeroIndex", 0)?;
        let row = state.tables.battle.find("MonthlyHero", &[("Index", id)]).ok_or_else(|| rule("Fail"))?;
        let opened = row["OpenDate"].as_str().and_then(|v| chrono::NaiveDateTime::parse_from_str(v,"%Y-%m-%d %H:%M:%S").ok())
            .is_some_and(|v|v.and_utc() <= crate::clock::now());
        if !opened {return Err(rule("Fail"));}
        // The native request is the receipt after watching the story. There is
        // no battle or purchase prerequisite; the calendar date gates access.
        claim(db,account,"monthly_hero",id,1,"all").await?;
        let info=json!({"MonthlyHeroIndex":id,"CompletedTime":state.server_time_str()});
        crate::api::extensions::put(db,account,"monthly_hero",id,&info).await?;
        let mut rewards=Rewards::default();
        item::reward(db,state,account,n(row,"RewardIndex") as i32,&mut rewards).await?;
        let reward=item::reward_response(db,state,account,rewards).await?;
        let mut out=item::success();
        for (key,value) in reward.as_object().unwrap() {out[key]=value.clone();}
        out["Info"]=info;
        out["TeamExpResultInfos"]=out["ExpResultInfos"].clone();
        out["StaminaResultInfos"]=json!([]);
        out["DungeonInfos"]=json!([]);
        return Ok(out);
    }
    if action.contains("attendance") || action == "get_logindaily_reward" {
        return attendance::execute(db, state, account, req, action).await;
    }
    let table = &state.tables.progression;
    let view = View::load(db, account).await?;
    let mut out = item::success();
    match action {
        "get_achievements" | "check_achievements" => {}
        "reward_achievement" => {
            let ids = arrays(req, "AchievementIndices")?;
            let steps = arrays(req, "Steps")?;
            if ids.len() != steps.len() || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
                return Err(rule("InvalidStep"));
            }
            let mut rewards = Rewards::default();
            let mut stamina = vec![];
            let mut booster = None;
            let mut daily_claims = 0;
            for (id, last_step) in ids.into_iter().zip(steps) {
                // Native GetStepArray sends AchievementInfo.LastStep, not the
                // next reward step. Match it against saved state before advancing.
                let mut step = last_step.checked_add(1).filter(|_| last_step >= 0)
                    .ok_or_else(|| rule("InvalidStep"))?;
                let mut first = true;
                // General (Type 1, Normal Achievements) and Hero (Type 4, e.g.
                // every 10 hero levels) achievements claim every completed
                // step at once; the first step keeps the native errors and
                // later steps stop at the first unmet one.
                loop {
                let row = match table
                    .achievements
                    .iter()
                    .find(|r| n(r, "Index") == id && n(r, "Step") == step)
                {
                    Some(row) => row,
                    None if first => return Err(rule("InvalidAchievementIndex")),
                    None => break,
                };
                let p = period(row);
                if first && view.last("achievement", id, &p) != last_step {
                    return Err(rule("InvalidStep"));
                }
                let (value, target) = view.achievement(state, row);
                // Completing these server-validated battles proves access to
                // their native menus. Their client System predicates are not
                // general server conditions; do not reject an earned reward
                // solely because its exact menu predicate is unknown.
                let battle_access = value >= target && (view.history_proves_access(row) ||
                    (((matches!(n(row,"Type"),2|5) && matches!(row["Kind"].as_str(),Some("ClearWorldBossDaily"|"ClearWorldBossWeekly"))) ||
                        (n(row,"Type")==1 && row["Kind"]=="JoinWorldBoss")) &&
                        row["OpenCondition"]==json!(["System","MenuOpenCheckManager","WorldBoss"])) ||
                    (matches!(n(row,"Type"),2|5) && matches!(row["Kind"].as_str(),Some("ClearChallengeTowerDaily"|"ClearChallengeTowerWeekly")) &&
                        row["OpenCondition"]==json!(["System","CanGoDungeon","2","27"])));
                if (matches!(n(row, "Type"), 3 | 7 | 8 | 9) && !state::daily_hot_time(row))
                    || (!view.condition(&row["OpenCondition"]) && !battle_access)
                {
                    if !first { break; }
                    return Err(rule("RewardTimeEnded"));
                }
                if value < target {
                    if !first { break; }
                    return Err(rule("AchievementNotCleared"));
                }
                claim(db, account, "achievement", id, step, &p).await?;
                if n(row, "Type") == 2 {
                    daily_claims += 1;
                }
                stamina.extend(
                    achievement_reward(db, state, account, row, &mut rewards, &mut booster).await?,
                );
                if !matches!(n(row, "Type"), 1 | 4) { break; }
                first = false;
                step += 1;
                }
            }
            if !rewards.heroes.is_empty() {
                return Err(rule("InvalidRewardData"));
            }
            // Lakrak's Forge: daily missions also pay Orvel Castle Gold Coins.
            if daily_claims > 0 {
                let coins = crate::api::festivals::Calendar::load(db, state).await?.forge_daily_mission_coins();
                if coins > 0 {
                    rewards.currencies.push(hero::currency(db, account, "EventOrvelPoint", coins * daily_claims).await?);
                }
            }
            let r = item::reward_response(db, state, account, rewards).await?;
            out["ItemTimeDurationInfo"] = json!(booster);
            out["CurrencyResults"] = r["CurrencyResults"].clone();
            out["itemResults"] = r["ItemResults"].clone();
            out["equipItemInfos"] = r["EquipItemResults"].clone();
            out["staminaResults"] = json!(stamina);
            out["expResult"] = r["ExpResultInfos"].get(0).cloned().unwrap_or(Value::Null);
            out["FriendshipPointResults"] = json!(r["CurrencyResults"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c["CurrencyType"] == "FriendshipPoint")
                .collect::<Vec<_>>());
        }
        "complete_sub_quest" => {
            let ids = arrays(req, "SubQuestIndices")?;
            if ids.iter().any(|id| *id <= 0) || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
                return Err(rule("Fail"));
            }
            let mut infos = vec![];
            let mut results = vec![];
            for id in ids {
                let step = view.last("subquest", id, "all") + 1;
                let r = table
                    .sub_quests
                    .iter()
                    .find(|r| n(r, "QuestIndex") == id && n(r, "Step") == step)
                    .ok_or_else(|| rule("Fail"))?;
                if r["ClientOnly"] == true || view.quest(state, r) < n(r, "ReqProgress").max(1) {
                    return Err(rule("Fail"));
                }
                claim(db, account, "subquest", id, step, "all").await?;
                let mut rewards = Rewards::default();
                if n(r, "RewardIndex") > 0 {
                    item::reward(db, state, account, n(r, "RewardIndex") as i32, &mut rewards)
                        .await?;
                }
                results.push(item::reward_response(db, state, account, rewards).await?);
                infos.push(json!({"SubQuestIndex":id,"LastStep":step,"Progress":0}));
            }
            out["SucceededSubQuestInfos"] = json!(infos);
            out["RewardResults"] = json!(results);
        }
        "progress_client_main_quest" => {
            let current: Option<(i64, i64)> = crate::db::query_as(
                "SELECT step,progress FROM progression_main_quest WHERE account_id=$1",
            )
            .bind(account)
            .fetch_optional(&mut *db)
            .await?;
            let (step, old) = current.unwrap_or((1, 0));
            let r = table
                .main_quests
                .iter()
                .find(|r| n(r, "Step") == step && n(r, "QuestIndex") > 0)
                .ok_or_else(|| rule("QuestDataNotFound"))?;
            if r["ClientOnly"] != true {
                return Err(rule("NotClientOnly"));
            }
            let progress = (old + 1).min(n(r, "ReqProgress").max(1));
            crate::db::query("INSERT INTO progression_main_quest(account_id,step,progress) VALUES($1,$2,$3) ON CONFLICT(account_id) DO UPDATE SET step=excluded.step,progress=excluded.progress").bind(account).bind(step).bind(progress).execute(&mut *db).await?;
            out["Progress"] = json!(progress);
        }
        "get_clear_mission_reward" | "get_newbie_mission_reward" => {
            let id = req.number("MissionIndex", 0)?;
            let clear = action == "get_clear_mission_reward";
            let family = if clear { "clear" } else { "newbie" };
            let row = if clear {
                &table.clear_missions
            } else {
                &table.newbie_missions
            }
            .iter()
            .find(|r| n(r, "Index") == id)
            .ok_or_else(|| rule("InvalidClearMissionIndex"))?;
            if view.last(family, id, "all") > 0 {
                return Err(rule("InvalidClearMissionStep"));
            }
            let entitled = if clear {
                table.clear_products.iter().any(|p| {
                    n(p, "ProductGroupIndex") == n(row, "ProductGroupIndex")
                        && (n(p, "PurchaseType") != 2
                            || view.entitled(n(p, "PayShopProductIndex")))
                        && view.condition(&p["MissionOpenCondition"])
                })
            } else {
                let c = row["Condition"].as_array();
                if c.is_some_and(|c| {
                    c.len() == 3 && c[0] == "NewbieBuyItemBonusCount" && c[2] == "OneDollarShop"
                }) {
                    let needed = c.unwrap()[1]
                        .as_str()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(usize::MAX);
                    table
                        .newbie_products
                        .iter()
                        .filter(|p| {
                            n(p, "PurchaseType") == 2
                                && n(p, "RewardType") == 6
                                && n(p, "ProductGroupIndex") == n(row, "ProductGroupIndex")
                                && view.entitled(n(p, "PayShopProductIndex"))
                        })
                        .count()
                        >= needed
                } else {
                    view.condition(&row["Condition"])
                }
            };
            if !entitled {
                return Err(rule("CheckConditionNotPassed"));
            }
            if clear && view.quest(state, row) < n(row, "ReqProgress").max(1) {
                return Err(rule("ClearMissionNotCleared"));
            }
            claim(db, account, family, id, 1, "all").await?;
            let mut rewards = Rewards::default();
            item::reward(
                db,
                state,
                account,
                n(row, "RewardIndex") as i32,
                &mut rewards,
            )
            .await?;
            let r = item::reward_response(db, state, account, rewards).await?;
            for key in ["CurrencyResults", "ItemResults", "EquipItemResults"] {
                out[key] = r[key].clone();
            }
            out[if clear {
                "ClearMissionResult"
            } else {
                "NewbieMissionResult"
            }] = if clear {
                json!({"MissionIndex":id,"LastStep":1,"Progress":view.quest(state,row),"RewardedTime":state.server_time_str()})
            } else {
                json!({"MissionIndex":id,"UpdateTime":state.server_time_str()})
            };
        }
        "reward_clear_chapter" => {
            let id = req.number("ChapterIndex", 0)?;
            let step = req.number("Step", -1)?;
            let row = table
                .chapter_rewards
                .iter()
                .find(|r| n(r, "ChapterIndex") == id && n(r, "StepIndex") == step)
                .ok_or_else(|| rule("ChapterClearRewardDataNotFound"))?;
            if !(0..=7).contains(&step)
                || view
                    .claims_all()
                    .iter()
                    .any(|c| c.0 == "chapter" && c.1 == id && c.2 == step)
            {
                return Err(rule("WrongStep"));
            }
            if view.stars(state, id) < n(row, "RewardReqStar") {
                return Err(rule("NotEnoughStar"));
            }
            claim(db, account, "chapter", id, step, "all").await?;
            let mut rewards = Rewards::default();
            let value = if n(row, "RewardType") == 1 {
                state
                    .tables
                    .get_item_index(row["RewardItemCode"].as_str().unwrap_or(""))
                    .ok_or_else(|| rule("InvalidRewardData"))? as i64
            } else {
                n(row, "RewardCount")
            };
            db_reward(
                db,
                state,
                account,
                &json!({"Type":row["RewardType"],"Value":value,"Count":row["RewardCount"]}),
                &mut rewards,
            )
            .await?;
            let r = item::reward_response(db, state, account, rewards).await?;
            if r["HeroInfos"].as_array().unwrap().len() > 1
                || r["ItemResults"].as_array().unwrap().len() > 1
                || r["EquipItemResults"].as_array().unwrap().len() > 1
            {
                return Err(rule("InvalidRewardData"));
            }
            out["CurrencyResults"] = r["CurrencyResults"].clone();
            out["ItemResult"] = r["ItemResults"].get(0).cloned().unwrap_or(Value::Null);
            out["EquipItemResult"] = r["EquipItemResults"].get(0).cloned().unwrap_or(Value::Null);
            out["HeroAddResult"] = r["HeroInfos"]
                .get(0)
                .map(|h| json!({"HeroInfo":h,"TeamExpResult":r["ExpResultInfos"].get(0)}))
                .unwrap_or(Value::Null);
            let mask = view
                .claims_all()
                .iter()
                .filter(|c| c.0 == "chapter" && c.1 == id)
                .fold(1 << step, |m, c| m | (1 << c.2));
            out["RewardInfo"] = json!({"ChapterIndex":id,"LastRewardDiff":mask});
        }
        "receive_completed_reward" => return world_reward(db, state, account, req).await,
        _ => return Err(rule("Fail")),
    }
    Ok(out)
}

async fn world_reward(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
) -> Result<Value> {
    let chapter = req.number("ChapterIndex", 0)?;
    let dungeons = arrays(req, "DungeonIndices")?;
    let events = arrays(req, "EventIndices")?;
    if !state
        .tables
        .progression
        .chapters
        .iter()
        .any(|r| n(r, "Index") == chapter || n(r, "ChapterIndex") == chapter)
    {
        return Err(rule("ChapterNotFound"));
    }
    if dungeons.len() != events.len() {
        return Err(rule("WorldMapEventNotFound"));
    }
    let mut seen = BTreeSet::new();
    let mut removed = vec![];
    let mut rewards = Rewards::default();
    for (dungeon, event) in dungeons.into_iter().zip(events) {
        if !seen.insert((dungeon, event)) {
            return Err(rule("WorldMapEventNotFound"));
        }
        if state
            .tables
            .get_campaign_dungeon(chapter as i32, dungeon as i32)
            .is_none()
        {
            return Err(rule("DungeonNotFound"));
        }
        let data:Option<String>=crate::db::query_scalar("SELECT data FROM progression_world_events WHERE account_id=$1 AND chapter=$2 AND dungeon=$3 AND event=$4").bind(account).bind(chapter).bind(dungeon).bind(event).fetch_optional(&mut *db).await?;
        let data: Value = serde_json::from_str(&data.ok_or_else(|| rule("WorldMapEventNotFound"))?)
            .map_err(|_| rule("WorldMapEventNotFound"))?;
        if data["Completed"] != true {
            return Err(rule("NotCompleted"));
        }
        if n(&data, "Duration") != 0
            && data["NoExpire"] != true
            && data["NoExpireOnComplete"] != true
        {
            let time = chrono::NaiveDateTime::parse_from_str(
                data["OccuredTime"].as_str().unwrap_or(""),
                "%Y-%m-%d %H:%M:%S",
            )
            .map_err(|_| rule("WorldMapEventNotFound"))?
            .and_utc()
            .timestamp();
            if time + n(&data, "Duration") <= state.server_time() {
                return Err(rule("WorldMapEventNotFound"));
            }
        }
        for kind in ["Gold", "Gem"] {
            let amount = n(&data, &format!("Reward{kind}"));
            if amount > 0 {
                rewards
                    .currencies
                    .push(hero::currency(db, account, kind, amount).await?);
            }
        }
        if let Some(encoded) = data["RewardItems"].as_str().filter(|s| !s.is_empty()) {
            let entries: Vec<Value> =
                serde_json::from_str(encoded).map_err(|_| rule("InvalidRewardData"))?;
            for r in entries {
                let id = state
                    .tables
                    .get_item_index(r["Code"].as_str().unwrap_or(""))
                    .ok_or_else(|| rule("InvalidRewardData"))?;
                db_reward(
                    db,
                    state,
                    account,
                    &json!({"Type":"Item","Value":id,"Count":r["Count"],"Star":r["Star"]}),
                    &mut rewards,
                )
                .await?;
            }
        }
        // Persisted normalized reward definitions are server-owned, never supplied by a claim request.
        for r in data["Rewards"].as_array().into_iter().flatten() {
            db_reward(db, state, account, r, &mut rewards).await?;
        }
        crate::db::query("DELETE FROM progression_world_events WHERE account_id=$1 AND chapter=$2 AND dungeon=$3 AND event=$4").bind(account).bind(chapter).bind(dungeon).bind(event).execute(&mut *db).await?;
        removed.push(data);
    }
    let r = item::reward_response(db, state, account, rewards).await?;
    if !r["HeroInfos"].as_array().unwrap().is_empty() {
        return Err(rule("InvalidRewardData"));
    }
    Ok(
        json!({"BaseResult":"Success","Result":"Success","CurrencyResults":r["CurrencyResults"],"ItemResults":r["ItemResults"],"EquipItemInfos":r["EquipItemResults"],"ExpResult":r["ExpResultInfos"].get(0),"WorldMapEventInfos":[],"RemovedWorldMapEventInfos":removed,"WorldMapEventTimeInfos":[]}),
    )
}

/// SPRK assistant: claim every completed mission reward of `kind` (2 daily,
/// 5 weekly) through the native `reward_achievement` rule, one at a time so a
/// rejected claim leaves the others. Returns (claims, completed missions whose
/// reward could not be claimed, reward responses).
pub(crate) async fn assistant_missions(db: &mut DbConn, state: &AppState, account: i64, kind: i64) -> Result<(i64, i64, Vec<Value>)> {
    let table = &state.tables.progression;
    let (mut claims, mut left, mut results) = (0, 0, vec![]);
    // Several passes: a multi-step mission may unlock its next step.
    for _ in 0..8 {
        let view = View::load(db, account).await?;
        let mut progress = false;
        left = 0;
        let mut seen = BTreeSet::new();
        for row in table.achievements.iter().filter(|r| n(r, "Type") == kind) {
            let id = n(row, "Index");
            if !seen.insert(id) {
                continue;
            }
            let last = view.last("achievement", id, &period(row));
            let Some(next) = table.achievements.iter().find(|r| n(r, "Index") == id && n(r, "Step") == last + 1) else { continue };
            let (value, target) = view.achievement(state, next);
            if value < target {
                continue;
            }
            let request = Request(std::collections::HashMap::from([
                ("AchievementIndices".to_owned(), format!("[{id}]")),
                ("Steps".to_owned(), format!("[{last}]")),
            ]));
            crate::db::query("SAVEPOINT sprk_assistant_mission").execute(&mut *db).await?;
            match execute(db, state, account, &request, "reward_achievement").await {
                Ok(v) => {
                    crate::db::query("RELEASE SAVEPOINT sprk_assistant_mission").execute(&mut *db).await?;
                    claims += 1;
                    progress = true;
                    results.push(v);
                }
                Err(ServerError::InvalidRequest(_)) => {
                    crate::db::query("ROLLBACK TO SAVEPOINT sprk_assistant_mission").execute(&mut *db).await?;
                    left += 1;
                    crate::db::query("RELEASE SAVEPOINT sprk_assistant_mission").execute(&mut *db).await?;
                }
                Err(e) => return Err(e),
            }
        }
        if !progress {
            break;
        }
    }
    Ok((claims, left, results))
}
