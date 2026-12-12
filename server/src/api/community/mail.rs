//! Persistent inboxes and atomic attachment claims using the native mail protocol.
use crate::models::item::ItemGrant;
use crate::api::{
    system::request::Request,
    tutorial::{self, Rewards},
};
use crate::{
    error::{Result, ServerError},
    models::equip::EquipItemInfo,
    state::AppState,
};
use axum::{body::Bytes, extract::State, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use crate::database::{DbConn, DbRow};
use crate::db::RowExt;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MailItemInfo {
    pub item_index: i32,
    pub item_count: i32,
}

fn response(result: &str) -> Value {
    json!({"BaseResult":"Success","Result":result})
}
fn attachments<T: serde::de::DeserializeOwned>(row: &DbRow, column: &str) -> Result<Vec<T>> {
    let data: Option<String> = row.get(column);
    match data.as_deref().filter(|s| !s.trim().is_empty()) {
        None | Some("null") => Ok(vec![]),
        Some(s) => serde_json::from_str(s)
            .map_err(|e| ServerError::Internal(format!("Invalid mail {column}: {e}"))),
    }
}

/// The durable queue is populated by a transactional trigger for every mail
/// source, including background rewards and direct administrator inserts.
pub fn start_notifications(state: AppState) -> tokio::task::JoinHandle<()> {
    crate::database::spawn_labelled("task:mail-notifications", async move {
        let interval_ms = if state.offline_mode { 1500 } else { 250 };
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(interval_ms));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            if let Err(error) = deliver_notifications(&state).await {
                tracing::warn!(%error,"Could not deliver mailbox notifications");
            }
        }
    })
}

pub(super) async fn deliver_notifications(state: &AppState) -> Result<usize> {
    let rows = crate::db::query("SELECT q.mail_id,q.account_id,q.is_global,(m.mail_id IS NOT NULL AND m.is_received=0 AND (m.expires_at IS NULL OR m.expires_at='' OR datetime(m.expires_at)>datetime('now'))) AS deliver FROM mail_notifications q LEFT JOIN mails m ON m.mail_id=q.mail_id ORDER BY q.mail_id LIMIT 256")
        .fetch_all(&state.db).await?;
    let Some(last) = rows.last() else { return Ok(0); };
    let last_id: i64 = last.get("mail_id");
    // One notification per recipient/inbox is sufficient for a whole burst.
    let mut arrivals = std::collections::BTreeMap::new();
    for row in &rows {
        if row.get::<bool,_>("deliver") {
            arrivals.insert((row.get::<i64,_>("account_id"),row.get::<bool,_>("is_global")),row.get::<i64,_>("mail_id"));
        }
    }
    for ((account,global),mail) in arrivals {
        state.chat.notify(account,0,"NewMailArrived",json!({"MailIndex":mail,"IsGlobal":global}));
    }
    // Offline clients obtain the persistent inbox on login. These hints can be
    // retried safely after a crash; they never create or claim rewards.
    crate::db::query("DELETE FROM mail_notifications WHERE mail_id<=$1").bind(last_id).execute(&state.db).await?;
    Ok(rows.len())
}

// Materialize a global announcement once per account. The delivery ledger survives claims.
async fn deliver_globals(state: &AppState, account: i64) -> Result<()> {
    // Native mailbox polling also delivers newly closed Arena periods while a
    // player stays logged in. Reward claims and messages commit together.
    // Most checks have nothing to deliver: probe on a reader and only queue for
    // the writer when needed. Both paths recheck under the writer transaction.
    let arena_pending = super::arena::pending(&mut *state.reads.acquire().await?, state, account).await?;
    if arena_pending {
        let mut arena = crate::database::begin(&state.db).await?;
        super::arena::settle(&mut arena, state, account).await?;
        arena.commit().await?;
    }
    let pending: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM global_mails g WHERE (expires_at IS NULL OR expires_at='' OR datetime(expires_at)>datetime('now')) AND NOT EXISTS(SELECT 1 FROM global_mail_deliveries d WHERE d.account_id=$1 AND d.global_id=g.global_id))")
        .bind(account).fetch_one(&state.reads).await?;
    if !pending { return Ok(()); }
    let mut tx = crate::database::begin(&state.db).await?;
    crate::postgres::lock_account(&mut *tx, account).await?;
    let rows = crate::db::query("SELECT global_id FROM global_mails g WHERE (expires_at IS NULL OR expires_at='' OR datetime(expires_at)>datetime('now')) AND NOT EXISTS(SELECT 1 FROM global_mail_deliveries d WHERE d.account_id=$1 AND d.global_id=g.global_id) ORDER BY global_id")
        .bind(account).fetch_all(&mut *tx).await?;
    for row in rows {
        let global: i64 = row.get("global_id");
        let mail = crate::db::query_scalar::<i64>("INSERT INTO mails(account_id,sender,title,content,reward_gold,reward_gem,reward_items,reward_stamina,reward_equipment,created_at,expires_at,opens_at,global_id) SELECT $1,sender,title,content,reward_gold,reward_gem,reward_items,reward_stamina,reward_equipment,created_at,expires_at,opens_at,global_id FROM global_mails WHERE global_id=$2 RETURNING mail_id")
            .bind(account).bind(global).fetch_one(&mut *tx).await?;
        crate::db::query(
            "INSERT INTO global_mail_deliveries(account_id,global_id,mail_id) VALUES ($1,$2,$3)",
        )
        .bind(account)
        .bind(global)
        .bind(mail)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

fn mail_info(row: &DbRow) -> Result<Value> {
    let opens: Option<String> = row.get("opens_at");
    let remain = opens
        .as_deref()
        .and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok())
        .map(|v| (v.and_utc() - crate::clock::now()).num_seconds().max(0))
        .unwrap_or(0);
    let equipment: Vec<EquipItemInfo> = attachments(row, "reward_equipment")?;
    let mut items: Vec<MailItemInfo> = attachments(row, "reward_items")?;
    items.retain(|item| !crate::models::item::disabled_reward(item.item_index));
    let currencies: Vec<Value> = attachments(row, "reward_currencies")?;
    Ok(
        json!({"MailIndex":row.get::<i64,_>("mail_id"),"OpenIndex":0,"SenderId":0,"SenderName":row.get::<String,_>("sender"),
        "ReceiverId":row.get::<i64,_>("account_id"),"Title":row.get::<String,_>("title"),"Content":row.get::<Option<String>,_>("content").unwrap_or_default(),
        "SendGold":row.get::<i64,_>("reward_gold"),"SendGem":row.get::<i64,_>("reward_gem"),"SendChicken":row.get::<i64,_>("reward_stamina"),
        "ReadTime":row.get::<Option<String>,_>("read_time"),"ExpireTime":row.get::<Option<String>,_>("expires_at"),"OpenTime":opens,"OpenRemainTime":remain,
        "ItemInfos":items,"EquipItemInfos":equipment,"CurrencyInfos":currencies,"StaminaInfos":[]}),
    )
}

pub async fn check_new_mail(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let account = req.account(&state)?;
    deliver_globals(&state, account).await?;
    let row=crate::db::query("SELECT COUNT(*) AS total, COALESCE(MAX(mail_id),0) AS latest FROM mails WHERE account_id=$1 AND is_received=0 AND (expires_at IS NULL OR expires_at='' OR datetime(expires_at)>datetime('now'))")
        .bind(account).fetch_one(&state.reads).await?;
    let latest: i64 = row.get("latest");
    Ok(Json(
        json!({"BaseResult":"Success","Result":"Success","NewMailArrived":latest>req.number("TopmostMailIndex",0)?,"TotalMailCount":row.get::<i64,_>("total"),"LastCheckedMailIndex":latest,"OpenedMailIndices":[]}),
    ))
}

pub async fn get_mail_list(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    list(state, body, false, false).await
}
pub async fn get_mail_list_by_page(
    State(state): State<AppState>,
    body: Bytes,
) -> Result<Json<Value>> {
    list(state, body, true, false).await
}
pub async fn get_global_mail_list(
    State(state): State<AppState>,
    body: Bytes,
) -> Result<Json<Value>> {
    list(state, body, false, true).await
}
async fn list(state: AppState, body: Bytes, paged: bool, global: bool) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let account = req.account(&state)?;
    deliver_globals(&state, account).await?;
    let max = if global {
        1000
    } else {
        req.number("MaxCount", 50)?.clamp(1, 100)
    };
    let cursor = if paged || global {
        0
    } else {
        req.number("LastMailIndex", 0)?.max(0)
    };
    let offset = if paged {
        req.number("PageNo", 0)?.clamp(0, 100000) * max
    } else {
        0
    };
    let filter="account_id=$1 AND is_received=0 AND (expires_at IS NULL OR expires_at='' OR datetime(expires_at)>datetime('now')) AND (($2=1 AND global_id IS NOT NULL) OR ($3=0 AND global_id IS NULL))";
    let rows=crate::db::query(sqlx::AssertSqlSafe(format!("SELECT * FROM mails WHERE {filter} AND ($4=0 OR mail_id<$5) ORDER BY mail_id DESC LIMIT $6 OFFSET $7")))
        .bind(account).bind(global).bind(global).bind(cursor).bind(cursor).bind(max).bind(offset).fetch_all(&state.reads).await?;
    let total: i64 = crate::db::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM mails WHERE {filter}")))
        .bind(account)
        .bind(global)
        .bind(global)
        .fetch_one(&state.reads)
        .await?;
    let infos = rows.iter().map(mail_info).collect::<Result<Vec<_>>>()?;
    Ok(Json(
        json!({"BaseResult":"Success","Result":"Success","MailInfos":infos,"TotalCount":total,"OpenedMailIndices":[]}),
    ))
}

async fn claim(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
    row: &DbRow,
) -> Result<Value> {
    let gold: i64 = row.get("reward_gold");
    let gem: i64 = row.get("reward_gem");
    let stamina: i64 = row.get("reward_stamina");
    if gold < 0 || gem < 0 || stamina < 0 {
        return Err(ServerError::Internal("Negative mail attachment".into()));
    }
    let mut rewards = Rewards::default();
    for currency in attachments::<Value>(row, "reward_currencies")? {
        let kind = currency["CurrencyType"].as_str().ok_or_else(|| ServerError::Internal("Invalid mail currency".into()))?;
        let amount = currency["Amount"].as_i64().filter(|n| *n > 0).ok_or_else(|| ServerError::Internal("Invalid mail currency amount".into()))?;
        rewards.currencies.push(crate::api::heroes::currency(db, account, kind, amount).await?);
    }
    tutorial::currency(db, account, "Gold", gold, &mut rewards).await?;
    tutorial::currency(db, account, "Gem", gem, &mut rewards).await?;
    for item in attachments::<MailItemInfo>(row, "reward_items")? {
        if crate::models::item::disabled_reward(item.item_index) {
            continue;
        }
        if item.item_count <= 0 {
            return Err(ServerError::Internal("Invalid mail item count".into()));
        }
        let metadata = state
            .tables
            .items
            .reward_item(item.item_index)
            .ok_or_else(|| ServerError::Internal("Unknown mail item".into()))?;
        if (metadata.kind == "Equip" && item.item_count > 1000)
            || (metadata.kind == "Hero" && item.item_count != 1)
        {
            return Err(ServerError::Internal(
                "Invalid mail attachment quantity".into(),
            ));
        }
        let owned: bool = if metadata.kind == "Hero" {
            crate::db::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND hero_index=$2)",
            )
            .bind(account)
            .bind(metadata.hero_index)
            .fetch_one(&mut *db)
            .await?
        } else {
            false
        };
        if owned && metadata.duplicate_reward_index > 0 {
            let reward = state
                .tables
                .get_reward(metadata.duplicate_reward_index)
                .ok_or_else(|| ServerError::Internal("Missing duplicate hero reward".into()))?;
            tutorial::currency(db, account, "Gold", reward.roll_gold(), &mut rewards).await?;
            tutorial::currency(db, account, "Gem", reward.roll_gem(), &mut rewards).await?;
            for drop in reward.roll_items(&state.tables.reward_string_pool) {
                let (code, _) = crate::tables::parse_item_code(&drop.item_code);
                let index = state.tables.get_item_index(&code).ok_or_else(|| {
                    ServerError::Internal("Unresolved duplicate hero reward".into())
                })?;
                crate::api::inventory::item::give(
                    db,
                    state,
                    account,
                    ItemGrant {
                        index,
                        count: drop.count,
                        star: drop.star_min,
                        custom: drop.custom_option_index,
                    },
                    &mut rewards,
                )
                .await?;
            }
        } else if !owned {
            crate::api::inventory::item::give(
                db,
                state,
                account,
                ItemGrant {
                    index: item.item_index,
                    count: item.item_count,
                    star: 0,
                    custom: 0,
                },
                &mut rewards,
            )
            .await?;
        }
    }
    let equipment = attachments::<EquipItemInfo>(row, "reward_equipment")?;
    if equipment.len() > 1000 {
        return Err(ServerError::Internal(
            "Too many mail equipment attachments".into(),
        ));
    }
    if !equipment.is_empty() {crate::api::inventory::item::capacity(db,state,account,0,equipment.len() as i64).await?;}
    for mut item in equipment {
        if state
            .tables
            .items
            .reward_item(item.item_index)
            .is_none_or(|m| m.kind != "Equip")
        {
            return Err(ServerError::Internal("Invalid mail equipment".into()));
        }
        item.created_time = state.server_time_str();
        let identified = item.identified;
        tutorial::equipment(db, account, item, &mut rewards).await?;
        let granted = rewards.equipment.last_mut().unwrap();
        granted.identified = identified;
        crate::api::extensions::save_equip(db, account, granted).await?;
    }
    // The native response has a single HeroAddResult. Reject malformed multi-hero mail atomically.
    if rewards.heroes.len() > 1 {
        return Err(ServerError::Internal(
            "A mail may grant only one hero".into(),
        ));
    }
    tutorial::team_exp(db, state, account, rewards.team_exp_to_add, &mut rewards).await?;
    let mut result = json!({"CurrencyResults":rewards.currencies,"ItemResults":rewards.items,"EquipItemResults":rewards.equipment,"StaminaResults":[]});
    if stamina > 0 {
        result["StaminaResults"] = json!([crate::api::account::stamina::add(db,state,account,1,stamina).await?]);
    }
    if let Some(index) = rewards.heroes.first() {
        result["HeroAddResult"] = json!({"HeroInfo":tutorial::hero_info(db,account,*index).await?,"TeamExpResult":rewards.team_exp.first()});
    }
    crate::db::query("UPDATE mails SET is_received=1,is_read=1,read_time=datetime('now'),received_time=datetime('now'),receipt=$1 WHERE mail_id=$2 AND account_id=$3")
        .bind(result.to_string()).bind(row.get::<i64,_>("mail_id")).bind(account).execute(db).await?;
    Ok(result)
}

pub async fn receive_mail(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    receive(state, body, false).await
}
pub async fn receive_all_mail(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    receive(state, body, true).await
}
async fn receive(state: AppState, body: Bytes, all: bool) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let account = req.account(&state)?;
    deliver_globals(&state, account).await?;
    let id = req.number("MailIndex", 0)?;
    // Updated clients opt in to per-mail commits while they drain the inbox.
    // Legacy clients retain the existing all-or-nothing batch contract.
    let until_full = all && matches!(req.text("ClaimUntilFull"), "true" | "True" | "1");
    let max = if all {
        req.number("MaxCount", 50)?.clamp(1, 100)
    } else {
        1
    };
    let mut tx = crate::database::begin(&state.db).await?;
    // Acquire the write lock before selecting attachments: concurrent claims cannot both grant.
    crate::postgres::lock_account(&mut *tx, account).await?;
    let rows=crate::db::query("SELECT * FROM mails WHERE account_id=$1 AND is_received=0 AND ($2=1 OR mail_id=$3) AND (expires_at IS NULL OR expires_at='' OR datetime(expires_at)>datetime('now')) AND (opens_at IS NULL OR opens_at='' OR datetime(opens_at)<=datetime('now')) ORDER BY mail_id DESC LIMIT $4")
        .bind(account).bind(all).bind(id).bind(max).fetch_all(&mut *tx).await?;
    if !all && rows.is_empty() {
        return Ok(Json(response("Fail")));
    }
    let mut results = vec![];
    let mut stop_message = String::new();
    for row in rows {
        if until_full {
            crate::db::query("SAVEPOINT mail_claim").execute(&mut *tx).await?;
        }
        match claim(&mut tx, &state, account, &row).await {
            Ok(result) => {
                if until_full {
                    crate::db::query("RELEASE SAVEPOINT mail_claim").execute(&mut *tx).await?;
                }
                results.push(result);
            }
            Err(error) => {
                tracing::warn!(%error, "Mail claim rolled back");
                if until_full {
                    // claim() can debit/grant currencies before checking gear.
                    // Roll back the entire blocked mail, keeping prior receipts.
                    crate::db::query("ROLLBACK TO SAVEPOINT mail_claim").execute(&mut *tx).await?;
                    crate::db::query("RELEASE SAVEPOINT mail_claim").execute(&mut *tx).await?;
                    stop_message = if matches!(&error, ServerError::InvalidRequest(code) if code == "EquipItemFull") {
                        "Equipment bag is full. Free space and try claiming the mail again."
                    } else {
                        "Claiming stopped because a mail reward could not be received. Remaining mail has been kept."
                    }.to_string();
                    break;
                }
                if matches!(&error, ServerError::InvalidRequest(code) if code == "EquipItemFull") {
                    return Ok(Json(json!({"BaseResult":"Success","Result":"Fail",
                        "InternalErrorMessage":"Equipment bag is full. Free space and try claiming the mail again."})));
                }
                return Ok(Json(response("Fail")));
            }
        }
    }
    tx.commit().await?;
    Ok(Json(if all {
        json!({"BaseResult":"Success","Result":"Success","ReceivedMailCount":results.len(),"MailReceiveResults":results,"InternalErrorMessage":stop_message})
    } else {
        json!({"BaseResult":"Success","Result":"Success","MailReceiveResult":results[0]})
    }))
}

// ============================================================
// Helper: Send System Mail (for internal use)
// ============================================================

#[allow(dead_code)]
pub async fn send_system_mail(
    state: &AppState,
    receiver_id: i64,
    title: &str,
    content: &str,
    gold: i64,
    gem: i64,
    items: Option<Vec<MailItemInfo>>,
) -> Result<i64> {
    let items_json = items.map(|mut i| {
        i.retain(|item| !crate::models::item::disabled_reward(item.item_index));
        serde_json::to_string(&i).unwrap_or_default()
    });

    let result = crate::db::query_scalar::<i64>(
        r#"INSERT INTO mails (account_id, sender, title, content, 
           reward_gold, reward_gem, reward_items, is_received)
           VALUES ($1, 'System', $2, $3, $4, $5, $6, 0) RETURNING mail_id"#,
    )
    .bind(receiver_id)
    .bind(title)
    .bind(content)
    .bind(gold)
    .bind(gem)
    .bind(items_json)
    .fetch_one(&state.db)
    .await?;

    let id = result;
    Ok(id)
}

#[cfg(test)]
mod claim_until_full_tests {
    use super::*;
    use std::sync::Arc;
    async fn setup() -> (AppState, Value, i64) {
        let s = crate::api::community::tests::setup().await;
        let u = crate::api::community::tests::login(&s, "mail-drain-test").await;
        let a = u["UserInfo"]["AccountId"].as_i64().unwrap();
        crate::db::query("DELETE FROM mails WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
        (s, u, a)
    }
    fn form(u: &Value, fields: &str) -> Bytes {
        Bytes::from(format!("SessionKey={}&{fields}", u["UserInfo"]["SessionKey"].as_str().unwrap()))
    }
    #[tokio::test]
    async fn mail_claim_until_full_drains_over_1000_mails_once_in_bounded_batches() {
        let (s, u, a) = setup().await;
        crate::db::query("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<1005) INSERT INTO mails(account_id,sender,title,reward_gold) SELECT $1,'System','Batch test',1 FROM n")
            .bind(a).execute(&s.db).await.unwrap();
        let before: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
        let mut total = 0;
        loop {
            let r = receive_all_mail(State(s.clone()), form(&u, "MaxCount=50&ClaimUntilFull=true")).await.unwrap().0;
            assert_eq!(r["Result"], "Success");
            let count = r["ReceivedMailCount"].as_i64().unwrap();
            assert!(count <= 50);
            total += count;
            if count < 50 { break; }
        }
        assert_eq!(total, 1005);
        assert_eq!(crate::db::query_scalar::<i64>("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap(), before + 1005);
        let retry = receive_all_mail(State(s.clone()), form(&u, "MaxCount=50&ClaimUntilFull=true")).await.unwrap().0;
        assert_eq!(retry["ReceivedMailCount"], 0);
    }
    #[tokio::test]
    async fn mail_claim_until_full_commits_fitting_mail_and_rolls_back_whole_blocked_attachment() {
        let (mut s, u, a) = setup().await;
        Arc::make_mut(&mut Arc::make_mut(&mut s.tables).inventory).constants.insert("EquipItemMaxCount".into(), 3);
        let mut gear = EquipItemInfo::default(); gear.item_index = 1001; gear.star = 2;
        let big = serde_json::to_string(&vec![gear.clone(), gear.clone()]).unwrap();
        let small = serde_json::to_string(&vec![gear]).unwrap();
        let blocked = crate::db::query_scalar::<i64>("INSERT INTO mails(account_id,sender,title,reward_gold,reward_equipment) VALUES($1,'System','Does not fit',999,$2) RETURNING mail_id")
            .bind(a).bind(big).fetch_one(&s.db).await.unwrap();
        for _ in 0..2 {
            crate::db::query("INSERT INTO mails(account_id,sender,title,reward_gold,reward_equipment) VALUES($1,'System','Fits',7,$2)")
                .bind(a).bind(&small).execute(&s.db).await.unwrap();
        }
        let before: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
        let r = receive_all_mail(State(s.clone()), form(&u, "MaxCount=50&ClaimUntilFull=true")).await.unwrap().0;
        assert_eq!(r["Result"], "Success"); assert_eq!(r["ReceivedMailCount"], 2);
        assert!(r["InternalErrorMessage"].as_str().unwrap().contains("Equipment bag is full"));
        assert_eq!(crate::db::query_scalar::<i64>("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap(), before + 14);
        assert_eq!(crate::db::query_scalar::<i64>("SELECT is_received FROM mails WHERE mail_id=$1").bind(blocked).fetch_one(&s.db).await.unwrap(), 0);
        assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM equip_items WHERE account_id=$1 AND item_index=1001").bind(a).fetch_one(&s.db).await.unwrap(), 2);
        crate::db::query("UPDATE inventory_settings SET inventory_extend=1 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
        let rest = receive_all_mail(State(s.clone()), form(&u, "MaxCount=50&ClaimUntilFull=true")).await.unwrap().0;
        assert_eq!(rest["ReceivedMailCount"], 1);
        assert_eq!(crate::db::query_scalar::<i64>("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap(), before + 14 + 999);
    }
    #[tokio::test]
    async fn mail_claim_until_full_keeps_legacy_atomicity_and_stops_on_invalid_rewards() {
        let (s, u, a) = setup().await;
        let bad = json!([{"ItemIndex":2147483647,"ItemCount":1}]).to_string();
        crate::db::query("INSERT INTO mails(account_id,sender,title,reward_gold,reward_items) VALUES($1,'System','Invalid',999,$2)")
            .bind(a).bind(bad).execute(&s.db).await.unwrap();
        crate::db::query("INSERT INTO mails(account_id,sender,title,reward_gold) VALUES($1,'System','Valid',7)")
            .bind(a).execute(&s.db).await.unwrap();
        let before: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
        let old = receive_all_mail(State(s.clone()), form(&u, "MaxCount=50")).await.unwrap().0;
        assert_eq!(old["Result"], "Fail");
        assert_eq!(crate::db::query_scalar::<i64>("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap(), before);
        let new = receive_all_mail(State(s.clone()), form(&u, "MaxCount=50&ClaimUntilFull=true")).await.unwrap().0;
        assert_eq!(new["ReceivedMailCount"], 1);
        assert!(!new["InternalErrorMessage"].as_str().unwrap().is_empty());
        assert_eq!(crate::db::query_scalar::<i64>("SELECT gold FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap(), before + 7);
        assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM mails WHERE account_id=$1 AND is_received=0").bind(a).fetch_one(&s.db).await.unwrap(), 1);
    }
}

/// SPRK assistant: deliver pending global mail (its own transaction; call
/// before opening the assistant's).
pub(crate) async fn assistant_deliver(state: &AppState, account: i64) -> Result<()> {
    deliver_globals(state, account).await
}

/// SPRK assistant: receive every open mail with the same per-mail rule as the
/// inbox's claim-until-full. A mail that cannot be received (full bag) is
/// kept and counted. Returns (received, kept, receipts).
pub(crate) async fn assistant_receive(db: &mut DbConn, state: &AppState, account: i64) -> Result<(i64, i64, Vec<Value>)> {
    let (mut kept, mut results) = (0, vec![]);
    let rows = crate::db::query("SELECT * FROM mails WHERE account_id=$1 AND is_received=0 AND (expires_at IS NULL OR expires_at='' OR datetime(expires_at)>datetime('now')) AND (opens_at IS NULL OR opens_at='' OR datetime(opens_at)<=datetime('now')) ORDER BY mail_id DESC LIMIT 1000")
        .bind(account).fetch_all(&mut *db).await?;
    for row in rows {
        crate::db::query("SAVEPOINT sprk_assistant_mail").execute(&mut *db).await?;
        match claim(db, state, account, &row).await {
            Ok(result) => {
                crate::db::query("RELEASE SAVEPOINT sprk_assistant_mail").execute(&mut *db).await?;
                results.push(result);
            }
            Err(ServerError::InvalidRequest(_)) => {
                crate::db::query("ROLLBACK TO SAVEPOINT sprk_assistant_mail").execute(&mut *db).await?;
                crate::db::query("RELEASE SAVEPOINT sprk_assistant_mail").execute(&mut *db).await?;
                kept += 1;
            }
            Err(e) => return Err(e),
        }
    }
    Ok((results.len() as i64, kept, results))
}
