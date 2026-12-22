//! Social, arena, and guild services. Mutations share the inventory write transaction.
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
use axum::{
    body::Bytes,
    extract::{OriginalUri, State},
    Json,
};
use serde_json::{json, Value};
use crate::database::DbConn;
use crate::db::RowExt;
use std::collections::BTreeSet;
pub(crate) mod arena;
pub(crate) mod bots;
mod bot_events;
mod bot_gear;
mod bot_life;
mod bot_max;
mod bot_mind;
mod bot_guilds;
pub(crate) mod solo;
pub(crate) mod rank100;
pub(crate) mod duel;
pub mod chat;
pub mod friend;
mod guild;
pub mod mail;
mod progression;
#[cfg(test)]
mod social_tests;
#[cfg(test)]
mod dispatch_duel_tests;
#[cfg(test)]
mod attendance_tests;
#[cfg(test)]
pub(crate) mod tests;
mod warfare;
pub(crate) mod conquest;
#[cfg(test)]
mod conquest_tests;
pub(crate) use conquest::{enter as conquest_enter, finish as conquest_finish, validate as conquest_validate, tickets as conquest_tickets, damage as conquest_damage};
pub(crate) use warfare::{raid_enter, raid_finish, raid_validate, raid_damage};

pub(crate) async fn guild_reward_boost(db: &mut DbConn, s: &AppState, a: i64) -> Result<(i64, i64)> {
    // Membership, the guild's existence and its stored info in one read; the
    // bonus needs only the skill levels, normalized as `guild::view` does.
    let row: Option<(Option<i64>, Option<String>)> = crate::db::query_as("SELECT g.guild_id,(SELECT data FROM community_state WHERE owner=m.guild_id AND kind='guild' AND idx=0) \
        FROM guild_members m LEFT JOIN guilds g ON g.guild_id=m.guild_id WHERE m.account_id=$1")
        .bind(a).fetch_optional(&mut *db).await?;
    let Some((guild, stored)) = row else { return Ok((0, 0)); };
    if guild.is_none() { return Err(rule("NoGuild")); }
    let stored: Value = stored.map(|v| parse(&v)).transpose()?.unwrap_or(Value::Null);
    let mut skills = stored["SkillInfos"].as_array().cloned().unwrap_or_default();
    for def in s.tables.arena_guild.rows("GuildSkill") {
        let id = n(def, "GuildSkillIndex");
        if !skills.iter().any(|v| n(v, "SkillIndex") == id) {
            skills.push(json!({"SkillIndex":id,"SkillLevel":1}));
        }
    }
    let mut result = (0, 0);
    for skill in &skills {
        let id = n(skill, "SkillIndex");
        let Some(def) = s.tables.arena_guild.find("GuildSkill", &[("GuildSkillIndex", id)]) else { continue; };
        let Some(level) = s.tables.arena_guild.find("GuildSkillLevel", &[("GuildSkillIndex", id), ("GuildSkillLevel", n(skill, "SkillLevel").max(1))]) else { continue; };
        let value = level["Values"][0].as_i64().unwrap_or(0);
        match n(def, "BonusType") { 3 => result.0 += value, 1 => result.1 += value, _ => {} }
    }
    Ok(result)
}

/// Guild Coins earned from stamina today (UTC), as PlayerGuildPointInfo's
/// DailyAccGuildPoint reports it.
pub(crate) async fn daily_guild_point(db: &mut DbConn, a: i64) -> Result<i64> {
    let v = get(db, a, "guild_point_daily", 0).await?;
    Ok(if v["Day"] == day() { n(&v, "Acc") } else { 0 })
}
/// Completes a GuildPointResult that did not come from stamina. The client
/// overwrites its DailyAccGuildPoint with NewDailyAccValue on every result,
/// so a missing value would read as 0.
pub(crate) async fn guild_point_result(db: &mut DbConn, a: i64, mut result: Value) -> Result<Value> {
    if result["AddDailyAccValue"].is_null() {
        result["AddDailyAccValue"] = json!(0);
    }
    result["NewDailyAccValue"] = json!(daily_guild_point(db, a).await?);
    Ok(result)
}
/// Spent stamina earns Guild Coins for the member (up to MaxDailyAccGuildPoint
/// a day; the Guild Master earns and may hold GuildMasterAdd*Percentage more),
/// plus Activity Score for the guild and the member's weekly score, as
/// natively. Returns null outside a guild, otherwise the GuildPointResult,
/// GuildActivityPointResult and GuildMemberAccActivityPointResult EndCampaign
/// carries.
pub(crate) async fn stamina_activity(db: &mut DbConn, s: &AppState, a: i64, spent: i64) -> Result<Value> {
    let spent = spent.max(0);
    if spent == 0 {
        return Ok(Value::Null);
    }
    // Lock the guild so concurrent members' battles do not lose each other's points.
    // With today's coins (the member's own row: its account lock is held).
    let guild: Option<(i64, i64, Option<String>)> = crate::db::query_as("SELECT g.guild_id,m.role,        (SELECT data FROM community_state WHERE owner=$1 AND kind='guild_point_daily' AND idx=0)         FROM guild_members m JOIN guilds g ON g.guild_id=m.guild_id WHERE m.account_id=$1")
        .bind(a).fetch_optional(&mut *db).await?;
    let Some((g, role, daily)) = guild else { return Ok(Value::Null); };
    let mut out = json!({});
    let master = role == 2;
    let bonus = |key: &str, value: i64| if master { value.saturating_mul(100 + constant(s, key, 20).max(0)) / 100 } else { value };
    let cap = bonus("GuildMasterAddDailyAccGuildPointPercentage", constant(s, "MaxDailyAccGuildPoint", 1000));
    let daily = match crate::api::system::prefetch::get(crate::api::system::prefetch::Table::Community, a, "guild_point_daily", 0) {
        Some(row) => row,
        None => daily,
    };
    let daily = daily.map(|v| parse::<Value>(&v)).transpose()?.unwrap_or(Value::Null);
    let acc = if daily["Day"] == day() { n(&daily, "Acc") } else { 0 };
    let coins = bonus("GuildMasterAddGuildPointPercentage", spent.saturating_mul(settings(s, "GuildPointPerStamina", 1).max(0)))
        .min((cap - acc).max(0));
    if coins > 0 {
        let mut result = hero::currency(db, a, "GuildPoint", coins).await?;
        put(db, a, "guild_point_daily", 0, &json!({"Day":day(),"Acc":acc + coins})).await?;
        result["AddDailyAccValue"] = json!(coins);
        result["NewDailyAccValue"] = json!(acc + coins);
        out["GuildPointResult"] = result;
    }
    let gain = spent.saturating_mul(settings(s, "GuildActivityPerStamina", 1).max(0));
    if gain <= 0 {
        return Ok(if coins > 0 { out } else { Value::Null });
    }
    // The guild's row after its lock, with the member's row, in one read.
    use crate::api::system::prefetch::{self, Table};
    let (info, member): (Option<String>, Option<String>) = match (prefetch::get(Table::Community, g, "guild", 0), prefetch::get(Table::Community, a, "guild_member", g)) {
        (Some(info), Some(member)) => (info, member),
        _ => crate::db::query_as("SELECT (SELECT data FROM community_state WHERE owner=$1 AND kind='guild' AND idx=0),            (SELECT data FROM community_state WHERE owner=$2 AND kind='guild_member' AND idx=$1)")
            .bind(g).bind(a).fetch_one(&mut *db).await?,
    };
    let mut info = info.map(|v| parse::<Value>(&v)).transpose()?.unwrap_or(Value::Null);
    if info.is_null() {
        info = guild::state(db, s, g).await?;
    }
    let total = n(&info, "ActivityPoint").saturating_add(gain);
    info["ActivityPoint"] = json!(total);
    // Save the guild state and mirrored exp column in the same transaction.
    let data = info.to_string();
    crate::db::query("INSERT INTO community_state(owner,kind,idx,data) VALUES($1,'guild',0,$2) ON CONFLICT(owner,kind,idx) DO UPDATE SET data=excluded.data")
        .bind(g).bind(&data).execute(&mut *db).await?;
    crate::db::query("UPDATE guilds SET exp=$2 WHERE guild_id=$1")
        .bind(g).bind(total).execute(&mut *db).await?;
    crate::api::system::prefetch::put(crate::api::system::prefetch::Table::Community, g, "guild", 0, data);
    let mut m = guild::member_state_of(s, member.map(|v| parse::<Value>(&v)).transpose()?.unwrap_or(Value::Null));
    let mine = n(&m, "AccActivityPoint").saturating_add(gain);
    m["AccActivityPoint"] = json!(mine);
    let data = m.to_string();
    crate::db::query("INSERT INTO community_state(owner,kind,idx,data) VALUES($1,'guild_member',$2,$3) ON CONFLICT(owner,kind,idx) DO UPDATE SET data=excluded.data")
        .bind(a).bind(g).bind(&data).execute(&mut *db).await?;
    crate::db::query("UPDATE guild_members SET contribution=contribution+$3 WHERE account_id=$1 AND guild_id=$2")
        .bind(a).bind(g).bind(gain).execute(&mut *db).await?;
    crate::api::system::prefetch::put(crate::api::system::prefetch::Table::Community, a, "guild_member", g, data);
    out["GuildActivityPointResult"] = json!({"NewValue":total});
    out["GuildMemberAccActivityPointResult"] = json!({"AddValue":gain,"NewValue":mine});
    Ok(out)
}

pub fn routes(t: &crate::tables::BattleTable) -> axum::Router<AppState> {
    let mut router = axum::Router::new();
    for p in t.contracts.keys() {
        router = router.route(&format!("/{p}"), axum::routing::post(handle));
    }
    router
}
pub async fn handle(
    State(s): State<AppState>,
    OriginalUri(uri): OriginalUri,
    body: Bytes,
) -> Result<Json<Value>> {
    execute_request(&s, uri.path().trim_start_matches('/'), body)
        .await
        .map(Json)
}
pub(crate) async fn execute_request(s: &AppState, path: &str, body: Bytes) -> Result<Value> {
    let mut r = if path.starts_with("match/") || path.starts_with("global_arena/") {
        Request::parse_with_arrays(&body, &["HeroIndices", "AliveHeroIndices"])?
    } else if path.starts_with("guild_arena/") {
        Request::parse_with_arrays(&body, &["HeroIndices", "AliveHeroIndices", "HeroIndices1", "HeroIndices2", "HeroIndices3", "HeroIndices4", "HeroIndices5", "SkillSlotIndices1", "SkillSlotIndices2", "SkillSlotIndices3", "SkillSlotIndices4", "SkillSlotIndices5"])?
    } else { Request::parse(&body)? };
    let a = r.account(s)?;
    let path = match path {
        "guild/info" => "guild/get_guildbasicinfo",
        "guild/create" => "guild/create_guild",
        "guild/join" => "guild/request_join_guild",
        "guild/leave" => "guild/withdraw_guild",
        "guild/search" => "guild/get_guildlist",
        _ => path,
    };
    for (old, new) in [("GuildName", "name"), ("SearchText", "name")] {
        if !r.0.contains_key(new) {
            if let Some(v) = r.0.get(old).cloned() {
                r.0.insert(new.into(), v);
            }
        }
    }
    if let Some(fields) = s
        .tables
        .arena_guild
        .contracts
        .get(path)
        .and_then(|v| v["Request"].as_object())
    {
        for (key, typ) in fields {
            if let Some(e) = typ.as_str().and_then(|t| s.tables.arena_guild.enums.get(t)) {
                if let Some(raw) = r.0.get_mut(key) {
                    if let Some(v) = e.get(raw) {
                        *raw = v.to_string();
                    }
                }
            }
        }
    }
    let action = path.rsplit('/').next().unwrap_or("");
    let arena = matches!(path.split('/').next(), Some("match" | "global_arena"));
    // Honor snapshots are reads: build them before queueing for the writer.
    let prebuilt = if arena { arena::prebuild(s, a, &r, action).await? } else { Default::default() };
    let mut tx = crate::database::begin(&s.db).await?;
    if !crate::api::system::performance::observation(&format!("/{path}")) {
        // Takes the account lock: one request per player at a time.
        item::init(&mut tx, s, a).await?;
        // Guild content reads and rewrites rows shared by all members (guild
        // raid HP, conquest, guild arena, member list), so members of one
        // guild take turns.
        if !arena {
            let guild: Option<i64> = crate::db::query_scalar("SELECT guild_id FROM guild_members WHERE account_id=$1")
                .bind(a).fetch_optional(&mut *tx).await?;
            if let Some(g) = guild { crate::postgres::lock_guild(&mut tx, g).await?; }
        } else {
            // Matchmaking pairs two players and charges both, so arena
            // requests take turns (they are short).
            crate::postgres::lock_arena_queue(&mut tx).await?;
        }
    }
    let result = match path.split('/').next().unwrap_or("") {
        "guild" => guild::execute(&mut tx, s, a, &r, action).await,
        "match" | "global_arena" => arena::execute_prebuilt(&mut tx, s, a, &r, action, prebuilt).await,
        _ => warfare::execute(&mut tx, s, a, &r, path).await,
    };
    match result {
        Ok(v) => {
            tx.commit().await?;
            if matches!(path.split('/').next(), Some("match" | "global_arena")) && action == "cancel_match" {
                crate::api::battle::cooperative::arena_http_cancelled(s,a).await?;
            }
            let mut out = response(s, path);
            merge(&mut out, v);
            Ok(out)
        }
        Err(ServerError::InvalidRequest(code)) => {
            tx.rollback().await?;
            if matches!(path.split('/').next(), Some("match" | "global_arena")) && action == "register_match"
                && matches!(code.as_str(),"CannotPlayInBattle"|"AlreadyOnBattleHero"|"NoHeroes"|"InvalidHero"|"WaitMore"|"MatchingBlocked") {
                duel::registration_failed(s,a,&r).await?;
            }
            let allowed = s
                .tables
                .arena_guild
                .contracts
                .get(path)
                .and_then(|v| v["Results"].as_array())
                .is_some_and(|v| v.contains(&json!(code)));
            Ok(json!({"BaseResult":"Success","Result":if allowed{code}else{"Fail".into()}}))
        }
        Err(e) => Err(e),
    }
}
fn response(s: &AppState, path: &str) -> Value {
    let mut out = item::success();
    if let Some(fields) = s
        .tables
        .arena_guild
        .contracts
        .get(path)
        .and_then(|v| v["Response"].as_object())
    {
        for (key, typ) in fields {
            let t = typ.as_str().unwrap_or("");
            out[key] = if t.ends_with("[]") {
                json!([])
            } else if t == "bool" {
                json!(false)
            } else if matches!(t, "byte" | "int" | "long") {
                json!(0)
            } else {
                Value::Null
            };
        }
    }
    out
}
fn merge(out: &mut Value, v: Value) {
    if let Some(m) = v.as_object() {
        for (k, v) in m {
            out[k] = v.clone();
        }
    }
}
fn int(r: &Request, k: &str) -> Result<i64> {
    let n = r.number(k, 0)?;
    if n < 0 || n > i32::MAX as i64 {
        return Err(rule("InvalidValue"));
    }
    Ok(n)
}
fn flag(r: &Request, k: &str) -> Result<bool> {
    match r.text(k) {
        "" | "false" | "False" | "0" => Ok(false),
        "true" | "True" | "1" => Ok(true),
        _ => Err(rule("InvalidValue")),
    }
}
fn ids(r: &Request, k: &str, max: usize) -> Result<Vec<i64>> {
    let values: Vec<Value> = serde_json::from_str(if r.text(k).is_empty() {
        "[]"
    } else {
        r.text(k)
    })
    .map_err(|_| rule("InvalidHero"))?;
    let ids: Vec<i64> = values.iter().map(|v| v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok())).ok_or_else(|| rule("InvalidHero")))
        .collect::<Result<_>>()?;
    if ids.len() > max
        || ids.iter().any(|v| *v <= 0 || *v > i32::MAX as i64)
        || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
    {
        return Err(rule("InvalidHero"));
    }
    Ok(ids)
}
fn now() -> i64 {
    crate::clock::now().timestamp()
}
fn time(v: i64) -> String {
    chrono::DateTime::from_timestamp(v, 0)
        .unwrap()
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}
fn day() -> String {
    crate::clock::now().format("%Y-%m-%d").to_string()
}
fn settings(s: &AppState, k: &str, default: i64) -> i64 {
    s.tables.arena_guild.rules[k].as_i64().unwrap_or(default)
}
fn constant(s: &AppState, k: &str, default: i64) -> i64 {
    s.tables.hero_shop.constant(k, default)
}
fn row<'a>(s: &'a AppState, t: &str, f: &[(&str, i64)]) -> Result<&'a Value> {
    s.tables
        .arena_guild
        .find(t, f)
        .ok_or_else(|| rule("InvalidValue"))
}
fn parse<T: serde::de::DeserializeOwned>(v: &str) -> Result<T> {
    serde_json::from_str(v).map_err(|e| ServerError::Internal(e.to_string()))
}
async fn get(db: &mut DbConn, a: i64, kind: &str, idx: i64) -> Result<Value> {
    use crate::api::system::prefetch;
    let v: Option<String> = match prefetch::get(prefetch::Table::Community, a, kind, idx) {
        Some(row) => row,
        None => crate::db::query_scalar("SELECT data FROM community_state WHERE owner=$1 AND kind=$2 AND idx=$3")
            .bind(a)
            .bind(kind)
            .bind(idx)
            .fetch_optional(db)
            .await?,
    };
    v.map(|v| parse(&v))
        .transpose()
        .map(|v| v.unwrap_or(Value::Null))
}
async fn put(db: &mut DbConn, a: i64, kind: &str, idx: i64, v: &Value) -> Result<()> {
    let data = v.to_string();
    crate::db::query("INSERT INTO community_state(owner,kind,idx,data) VALUES($1,$2,$3,$4) ON CONFLICT(owner,kind,idx) DO UPDATE SET data=excluded.data").bind(a).bind(kind).bind(idx).bind(&data).execute(db).await?;
    crate::api::system::prefetch::put(crate::api::system::prefetch::Table::Community, a, kind, idx, data);
    Ok(())
}
async fn claim(
    db: &mut DbConn,
    a: i64,
    k: &str,
    target: i64,
    period: &str,
) -> Result<()> {
    if crate::db::query(
        "INSERT INTO community_claims(account,kind,target,period) VALUES($1,$2,$3,$4) ON CONFLICT DO NOTHING",
    )
    .bind(a)
    .bind(k)
    .bind(target)
    .bind(period)
    .execute(db)
    .await?
    .rows_affected()
        != 1
    {
        return Err(rule("AlreadyCompleted"));
    }
    Ok(())
}
async fn reward(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    idx: i64,
    rewards: &mut Rewards,
) -> Result<()> {
    if idx > 0 {
        item::reward(db, s, a, idx as i32, rewards).await?;
    }
    Ok(())
}
async fn rewards(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    reward: Rewards,
) -> Result<Value> {
    item::reward_response(db, s, a, reward).await
}
pub(crate) async fn cached_hero(db: &mut DbConn, a: i64, id: i64) -> Result<Value> {
    let mut h = hero::info(db, a, id as i32).await?;
    // All equipped pieces (1-10 native, 11 the ring) in one statement: snapshots run per Hero, and
    // Honor/inspection build up to ~200 of them in one transaction.
    let slots: Vec<i64> = (1..=crate::models::hero::EQUIP_PARTS as i64).map(|part| n(&h, &format!("EquipItemSlotIndex{part}"))).collect();
    let rows = crate::db::query("SELECT * FROM equip_items WHERE account_id=$1 AND slot_index IN (SELECT value FROM json_each($2))")
        .bind(a)
        .bind(json!(slots).to_string())
        .fetch_all(&mut *db)
        .await?;
    for (part, slot) in (1..=crate::models::hero::EQUIP_PARTS as i64).zip(slots) {
        let r = rows.iter().find(|r| r.get::<i64, _>("slot_index") == slot);
        h[format!("EquipItemInfo{part}")] = r
            .map(|r| json!(crate::models::equip::EquipItemInfo::from_row(r)))
            .unwrap_or(Value::Null);
        if r.is_some() {
            h[format!("EquipItemInfo{part}")]["SoulWeaponInfo"] =
                crate::api::extensions::get(db, a, "soul", slot).await?;
        }
    }
    h["PunishmentRuneOptionInfos"] = crate::api::extensions::punishment::options(db, a, &h).await?;
    crate::api::extensions::cosmetics::complete_snapshot_appearance(db, a, &mut h).await?;
    Ok(h)
}
async fn user(db: &mut DbConn, a: i64) -> Result<Value> {
    let r=crate::db::query("SELECT (CASE WHEN a.nick IS NULL OR a.nick = '' THEN a.nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = a.account_id), '') || a.nick END) AS nick,a.last_login,u.team_level,u.avatar_hero_index FROM accounts a JOIN user_info u ON u.account_id=a.account_id WHERE a.account_id=$1").bind(a).fetch_optional(db).await?.ok_or_else(||rule("GuildMemberNotFound"))?;
    Ok(
        json!({"AccountId":a,"Nick":r.get::<String,_>("nick"),"TeamLevel":r.get::<i64,_>("team_level"),"AvatarHeroIndex":r.get::<i64,_>("avatar_hero_index"),"LastLoginTime":r.get::<Option<String>,_>("last_login"),"MatchScore":0,"SeasonWin":0,"SeasonLose":0}),
    )
}
pub(crate) async fn validate_shop(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    shop: i64,
) -> Result<i64> {
    let (g, _) = guild::membership(db, a).await?;
    let info = guild::state(db, s, g).await?;
    let building = info["GuildBuildingInfos"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| n(v, "BuildingIndex") == 3)
        .ok_or_else(|| rule("ContentsDisabled"))?;
    let level = n(building, "BuildingLevel");
    if level <= 0 {
        return Err(rule("ContentsDisabled"));
    }
    let data = row(s, "GuildBuilding", &[("Index", 3), ("Level", level)])?;
    if shop != n(data, "ShopIndex") && !matches!(shop, 20 | 21 | 27) {
        return Err(rule("ContentsDisabled"));
    }
    Ok(level)
}
/// The login snapshot inside the caller's transaction, which holds the
/// account lock and has initialized the inventory
/// (`account::stamina::locked_logins`).
pub(crate) async fn login_in(tx: &mut DbConn, s: &AppState, a: i64) -> Result<Value> {
    let mut tx = tx;
    arena::settle(&mut tx, s, a).await?;
    warfare::settle(&mut tx, s, a).await?;
    conquest::settle(&mut tx,s,a).await?;
    let mut out = json!({"BattleInfo":arena::battle_info(&mut tx,s,a).await?,"SwordResult":arena::tickets(&mut tx,s,a,"Sword",0).await?,"GuildPoint":hero::currency(&mut tx,a,"GuildPoint",0).await?["NewValue"],"DailyAccGuildPoint":daily_guild_point(&mut tx,a).await?});
    out["GuildRaidTicket"] = guild_ticket(&mut tx, s, a, 0).await?;
    let withdrawal = get(&mut tx, a, "withdraw", 0).await?;
    out["MiscInfo"] = json!({"GuildWithdrawCount":n(&withdrawal,"Count"),"GuildWithdrawTime":if n(&withdrawal,"At")>0{json!(time(n(&withdrawal,"At")))}else{Value::Null}});
    if let Ok((g, _)) = guild::membership(&mut tx, a).await {
        out["MyGuildInfo"] = guild::state(&mut tx, s, g).await?;
        out["GuildMemberInfo"] = guild::member(&mut tx, s, a).await?;
    }
    Ok(out)
}
pub(crate) async fn guild_ticket(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    amount: i64,
) -> Result<Value> {
    let mut info = get(db,a,"guild_ticket",0).await?;
    let stored = info.clone();
    let current:i64 = crate::db::query_scalar("SELECT guild_raid_ticket FROM user_info WHERE account_id=$1")
        .bind(a).fetch_one(&mut *db).await?;
    info["Count"] = json!(if info.is_null(){current.max(2)}else{current});
    let def = s.tables.services.find("Stamina", &[("StaminaType",10)])
        .ok_or_else(||rule("InvalidStaminaType"))?;
    let overrides = &s.tables.battle.rules["EntryRechargeOverrides"]["GuildRaidTicket"];
    let (mut saved,mut result) = crate::api::account::recharge::at(
        &info,def,overrides,current,crate::clock::now(),(-amount).max(0))?;
    if amount>0 {
        saved["Count"] = json!(n(&saved,"Count").checked_add(amount)
            .ok_or_else(||rule("MaxStamina"))?);
        let added=n(&result,"AddValue")+amount;
        let refreshed=crate::api::account::recharge::at(&saved,def,overrides,current,crate::clock::now(),0)?;
        saved=refreshed.0; result=refreshed.1; result["AddValue"]=json!(added);
    }
    // Reading the balance writes only when the recharge changed it.
    if n(&saved,"Count") != current {
        crate::db::query("UPDATE user_info SET guild_raid_ticket=$1 WHERE account_id=$2")
            .bind(n(&saved,"Count")).bind(a).execute(&mut *db).await?;
    }
    if saved != stored { put(db,a,"guild_ticket",0,&saved).await?; }
    Ok(result)
}
pub(crate) async fn ensure_available(
    db: &mut DbConn,
    a: i64,
    heroes: &[i64],
) -> Result<()> {
    let rows:Vec<String>=crate::db::query_scalar("SELECT data FROM arena_runs WHERE account=$1 AND status IN ('waiting','battle') AND COALESCE(json_extract(data,'$.Expires'),started+900)>=$2").bind(a).bind(now()).fetch_all(&mut *db).await?;
    for v in rows {
        let v: Value = parse(&v)?;
        if v["Heroes"]
            .as_array()
            .is_some_and(|v| heroes.iter().any(|id| v.contains(&json!(id))))
        {
            return Err(rule("AlreadyOnBattleHero"));
        }
    }
    let v = get(db, a, "guild_arena_active", 0).await?;
    if v["Active"] == true
        && n(&v, "Expires") >= now()
        && v["Heroes"]
            .as_array()
            .is_some_and(|v| heroes.iter().any(|id| v.contains(&json!(id))))
    {
        return Err(rule("AlreadyOnBattleHero"));
    }
    Ok(())
}

pub(crate) use arena::tickets;
pub(crate) use arena::RegisteredDeck;

pub(crate) use arena::service_result as service_match_result;

/// SPRK assistant: today's guild check-in through the native
/// `set_guild_attendance` (its daily reward arrives by mail), then the
/// milestone rewards of `send_guild_attendance_reward`. None when the player
/// has no guild; Err(AlreadyReceived-like) when already checked in today.
pub(crate) async fn assistant_guild_checkin(db: &mut DbConn, s: &AppState, a: i64) -> Result<Option<Value>> {
    if guild::membership(db, a).await.is_err() {
        return Ok(None);
    }
    let empty = Request(std::collections::HashMap::new());
    let out = guild::execute(db, s, a, &empty, "set_guild_attendance").await?;
    match guild::execute(db, s, a, &empty, "send_guild_attendance_reward").await {
        Ok(_) | Err(ServerError::InvalidRequest(_)) => {}
        Err(e) => return Err(e),
    }
    Ok(Some(out))
}
