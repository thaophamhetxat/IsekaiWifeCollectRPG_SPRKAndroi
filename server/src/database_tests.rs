//! Reads routed to the read-only pool must never write. Production readers run
//! with default_transaction_read_only, so any misrouted write fails here.
use crate::{api, database, state::AppState};
use axum::{body::Bytes, extract::State};
use serde_json::{json, Value};
use tower::ServiceExt;

#[tokio::test]
async fn read_pool_serves_routed_reads_and_rejects_writes() {
    let db = database::test_pool().await;
    let reads = database::test_read_pool(&db).await;
    let s = AppState::new(db.clone(), crate::tables::test_tables()).with_reads(reads.clone());

    let error = crate::db::query("INSERT INTO global_mails(title) VALUES('x')").execute(&reads).await.unwrap_err();
    let msg = error.to_string().to_ascii_lowercase();
    assert!(msg.contains("readonly") || msg.contains("read-only"), "{error}");

    let login = api::account::user::test_login(State(s.clone()), Bytes::from_static(b"LoginId=reader-pool")).await.unwrap().0;
    let key = login.user_info.session_key.clone();
    let account = login.user_info.account_id;
    let form = |extra: &str| Bytes::from(format!("SessionKey={key}&{extra}"));

    // Mail reads see the writer's committed deliveries; pending global mail
    // still takes the writer path and is delivered exactly once.
    api::community::mail::send_system_mail(&s, account, "Reader", "Body", 1, 0, None).await.unwrap();
    crate::db::query("INSERT INTO global_mails(title,reward_gold) VALUES('Reader announcement',1)").execute(&s.db).await.unwrap();
    let globals = api::community::mail::get_global_mail_list(State(s.clone()), form("")).await.unwrap().0;
    assert_eq!(globals["MailInfos"].as_array().unwrap().len(), 1, "{globals}");
    let again = api::community::mail::get_global_mail_list(State(s.clone()), form("")).await.unwrap().0;
    assert_eq!(again["MailInfos"].as_array().unwrap().len(), 1, "{again}");
    let check = api::community::mail::check_new_mail(State(s.clone()), form("TopmostMailIndex=0")).await.unwrap().0;
    assert_eq!(check["NewMailArrived"], true, "{check}");
    let list = api::community::mail::get_mail_list(State(s.clone()), form("MaxCount=10")).await.unwrap().0;
    // Personal mail: the welcome mail plus the one just sent (global excluded).
    assert_eq!(list["MailInfos"].as_array().unwrap().len(), 2, "{list}");
    assert!(list["MailInfos"].as_array().unwrap().iter().any(|m| m["Title"] == "Reader"), "{list}");

    for value in [
        api::community::friend::get_friend_list(State(s.clone()), form("")).await.unwrap().0,
        api::community::friend::search_friend(State(s.clone()), form("Keyword=")).await.unwrap().0,
        api::community::chat::get_recent_chats(State(s.clone()), form("ChannelId=1")).await.unwrap().0,
    ] {
        assert_eq!(value["BaseResult"], "Success", "{value}");
    }

    // Inspection and mission-category validation run on readers, so they never
    // queue behind (or wait for) a writer held by another request. A guild
    // member's profile includes the guild info, which must not be persisted.
    let guild = crate::db::query_scalar::<i64>("INSERT INTO guilds(name,master_account_id) VALUES('ReaderGuild',$1) RETURNING guild_id")
        .bind(account).fetch_one(&s.db).await.unwrap();
    crate::db::query("INSERT INTO guild_members(account_id,guild_id,role) VALUES($1,$2,2)")
        .bind(account).bind(guild).execute(&s.db).await.unwrap();
    {
        let writer = s.db.acquire().await.unwrap();
        let inspected = tokio::time::timeout(std::time::Duration::from_secs(5),
            api::community::friend::inspect_user(State(s.clone()), form(&format!("TargetAccountId={account}"))))
            .await.expect("inspection waited for the writer").unwrap().0;
        assert_eq!(inspected["Result"], "Success", "{inspected}");
        assert!(inspected["CachedAccountInfo"]["HeroInfos"].as_object().is_some_and(|h| !h.is_empty()), "{inspected}");
        assert_eq!(inspected["GuildInfo"]["Name"], "ReaderGuild", "{inspected}");
        drop(writer);
    }
    let opened = api::progression::mission_categories(&mut s.reads.acquire().await.unwrap(), &s, account).await.unwrap();
    let category = format!("{}:{}", opened[0]["MainCategoryIndex"], opened[0]["SubCategoryIndex"]);
    let seen = api::progression::mission_history_sync::sync(State(s.clone()), form(&format!("SeenCategories=[\"{category}\"]"))).await.unwrap().0;
    assert_eq!(seen["SeenMissionCategories"], json!([category]), "{seen}");

    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-sprk-compact-lobby", "1".parse().unwrap());
    let request = || api::account::lobby::EnterLobbyRequest { session_id: None, session_key: Some(key.clone()) };
    let lobby = api::account::lobby::enter_lobby_http(State(s.clone()), headers.clone(), axum::extract::Form(request())).await.unwrap().0;
    assert!(lobby["PayShopProductInfos"].as_array().is_some_and(|p| !p.is_empty()), "catalog missing");
    let unread: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM mails WHERE account_id=$1 AND is_received=0")
        .bind(account).fetch_one(&s.db).await.unwrap();
    assert_eq!(lobby["NewMailCount"], unread);

    // Mutation notifiers: the first response repairs under the writer, the
    // second takes the reader-side unchanged-revision paths.
    let app = axum::Router::new()
        .route("/test/mutate", axum::routing::post(|| async { axum::Json(json!({"BaseResult":"Success","Result":"Success"})) }))
        .layer(axum::middleware::from_fn_with_state(s.clone(), api::progression::notifications::notify))
        .layer(axum::middleware::from_fn_with_state(s.clone(), api::inventory::hero_level::notify))
        .with_state(s.clone());
    for _ in 0..2 {
        let response = app.clone().oneshot(axum::http::Request::post("/test/mutate")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(axum::body::Body::from(form(""))).unwrap()).await.unwrap();
        assert!(response.status().is_success());
        let body: Value = serde_json::from_slice(&axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
        assert_eq!(body["Result"], "Success", "{body}");
    }

    // A progression cache miss rebuilds on the readers: it must not write
    // (the read pool is read-only) or queue behind the writer, which is held here.
    crate::db::query("UPDATE user_info SET team_level=team_level+1 WHERE account_id=$1").bind(account).execute(&s.db).await.unwrap();
    let writer = s.db.acquire().await.unwrap();
    let rebuilt = tokio::time::timeout(std::time::Duration::from_secs(5), api::progression::cache::get(&s, &key, account))
        .await.expect("cache miss waited for the writer").unwrap();
    assert!(rebuilt["AchievementInfos"].is_array(), "{rebuilt}");
    drop(writer);
    // A new day still needs the writer to count the login before the snapshot.
    crate::db::query("UPDATE progression_login SET last_day='2000-01-01' WHERE account_id=$1").bind(account).execute(&s.db).await.unwrap();
    api::progression::cache::get(&s, &key, account).await.unwrap();
    let day: String = crate::db::query_scalar("SELECT last_day FROM progression_login WHERE account_id=$1").bind(account).fetch_one(&s.db).await.unwrap();
    let today: String = crate::db::query_scalar("SELECT date('now')").fetch_one(&s.db).await.unwrap();
    assert_eq!(day, today);

    reads.close().await;
    db.close().await;
}

/// Hero Info 3A: a database left at migration 0004 (as on players' phones)
/// upgrades to 0005 without losing a Hero or a worn piece; the new ring
/// position starts empty and its changes bump the same revisions as 1-10.
#[tokio::test]
async fn hero_ring_slot_migration_keeps_old_heroes_and_tracks_slot_eleven() {
    let path = std::env::temp_dir().join(format!("sprk_sqlite_m0005_{}.db", uuid::Uuid::new_v4().simple()));
    let db = crate::sqlite::connect(path.to_str().unwrap()).await.unwrap();
    let up_to_0004 = sqlx::migrate::Migrator::with_migrations(
        crate::sqlite::MIGRATOR.iter().filter(|m| m.version <= 4).cloned().collect(),
    );
    up_to_0004.run(&db).await.unwrap();
    let columns = |db: database::DbPool| async move {
        crate::db::query_scalar::<String>("SELECT name FROM pragma_table_info('heroes') ORDER BY cid")
            .fetch_all(&db).await.unwrap()
    };
    assert!(!columns(db.clone()).await.contains(&"equip_item_slot_index_11".to_string()));

    // Old data: two accounts, Heroes wearing all ten positions, revisions.
    for (account, login) in [(1_i64, "m0005-a"), (2, "m0005-b")] {
        crate::db::query("INSERT INTO accounts(account_id,login_id) VALUES($1,$2)").bind(account).bind(login).execute(&db).await.unwrap();
        for hero in 1..=3_i64 {
            let gear: Vec<i64> = (1..=10).map(|part| account * 1000 + hero * 100 + part).collect();
            let cols = (1..=10).map(|p| format!("equip_item_slot_index_{p}")).collect::<Vec<_>>().join(",");
            let vals = gear.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            crate::db::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO heroes(account_id,hero_id,hero_index,level,star,{cols}) VALUES($1,$2,$2,$3,5,{vals})")))
                .bind(account).bind(hero).bind(10 * hero).execute(&db).await.unwrap();
        }
    }
    let snapshot = |db: database::DbPool| async move {
        crate::db::query_scalar::<String>(
            "SELECT json_array(unique_hero_id,account_id,hero_id,hero_index,star,level,exp,transcend,awakened,\
             skill_level_1,skill_level_2,skill_level_3,skill_level_4,unique_weapon_id,closeness,is_bookmarked,\
             equip_item_slot_index_1,equip_item_slot_index_2,equip_item_slot_index_3,equip_item_slot_index_4,\
             equip_item_slot_index_5,equip_item_slot_index_6,equip_item_slot_index_7,equip_item_slot_index_8,\
             equip_item_slot_index_9,equip_item_slot_index_10) FROM heroes ORDER BY unique_hero_id")
            .fetch_all(&db).await.unwrap()
    };
    let revisions = |db: database::DbPool| async move {
        crate::db::query_scalar::<String>(
            "SELECT scope||':'||account||':'||revision FROM response_revisions ORDER BY scope,account")
            .fetch_all(&db).await.unwrap()
    };
    let heroes_before = snapshot(db.clone()).await;
    let revisions_before = revisions(db.clone()).await;
    assert_eq!(heroes_before.len(), 6);

    // Upgrade with the real migrator, as the server does at start.
    crate::sqlite::migrate(&db).await.unwrap();
    let applied: Vec<i64> = crate::db::query_scalar("SELECT version FROM _sqlx_migrations WHERE success ORDER BY version")
        .fetch_all(&db).await.unwrap();
    assert_eq!(applied, vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(snapshot(db.clone()).await, heroes_before, "old Hero rows changed");
    assert_eq!(revisions(db.clone()).await, revisions_before, "the migration itself bumped a revision");
    let info: (String, i64, Option<String>) = crate::db::query_as(
        "SELECT type,\"notnull\",dflt_value FROM pragma_table_info('heroes') WHERE name='equip_item_slot_index_11'")
        .fetch_one(&db).await.unwrap();
    assert_eq!(info, ("INTEGER".to_string(), 1, Some("0".to_string())));
    let ring: Vec<i64> = crate::db::query_scalar("SELECT equip_item_slot_index_11 FROM heroes").fetch_all(&db).await.unwrap();
    assert_eq!(ring, vec![0; 6]);
    assert!(crate::db::query_scalar::<String>("PRAGMA integrity_check").fetch_one(&db).await.unwrap() == "ok");

    // 0006 (transcendence 6-9) rebuilds the progression triggers to watch its column.
    let unchanged = revisions(db.clone()).await;
    crate::db::query("UPDATE heroes SET ascend=1 WHERE account_id=1 AND hero_index=2").execute(&db).await.unwrap();
    assert_ne!(revisions(db.clone()).await, unchanged, "a new transcendence step must refresh cached heroes");

    // The four recreated triggers watch slot 11 like slots 1-10.
    let triggers: Vec<String> = crate::db::query_scalar(
        "SELECT name FROM sqlite_master WHERE type='trigger' AND tbl_name='heroes' AND sql LIKE '%equip_item_slot_index_11%' ORDER BY name")
        .fetch_all(&db).await.unwrap();
    assert_eq!(triggers, vec![
        "rev_equipment_heroes_account_id_u", "rev_equipment_heroes_account_id_u_old",
        "rev_progression_heroes_account_id_u", "rev_progression_heroes_account_id_u_old",
    ]);
    let revision = |db: database::DbPool, scope: &'static str| async move {
        crate::db::query_scalar::<i64>("SELECT COALESCE((SELECT revision FROM response_revisions WHERE scope=$1 AND account=1),0)")
            .bind(scope).fetch_one(&db).await.unwrap()
    };
    let (equipment, progression) = (revision(db.clone(), "equipment").await, revision(db.clone(), "progression").await);
    crate::db::query("UPDATE heroes SET equip_item_slot_index_11=4242 WHERE account_id=1 AND hero_index=1").execute(&db).await.unwrap();
    assert_eq!(revision(db.clone(), "equipment").await, equipment + 1);
    assert_eq!(revision(db.clone(), "progression").await, progression + 1);
    let part: i64 = crate::db::query_scalar(
        "SELECT revision FROM response_revision_parts WHERE scope='progression' AND account=1 AND part='heroes'")
        .fetch_one(&db).await.unwrap();
    assert_eq!(part, progression + 1);
    // Slot 1-10 changes still bump them as before; a no-op write does not.
    crate::db::query("UPDATE heroes SET equip_item_slot_index_3=0 WHERE account_id=1 AND hero_index=1").execute(&db).await.unwrap();
    assert_eq!(revision(db.clone(), "equipment").await, equipment + 2);
    crate::db::query("UPDATE heroes SET equip_item_slot_index_11=4242 WHERE account_id=1 AND hero_index=1").execute(&db).await.unwrap();
    assert_eq!(revision(db.clone(), "equipment").await, equipment + 2);
    // Moving a Hero to another account bumps the old account too (`_u_old`).
    let old_account_equipment = revision(db.clone(), "equipment").await;
    crate::db::query("UPDATE heroes SET account_id=2, hero_id=99 WHERE account_id=1 AND hero_index=2").execute(&db).await.unwrap();
    assert_eq!(revision(db.clone(), "equipment").await, old_account_equipment + 1);

    db.close().await;
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}
