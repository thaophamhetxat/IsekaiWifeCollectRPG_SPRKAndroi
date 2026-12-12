//! Native stamina APIs share the same balances used by battles and rewards.
use crate::{
    api::{
        battle, community,
        extensions::{get, put},
        heroes,
        inventory::item::{n, rule},
        system::request::Request,
    },
    error::{Result, ServerError},
    state::AppState,
};
use axum::{body::Bytes, extract::State, Json};
use serde_json::{json, Value};
use crate::database::DbConn;
use crate::db::RowExt;
fn kind(s: &AppState, v: &str) -> Result<i64> {
    s.tables
        .services
        .enums
        .get("StaminaType")
        .and_then(|e| e.get(v))
        .copied()
        .or_else(|| v.parse().ok())
        .filter(|v| *v > 0 && *v <= 30)
        .ok_or_else(|| rule("InvalidStaminaType"))
}
fn name(s: &AppState, k: i64) -> Result<&str> {
    s.tables
        .services
        .enums
        .get("StaminaType")
        .and_then(|e| e.iter().find(|(_, v)| **v == k))
        .map(|(k, _)| k.as_str())
        .ok_or_else(|| rule("InvalidStaminaType"))
}
fn constant(s: &AppState, key: &str) -> Result<i64> {
    s.tables
        .services
        .rows("Constant")
        .iter()
        .find(|v| v["Key"] == key)
        .and_then(|v| v["Value"].as_str())
        .and_then(|v| v.parse().ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| rule("Fail"))
}
async fn counter(db: &mut DbConn, a: i64, k: i64) -> Result<Value> {
    let v = get(db, a, "stamina_recharges", k).await?;
    let days = super::recharge::reset_days(k);
    let day = super::recharge::period(crate::clock::now().date_naive(), days).to_string();
    let previous = v["Day"].as_str()
        .and_then(|v| chrono::NaiveDate::parse_from_str(v,"%Y-%m-%d").ok())
        .map(|v| super::recharge::period(v,days).to_string());
    Ok(if previous.as_deref().is_some_and(|previous| previous >= day.as_str()) {
        v
    } else {
        json!({"Day":day,"Count":0})
    })
}
/// The client's displayed Chicken stamina maximum: the team-level maximum plus
/// every owned hero's AddStamina bonus. Returns (cap, recharge interval).
pub(crate) async fn chicken_cap(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    team_level: i64,
) -> Result<(i64, i64)> {
    let ids: Vec<i32> = crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1")
        .bind(a)
        .fetch_all(&mut *db)
        .await?;
    chicken_cap_of(s, team_level, &ids)
}
/// `chicken_cap` for the owned hero indices `ids`.
fn chicken_cap_of(s: &AppState, team_level: i64, ids: &[i32]) -> Result<(i64, i64)> {
    let team = s
        .tables
        .services
        .find("TeamLevel", &[("Level", team_level)])
        .ok_or_else(|| rule("Fail"))?;
    let cap = n(team, "MaxStamina")
        + ids
            .iter()
            .filter_map(|id| s.tables.hero_shop.heroes.get(id))
            .map(|v| n(v, "AddStamina"))
            .sum::<i64>();
    Ok((cap, n(team, "RechargeStaminaSec").max(1)))
}
pub(crate) async fn chicken(db: &mut DbConn, s: &AppState, a: i64) -> Result<Value> {
    Ok(chicken_state(db, s, a).await?.result(0))
}
/// The stored Chicken balance after its recharge (`chicken` without the
/// result), so a charge can report its new balance without reading it again.
pub(crate) struct Chicken { pub added: i64, value: i64, anchor: i64, cap: i64, interval: i64, now: i64 }
pub(crate) async fn chicken_state(db: &mut DbConn, s: &AppState, a: i64) -> Result<Chicken> {
    // The balance, its level and the owned heroes (cap bonuses) in one read.
    let row = crate::db::query(
        "SELECT stamina,stamina_recharge_time,team_level,COALESCE((SELECT json_group_array(hero_index) FROM heroes WHERE account_id=$1),'[]') AS heroes FROM user_info WHERE account_id=$1",
    )
    .bind(a)
    .fetch_one(&mut *db)
    .await?;
    let (cap, interval) = chicken_cap_of(s, row.get("team_level"), &serde_json::from_str::<Vec<i32>>(&row.get::<String, _>("heroes")).map_err(|e| crate::error::ServerError::Internal(e.to_string()))?)?;
    let now = s.server_time();
    let old = row.get::<i64, _>("stamina");
    let stored = row.get::<i64, _>("stamina_recharge_time");
    let last = if stored <= 0 || stored > now { now } else { stored };
    let added = if old < cap {
        ((now - last) / interval).min(cap - old)
    } else {
        0
    };
    let value = old + added;
    let anchor = if value >= cap {
        now
    } else {
        last + added * interval
    };
    // Reading the balance writes only when the recharge changed it.
    if value != old || anchor != stored {
        crate::db::query("UPDATE user_info SET stamina=$1,stamina_recharge_time=$2 WHERE account_id=$3")
            .bind(value)
            .bind(anchor)
            .bind(a)
            .execute(db)
            .await?;
    }
    Ok(Chicken { added, value, anchor, cap, interval, now })
}
impl Chicken {
    /// The native result once `spent` more stamina is deducted, at the time
    /// the balance was read. Deducting never completes a recharge step: the
    /// anchor is already within one interval of that time, so reading the
    /// balance again would recharge nothing and write nothing.
    pub(crate) fn result(&self, spent: i64) -> Value {
        let value = self.value - spent;
        let (cap, interval, now) = (self.cap, self.interval, self.now);
        let anchor = if value >= cap { now } else { self.anchor };
        let next = if value < cap {
            interval - (now - anchor)
        } else {
            0
        };
        json!({"Type":"Chicken","AddValue":if spent == 0 { self.added } else { 0 },"NewValue":value,"StaminaRechargeTime":chrono::DateTime::from_timestamp(anchor,0).unwrap().format("%Y-%m-%d %H:%M:%S").to_string(),"NextRechargeRemainTime":next,"FullRechargeRemainTime":if value<cap{next+(cap-value-1)*interval}else{0},"RechargeCount":0,"IsHide":false})
    }
}
pub(crate) async fn snapshot(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    k: i64,
) -> Result<Value> {
    let mut v = match k {
        1 => chicken(db, s, a).await?,
        2 | 20 => community::tickets(db, s, a, name(s, k)?, 0).await?,
        10 => community::guild_ticket(db, s, a, 0).await?,
        _ => battle::charge_key(db, s, a, k, 0).await?,
    };
    v["RechargeCount"] = counter(db, a, k).await?["Count"].clone();
    Ok(v)
}
pub(crate) async fn login(s: &AppState, a: i64) -> Result<Value> {
    use crate::api::system::prefetch;
    let mut tx = crate::database::begin(&s.db).await?;
    crate::api::inventory::item::init(&mut tx, s, a).await?;
    // Every type reads its key and recharge-count rows: one statement per table.
    let rows = prefetch::Rows::default()
        .load(&mut tx, prefetch::Table::Battle, a, &["key"]).await?
        .load(&mut tx, prefetch::Table::Extension, a, &["stamina_recharges"]).await?
        .load(&mut tx, prefetch::Table::Community, a, &["tickets", "guild_ticket"]).await?;
    let out = prefetch::scope(rows, login_in(&mut tx, s, a)).await?;
    tx.commit().await?;
    Ok(out)
}
/// The login balances inside the caller's transaction, which holds the
/// account lock and has initialized the inventory.
pub(crate) async fn login_in(tx: &mut DbConn, s: &AppState, a: i64) -> Result<Value> {
    let mut out = vec![];
    for k in (1..=30).filter(|k| !matches!(k, 3 | 4 | 7)) {
        out.push(snapshot(&mut *tx, s, a, k).await?);
    }
    Ok(json!(out))
}

/// Kinds `login_in` reads, by table, written only through `put`.
pub(crate) const LOGIN_EXTENSION_KINDS: &[&str] = &["stamina_recharges"];

/// The battle, community and stamina login snapshots (in that order) in one
/// transaction under the account lock, with one prefetch for all three: the
/// lobby and login run them back to back, and separately they cost three
/// lock/commit cycles, three inventory checks and repeated row reads.
pub(crate) async fn locked_logins(s: &AppState, a: i64) -> Result<(Value, Value, Value)> {
    use crate::api::system::prefetch;
    let mut tx = crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *tx, a).await?;
    let rows = prefetch::Rows::default()
        .load(&mut tx, prefetch::Table::Battle, a, crate::api::battle::LOGIN_BATTLE_KINDS).await?
        .load(&mut tx, prefetch::Table::Extension, a, LOGIN_EXTENSION_KINDS).await?
        .load(&mut tx, prefetch::Table::Community, a, &["tickets", "guild_ticket", "withdraw"]).await?;
    let out = prefetch::scope(rows, async {
        let battle = crate::api::battle::login_in(&mut tx, s, a).await?;
        let community = crate::api::community::login_in(&mut tx, s, a).await?;
        let stamina = login_in(&mut tx, s, a).await?;
        Ok::<_, crate::error::ServerError>((battle, community, stamina))
    }).await?;
    tx.commit().await?;
    Ok(out)
}

pub(crate) async fn add(
    db: &mut DbConn, s: &AppState, a: i64, k: i64, amount: i64,
) -> Result<Value> {
    add_inner(db,s,a,k,amount,false).await
}
pub(crate) async fn refund(
    db: &mut DbConn,s:&AppState,a:i64,k:i64,amount:i64,
) -> Result<Value> {
    add_inner(db,s,a,k,amount,true).await
}
async fn add_inner(
    db:&mut DbConn,s:&AppState,a:i64,k:i64,amount:i64,allow_overflow:bool,
) -> Result<Value> {
    if amount <= 0 { return Err(rule("InvalidCost")); }
    let before = snapshot(db,s,a,k).await?;
    let new = n(&before,"NewValue").checked_add(amount)
        .ok_or_else(||rule("MaxStamina"))?;
    if let Some(def)=s.tables.services.find("Stamina", &[("StaminaType",k)]) {
        if !allow_overflow && def["AllowOverflow"] == false && def["MaxCountValue"].as_str()
            .and_then(|v|v.parse::<i64>().ok()).is_some_and(|cap|new>cap) {
            return Err(rule("MaxStamina"));
        }
    }
    match k {
        2 | 20 => { community::tickets(db,s,a,name(s,k)?,amount).await?; }
        10 => { community::guild_ticket(db,s,a,amount).await?; }
        15 => {
            crate::db::query("UPDATE community_state SET data=json_set(data,'$.Count',$1) WHERE owner=$2 AND kind='guild_conquest_keys' AND idx=0")
                .bind(new).bind(a).execute(&mut *db).await?;
        }
        1 | 11 | 13 => {
            let column=match k {1=>"stamina",11=>"world_boss_ticket",_=>"sword2"};
            crate::db::query(sqlx::AssertSqlSafe(format!("UPDATE user_info SET {column}=$1 WHERE account_id=$2")))
                .bind(new).bind(a).execute(&mut *db).await?;
        }
        _ => {
            let mut key=battle::get(db,a,"key",k).await?;
            key["Count"]=json!(new);
            battle::put(db,a,"key",k,&key).await?;
        }
    }
    let mut result=snapshot(db,s,a,k).await?;
    result["AddValue"]=json!(n(&before,"AddValue")+amount+n(&result,"AddValue"));
    Ok(result)
}
pub(crate) async fn execute(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    path: &str,
) -> Result<Value> {
    if path.ends_with("get_stamina_infos") {
        let raw = r.text("StaminaTypes");
        let values: Vec<Value> = serde_json::from_str(raw).unwrap_or_else(|_| vec![json!(raw)]);
        if values.is_empty() || values.len() > 30 {
            return Err(rule("InvalidStaminaType"));
        }
        let mut out = vec![];
        for v in values {
            let k = kind(
                s,
                &v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string()),
            )?;
            out.push(snapshot(db, s, a, k).await?);
        }
        return Ok(json!({"StaminaResults":out}));
    }
    let k = kind(s, r.text("StaminaType"))?;
    let mut out = snapshot(db, s, a, k).await?;
    if path.ends_with("get_stamina") {
        return Ok(json!({"StaminaResult":out}));
    }
    let mut count = counter(db, a, k).await?;
    let (amount, gold, gem) = if path.ends_with("buy_stamina") {
        if k != 1 {
            return Err(rule("InvalidStaminaType"));
        }
        (constant(s, "BuyStamina")?, 0, constant(s, "BuyStaminaGem")?)
    } else {
        let def = s
            .tables
            .services
            .find("Stamina", &[("StaminaType", k)])
            .ok_or_else(|| rule("InvalidStaminaType"))?;
        if n(def, "RechargeCostType") != 1 {
            return Err(rule("InvalidStaminaType"));
        }
        if def["IsResetLimit"] == true && n(&count, "Count") >= n(def, "ResetLimitCount") {
            return Err(rule("ResetLimitExceeded"));
        }
        let cost = |key: &str| -> Result<i64> {
            let Some(v) = def[key].as_array().filter(|v| !v.is_empty()) else {
                return Ok(0);
            };
            v[(n(&count, "Count") as usize).min(v.len() - 1)]
                .as_str()
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|v| *v >= 0)
                .ok_or_else(|| rule("Fail"))
        };
        let amount = def["ResetCount"]
            .as_array()
            .and_then(|v| v.first())
            .and_then(Value::as_i64)
            .filter(|v| *v > 0)
            .ok_or_else(|| rule("InvalidStaminaType"))?;
        let max = def["MaxCountValue"]
            .as_str()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        if (def["AllowOverflow"] == false || matches!(n(def, "MaxCountType"), 4 | 6))
            && n(&out, "NewValue") + amount > max
        {
            return Err(rule("MaxStamina"));
        }
        (
            amount,
            cost("RechargeGoldValue")?,
            cost("RechargeGemValue")?,
        )
    };
    if gold == 0 && gem == 0 {
        return Err(rule("InvalidStaminaType"));
    }
    if gold > 0 {
        heroes::currency(db, a, "Gold", -gold).await?;
    }
    let currency = heroes::currency(
        db,
        a,
        if gem > 0 { "Gem" } else { "Gold" },
        if gem > 0 { -gem } else { 0 },
    )
    .await?;
    let recovered=n(&out,"AddValue");
    out=add(db,s,a,k,amount).await?;
    out["AddValue"]=json!(recovered+n(&out,"AddValue"));
    count["Count"] = json!(n(&count, "Count") + 1);
    put(db, a, "stamina_recharges", k, &count).await?;
    out["RechargeCount"] = count["Count"].clone();
    Ok(json!({"CurrencyResult":currency,"StaminaResult":out}))
}
async fn legacy(s: AppState, body: Bytes, path: &str) -> Result<Json<Value>> {
    let mut r = Request::parse(&body)?;
    r.0.insert("StaminaType".into(), "Chicken".into());
    let body = serde_urlencoded::to_string(&r.0).map_err(|_| rule("Fail"))?;
    crate::api::services::execute_request(
        &s,
        path,
        &axum::http::HeaderMap::new(),
        Bytes::from(body),
    )
    .await
    .map(Json)
}
pub async fn get_stamina_info(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    legacy(s, body, "user/get_stamina").await
}
pub async fn buy_stamina(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    legacy(s, body, "user/buy_stamina").await
}
pub async fn use_stamina(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let r = Request::parse(&body)?;
    let a = r.account(&s)?;
    let amount = r.number("Amount", 0)?;
    if amount <= 0 {
        return Err(rule("InvalidCost"));
    }
    let mut tx = crate::database::begin(&s.db).await?;
    crate::api::inventory::item::init(&mut tx, &s, a).await?;
    chicken(&mut tx, &s, a).await?;
    let mut out = battle::charge_key(&mut tx, &s, a, 1, amount).await?;
    // Eclipse points are already stored; this response has no field for them.
    if let Some(v) = out.as_object_mut() { v.remove("EclipsePointAward"); }
    tx.commit().await?;
    Ok(Json(
        json!({"BaseResult":"Success","Result":"Success","StaminaResult":out}),
    ))
}
pub async fn restore_stamina(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    Request::parse(&body)?.account(&s)?;
    Err(ServerError::InvalidRequest(
        "Stamina restoration requires a server reward".into(),
    ))
}
