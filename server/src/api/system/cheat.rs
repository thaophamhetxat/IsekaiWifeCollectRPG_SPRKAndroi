use axum::{
    extract::{State, Form},
    Json,
};
use serde::{Deserialize, Serialize};
use crate::db::RowExt;
use crate::{
    error::{Result, ServerError},
    models::BaseResultType,
    state::AppState,
};

#[cfg(test)]
mod tests;

/// A separate listener prevents Cloudflare's game origin from serving GM routes.
pub fn public_routes() -> axum::Router<AppState> {
    use axum::{routing::any, http::StatusCode, Router};
    Router::new().route("/cheat", any(|| async { StatusCode::NOT_FOUND }))
        .route("/cheat/{*path}", any(|| async { StatusCode::NOT_FOUND }))
}

pub async fn start_admin(state: AppState) -> anyhow::Result<()> {
    let key = std::env::var("SPRK_GM_KEY").unwrap_or_default();
    if key.is_empty() {
        tracing::info!("GM listener disabled: SPRK_GM_KEY is unset");
        return Ok(());
    }
    anyhow::ensure!(key.len() >= 32 && key.bytes().all(|b| b.is_ascii_graphic()), "SPRK_GM_KEY must contain at least 32 printable non-space ASCII characters");
    let bind = std::env::var("SPRK_GM_BIND").unwrap_or_else(|_| "127.0.0.1:8082".into());
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!(address=%listener.local_addr()?, "GM listener started");
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, admin_routes(state, key)).await {
            tracing::error!(%error, "GM listener stopped");
        }
    });
    Ok(())
}

fn admin_routes(state: AppState, key: String) -> axum::Router {
    use axum::{routing::post, middleware, Router};
    Router::new()
        .route("/cheat/players", post(gm_players))
        .route("/cheat/currency", post(gm_add_currency))
        .route("/cheat/hero", post(gm_add_hero))
        .route("/cheat/level", post(gm_set_level))
        .route("/cheat/unlock", post(gm_unlock_all))
        .route("/cheat/reset", post(gm_reset_account))
        .route("/cheat/allheroes", post(gm_add_all_heroes))
        .route("/cheat/uwut", post(gm_add_all_uwut))
        .route("/cheat/festivals", post(gm_festivals))
        .route("/cheat/world-boss", post(gm_world_boss))
        .route("/cheat/name-tag", post(crate::api::account::name_tag::gm))
        .route_layer(middleware::from_fn_with_state(key, authorize))
        .with_state(state)
}

async fn authorize(
    State(key): State<String>, request: axum::extract::Request, next: axum::middleware::Next,
) -> std::result::Result<axum::response::Response, axum::http::StatusCode> {
    use sha2::{Digest, Sha256};
    let supplied = request.headers().get("authorization").and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ")).unwrap_or_default();
    // Compare fixed-size hashes without returning early on a differing byte.
    let expected = Sha256::digest(key.as_bytes());
    let actual = Sha256::digest(supplied.as_bytes());
    let different = expected.iter().zip(actual.iter()).fold(0u8, |d, (a,b)| d | (a ^ b));
    if key.is_empty() || supplied.is_empty() || different != 0 {
        return Err(axum::http::StatusCode::UNAUTHORIZED);
    }
    Ok(next.run(request).await)
}

async fn target_account(state: &AppState, account: Option<i64>, session: Option<&str>) -> Result<i64> {
    let account = match (account, session.filter(|s| !s.is_empty())) {
        (Some(id), None) if id > 0 => id,
        (None, Some(key)) => state.get_session(key).ok_or(ServerError::SessionExpired)?.account_id,
        _ => return Err(ServerError::InvalidRequest("Specify one positive AccountId or SessionId".into())),
    };
    let exists: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE account_id=$1)")
        .bind(account).fetch_one(&state.db).await?;
    if !exists { return Err(ServerError::NotFound("Account not found".into())); }
    Ok(account)
}

#[derive(Deserialize)]
#[serde(rename_all="PascalCase")]
pub struct PlayerSearch {
    pub query: Option<String>,
    pub after: Option<i64>,
}

pub async fn gm_players(State(state): State<AppState>, Form(req): Form<PlayerSearch>) -> Result<Json<serde_json::Value>> {
    let query = req.query.unwrap_or_default();
    let rows = crate::db::query("SELECT a.account_id,a.nick,c.username,MAX(COALESCE(a.last_login,''),COALESCE(a.last_logout,'')) AS last_online FROM accounts a LEFT JOIN credentials c ON c.login_id=a.login_id WHERE a.account_id>$1 AND ($2='' OR CAST(a.account_id AS TEXT)=$3 OR instr(lower(COALESCE(a.nick,'')),lower($4))>0 OR instr(lower(COALESCE(c.username,'')),lower($5))>0) ORDER BY a.account_id LIMIT 100")
        .bind(req.after.unwrap_or(0)).bind(&query).bind(&query).bind(&query).bind(&query).fetch_all(&state.db).await?;
    let players: Vec<_> = rows.iter().map(|row| serde_json::json!({
        "AccountId":row.get::<i64,_>("account_id"),
        "Nickname":row.get::<Option<String>,_>("nick"),
        "Username":row.get::<Option<String>,_>("username"),
        // Same rule as the friend list's online indicator.
        "Online":crate::api::community::friend::online(&state,row.get("account_id")),
        "LastOnlineTime":Some(row.get::<String,_>("last_online")).filter(|t|!t.is_empty()),
    })).collect();
    let next = if players.len()==100 {players.last().map(|p|p["AccountId"].clone())} else {None};
    Ok(Json(serde_json::json!({"Players":players,"NextAfter":next})))
}

#[derive(Deserialize)]
#[serde(rename_all="PascalCase")]
pub struct WorldBossOverride {
    /// A global World Boss index, or 0 to follow the rotation; absent shows status.
    pub index: Option<i64>,
    pub hours: Option<i64>,
}
/// GM testing: show a chosen World Boss instead of the weekly rotation.
pub async fn gm_world_boss(State(state): State<AppState>, Form(req): Form<WorldBossOverride>) -> Result<Json<serde_json::Value>> {
    let mut tx = crate::database::begin(&state.db).await?;
    let status = crate::api::battle::set_world_boss_override(&mut tx, &state, req.index, req.hours.unwrap_or(24)).await?;
    tx.commit().await?;
    Ok(Json(status))
}

#[derive(Deserialize)]
#[serde(rename_all="PascalCase")]
pub struct FestivalOverride {
    pub key: Option<String>,
    pub mode: Option<String>,
    pub hours: Option<i64>,
}

/// Festival schedule status; with Key and Mode (Open, Closed or Auto), a
/// server-wide override for testing. Clients see a change at their next login.
pub async fn gm_festivals(State(state): State<AppState>, Form(req): Form<FestivalOverride>) -> Result<Json<serde_json::Value>> {
    let mut tx = crate::database::begin(&state.db).await?;
    let festivals = match req.key.as_deref().filter(|k| !k.is_empty()) {
        Some(key) => crate::api::festivals::set_override(&mut tx, &state, key,
            req.mode.as_deref().unwrap_or("Auto"), req.hours.unwrap_or(24)).await?,
        None => crate::api::festivals::Calendar::load(&mut tx, &state).await?.status(),
    };
    tx.commit().await?;
    Ok(Json(serde_json::json!({"Festivals":festivals})))
}

/// Core hero indices from CreatureTable (index 1-102 + 111 Valance).
/// This is the actual playable hero roster; higher indices are variant skins,
/// NPCs, and special creatures that shouldn't appear in the hero index.
const ALL_HERO_INDICES: &[i32] = &[
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
    21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40,
    41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60,
    61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80,
    81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100,
    101, 102, 111,
];

/// GM add currency request
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmAddCurrencyRequest {
    pub session_id: Option<String>,
    pub account_id: Option<i64>,
    pub gold: Option<i64>,
    pub gem: Option<i64>,
    pub stamina: Option<i64>,
}

/// GM add currency response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmAddCurrencyResponse {
    pub base_result: i32,
    pub new_gold: i64,
    pub new_gem: i64,
    pub new_stamina: i64,
}

/// Handle GM add currency request
pub async fn gm_add_currency(
    State(state): State<AppState>,
    Form(req): Form<GmAddCurrencyRequest>,
) -> Result<Json<GmAddCurrencyResponse>> {
    let account_id = target_account(&state, req.account_id, req.session_id.as_deref()).await?;
    


    let gold = req.gold.unwrap_or(0);
    let gem = req.gem.unwrap_or(0);
    let stamina = req.stamina.unwrap_or(0);

    let mut tx = crate::database::begin(&state.db).await?;
    let new_gold = crate::api::inventory::item::money(&mut tx, account_id, "Gold", gold).await?;
    let new_gem = crate::api::inventory::item::money(&mut tx, account_id, "Gem", gem).await?;
    let new_stamina = crate::currency::user(&mut tx, account_id, "stamina", stamina, 0).await?;
    tx.commit().await?;

    Ok(Json(GmAddCurrencyResponse {
        base_result: BaseResultType::Success as i32,
        new_gold: new_gold["NewValue"].as_i64().unwrap(),
        new_gem: new_gem["Value1"].as_i64().unwrap(),
        new_stamina,
    }))
}

/// GM add hero request
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmAddHeroRequest {
    pub session_id: Option<String>,
    pub account_id: Option<i64>,
    pub hero_id: Option<i64>,
    pub level: Option<i32>,
    pub star: Option<i32>,
}

/// GM add hero response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmAddHeroResponse {
    pub base_result: i32,
    pub result: i32,
    pub unique_hero_id: i64,
}

/// Handle GM add hero request
pub async fn gm_add_hero(
    State(state): State<AppState>,
    Form(req): Form<GmAddHeroRequest>,
) -> Result<Json<GmAddHeroResponse>> {
    let account_id = target_account(&state, req.account_id, req.session_id.as_deref()).await?;
    let hero_id = req.hero_id.ok_or_else(|| ServerError::InvalidRequest("Missing hero_id".to_string()))?;
    


    let level = req.level.unwrap_or(1);
    let star = req.star.unwrap_or(1);

    // The request's HeroId is the hero index; an owned hero is returned unchanged.
    let hero_index = i32::try_from(hero_id).map_err(|_| ServerError::InvalidRequest("Invalid hero_id".into()))?;
    let mut tx = crate::database::begin(&state.db).await?;
    crate::postgres::lock_account(&mut *tx, account_id).await?;
    let unique_hero_id = match grant_hero(&mut tx, account_id, hero_index, star, 0, level).await? {
        Some(id) => id,
        None => crate::db::query_scalar("SELECT unique_hero_id FROM heroes WHERE account_id=$1 AND hero_index=$2")
            .bind(account_id).bind(hero_index).fetch_one(&mut *tx).await?,
    };
    tx.commit().await?;

    Ok(Json(GmAddHeroResponse {
        base_result: BaseResultType::Success as i32,
        result: 0,
        unique_hero_id,
    }))
}

/// GM set level request
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmSetLevelRequest {
    pub session_id: Option<String>,
    pub account_id: Option<i64>,
    pub level: Option<i32>,
}

/// GM set level response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmSetLevelResponse {
    pub base_result: i32,
    pub new_level: i32,
}

/// Handle GM set level request
pub async fn gm_set_level(
    State(state): State<AppState>,
    Form(req): Form<GmSetLevelRequest>,
) -> Result<Json<GmSetLevelResponse>> {
    let account_id = target_account(&state, req.account_id, req.session_id.as_deref()).await?;
    let level = req.level.ok_or_else(|| ServerError::InvalidRequest("Missing level".to_string()))?;
    


    // Set player level
    crate::db::query("UPDATE user_info SET team_level = $1 WHERE account_id = $2")
        .bind(level)
        .bind(account_id)
        .execute(&state.db)
        .await?;

    Ok(Json(GmSetLevelResponse {
        base_result: BaseResultType::Success as i32,
        new_level: level,
    }))
}

/// GM unlock all request
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmUnlockAllRequest {
    pub session_id: Option<String>,
    pub account_id: Option<i64>,
}

/// GM unlock all response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmUnlockAllResponse {
    pub base_result: i32,
    pub result: i32,
}

/// Handle GM unlock all request - unlocks all chapters, skips tutorial
pub async fn gm_unlock_all(
    State(state): State<AppState>,
    Form(req): Form<GmUnlockAllRequest>,
) -> Result<Json<GmUnlockAllResponse>> {
    let account_id = target_account(&state, req.account_id, req.session_id.as_deref()).await?;
    


    let completed_time = state.server_time_str();

    crate::db::query("INSERT INTO tutorial_settings (account_id, is_skipped) VALUES ($1, 1) ON CONFLICT(account_id) DO UPDATE SET is_skipped = 1")
        .bind(account_id).execute(&state.db).await?;

    // Skip tutorial - mark all key tutorials as completed
    let key_tutorials = [
        1, 1000, 10000, 10010, 10110, 10202, 10220, 10230, 10300, 10310,
        10400, 10600, 7400,
    ];
    for &tutorial_idx in &key_tutorials {
        crate::db::query(
            "INSERT INTO tutorial_progress (account_id, tutorial_index, is_completed, completed_time) VALUES ($1, $2, 1, $3) ON CONFLICT (account_id, tutorial_index) DO UPDATE SET is_completed = 1, completed_time = excluded.completed_time, completion_response = NULL"
        )
        .bind(account_id)
        .bind(tutorial_idx)
        .bind(&completed_time)
        .execute(&state.db)
        .await?;
    }

    // Unlock all main story chapters (1-11) with all their dungeons cleared
    // This satisfies the prerequisite checks (ReqChapterIndex/ReqDungeonIndex)
    // Chapter dungeon counts vary; we mark key dungeons as cleared per chapter
    let chapter_dungeons: &[(i32, &[i32])] = &[
        (1, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23]),
        (2, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22]),
        (3, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24]),
        (4, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23]),
        (5, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24]),
        (6, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 24]),
        (7, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]),
        (8, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26]),
        (9, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23]),
        (10, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41]),
        (11, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
        // GodKingTemple prerequisite: IsOpenGodKingTemple() checks
        // ConstantData "GodKingTempleReqChapter"(default 65), "GodKingTempleReqDungeon"(default 11)
        // Since those keys don't exist in ConstantTable.jit, the fallback (ch65, d11) is used.
        (65, &[11_i32]),
    ];

    for &(chapter_id, dungeons) in chapter_dungeons {
        for &dungeon_id in dungeons {
            crate::db::query(
                "INSERT INTO campaign_progress (account_id, chapter_id, dungeon_id, clear_count, best_star, is_unlocked, completed_time) VALUES ($1, $2, $3, 1, 3, 1, $4) ON CONFLICT (account_id, chapter_id, dungeon_id) DO UPDATE SET clear_count = 1, best_star = 3, is_unlocked = 1, completed_time = excluded.completed_time"
            )
            .bind(account_id)
            .bind(chapter_id)
            .bind(dungeon_id)
            .bind(&completed_time)
            .execute(&state.db)
            .await?;
        }
    }

    // Set team level high enough to access all content
    crate::db::query(
        "UPDATE user_info SET team_level = MAX(team_level, 90) WHERE account_id = $1"
    )
    .bind(account_id)
    .execute(&state.db)
    .await?;

    Ok(Json(GmUnlockAllResponse {
        base_result: BaseResultType::Success as i32,
        result: 0,
    }))
}

/// GM reset account request
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmResetAccountRequest {
    pub session_id: Option<String>,
    pub account_id: Option<i64>,
    pub keep_heroes: Option<bool>,
}

/// GM reset account response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmResetAccountResponse {
    pub base_result: i32,
    pub result: i32,
}

/// Handle GM reset account request
pub async fn gm_reset_account(
    State(state): State<AppState>,
    Form(req): Form<GmResetAccountRequest>,
) -> Result<Json<GmResetAccountResponse>> {
    let account_id = target_account(&state, req.account_id, req.session_id.as_deref()).await?;
    let keep_heroes = req.keep_heroes.unwrap_or(false);
    


    let mut tx = crate::database::begin(&state.db).await?;
    // Reset user info to defaults
    crate::db::query(
        "UPDATE user_info SET team_level = 1, team_exp = 0, event_dungeon_point = 0, gold = 10000, gem = 100, stamina = 100 WHERE account_id = $1"
    )
    .bind(account_id)
    .execute(&mut *tx)
    .await?;

    // Clear progress
    crate::api::battle::reset(&mut tx,account_id,keep_heroes).await?;
    crate::db::query("DELETE FROM campaign_progress WHERE account_id = $1")
        .bind(account_id)
        .execute(&mut *tx)
        .await?;
    crate::db::query("DELETE FROM monster_archive WHERE account_id = $1")
        .bind(account_id)
        .execute(&mut *tx)
        .await?;

    crate::db::query("DELETE FROM tutorial_progress WHERE account_id = $1")
        .bind(account_id)
        .execute(&mut *tx)
        .await?;

    crate::db::query("DELETE FROM attendance WHERE account_id = $1")
        .bind(account_id)
        .execute(&mut *tx)
        .await?;

    crate::db::query("DELETE FROM achievements WHERE account_id = $1")
        .bind(account_id)
        .execute(&mut *tx)
        .await?;

    crate::db::query("INSERT INTO tutorial_settings (account_id, is_skipped) VALUES ($1, 0) ON CONFLICT(account_id) DO UPDATE SET is_skipped = 0")
        .bind(account_id).execute(&mut *tx).await?;

    if !keep_heroes {
        crate::db::query("DELETE FROM heroes WHERE account_id = $1")
            .bind(account_id)
            .execute(&mut *tx)
            .await?;

        crate::db::query("DELETE FROM equip_items WHERE account_id = $1")
            .bind(account_id)
            .execute(&mut *tx)
            .await?;

        crate::db::query("DELETE FROM items WHERE account_id = $1")
            .bind(account_id)
            .execute(&mut *tx)
            .await?;
        let kasel = state.tables.tutorials.support.items.get(&1)
            .ok_or_else(|| ServerError::Internal("Missing starter hero data".into()))?;
        crate::db::query("INSERT INTO heroes (account_id, hero_id, hero_index, star, level) VALUES ($1, 1, $2, $3, $4)")
            .bind(account_id).bind(kasel.hero_index).bind(kasel.star).bind(kasel.level)
            .execute(&mut *tx).await?;
    }

    for table in ["play_record_values","progression_claims","progression_metrics","progression_login","attendance_calendar_state","progression_world_events","progression_main_quest"] {
        crate::db::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table} WHERE account_id=$1"))).bind(account_id).execute(&mut *tx).await?;
    }
    for table in if keep_heroes {vec![]}else{vec!["equipment_pending","sprk_target_pity","extension_state","hero_details"]} {
        crate::db::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table} WHERE account_id=$1"))).bind(account_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;

    Ok(Json(GmResetAccountResponse {
        base_result: BaseResultType::Success as i32,
        result: 0,
    }))
}

/// Adds a hero the account does not own yet and returns its unique ID.
/// `hero_id` is account-local and allocated like normal recruitment
/// (`tutorial::grant_item_rolled`): story recruits get sequential IDs, so
/// reusing the hero index as the ID collided with them. Callers hold the
/// account lock so concurrent grants cannot pick the same ID.
async fn grant_hero(db: &mut crate::database::DbConn, account_id: i64, hero_index: i32, star: i32, transcend: i32, level: i32) -> Result<Option<i64>> {
    Ok(crate::db::query_scalar("INSERT INTO heroes (account_id, hero_id, hero_index, star, transcend, level, skill_level_1, skill_level_2, skill_level_3, skill_level_4) SELECT $1, COALESCE(MAX(hero_id), 0) + 1, $2, $3, $4, $5, 1, 1, 1, 1 FROM heroes WHERE account_id = $1 HAVING NOT EXISTS (SELECT 1 FROM heroes WHERE account_id = $1 AND hero_index = $2) RETURNING unique_hero_id")
        .bind(account_id).bind(hero_index).bind(star).bind(transcend).bind(level)
        .fetch_optional(&mut *db).await?)
}

/// GM add all heroes request
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmAddAllHeroesRequest {
    pub session_id: Option<String>,
    pub account_id: Option<i64>,
    pub level: Option<i32>,
    pub star: Option<i32>,
    /// Transcendence 0-5 (T1-T5); needs 5 stars.
    pub transcend: Option<i32>,
}

/// GM add all heroes response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmAddAllHeroesResponse {
    pub base_result: i32,
    pub heroes_added: i32,
    /// Owned heroes raised to the requested star, transcendence or level.
    pub heroes_upgraded: i32,
}

/// Handle GM add all heroes request
pub async fn gm_add_all_heroes(
    State(state): State<AppState>,
    Form(req): Form<GmAddAllHeroesRequest>,
) -> Result<Json<GmAddAllHeroesResponse>> {
    let account_id = target_account(&state, req.account_id, req.session_id.as_deref()).await?;
    


    let level = req.level.unwrap_or(90);
    let star = req.star.unwrap_or(5);

    let transcend = req.transcend.unwrap_or(0);
    if !(1..=5).contains(&star) || !(0..=5).contains(&transcend) || (transcend > 0 && star != 5) {
        return Err(ServerError::InvalidRequest("Star must be 1-5 and Transcend 0-5 (Transcend needs 5 stars)".into()));
    }
    let cap = state.tables.tutorials.support.hero_stars.iter()
        .find(|s| s.star == star && s.transcended == transcend)
        .map(|s| s.max_hero_level)
        .ok_or_else(|| ServerError::Internal("Missing hero star data".into()))?;
    // A level above the star/transcendence cap would be unreachable in the game.
    let level = level.clamp(1, cap);

    // Add all real heroes from CreatureTable (TagType 1-7, base indices only).
    // Owned heroes are raised to the requested grade, never lowered.
    let mut heroes_added = 0;
    let mut tx = crate::database::begin(&state.db).await?;
    crate::postgres::lock_account(&mut *tx, account_id).await?;
    let mut upgraded = 0;
    for &hero_index in ALL_HERO_INDICES {
        if grant_hero(&mut tx, account_id, hero_index, star, transcend, level).await?.is_some() {
            heroes_added += 1;
        } else if crate::db::query("UPDATE heroes SET star=MAX(star,$3), transcend=MAX(transcend,$4), level=MAX(level,$5) WHERE account_id=$1 AND hero_index=$2 AND (star<$3 OR transcend<$4 OR level<$5)")
            .bind(account_id).bind(hero_index).bind(star).bind(transcend).bind(level)
            .execute(&mut *tx).await?.rows_affected() > 0
        {
            upgraded += 1;
        }
    }
    tx.commit().await?;

    Ok(Json(GmAddAllHeroesResponse {
        base_result: BaseResultType::Success as i32,
        heroes_added,
        heroes_upgraded: upgraded,
    }))
}

/// Heroes that have no UW/UT items in the game data (incomplete heroes 103-110)
const NO_UWUT_HEROES: &[i32] = &[103, 104, 105, 106, 107, 108, 109, 110];

/// GM add all UW/UT request
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmAddAllUwUtRequest {
    pub session_id: Option<String>,
    pub account_id: Option<i64>,
}

/// GM add all UW/UT response
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct GmAddAllUwUtResponse {
    pub base_result: i32,
    pub items_added: i32,
}

/// Handle GM add all UW/UT request.
///
/// Item index formula (verified against ItemTable + hero_tabledata.py localization pattern):
///   UW  → item_index = 1000 + hero_index          (equip slot 1)
///   UT1 → item_index = 103000 + hero_index         (equip slot 7)
///   UT2 → item_index = 102000 + hero_index         (equip slot 8)
///   UT3 → item_index = 101000 + hero_index         (equip slot 9)
///   UT4 → item_index = 104000 + hero_index         (equip slot 10)
///
/// Heroes 103-110 have no UW/UT items in the game tables and are skipped.
/// Only equips items into empty slots (does not overwrite existing equips).
pub async fn gm_add_all_uwut(
    State(state): State<AppState>,
    Form(req): Form<GmAddAllUwUtRequest>,
) -> Result<Json<GmAddAllUwUtResponse>> {
    let account_id = target_account(&state, req.account_id, req.session_id.as_deref()).await?;



    let created_time = state.server_time_str();
    let mut items_added = 0;

    // (hero_equip_slot_column, item_index_base)
    // Slot 1 = Weapon (UW), Slots 7-10 = Treasure (UT1-UT4)
    let slot_map: &[(&str, i32)] = &[
        ("equip_item_slot_index_1",  1000),   // UW
        ("equip_item_slot_index_7",  103000), // UT1 (SubType 15)
        ("equip_item_slot_index_8",  102000), // UT2 (SubType 16)
        ("equip_item_slot_index_9",  101000), // UT3 (SubType 17)
        ("equip_item_slot_index_10", 104000), // UT4 (SubType 18)
    ];

    for &hero_index in ALL_HERO_INDICES {
        if NO_UWUT_HEROES.contains(&hero_index) {
            continue;
        }

        // Fetch the hero row with all relevant slot columns
        let hero_row = crate::db::query(
            "SELECT unique_hero_id,
                    equip_item_slot_index_1,
                    equip_item_slot_index_7,
                    equip_item_slot_index_8,
                    equip_item_slot_index_9,
                    equip_item_slot_index_10
             FROM heroes WHERE account_id = $1 AND hero_index = $2"
        )
        .bind(account_id)
        .bind(hero_index)
        .fetch_optional(&state.db)
        .await?;

        let hero_row = match hero_row {
            Some(r) => r,
            None => continue, // Hero not owned by this account
        };

        let unique_hero_id: i64 = hero_row.get("unique_hero_id");

        for &(col, base) in slot_map {
            let current: i32 = hero_row.get(col);
            if current != 0 {
                continue; // Slot already has an item
            }

            let item_index = base + hero_index;

            // Insert the equip item instance
            let result = crate::db::query_scalar::<i64>(
                "INSERT INTO equip_items (account_id, item_index, star, created_time, identified) \
                 VALUES ($1, $2, 5, $3, 1) RETURNING slot_index"
            )
            .bind(account_id)
            .bind(item_index)
            .bind(&created_time)
            .fetch_one(&state.db)
            .await?;

            let slot_index = result as i32;

            // Link the equip item to the hero's slot
            crate::db::query(sqlx::AssertSqlSafe(format!(
                "UPDATE heroes SET {} = $1 WHERE unique_hero_id = $2", col
            )))
            .bind(slot_index)
            .bind(unique_hero_id)
            .execute(&state.db)
            .await?;

            items_added += 1;
        }
    }

    Ok(Json(GmAddAllUwUtResponse {
        base_result: BaseResultType::Success as i32,
        items_added,
    }))
}
