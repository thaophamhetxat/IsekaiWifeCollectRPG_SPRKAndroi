//! SPRK assistant (Trợ lý): routine daily chores the player ticks in the
//! client's Assistant window (Etc menu), run by the server's own rules.
//!
//! `/sprk/assistant/get` returns the tasks, the saved choices, the last run
//! and its summary; `/sprk/assistant/save` stores the choices;
//! `/sprk/assistant/run` runs the ticked tasks and returns the refreshed
//! missions. The server also runs them at login, before the login snapshot.
//!
//! Rules:
//! - Today's login is counted first, then the tasks run in `TASKS` order:
//!   Dispatch, guild and shop complete missions, so missions follow them, and
//!   guild rewards arrive by mail, so mail is last.
//! - Only ticked tasks run. Every run collects whatever can be collected now:
//!   the game's own ledgers (claims, received mail, collected dispatches) stop
//!   a second payment. Only the gold shop is limited to one purchase round a
//!   day, which keeps its gold budget.
//! - A task is marked done for the day (`Done`) only when it really received
//!   something. `Seen` is the last day attendance was checked without an
//!   error: days up to it are never caught up again.
//! - Attendance pays one reward per day away (at most 7) plus today, in the
//!   native order (no broken streak); a task ticked later never catches up
//!   days before it was ticked.
//! - Never spends ruby: a task whose transaction lowers the player's ruby is
//!   rolled back and reported. No gacha, selling, enhancing or upgrading.
//!   Gold is spent only by the gold-shop task, within its daily budget.
//! - Each task commits on its own; a failing task leaves the others.
use crate::api::{inventory::item::n, system::request::Request};
use crate::database::DbConn;
use crate::error::{Result, ServerError};
use crate::state::AppState;
use axum::{body::Bytes, extract::State, Json};
use serde_json::{json, Value};

const KIND: &str = "sprk_assistant";
const MAX_CATCH_UP_DAYS: i64 = 7;
/// Gold-shop task: at most this much gold a day, never below the reserve.
pub(crate) const SHOP_DAILY_GOLD: i64 = 300_000;
pub(crate) const SHOP_GOLD_RESERVE: i64 = 1_000_000;

/// In running order: (key, name, description, available, reason when unavailable)
const TASKS: [(&str, &str, &str, bool, &str); 8] = [
    ("attendance", "Điểm danh", "Nhận quà điểm danh hôm nay và bù các ngày vắng (tối đa 7 ngày), chuỗi không đứt.", true, ""),
    ("dispatch", "Dispatch", "Nhận các đợt Dispatch đã xong và gửi lại đúng đợt đó (tốn năng lượng như khi tự gửi).", true, ""),
    ("guild", "Check-in guild", "Điểm danh guild hôm nay và nhận mốc thưởng điểm danh (thưởng gửi qua thư).", true, ""),
    ("guild_gold", "Đóng góp guild bằng vàng", "Chưa hỗ trợ: đóng góp guild của server chỉ dùng ruby.", false, "Server chỉ có đóng góp bằng ruby — trợ lý không chi ruby."),
    ("shop", "Shop giá vàng", "Mua vật phẩm (không mua trang bị) ở shop Thương nhân, Sách kỹ năng, Đá linh hồn, Rune; tối đa 300.000 vàng/ngày, luôn giữ lại 1.000.000 vàng.", true, ""),
    ("daily", "Nhiệm vụ hằng ngày", "Nhận thưởng các nhiệm vụ ngày đã hoàn thành.", true, ""),
    ("weekly", "Nhiệm vụ tuần", "Nhận thưởng các nhiệm vụ tuần đã hoàn thành.", true, ""),
    ("mail", "Nhận thư", "Nhận toàn bộ quà trong hộp thư; thư không nhận được (túi đầy) được giữ lại.", true, ""),
];

pub(crate) fn today() -> i64 {
    crate::clock::now().timestamp().div_euclid(86400)
}
fn date(day: i64) -> String {
    chrono::DateTime::from_timestamp(day * 86400, 0).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

async fn load(db: &mut DbConn, a: i64) -> Result<Value> {
    let v = crate::api::extensions::get(db, a, KIND, 0).await?;
    Ok(if v.is_object() { v } else { json!({"Tasks": {}, "Enabled": {}, "Done": {}, "LastRunDay": 0}) })
}

fn ticked(state: &Value, key: &str) -> bool {
    state["Tasks"][key] == true && TASKS.iter().any(|t| t.0 == key && t.3)
}

fn tasks_view(state: &Value) -> Value {
    json!(TASKS.iter().map(|(key, name, desc, available, reason)| json!({
        "Key": key, "Name": name, "Description": desc, "Available": available, "Reason": reason,
        "Checked": *available && state["Tasks"][*key] == true,
        "LastDay": if n(&state["Done"], key) > 0 { date(n(&state["Done"], key)) } else { String::new() },
    })).collect::<Vec<_>>())
}

async fn view(db: &mut DbConn, a: i64) -> Result<Value> {
    let state = load(db, a).await?;
    let summary = crate::api::extensions::get(db, a, KIND, 1).await?;
    let last = n(&state, "LastRunDay");
    Ok(json!({
        "BaseResult": "Success", "Result": "Success", "SprkAssistant": 1,
        "ServerTime": crate::clock::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "Today": date(today()), "LastRunDay": if last > 0 { date(last) } else { String::new() },
        "LastRunTime": state["LastRunTime"].clone(),
        "Tasks": tasks_view(&state), "Summary": summary,
        "ShopDailyGold": SHOP_DAILY_GOLD, "ShopGoldReserve": SHOP_GOLD_RESERVE,
    }))
}

pub async fn get(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let mut db = s.db.acquire().await?;
    Ok(Json(view(&mut db, a).await?))
}

/// `Tasks`: a JSON object {key: bool}. A task ticked now starts from today:
/// it never catches up days before it was ticked.
pub async fn save(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let chosen: Value = serde_json::from_str(req.text("Tasks")).map_err(|_| ServerError::InvalidRequest("InvalidTasks".into()))?;
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    save_choices(&mut tx, a, &chosen).await?;
    let out = view(&mut tx, a).await?;
    tx.commit().await?;
    Ok(Json(out))
}

pub(crate) async fn save_choices(db: &mut DbConn, a: i64, chosen: &Value) -> Result<()> {
    let mut state = load(db, a).await?;
    let day = today();
    for (key, _, _, available, _) in TASKS {
        let on = available && chosen[key] == true;
        if on && state["Tasks"][key] != true {
            state["Enabled"][key] = json!(day);
        }
        state["Tasks"][key] = json!(on);
    }
    crate::api::extensions::put(db, a, KIND, 0, &state).await
}

pub async fn run(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let a = req.account(&s)?;
    let summary = run_for(&s, a, today()).await?;
    let mut out = view(&mut *s.db.acquire().await?, a).await?;
    out["RunSummary"] = summary;
    // The client applies these like any native reply, so its mission screens
    // show what was just claimed.
    let key = req.0.get("SessionKey").or(req.0.get("SessionId")).map(String::as_str).unwrap_or("");
    let missions = crate::api::progression::cache::get(&s, key, a).await?;
    for (wire, field) in [
        ("AchievementInfos", "AchievementInfos"),
        ("ReservedMainQuestInfo", "MainQuestInfo"),
        ("ReservedClearMissionInfos", "ClearMissionInfos"),
        ("ReservedPlayRecordInfos", "PlayRecordInfos"),
    ] {
        out[wire] = missions[field].clone();
    }
    out["ReservedSubQuestInfos"] = json!(crate::api::progression::notifications::subquest_updates(&s, key, &missions["SubQuestInfos"]));
    Ok(Json(out))
}

/// Player balances read before and after each task.
async fn wallet(db: &mut DbConn, a: i64) -> Result<(i64, i64, i64)> {
    Ok(crate::db::query_as("SELECT gold,gem,stamina FROM user_info WHERE account_id=$1").bind(a).fetch_one(&mut *db).await?)
}

/// Items, equipment (count per (item, star)) and other currencies from native
/// reward responses.
fn collect(v: &Value, items: &mut std::collections::BTreeMap<i64, i64>, equipment: &mut std::collections::BTreeMap<(i64, i64), i64>, other: &mut std::collections::BTreeMap<String, i64>) {
    match v {
        Value::Object(map) => {
            for (k, x) in map {
                match k.as_str() {
                    "ItemResults" | "itemResults" => for r in x.as_array().into_iter().flatten() {
                        *items.entry(n(r, "ItemIndex")).or_default() += n(r, "AddCount");
                    },
                    "ItemResult" if x.is_object() => { *items.entry(n(x, "ItemIndex")).or_default() += n(x, "AddCount"); }
                    "EquipItemResults" | "equipItemInfos" | "EquipItems" => for r in x.as_array().into_iter().flatten() {
                        *equipment.entry((n(r, "ItemIndex"), n(r, "Star"))).or_default() += 1;
                    },
                    "CurrencyResults" => for r in x.as_array().into_iter().flatten() {
                        let kind = r["CurrencyType"].as_str().unwrap_or("").to_owned();
                        if !matches!(kind.as_str(), "Gold" | "Gem" | "") && n(r, "AddValue") > 0 {
                            *other.entry(kind).or_default() += n(r, "AddValue");
                        }
                    },
                    _ => collect(x, items, equipment, other),
                }
            }
        }
        Value::Array(list) => for x in list { collect(x, items, equipment, other); },
        _ => {}
    }
}

/// What a task did. `got`: it really received (or sent, bought) something.
struct Outcome {
    got: bool,
    detail: String,
    responses: Vec<Value>,
}

/// Run every ticked task on `day`. Public for tests (which move the day).
pub(crate) async fn run_for(s: &AppState, a: i64, day: i64) -> Result<Value> {
    crate::api::progression::assistant_touch_login(s, a).await?;
    let state = { let mut db = s.db.acquire().await?; load(&mut db, a).await? };
    let last = n(&state, "LastRunDay");
    let absent = if last > 0 { (day - last - 1).clamp(0, MAX_CATCH_UP_DAYS) } else { 0 };
    let mut reports = vec![];
    let (mut gold_in, mut gold_out, mut gem_in, mut stamina_in, mut stamina_out) = (0, 0, 0, 0, 0);
    let mut equipment = std::collections::BTreeMap::new();
    let mut items = std::collections::BTreeMap::new();
    let mut other = std::collections::BTreeMap::new();
    if ticked(&state, "mail") || ticked(&state, "guild") {
        // Global mail lands in the inbox in its own transaction.
        crate::api::community::mail::assistant_deliver(s, a).await?;
    }
    for (key, name, _, available, reason) in TASKS {
        if !available {
            if state["Tasks"][key] == true {
                reports.push(json!({"Key": key, "Name": name, "Status": "skipped", "Detail": reason}));
            }
            continue;
        }
        if !ticked(&state, key) {
            continue;
        }
        let mut tx = crate::database::begin(&s.db).await?;
        crate::postgres::lock_account(&mut *tx, a).await?;
        let mut current = load(&mut tx, a).await?;
        let done = n(&current["Done"], key);
        if key == "shop" && done >= day {
            reports.push(json!({"Key": key, "Name": name, "Status": "already", "Detail": "Đã mua hôm nay — giữ hạn mức vàng mỗi ngày."}));
            continue;
        }
        // Days this task missed: since it last ran, never before it was ticked.
        // Attendance ignores `last`: a day it failed is still owed.
        let since = done.max(n(&current["Seen"], key)).max(n(&current["Enabled"], key) - 1)
            .max(if key == "attendance" { 0 } else { last });
        let missed = if since > 0 { (day - since - 1).clamp(0, MAX_CATCH_UP_DAYS) } else { 0 };
        let before = wallet(&mut tx, a).await?;
        let outcome = task(&mut tx, s, a, key, missed).await;
        let after = wallet(&mut tx, a).await?;
        let (status, detail, responses) = match outcome {
            Ok(o) if after.1 < before.1 => {
                tracing::warn!(task = key, "SPRK assistant: ruby would be spent; rolled back");
                ("error", format!("Đã hủy: tác vụ sẽ tiêu ruby ({}).", o.detail), vec![])
            }
            Ok(o) if key != "shop" && after.0 < before.0 => ("error", format!("Đã hủy: tác vụ sẽ tiêu vàng ({}).", o.detail), vec![]),
            Ok(o) if o.got => ("done", o.detail, o.responses),
            Ok(o) => (if done >= day { "already" } else { "nothing" }, o.detail, vec![]),
            Err(ServerError::InvalidRequest(code)) if key == "guild" && code.starts_with("Already") =>
                ("already", "Đã check-in guild hôm nay.".into(), vec![]),
            Err(ServerError::InvalidRequest(code)) => ("skipped", reason_text(key, &code), vec![]),
            Err(e) => {
                tracing::warn!(task = key, error = %e, "SPRK assistant: task failed");
                ("error", format!("Lỗi: {e}"), vec![])
            }
        };
        if status == "done" || (key == "attendance" && matches!(status, "already" | "nothing")) {
            if status == "done" {
                current["Done"][key] = json!(day);
            }
            if key == "attendance" {
                current["Seen"][key] = json!(day);
            }
            crate::api::extensions::put(&mut tx, a, KIND, 0, &current).await?;
            tx.commit().await?;
            let (g, r, st) = (after.0 - before.0, after.1 - before.1, after.2 - before.2);
            if g >= 0 { gold_in += g } else { gold_out -= g }
            gem_in += r.max(0);
            if st >= 0 { stamina_in += st } else { stamina_out -= st }
            for v in &responses { collect(v, &mut items, &mut equipment, &mut other); }
        } else {
            tx.rollback().await?;
        }
        reports.push(json!({"Key": key, "Name": name, "Status": status, "Detail": detail}));
    }
    // Keep the day's useful summary: a later run that found nothing new does
    // not replace it.
    let ran = !reports.is_empty() && (last < day || reports.iter().any(|r| matches!(r["Status"].as_str(), Some("done" | "error"))));
    let summary = json!({
        "Day": date(day), "Time": crate::clock::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "AbsentDays": absent, "Tasks": reports,
        "Gold": gold_in, "GoldSpent": gold_out, "Gem": gem_in, "Stamina": stamina_in, "StaminaSpent": stamina_out,
        "Items": items.iter().filter(|(k, c)| **k > 0 && **c > 0).map(|(k, c)| json!({"ItemIndex": k, "Count": c})).collect::<Vec<_>>(),
        "Equipment": equipment.values().sum::<i64>(), "Currencies": other,
        "Equips": equipment.iter().filter(|((k, _), _)| *k > 0).map(|((k, star), c)| json!({"ItemIndex": k, "Star": star, "Count": c})).collect::<Vec<_>>(),
    });
    let mut summary = summary;
    {
        let mut db = s.db.acquire().await?;
        let (g, r, st) = wallet(&mut db, a).await?;
        summary["Balances"] = json!({"Gold": g, "Gem": r, "Stamina": st});
    }
    if ran {
        let mut tx = crate::database::begin(&s.db).await?;
        let mut current = load(&mut tx, a).await?;
        current["LastRunDay"] = json!(day.max(n(&current, "LastRunDay")));
        current["LastRunTime"] = summary["Time"].clone();
        crate::api::extensions::put(&mut tx, a, KIND, 0, &current).await?;
        crate::api::extensions::put(&mut tx, a, KIND, 1, &summary).await?;
        tx.commit().await?;
    }
    Ok(summary)
}

fn reason_text(key: &str, code: &str) -> String {
    match (key, code) {
        ("guild", "NoGuild") => "Chưa vào guild.".into(),
        _ => format!("Bỏ qua ({code})."),
    }
}

/// One task inside the caller's transaction.
async fn task(db: &mut DbConn, s: &AppState, a: i64, key: &str, missed: i64) -> Result<Outcome> {
    let outcome = |got: bool, detail: String, responses: Vec<Value>| Ok(Outcome { got, detail, responses });
    match key {
        "attendance" => {
            let (claims, caught, result) = crate::api::progression::assistant_attendance(db, s, a, missed).await?;
            if claims == 0 {
                return outcome(false, "Không có quà điểm danh mới (đã nhận hôm nay).".into(), vec![]);
            }
            outcome(true, format!("Nhận {claims} lượt điểm danh ({caught} ngày bù + hôm nay{}).", if claims > caught { "" } else { " đã nhận trước" }), vec![result])
        }
        "mail" => {
            let (got, kept, results) = crate::api::community::mail::assistant_receive(db, s, a).await?;
            let detail = match (got, kept) {
                (0, 0) => "Hộp thư không còn quà.".into(),
                (_, 0) => format!("Đã nhận {got} thư."),
                _ => format!("Đã nhận {got} thư, còn {kept} thư chưa nhận được (túi đầy?)."),
            };
            outcome(got > 0, detail, results)
        }
        "daily" | "weekly" => {
            let (claims, left, results) = crate::api::progression::assistant_missions(db, s, a, if key == "daily" { 2 } else { 5 }).await?;
            let mut detail = match (claims, left) {
                (0, 0) => "Không còn nhiệm vụ đã xong nào chờ nhận thưởng.".into(),
                (_, 0) => format!("Đã nhận thưởng {claims} nhiệm vụ."),
                _ => format!("Đã nhận thưởng {claims} nhiệm vụ, còn {left} nhiệm vụ chưa nhận được (túi đầy?)."),
            };
            if claims > 0 && missed > 0 {
                detail.push_str(" Ngày vắng không có tiến độ nhiệm vụ nên không bù.");
            }
            outcome(claims > 0, detail, results)
        }
        "dispatch" => {
            let (collected, resent, results, notes) = crate::api::battle::assistant_dispatch(db, s, a, true).await?;
            let mut detail = if collected == 0 { "Chưa có đợt Dispatch nào xong.".into() } else { format!("Nhận {collected} đợt xong, gửi lại {resent} đợt.") };
            if !notes.is_empty() {
                detail.push_str(&format!(" Không xử lý được: {}.", notes.join(", ")));
            }
            outcome(collected > 0, detail, results)
        }
        "guild" => match crate::api::community::assistant_guild_checkin(db, s, a).await? {
            Some(v) => outcome(true, format!("Đã check-in guild hôm nay.{}", if missed > 0 { " Ngày vắng không bù (guild tính theo ngày thật)." } else { "" }), vec![v]),
            None => Err(ServerError::InvalidRequest("NoGuild".into())),
        },
        "shop" => {
            let (spent, bought) = crate::api::inventory::shop::assistant_gold_shop(db, s, a, SHOP_DAILY_GOLD, SHOP_GOLD_RESERVE).await?;
            if bought.is_empty() {
                return outcome(false, "Không có món nào mua được trong hạn mức vàng.".into(), vec![]);
            }
            let items = bought.iter().map(|b| json!({"ItemResult": {"ItemIndex": b["ItemIndex"], "AddCount": b["Count"]}})).collect();
            outcome(true, format!("Mua {} món, tốn {spent} vàng.", bought.len()), items)
        }
        _ => Err(ServerError::InvalidRequest("UnknownTask".into())),
    }
}

#[cfg(test)]
#[path = "assistant_tests.rs"]
mod tests;
