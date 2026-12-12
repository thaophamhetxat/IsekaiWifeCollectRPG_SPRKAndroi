use super::*;

pub(super) fn calendars(state: &AppState, view: &View) -> Vec<Value> {
    let now = state.server_time_str();
    state
        .tables
        .progression
        .calendars
        .iter()
        .filter(|c| {
            c["Enabled"] != false
                && n(c, "OpenLevel") <= view.level()
                && c["StartDate"].as_str().is_none_or(|s| s <= now.as_str())
                && c["EndDate"].as_str().is_none_or(|s| s > now.as_str())
                && view.condition(&c["Conditions"])
        })
        .cloned()
        .collect()
}
/// Attendance after this transaction's own writes (the view may predate them).
pub(super) async fn snapshot(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    view: &View,
) -> Result<(Vec<Value>, Vec<Value>)> {
    let rows:Vec<(i64,i64,String,Option<String>)>=crate::db::query_as("SELECT idx,claims,last_day,completed_time FROM attendance_calendar_state WHERE account_id=$1").bind(account).fetch_all(db).await?;
    Ok(from_rows(state, view, &rows))
}
/// Attendance from the view's own calendar rows.
pub(super) fn from_view(state: &AppState, view: &View) -> (Vec<Value>, Vec<Value>) {
    from_rows(state, view, view.attendance())
}
fn from_rows(state: &AppState, view: &View, rows: &[(i64,i64,String,Option<String>)]) -> (Vec<Value>, Vec<Value>) {
    let mut infos = vec![];
    let mut datas = calendars(state, view);
    for c in &mut datas {
        let id = n(&c, "Index");
        let max = c["Reward"].as_array().unwrap().len() as i64;
        let row = rows.iter().find(|r| r.0 == id);
        let count = row.map(|r| r.1).unwrap_or(0);
        let today = row.is_some_and(|r| r.2 == state.server_date());
        let finished = n(&c, "Repeatable") == 0 && count >= max;
        let last = if count == 0 {
            0
        } else if today || finished {
            (count - 1) % max + 1
        } else {
            count % max
        };
        // The native client uses this as the next claimable day (not a count),
        // and reserves the login popup only when it is nonzero.
        c["AttendanceRewardableDays"] = json!(if today || finished { 0 } else { last + 1 });
        infos.push(json!({"AttendanceIndex":id,"CompletedDay":last,"LastRewardedDay":last,"CompletedTime":row.and_then(|r|r.3.clone()),"EndTime":c["EndDate"],"SuspendEndTime":null}));
    }
    (datas, infos)
}
pub(super) async fn execute(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    req: &Request,
    action: &str,
) -> Result<Value> {
    let view = View::load(db, account).await?;
    let mut out = item::success();
    if action == "attendance_info" {
        let (datas, infos) = snapshot(db, state, account, &view).await?;
        out["AttendanceInfos"] = json!(infos);
        out["AttendanceDatas"] = json!(datas);
        return Ok(out);
    }
    let mut rewards = Rewards::default();
    if action == "get_logindaily_reward" {
        let id = req.number("LoginDailyIndex", 0)?;
        let r = state
            .tables
            .progression
            .login_rewards
            .iter()
            .find(|r| n(r, "Index") == id)
            .ok_or_else(|| rule("AccumulateLoginRewardTableaNotFound"))?;
        if view.last("login", id, "all") > 0 {
            return Err(rule("AlreadyReceived"));
        }
        if view.login_days() < n(r, "Day") {
            return Err(rule("IsNotCondition"));
        }
        claim(db, account, "login", id, 1, "all").await?;
        for i in 1..=3 {
            db_reward(db,state,account,&json!({"Type":r[format!("Type{i}")],"Value":r[format!("Value{i}")],"Count":r[format!("Count{i}")]}),&mut rewards).await?;
        }
        out["LoginDailyRewardResult"] = item::reward_response(db, state, account, rewards).await?;
        out["LoginDailyInfo"] = json!({"LoginDailyIndex":id,"CompletedCount":1,"CompletedTime":state.server_time_str()});
    } else {
        let ids = if action == "get_all_conditional_attendance_reward" {
            req.ids("AttendanceIndex")?
        } else {
            vec![req.number("AttendanceIndex", 0)?]
        };
        if ids.is_empty() {
            return Err(rule("Fail"));
        }
        let calendars = calendars(state, &view);
        for id in ids {
            let c = calendars
                .iter()
                .find(|c| n(c, "Index") == id)
                .ok_or_else(|| rule("Fail"))?;
            let count:Option<(i64,String)>=crate::db::query_as("SELECT claims,last_day FROM attendance_calendar_state WHERE account_id=$1 AND idx=$2").bind(account).bind(id).fetch_optional(&mut *db).await?;
            let (count, day) = count.unwrap_or((0, String::new()));
            let days = c["Reward"].as_array().ok_or_else(|| rule("Fail"))?;
            if day == state.server_date() || (n(c, "Repeatable") == 0 && count >= days.len() as i64)
            {
                return Err(rule("AlreadyReceived"));
            }
            let reward = &days[count as usize % days.len()];
            let entries = reward["Reward"]
                .as_array()
                .ok_or_else(|| rule("InvalidRewardData"))?;
            if entries.is_empty() {
                return Err(rule("InvalidRewardData"));
            }
            // Direct delivery is used for local calendars; mail-only calendars need a delivery integration.
            if n(c, "SendMail") != 0 || entries.iter().any(|r| r["SendMail"] == true) {
                return Err(rule("InvalidRewardData"));
            }
            for r in entries {
                db_reward(db, state, account, r, &mut rewards).await?;
            }
            crate::db::query("INSERT INTO attendance_calendar_state(account_id,idx,claims,last_day,completed_time) VALUES($1,$2,$3,date('now'),datetime('now')) ON CONFLICT(account_id,idx) DO UPDATE SET claims=excluded.claims,last_day=excluded.last_day,completed_time=excluded.completed_time").bind(account).bind(id).bind(count+1).execute(&mut *db).await?;
        }
        out["AttendanceRewardResult"] = item::reward_response(db, state, account, rewards).await?;
        let (datas, infos) = snapshot(db, state, account, &view).await?;
        out["AttendanceInfos"] = json!(infos);
        out["AttendanceDatas"] = json!(datas);
    }
    Ok(out)
}

/// SPRK assistant: claim today's reward of every local attendance calendar,
/// plus one reward for each of `missed` earlier days (at most 7) the player
/// was away. Rewards advance in the native counter order, so a streak never
/// breaks; a calendar already claimed today still gets its missed days.
/// Mail-delivered and finished one-time calendars are skipped.
/// Returns (rewards claimed, of which catch-up days, reward response).
pub(crate) async fn assistant_claim(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    missed: i64,
) -> Result<(i64, i64, Value)> {
    let view = View::load(db, account).await?;
    let today = state.server_date();
    let mut rewards = Rewards::default();
    let (mut claims, mut caught_up) = (0, 0);
    for c in calendars(state, &view) {
        let Some(days) = c["Reward"].as_array().filter(|d| !d.is_empty()) else { continue };
        let mailed = n(&c, "SendMail") != 0
            || days.iter().any(|d| d["Reward"].as_array().is_none_or(|e| e.is_empty() || e.iter().any(|r| r["SendMail"] == true)));
        if mailed {
            continue;
        }
        let id = n(&c, "Index");
        let row: Option<(i64, String)> = crate::db::query_as("SELECT claims,last_day FROM attendance_calendar_state WHERE account_id=$1 AND idx=$2")
            .bind(account).bind(id).fetch_optional(&mut *db).await?;
        let (mut count, last) = row.unwrap_or((0, String::new()));
        let today_claim = i64::from(last != today);
        let mut want = missed.clamp(0, 7) + today_claim;
        if n(&c, "Repeatable") == 0 {
            want = want.min(days.len() as i64 - count).max(0);
        }
        if want == 0 {
            continue;
        }
        for _ in 0..want {
            let entries = days[count as usize % days.len()]["Reward"].as_array().ok_or_else(|| rule("InvalidRewardData"))?;
            for r in entries {
                db_reward(db, state, account, r, &mut rewards).await?;
            }
            count += 1;
        }
        claims += want;
        caught_up += (want - today_claim).max(0);
        crate::db::query("INSERT INTO attendance_calendar_state(account_id,idx,claims,last_day,completed_time) VALUES($1,$2,$3,date('now'),datetime('now')) ON CONFLICT(account_id,idx) DO UPDATE SET claims=excluded.claims,last_day=excluded.last_day,completed_time=excluded.completed_time")
            .bind(account).bind(id).bind(count).execute(&mut *db).await?;
    }
    let result = item::reward_response(db, state, account, rewards).await?;
    Ok((claims, caught_up, result))
}
