use axum::{
    extract::State,
    body::Bytes,
    Json,
};
use serde::{Deserialize, Serialize};
use crate::db::RowExt;
use crate::{
    error::{Result, ServerError},
    models::hero::EQUIP_PARTS,
    state::AppState,
    tables::wedding_rings,
};

/// Set equip request - equip items to a hero
/// Client sends: HeroIndex, HeroPartIndex[], EquipItemSlotIndex[]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SetEquipRequest {
    pub session_id: Option<String>,
    pub hero_index: Option<i32>,
    pub hero_part_index: Option<Vec<i32>>,
    pub equip_item_slot_index: Option<Vec<i32>>,
}

/// Set equip response
#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct SetEquipResponse {
    pub base_result: String,
    pub result: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_error_message: Option<String>,
    /// Equipment slots that were equipped
    pub equipped_slot_index: Vec<i32>,
    /// Equipment slots that were unequipped (from previous hero)
    pub un_equipped_slot_index: Vec<i32>,
}

/// Parse set equip request from form body
fn parse_set_equip_request(body: &str) -> SetEquipRequest {
    // Try JSON first
    if body.starts_with('{') {
        if let Ok(req) = serde_json::from_str::<SetEquipRequest>(body) {
            return req;
        }
    }
    
    // WWWForm repeats each array field; preserve the item/part pairing and order.
    let params = match crate::api::system::request::Request::parse_with_arrays(
        body.as_bytes(), &["HeroPartIndex", "EquipItemSlotIndex"],
    ) {
        Ok(req) => req.0,
        Err(_) => return SetEquipRequest { session_id: None, hero_index: None,
            hero_part_index: None, equip_item_slot_index: None },
    };
    let array = |key: &str| -> Option<Vec<i32>> {
        let values: Vec<serde_json::Value> = serde_json::from_str(params.get(key)?).ok()?;
        values.iter().map(|v| v.as_i64().and_then(|n| i32::try_from(n).ok())
            .or_else(|| v.as_str()?.parse().ok())).collect()
    };
    SetEquipRequest {
        session_id: params.get("SessionKey").or(params.get("SessionId")).cloned(),
        hero_index: params.get("HeroIndex").and_then(|v| v.parse().ok()),
        hero_part_index: array("HeroPartIndex"),
        equip_item_slot_index: array("EquipItemSlotIndex"),
    }
}

/// Handle set equip request
pub async fn set_equip(
    State(state): State<AppState>,
    body: Bytes,
) -> Result<Json<SetEquipResponse>> {
    let body_str = String::from_utf8_lossy(&body);

    
    let req = parse_set_equip_request(&body_str);
    
    let session_id = req.session_id.ok_or_else(|| ServerError::SessionExpired)?;
    let hero_index = req.hero_index.ok_or_else(|| ServerError::InvalidRequest("Missing hero_index".to_string()))?;
    let hero_part_indices = req.hero_part_index.unwrap_or_default();
    let equip_slot_indices = req.equip_item_slot_index.unwrap_or_default();
    
    let session = state.get_session(&session_id)
        .ok_or(ServerError::SessionExpired)?;

    tracing::info!("SetEquip: hero_index={}, parts={:?}, slots={:?}", 
        hero_index, hero_part_indices, equip_slot_indices);

    if hero_part_indices.is_empty() || hero_part_indices.len()!=equip_slot_indices.len() || hero_part_indices.len()>EQUIP_PARTS as usize
        || hero_part_indices.iter().any(|p|!(1..=EQUIP_PARTS).contains(p))
        || hero_part_indices.iter().collect::<std::collections::HashSet<_>>().len()!=hero_part_indices.len()
        || equip_slot_indices.iter().collect::<std::collections::HashSet<_>>().len()!=equip_slot_indices.len() {
        return Err(ServerError::InvalidRequest("Invalid equipment slots".into()));
    }
    let mut tx=crate::database::begin(&state.db).await?;
    crate::postgres::lock_account(&mut *tx, session.account_id).await?;
    let owned:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND hero_index=$2)").bind(session.account_id).bind(hero_index).fetch_one(&mut *tx).await?;
    if !owned {return Err(ServerError::InvalidRequest("HeroNotOwned".into()));}
    for (part, slot) in hero_part_indices.iter().zip(&equip_slot_indices) {
        let owned:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM equip_items WHERE account_id=$1 AND slot_index=$2 AND inventory_type=0)").bind(session.account_id).bind(slot).fetch_one(&mut *tx).await?;
        if !owned {return Err(ServerError::InvalidRequest("EquipNotOwned".into()));}
        let item_index:i32=crate::db::query_scalar("SELECT item_index FROM equip_items WHERE account_id=$1 AND slot_index=$2").bind(session.account_id).bind(slot).fetch_one(&mut *tx).await?;
        if state.tables.inventory.items.get(&item_index).is_some_and(|v|crate::api::inventory::item::n(v,"Type")==52)
            // The ring slot takes rings, and rings go nowhere else.
            || wedding_rings::is(item_index) != (*part == wedding_rings::SLOT) {
            return Err(ServerError::InvalidRequest("ImpossibleEquipItem".into()));
        }
    }
    let mut equipped_slots: Vec<i32> = Vec::new();
    let mut unequipped_slots: Vec<i32> = Vec::new();

    // Process each equipment slot
    for (i, &part_index) in hero_part_indices.iter().enumerate() {
        if i >= equip_slot_indices.len() {
            break;
        }
        let equip_slot_index = equip_slot_indices[i];
        
        // HeroPartIndex is 1-10 (native) or 11 (wedding ring), matching the
        // database column suffix.
        // equip_slot_index is the SlotIndex of the equipment item from inventory
        
        // First, check if the equipment is currently on another hero and unequip it
        let current_owner = crate::db::query(
            r#"SELECT hero_index FROM heroes 
               WHERE account_id = $1 AND (
                   equip_item_slot_index_1 = $2 OR equip_item_slot_index_2 = $3 OR
                   equip_item_slot_index_3 = $4 OR equip_item_slot_index_4 = $5 OR
                   equip_item_slot_index_5 = $6 OR equip_item_slot_index_6 = $7 OR
                   equip_item_slot_index_7 = $8 OR equip_item_slot_index_8 = $9 OR
                   equip_item_slot_index_9 = $10 OR equip_item_slot_index_10 = $11 OR
                   equip_item_slot_index_11 = $12
               )"#
        )
        .bind(session.account_id)
        .bind(equip_slot_index).bind(equip_slot_index)
        .bind(equip_slot_index).bind(equip_slot_index)
        .bind(equip_slot_index).bind(equip_slot_index)
        .bind(equip_slot_index).bind(equip_slot_index)
        .bind(equip_slot_index).bind(equip_slot_index)
        .bind(equip_slot_index)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(row) = current_owner {
            let other_hero_index: i32 = row.get("hero_index");
            if other_hero_index != hero_index {
                // Unequip from the other hero by setting all matching slots to 0
                for slot in 1..=EQUIP_PARTS {
                    let column = format!("equip_item_slot_index_{}", slot);
                    crate::db::query(sqlx::AssertSqlSafe(format!(
                        "UPDATE heroes SET {} = 0 WHERE account_id = $1 AND hero_index = $2 AND {} = $3",
                        column, column
                    )))
                    .bind(session.account_id)
                    .bind(other_hero_index)
                    .bind(equip_slot_index)
                    .execute(&mut *tx)
                    .await?;
                }
                unequipped_slots.push(equip_slot_index);
                tracing::info!("Unequipped slot {} from hero {}", equip_slot_index, other_hero_index);
            }
        }

        // Check if something is currently in the target slot and unequip it
        let slot_column = format!("equip_item_slot_index_{}", part_index);
        let current_in_slot = crate::db::query(sqlx::AssertSqlSafe(format!(
            "SELECT {} as current_equip FROM heroes WHERE account_id = $1 AND hero_index = $2",
            slot_column
        )))
        .bind(session.account_id)
        .bind(hero_index)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(row) = current_in_slot {
            let current_equip: i32 = row.get("current_equip");
            if current_equip != 0 && current_equip != equip_slot_index {
                unequipped_slots.push(current_equip);
                tracing::info!("Unequipped slot {} from target slot {}", current_equip, part_index);
            }
        }

        // Now equip the item to the hero
        let query = format!(
            "UPDATE heroes SET {} = $1 WHERE account_id = $2 AND hero_index = $3",
            slot_column
        );
        crate::db::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(equip_slot_index)
            .bind(session.account_id)
            .bind(hero_index)
            .execute(&mut *tx)
            .await?;

        equipped_slots.push(equip_slot_index);
        tracing::info!("Equipped slot {} to hero {} part {}", equip_slot_index, hero_index, part_index);
    }

    tx.commit().await?;
    Ok(Json(SetEquipResponse {
        base_result: "Success".to_string(),
        result: "Success".to_string(),
        internal_error_message: None,
        equipped_slot_index: equipped_slots,
        un_equipped_slot_index: unequipped_slots,
    }))
}

/// Unset equip request - unequip items from hero
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UnsetEquipRequest {
    #[serde(alias = "SessionKey")]
    pub session_id: Option<String>,
    pub equip_item_slot_index: Option<Vec<i32>>,
}

/// Unset equip response
#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct UnsetEquipResponse {
    pub base_result: String,
    pub result: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_error_message: Option<String>,
    /// Equipment slots that were unequipped
    pub unequipped_slot_index: Vec<i32>,
}

/// Parse unset equip request from form body
fn parse_unset_equip_request(body: &[u8]) -> Result<UnsetEquipRequest> {
    let invalid = || ServerError::InvalidRequest("Invalid equipment slot list".into());
    let req = if body.iter().copied().find(|b| !b.is_ascii_whitespace()) == Some(b'{') {
        serde_json::from_slice::<UnsetEquipRequest>(body).map_err(|_| invalid())?
    } else {
        let fields = crate::api::system::request::Request::parse_with_integer_arrays(body, &["EquipItemSlotIndex"])?;
        UnsetEquipRequest {
            session_id: fields.0.get("SessionKey").or(fields.0.get("SessionId")).cloned(),
            equip_item_slot_index: if fields.text("EquipItemSlotIndex").is_empty() { None } else {
                Some(serde_json::from_str(fields.text("EquipItemSlotIndex")).map_err(|_| invalid())?)
            },
        }
    };
    let mut seen = std::collections::BTreeSet::new();
    if let Some(slots) = &req.equip_item_slot_index {
        if slots.len() > 1000 || slots.iter().any(|slot| *slot <= 0 || !seen.insert(*slot)) {
            return Err(invalid());
        }
    }
    Ok(req)
}

/// Handle unset equip request
pub async fn unset_equip(
    State(state): State<AppState>,
    body: Bytes,
) -> Result<Json<UnsetEquipResponse>> {
    let req = parse_unset_equip_request(&body)?;
    
    let session_id = req.session_id.ok_or_else(|| ServerError::SessionExpired)?;
    let equip_slot_indices = req.equip_item_slot_index.unwrap_or_default();
    
    let session = state.get_session(&session_id)
        .ok_or(ServerError::SessionExpired)?;

    tracing::info!("UnsetEquip: slots={:?}", equip_slot_indices);

    let mut unequipped_slots: Vec<i32> = Vec::new();
    let mut tx = crate::database::begin(&state.db).await?;

    // For each equipment slot to unequip
    for equip_slot_index in equip_slot_indices {
        // Find which hero has this equipment and unequip it
        for slot in 1..=EQUIP_PARTS {
            let column = format!("equip_item_slot_index_{}", slot);
            let result = crate::db::query(sqlx::AssertSqlSafe(format!(
                "UPDATE heroes SET {} = 0 WHERE account_id = $1 AND {} = $2",
                column, column
            )))
            .bind(session.account_id)
            .bind(equip_slot_index)
            .execute(&mut *tx)
            .await?;

            if result.rows_affected() > 0 {
                unequipped_slots.push(equip_slot_index);
                tracing::info!("Unequipped slot {} from slot position {}", equip_slot_index, slot);
                break;
            }
        }
    }

    tx.commit().await?;
    Ok(Json(UnsetEquipResponse {
        base_result: "Success".to_string(),
        result: "Success".to_string(),
        internal_error_message: None,
        unequipped_slot_index: unequipped_slots,
    }))
}
