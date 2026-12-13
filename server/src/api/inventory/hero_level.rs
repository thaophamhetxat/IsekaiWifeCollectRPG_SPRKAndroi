//! Hero-specific unique equipment grows with its hero, including spare copies.
//! Shared unique equipment grows with its equipped hero, rather than forge EXP.
//! Also deliver automatic Team Level buff unlocks through the native response.
//! The client consumes ReservedUpdatedEquipItemInfos and ReserveTeamLevelBuffInfos.
use super::item::n;
use crate::{error::Result, state::AppState};
use axum::{
    body::{to_bytes, Body},
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use serde_json::{json, Value};
use crate::database::DbConn;
use crate::db::RowExt;
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Lookup {
    table: Option<std::sync::Arc<crate::tables::ExtensionTable>>,
    // None denotes shared gear; Some(hero) denotes a single owning hero.
    items: std::sync::Arc<HashMap<i64, Option<i64>>>,
    // `items` as a JSON object (item -> owning hero, or null), bound to the
    // synchronizing statement.
    json: std::sync::Arc<str>,
}

fn lookup(state: &AppState) -> (std::sync::Arc<HashMap<i64, Option<i64>>>, std::sync::Arc<str>) {
    let mut cached = state.hero_equipment_lookup.lock().unwrap_or_else(|e| e.into_inner());
    if !cached.table.as_ref().is_some_and(|t| std::sync::Arc::ptr_eq(t, &state.tables.extensions)) {
        let mut details = HashMap::new();
        for row in state.tables.extensions.rows("EquipItemDetail") {
            details.entry(n(row, "DetailIndex")).or_insert(row["MaxLevelByHero"] == true);
        }
        let mut items = HashMap::new();
        for data in state.tables.extensions.rows("EquipItem") {
            let index = n(data, "ItemIndex");
            items.remove(&index); // preserve the previous last-row-wins lookup
            if details.get(&n(data, "DetailIndex")) != Some(&true) { continue; }
            if data["CreatureIndex"].as_array().is_some_and(|a| a.len() == 1 && a[0].as_i64().is_none()) { continue; }
            let owner = data["CreatureIndex"].as_array().filter(|a| a.len() == 1)
                .and_then(|a| a[0].as_i64());
            items.insert(index, owner);
        }
        let json: serde_json::Map<String, Value> = items.iter().map(|(item, owner)| (item.to_string(), json!(owner))).collect();
        cached.table = Some(state.tables.extensions.clone());
        cached.items = std::sync::Arc::new(items);
        cached.json = Value::Object(json).to_string().into();
    }
    (cached.items.clone(), cached.json.clone())
}

pub(crate) async fn synchronize(
    db: &mut DbConn,
    state: &AppState,
    account: i64,
) -> Result<Vec<Value>> {
    let (items, lookup) = lookup(state);
    if items.is_empty() {
        return Ok(Vec::new());
    }
    // One statement: it ran after every battle that dropped gear or gave hero
    // EXP, and reading every hero and piece (1,600+ for active players) to
    // compare them here took two reads and ~10 ms.
    // UWs and UTs bound to exactly one hero (`owner`) must agree across all
    // copies, including inventory/storage copies that have never been
    // equipped; the highest level among that hero's rows wins. Class weapons
    // and other shared gear (null owner) follow the highest-level hero
    // wearing them.
    let rows = crate::db::query(
        "WITH lookup AS (SELECT CAST(key AS INTEGER) AS item, CAST(value AS INTEGER) AS owner FROM json_each($2)), \
         hero_level AS (SELECT hero_index, MAX(level) AS level FROM heroes WHERE account_id=$1 GROUP BY hero_index), \
         worn_level AS (SELECT CAST(w.value AS INTEGER) AS slot, MAX(h.level) AS level FROM heroes h, json_each(json_array(\
         h.equip_item_slot_index_1, h.equip_item_slot_index_2, h.equip_item_slot_index_3, h.equip_item_slot_index_4, \
         h.equip_item_slot_index_5, h.equip_item_slot_index_6, h.equip_item_slot_index_7, h.equip_item_slot_index_8, \
         h.equip_item_slot_index_9, h.equip_item_slot_index_10, h.equip_item_slot_index_11)) AS w \
         WHERE h.account_id=$1 AND CAST(w.value AS INTEGER) > 0 GROUP BY slot), \
         target AS (SELECT e.slot_index, COALESCE(hl.level, wl.level) AS level FROM equip_items e \
         JOIN lookup l ON l.item = e.item_index \
         LEFT JOIN hero_level hl ON l.owner IS NOT NULL AND hl.hero_index = l.owner \
         LEFT JOIN worn_level wl ON l.owner IS NULL AND wl.slot = e.slot_index \
         WHERE e.account_id=$1) \
         UPDATE equip_items SET level = target.level FROM target \
         WHERE equip_items.account_id=$1 AND equip_items.slot_index = target.slot_index AND target.level >= 1 AND target.level <> equip_items.level \
         RETURNING equip_items.slot_index, equip_items.item_index, equip_items.level"
    ).bind(account).bind(lookup.to_string()).fetch_all(&mut *db).await?;
    let mut updates: Vec<(i64, i64, i64)> = rows.iter()
        .map(|row| (row.get("slot_index"), row.get("item_index"), row.get("level"))).collect();
    updates.sort_unstable();
    let updates: Vec<Value> = updates.into_iter()
        .map(|(slot, item, level)| json!({"SlotIndex":slot,"ItemIndex":item,"Level":level})).collect();
    // Unequipped shared gear retains its last level. Transferring it recalculates
    // that level, including when its new recipient has a lower hero level.
    Ok(updates)
}

fn update_snapshots(value: &mut Value, updates: &[Value]) {
    match value {
        Value::Array(items) => {
            for item in items {
                update_snapshots(item, updates);
            }
        }
        Value::Object(object) => {
            if object.contains_key("Level") {
                if let Some(update) = updates.iter().find(|u| {
                    object.get("SlotIndex") == u.get("SlotIndex")
                        && object.get("ItemIndex") == u.get("ItemIndex")
                }) {
                    object.insert("Level".into(), update["Level"].clone());
                }
            }
            for child in object.values_mut() {
                update_snapshots(child, updates);
            }
        }
        _ => {}
    }
}

/// Add synchronized gear levels and unlocked Team Level buffs to a response.
fn attach(value: &mut Value, updates: Vec<Value>, team_buffs: Vec<Value>) {
    if !value.is_object() || (updates.is_empty() && team_buffs.is_empty()) { return; }
    // Full equipment snapshots (e.g. applying presets) must agree with
    // reserved updates regardless of the client's callback ordering.
    update_snapshots(value, &updates);
    let reserved = value
        .as_object_mut()
        .unwrap()
        .entry("ReservedUpdatedEquipItemInfos")
        .or_insert_with(|| json!([]));
    if !reserved.is_array() {
        *reserved = json!([]);
    }
    let array = reserved.as_array_mut().unwrap();
    array.retain(|old| !updates.iter().any(|u| u["SlotIndex"] == old["SlotIndex"]));
    array.extend(updates);
    if !team_buffs.is_empty() {
        let reserved = value.as_object_mut().unwrap().entry("ReserveTeamLevelBuffInfos")
            .or_insert_with(|| json!([]));
        if !reserved.is_array() { *reserved = json!([]); }
        let array = reserved.as_array_mut().unwrap();
        // Keep an endpoint's newer enhancement value if supplied.
        for info in team_buffs {
            if !array.iter().any(|old| old["OpenBuffLevel"] == info["OpenBuffLevel"]) { array.push(info); }
        }
    }
}

/// What `notify` does after the response, inside the endpoint's own
/// transaction (the caller holds the account lock): saves `notify` a second
/// write transaction after battles, which nearly always change hero levels or
/// drop gear. Returns the equipment revision to `remember` after commit.
pub(crate) async fn settle(db: &mut DbConn, state: &AppState, account: i64, value: &mut Value) -> Result<i64> {
    let updates = synchronize(db, state, account).await?;
    let team_buffs = crate::api::extensions::buffs::unlock_team_buffs(db, state, account).await?;
    attach(value, updates, team_buffs);
    crate::api::system::revisions::get(db, "equipment", account).await
}

/// After `settle`'s transaction committed: `notify` then only checks that
/// the equipment revision is still `revision`.
pub(crate) fn remember(state: &AppState, session_key: &str, revision: i64) {
    if let Some(session) = state.get_session(session_key) {
        let tables = std::sync::Arc::as_ptr(&state.tables) as usize;
        *session.equipment_revision.lock().unwrap_or_else(|e| e.into_inner()) = Some((revision, tables));
    }
}

/// Cover equipment, presets, potions, battle EXP and recruitment items through
/// one native response path, so new hero-level sources cannot leave stale gear.
/// Team EXP from any successful mutation also unlocks its newly eligible buffs.
pub(crate) async fn notify(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if request.method() != axum::http::Method::POST
        || crate::api::system::performance::observation(request.uri().path())
        || crate::api::system::performance::cosmetic(request.uri().path()) {
        return next.run(request).await;
    }
    let (parts, body) = request.into_parts();
    let Ok(bytes) = to_bytes(body, 2 * 1024 * 1024).await else {
        return Response::builder().status(413).body(Body::empty()).unwrap();
    };
    let identity = crate::api::system::request::Request::parse(&bytes)
        .ok()
        .and_then(|r| Some((r.account(&state).ok()?, r.0.get("SessionKey").or(r.0.get("SessionId"))?.clone())))
        .map(|(account, key)| (account, state.get_session(&key)));
    let response = next
        .run(Request::from_parts(parts, Body::from(bytes)))
        .await;
    let Some((account, session)) = identity else {
        return response;
    };
    if !response.status().is_success() {
        return response;
    }
    let tables = std::sync::Arc::as_ptr(&state.tables) as usize;
    let current = session.as_ref().and_then(|s| *s.equipment_revision.lock().unwrap_or_else(|e| e.into_inner()));
    if let Some((cached, cached_tables)) = current.filter(|(_, t)| *t == tables) {
        let revision = async {
            // Committed-state probe; the repair path below takes the writer.
            let mut db = state.reads.acquire().await?;
            crate::api::system::revisions::get(&mut db, "equipment", account).await
        }.await;
        if revision.ok() == Some(cached) && cached_tables == tables {
            // No scan, write transaction, or JSON parse/copy on unchanged state.
            return response;
        }
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, 16 * 1024 * 1024).await else {
        return Response::builder().status(500).body(Body::empty()).unwrap();
    };
    // Only the result codes decide whether to synchronize; the whole body
    // (100+ KB with a progression snapshot) is parsed only to add updates.
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Status { base_result: Option<Value>, result: Option<Value> }
    let Ok(status) = serde_json::from_slice::<Status>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let success = Some(json!("Success"));
    if status.base_result != success || status.result != success {
        return Response::from_parts(parts, Body::from(bytes));
    }
    let result = async {
        // Serialize with the account's other writers before reading a revision
        // that may need repair: `begin` holds it already for the acting player.
        let mut tx = crate::database::begin(&state.db).await?;
        if crate::database::ACTING_ACCOUNT.try_with(|acting| *acting).ok() != Some(account) {
            crate::postgres::lock_account(&mut *tx, account).await?;
        }
        let revision = crate::api::system::revisions::get(&mut tx, "equipment", account).await?;
        let current = session.as_ref().and_then(|s| *s.equipment_revision.lock().unwrap_or_else(|e| e.into_inner()));
        if current == Some((revision, tables)) {
            tx.commit().await?;
            return Ok((Vec::new(), Vec::new()));
        }
        let updates = synchronize(&mut tx, &state, account).await?;
        let team_buffs = crate::api::extensions::buffs::unlock_team_buffs(&mut tx, &state, account).await?;
        let revision = crate::api::system::revisions::get(&mut tx, "equipment", account).await?;
        tx.commit().await?;
        if let Some(session) = &session {
            *session.equipment_revision.lock().unwrap_or_else(|e| e.into_inner()) = Some((revision, tables));
        }
        Ok::<_, crate::error::ServerError>((updates, team_buffs))
    }
    .await;
    match result {
        Ok((updates, team_buffs)) if !updates.is_empty() || !team_buffs.is_empty() => {
            let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
                return Response::from_parts(parts, Body::from(bytes));
            };
            attach(&mut value, updates, team_buffs);
            parts.headers.remove(axum::http::header::CONTENT_LENGTH);
            Response::from_parts(parts, Body::from(serde_json::to_vec(&value).unwrap()))
        }
        Err(error) => {
            tracing::warn!(%error,"Could not synchronize hero-level equipment and Team Level buffs");
            Response::from_parts(parts, Body::from(bytes))
        }
        _ => Response::from_parts(parts, Body::from(bytes)),
    }
}
