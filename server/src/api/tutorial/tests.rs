use super::*;
use crate::api::account::user;
use crate::tables::GameTables;
use axum::body::Bytes;
use std::sync::Arc;

fn tables() -> GameTables {
    crate::tables::test_tables()
}

async fn setup() -> (AppState, user::LoginResponse) {
    let pool = crate::database::test_pool().await;
    let state = AppState::new(pool, tables());
    let response = login(&state).await;
    (state, response)
}

async fn login(state: &AppState) -> user::LoginResponse {
    user::test_login(
        State(state.clone()),
        Bytes::from_static(b"LoginId=tutorial-test"),
    )
    .await
    .unwrap()
    .0
}

fn request(key: &str, index: i32) -> TutorialRequest {
    TutorialRequest {
        session_id: None,
        session_key: Some(key.into()),
        tutorial_index: Some(index),
    }
}

async fn complete(state: &AppState, key: &str, index: i32) -> Value {
    complete_tutorial(State(state.clone()), Form(request(key, index)))
        .await
        .unwrap()
        .0
}
fn reward_receipt(mut v:Value)->Value {
    v.as_object_mut().unwrap().remove("StaminaResultInfos");
    v
}

#[tokio::test]
async fn tutorial_completion_and_retry_refresh_stamina_clock() {
    let (s,u)=setup().await;let a=u.user_info.account_id;
    for _ in 0..2 {
        crate::db::query("UPDATE user_info SET stamina=0,stamina_recharge_time=$1 WHERE account_id=$2")
            .bind(crate::clock::now().timestamp()).bind(a).execute(&s.db).await.unwrap();
        let out=complete(&s,&u.user_info.session_key,10001).await;
        let timer=&out["StaminaResultInfos"][0];
        assert_eq!(timer["Type"],"Chicken");
        assert!(timer["NextRechargeRemainTime"].as_i64().unwrap()>0);
        assert!(timer["FullRechargeRemainTime"].as_i64().unwrap()>0);
    }
}

#[tokio::test]
async fn fresh_account_recruits_party_and_resumes_after_login() {
    let (state, first) = setup().await;
    assert!(!first.is_tutorial_skip);
    assert_eq!(first.heroes.len(), 1);
    assert_eq!((first.heroes[0].hero_index, first.heroes[0].star), (1, 1));
    let key = &first.user_info.session_key;
    let frey = complete(&state, key, 1000).await;
    assert_eq!(frey["HeroInfos"][0]["HeroIndex"], 2);
    assert_eq!(frey["TeamExpResultInfos"][0]["NewLevel"], 2);
    let battle = complete(&state, key, 10000).await;
    assert_eq!(battle["DungeonInfos"][0]["DungeonIndex"], 1);
    assert_eq!(battle["DungeonInfos"][0]["MaxStar"], 13);
    assert_eq!(battle["HeroInfos"][0]["Level"], 2);
    assert_eq!(battle["HeroInfos"][0]["Exp"], 0);
    let recruits = complete(&state, key, 10001).await;
    assert_eq!(
        recruits["HeroInfos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["HeroIndex"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![3, 4]
    );
    assert_eq!(recruits["HeroInfos"][0]["Level"], 3);
    assert_eq!(recruits["EquipItemResults"].as_array().unwrap().len(), 2);
    let gem = recruits["CurrencyResults"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["CurrencyType"] == "Gem")
        .unwrap();
    assert_eq!(gem["AddValue"], 37);
    assert_eq!(gem["Field1"], "NewSysGem");
    let again = login(&state).await;
    assert!(!again.is_new_user);
    assert!(!again.is_tutorial_skip);
    assert_eq!(again.heroes.len(), 4);
    assert_eq!(again.tutorials.len(), 3);
    assert_eq!(again.equip_items.len(), 2);
    assert_eq!(again.user_info.gem, first.user_info.gem + 37);
}

#[tokio::test]
async fn begin_never_clears_or_rewards_a_battle() {
    let (state, first) = setup().await;
    let _ = begin_tutorial(
        State(state.clone()),
        Form(request(&first.user_info.session_key, 10010)),
    )
    .await
    .unwrap();
    let clears: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM campaign_progress")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(clears, 0);
    let again = login(&state).await;
    assert!(again.tutorials.is_empty());
    assert_eq!(again.user_info.gold, first.user_info.gold);
    assert_eq!(again.heroes.len(), 1);
}

#[tokio::test]
async fn concurrent_completion_grants_once_and_replays_response() {
    let (state, first) = setup().await;
    let key = &first.user_info.session_key;
    let (left, right) = tokio::join!(complete(&state, key, 10001), complete(&state, key, 10001));
    assert_eq!(reward_receipt(left.clone()), reward_receipt(right));
    let current = login(&state).await;
    assert_eq!(current.user_info.gold, first.user_info.gold + 1200);
    assert_eq!(current.heroes.len(), 3);
    assert_eq!(current.equip_items.len(), 2);
    let replay = complete(&state, key, 10001).await;
    assert_eq!(reward_receipt(left), reward_receipt(replay));
}

#[tokio::test]
async fn failure_rolls_back_completion_and_partial_rewards() {
    let (mut state, first) = setup().await;
    let table = Arc::make_mut(&mut Arc::make_mut(&mut state.tables).tutorials);
    table.support.items.get_mut(&4).unwrap().star = 99; // Fail after inserting heroes, before granting team EXP.
    assert!(complete_tutorial(
        State(state.clone()),
        Form(request(&first.user_info.session_key, 10001))
    )
    .await
    .is_err());
    let current = login(&state).await;
    assert_eq!(current.heroes.len(), 1);
    assert!(current.tutorials.is_empty());
    assert_eq!(current.user_info.team_exp, first.user_info.team_exp);
    assert_eq!(current.user_info.team_level, first.user_info.team_level);
    state.tables = Arc::new(tables());
    assert_eq!(
        complete(&state, &first.user_info.session_key, 10001).await["HeroInfos"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn unknown_missing_and_unauthenticated_requests_do_not_write() {
    let (state, first) = setup().await;
    for req in [
        request("bad-key", 1000),
        request(&first.user_info.session_key, -1),
        TutorialRequest {
            tutorial_index: None,
            ..request(&first.user_info.session_key, 1)
        },
    ] {
        assert!(complete_tutorial(State(state.clone()), Form(req))
            .await
            .is_err());
    }
    let count: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM tutorial_progress")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let req: TutorialRequest = serde_urlencoded::from_str(&format!(
        "SessionId={}&TutorialIndex=1000",
        first.user_info.session_key
    ))
    .unwrap();
    assert!(begin_tutorial(State(state), Form(req)).await.is_ok());
}

#[tokio::test]
async fn every_shipped_tutorial_reward_is_supported() {
    let (state, first) = setup().await;
    crate::db::query("INSERT INTO campaign_progress(account_id,chapter_id,dungeon_id,clear_count,is_unlocked) VALUES($1,1,20,1,1)")
        .bind(first.user_info.account_id).execute(&state.db).await.unwrap();
    let mut indices: Vec<_> = state.tables.tutorials.definitions.keys().copied().collect();
    indices.sort();
    for index in indices {
        let response = complete_tutorial(
            State(state.clone()),
            Form(request(&first.user_info.session_key, index)),
        )
        .await;
        assert!(response.is_ok(), "tutorial {index}: {response:?}");
    }
    let current = login(&state).await;
    assert!(current
        .heroes
        .iter()
        .any(|h| h.hero_index == 15 && h.level == 20));
    assert!(current.heroes.iter().any(|h| h.hero_index == 111));
    assert!(current
        .heroes
        .iter()
        .any(|h| h.hero_index == 88 && h.level == 50));
    assert!(current.user_info.event_dungeon_point > 0);
    assert_eq!(current.user_info.raid_point, 400);
    assert!(current
        .equip_items
        .iter()
        .any(|e| e.item_index == 81104 && e.option_index_4 == 805));
    assert!(current
        .equip_items
        .iter()
        .any(|e| e.item_index == 51401 && e.option_step_1 == 10));
}

#[tokio::test]
async fn skip_persists_without_overwriting_owned_heroes() {
    let (state, first) = setup().await;
    crate::db::query("UPDATE heroes SET level = 25 WHERE account_id = $1")
        .bind(first.user_info.account_id)
        .execute(&state.db)
        .await
        .unwrap();
    let req = request(&first.user_info.session_key, 0);
    let _ = skip_tutorial(State(state.clone()), Form(req))
        .await
        .unwrap();
    let current = login(&state).await;
    assert!(current.is_tutorial_skip);
    assert!(current.tutorials.iter().any(|t| t.tutorial_index == 14000));
    assert_eq!(current.heroes.len(), 4);
    assert_eq!(
        current
            .heroes
            .iter()
            .find(|h| h.hero_index == 1)
            .unwrap()
            .level,
        25
    );
    assert_eq!(current.chapter_dungeons[0].max_star, 0);
    let _ = skip_tutorial(
        State(state.clone()),
        Form(request(&first.user_info.session_key, 0)),
    )
    .await
    .unwrap();
    let repeated = login(&state).await;
    assert_eq!(repeated.user_info.team_level, current.user_info.team_level);
    assert_eq!(repeated.user_info.team_exp, current.user_info.team_exp);
}

#[tokio::test]
async fn new_accounts_opt_into_the_tutorial() {
    // Legacy accounts were backfilled as skipped by the last SQLite build;
    // the copied data keeps that. New accounts start the tutorial.
    let (state, first) = setup().await;
    assert!(!login(&state).await.is_tutorial_skip);
    let gates: Vec<i64> = crate::db::query_scalar("SELECT account_id FROM tutorial_progress WHERE tutorial_index = 14000 AND is_completed = 1")
        .fetch_all(&state.db).await.unwrap();
    assert!(gates.is_empty());
    crate::db::query("INSERT INTO tutorial_progress (account_id, tutorial_index, is_completed, completed_time) VALUES ($1, 10001, 1, '2025-01-01 00:00:00')")
        .bind(first.user_info.account_id).execute(&state.db).await.unwrap();
    let response = complete(&state, &first.user_info.session_key, 10001).await;
    assert_eq!(response["Info"]["CompletedTime"], "2025-01-01 00:00:00");
    assert_eq!(login(&state).await.heroes.len(), 1);
}

#[tokio::test]
async fn dungeon_completion_uses_table_and_preserves_existing_clear() {
    let (state, first) = setup().await;
    let key = &first.user_info.session_key;
    let response = complete(&state, key, 10310).await;
    assert_eq!(response["DungeonInfos"][0]["DungeonIndex"], 8);
    crate::db::query("UPDATE campaign_progress SET clear_count = 7, completed_time = '2025-01-01 00:00:00' WHERE dungeon_id = 8").execute(&state.db).await.unwrap();
    let count: i64 =
        crate::db::query_scalar("SELECT COUNT(*) FROM campaign_progress WHERE dungeon_id = 5")
            .fetch_one(&state.db)
            .await
            .unwrap();
    assert_eq!(count, 0);
    complete(&state, key, 10310).await;
    let clear_count: i64 =
        crate::db::query_scalar("SELECT clear_count FROM campaign_progress WHERE dungeon_id = 8")
            .fetch_one(&state.db)
            .await
            .unwrap();
    assert_eq!(clear_count, 7);
}

#[tokio::test]
async fn old_receipts_return_current_inventory_and_hero_state() {
    let (state, first) = setup().await;
    let key = &first.user_info.session_key;
    let original = complete(&state, key, 10001).await;
    crate::db::query(
        "UPDATE user_info SET gold = 7, gem = 9, pay_gem = 11, team_level = 15, team_exp = 23",
    )
    .execute(&state.db)
    .await
    .unwrap();
    crate::db::query("UPDATE heroes SET level = 20, star = 3, skill_level_1 = 5 WHERE hero_index = 3")
        .execute(&state.db)
        .await
        .unwrap();
    crate::db::query("UPDATE equip_items SET level = 8, locked = 1")
        .execute(&state.db)
        .await
        .unwrap();
    let replay = complete(&state, key, 10001).await;
    assert_eq!(replay["Info"], original["Info"]);
    assert_eq!(replay["CurrencyResults"][0]["NewValue"], 7);
    assert_eq!(replay["CurrencyResults"][1]["Value1"], 9);
    assert_eq!(replay["CurrencyResults"][1]["Value2"], 11);
    assert_eq!(replay["HeroInfos"][0]["Level"], 20);
    assert_eq!(replay["HeroInfos"][0]["SkillLevel1"], 5);
    assert_eq!(replay["EquipItemResults"][0]["Level"], 8);
    assert_eq!(replay["EquipItemResults"][0]["Locked"], 1);
    assert_eq!(replay["TeamExpResultInfos"][0]["NewLevel"], 15);
    assert_eq!(replay["TeamExpResultInfos"][0]["NewValue"], 23);
    let books = complete(&state, key, 10030).await;
    assert_eq!(books["ItemResults"][0]["AddCount"], 20);
    crate::db::query("UPDATE items SET count = 2")
        .execute(&state.db)
        .await
        .unwrap();
    assert_eq!(
        complete(&state, key, 10030).await["ItemResults"][0]["NewCount"],
        2
    );
}

#[tokio::test]
async fn custom_equipment_survives_relogin_and_replay() {
    let (state, first) = setup().await;
    let original = complete(&state, &first.user_info.session_key, 9500).await;
    assert_eq!(original["EquipItemResults"][0]["OptionRenewCount4"], 1);
    assert_eq!(original["EquipItemResults"][0]["IsRenewedOption4"], 1);
    let current = login(&state).await;
    assert_eq!(current.equip_items[0].option_renew_count_4, 1);
    assert_eq!(current.equip_items[0].is_renewed_option_4, 1);
    assert_eq!(
        reward_receipt(original),
        reward_receipt(complete(&state, &first.user_info.session_key, 9500).await)
    );
}

#[tokio::test]
async fn gm_reset_restarts_tutorial_with_kasel() {
    use crate::api::system::cheat::{
        gm_reset_account, gm_unlock_all, GmResetAccountRequest, GmUnlockAllRequest,
    };
    let (state, first) = setup().await;
    let key = &first.user_info.session_key;
    complete(&state, key, 1000).await;
    complete(&state, key, 10001).await;
    let _ = gm_unlock_all(
        State(state.clone()),
        Form(GmUnlockAllRequest {
            account_id: None,
            session_id: Some(key.clone()),
        }),
    )
    .await
    .unwrap();
    assert!(login(&state).await.is_tutorial_skip);
    let _ = gm_reset_account(
        State(state.clone()),
        Form(GmResetAccountRequest {
            account_id: None,
            session_id: Some(key.clone()),
            keep_heroes: Some(false),
        }),
    )
    .await
    .unwrap();
    let current = login(&state).await;
    assert!(!current.is_tutorial_skip);
    assert!(current.tutorials.is_empty());
    assert!(current.chapter_dungeons.is_empty());
    assert!(current.equip_items.is_empty());
    assert_eq!(current.heroes.len(), 1);
    assert_eq!(current.heroes[0].hero_index, 1);
    assert_eq!(current.user_info.team_level, 1);
    assert_eq!(
        complete(&state, key, 1000).await["HeroInfos"][0]["HeroIndex"],
        2
    );
}

#[tokio::test]
async fn failed_new_account_creation_is_atomic() {
    let pool = crate::database::test_pool().await;
    let state = AppState::new(pool, GameTables::empty());
    assert!(user::test_login(
        State(state.clone()),
        Bytes::from_static(b"LoginId=missing-data")
    )
    .await
    .is_err());
    let count: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM accounts")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn hero_exp_uses_local_levels_and_star_cap() {
    let data = tables();
    let levels = &data.tutorials.support.hero_levels;
    assert_eq!(add_exp(levels, 1, 0, 15, 30), (2, 0));
    assert_eq!(add_exp(levels, 2, 5, 110, 30), (4, 0));
    assert_eq!(add_exp(levels, 29, 0, 1_000_000, 30), (30, 0));
}

#[tokio::test]
async fn side_tutorial_difficulty_matches_relogin() {
    let (state, first) = setup().await;
    for index in [70001, 200100, 200101] {
        let response = complete(&state, &first.user_info.session_key, index).await;
        let dungeon = &response["DungeonInfos"][0];
        let current = login(&state).await;
        let saved = current
            .chapter_dungeons
            .iter()
            .find(|node| {
                Some(node.chapter_index as i64) == dungeon["ChapterIndex"].as_i64()
                    && Some(node.dungeon_index as i64) == dungeon["DungeonIndex"].as_i64()
            })
            .unwrap();
        assert_eq!(json!(saved.max_star), dungeon["MaxStar"]);
        assert_eq!(
            json!(saved.first_rewarded_diff),
            dungeon["FirstRewardedDiff"]
        );
    }
}


#[tokio::test]
async fn skipped_cave_story_recovers_only_after_both_clears_on_login() {
    let (state, first) = setup().await;
    let a = first.user_info.account_id;
    crate::db::query("INSERT INTO tutorial_settings(account_id,is_skipped) VALUES($1,1) ON CONFLICT(account_id) DO UPDATE SET is_skipped=1")
        .bind(a).execute(&state.db).await.unwrap();
    crate::db::query("INSERT INTO campaign_progress(account_id,chapter_id,dungeon_id,clear_count) VALUES($1,117,3,1),($2,117,4,0)")
        .bind(a).bind(a).execute(&state.db).await.unwrap();
    assert!(!login(&state).await.tutorials.iter().any(|t|t.tutorial_index==70001));
    crate::db::query("UPDATE campaign_progress SET clear_count=1 WHERE account_id=$1 AND chapter_id=117 AND dungeon_id=4")
        .bind(a).execute(&state.db).await.unwrap();
    crate::db::query("UPDATE tutorial_settings SET is_skipped=0 WHERE account_id=$1").bind(a).execute(&state.db).await.unwrap();
    assert!(!login(&state).await.tutorials.iter().any(|t|t.tutorial_index==70001));
    crate::db::query("UPDATE tutorial_settings SET is_skipped=1 WHERE account_id=$1").bind(a).execute(&state.db).await.unwrap();
    let recovered=login(&state).await;
    let stamp=&recovered.tutorials.iter().find(|t|t.tutorial_index==70001).unwrap().completed_time;
    let again=login(&state).await;
    assert_eq!(&again.tutorials.iter().find(|t|t.tutorial_index==70001).unwrap().completed_time,stamp);
    assert!(!again.chapter_dungeons.iter().any(|d|d.chapter_index==7 && d.dungeon_index==7));
}

#[tokio::test]
async fn clause_requires_clear_and_recovers_on_lobby_entry_once() {
    let (state, first) = setup().await;
    let key = &first.user_info.session_key;
    let a = first.user_info.account_id;
    assert!(complete_tutorial(State(state.clone()), Form(request(key, 20001))).await.is_err());
    assert!(complete_tutorial(State(state.clone()), Form(request(key, 20002))).await.is_err());
    crate::db::query("INSERT INTO campaign_progress(account_id,chapter_id,dungeon_id,is_unlocked) VALUES($1,1,20,1)")
        .bind(a).execute(&state.db).await.unwrap();
    restore_clause_reward(&state,a).await.unwrap();
    assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM heroes WHERE account_id=$1 AND hero_index=15").bind(a).fetch_one(&state.db).await.unwrap(),0);
    crate::db::query("UPDATE campaign_progress SET clear_count=1 WHERE account_id=$1 AND chapter_id=1 AND dungeon_id=20")
        .bind(a).execute(&state.db).await.unwrap();
    let lobby = crate::api::account::lobby::enter_lobby(State(state.clone()), Form(crate::api::account::lobby::EnterLobbyRequest {session_id:None,session_key:Some(key.clone())})).await.unwrap().0;
    let clause = lobby.heroes.iter().find(|h|h.hero_index==15).unwrap();
    assert_eq!((clause.star,clause.level),(2,20));
    let exp: i64 = crate::db::query_scalar("SELECT team_exp FROM user_info WHERE account_id=$1").bind(a).fetch_one(&state.db).await.unwrap();
    crate::db::query("UPDATE heroes SET level=70,star=5 WHERE account_id=$1 AND hero_index=15").bind(a).execute(&state.db).await.unwrap();
    let receipt = complete(&state,key,20002).await;
    assert_eq!(receipt["HeroInfos"][0]["Level"],70);
    let again = login(&state).await;
    assert_eq!(again.heroes.iter().filter(|h|h.hero_index==15).count(),1);
    assert_eq!(again.heroes.iter().find(|h|h.hero_index==15).unwrap().level,70);
    assert_eq!(crate::db::query_scalar::<i64>("SELECT team_exp FROM user_info WHERE account_id=$1").bind(a).fetch_one(&state.db).await.unwrap(),exp);
}

#[tokio::test]
async fn clause_login_catches_up_past_chapter_one_without_resetting_owned_hero() {
    let (state, first) = setup().await;
    let a = first.user_info.account_id;
    for (c,d) in [(1,20),(2,1)] {
        crate::db::query("INSERT INTO campaign_progress(account_id,chapter_id,dungeon_id,clear_count,is_unlocked) VALUES($1,$2,$3,1,1)")
            .bind(a).bind(c).bind(d).execute(&state.db).await.unwrap();
    }
    let recovered = login(&state).await;
    assert!(recovered.heroes.iter().any(|h|h.hero_index==15 && h.level==20 && h.star==2));
    assert!(recovered.tutorials.iter().any(|t|t.tutorial_index==20001));
    assert!(recovered.tutorials.iter().any(|t|t.tutorial_index==20002));
    // An independently recruited Clause must retain upgrades and award no recruitment EXP.
    crate::db::query("DELETE FROM tutorial_progress WHERE account_id=$1 AND tutorial_index IN (20001,20002)").bind(a).execute(&state.db).await.unwrap();
    crate::db::query("UPDATE heroes SET level=80,star=5 WHERE account_id=$1 AND hero_index=15").bind(a).execute(&state.db).await.unwrap();
    let before:i64=crate::db::query_scalar("SELECT team_exp FROM user_info WHERE account_id=$1").bind(a).fetch_one(&state.db).await.unwrap();
    let recovered = login(&state).await;
    assert!(recovered.heroes.iter().any(|h|h.hero_index==15 && h.level==80 && h.star==5));
    assert_eq!(crate::db::query_scalar::<i64>("SELECT team_exp FROM user_info WHERE account_id=$1").bind(a).fetch_one(&state.db).await.unwrap(),before);
}

async fn skip_opening(state: &AppState, key: &str) -> Result<Json<Value>> {
    skip_opening_tutorial(State(state.clone()), Form(request(key, 0))).await
}

#[tokio::test]
async fn new_player_skips_opening_to_chapter_one_four_with_its_rewards() {
    let (state, first) = setup().await;
    assert!(first.sprk_opening_skip_offer);
    let key = &first.user_info.session_key;
    let out = skip_opening(&state, key).await.unwrap().0;
    let receipts = out["Responses"].as_array().unwrap();
    assert_eq!(
        receipts.iter().map(|r| r["Info"]["TutorialIndex"].as_i64().unwrap()).collect::<Vec<_>>(),
        OPENING_TUTORIALS.iter().map(|&i| i as i64).collect::<Vec<_>>()
    );
    let after = login(&state).await;
    assert!(!after.sprk_opening_skip_offer);
    assert!(!after.is_tutorial_skip, "later tutorials stay enabled");
    let mut heroes: Vec<_> = after.heroes.iter().map(|h| h.hero_index).collect();
    heroes.sort();
    assert_eq!(heroes, vec![1, 2, 3, 4]);
    for index in OPENING_TUTORIALS {
        assert!(after.tutorials.iter().any(|t| t.tutorial_index == index), "{index}");
    }
    let cleared: Vec<i32> = after.chapter_dungeons.iter()
        .filter(|d| d.chapter_index == 1 && d.daily_completed_count > 0)
        .map(|d| d.dungeon_index).collect();
    assert_eq!(cleared, vec![1, 2, 3]);
    assert!(after.chapter_dungeons.iter().any(|d| d.chapter_index == 1 && d.dungeon_index == 4));
    assert!(after.user_info.gem > first.user_info.gem);

    // A retried request replays the receipts without granting anything again.
    let again = skip_opening(&state, key).await.unwrap().0;
    assert_eq!(again["Responses"].as_array().unwrap().len(), OPENING_TUTORIALS.len());
    let replay = login(&state).await;
    assert_eq!(replay.user_info.gem, after.user_info.gem);
    assert_eq!(replay.user_info.gold, after.user_info.gold);
    assert_eq!(replay.user_info.team_exp, after.user_info.team_exp);
    assert_eq!(replay.equip_items.len(), after.equip_items.len());
}

#[tokio::test]
async fn opening_skip_resumes_a_partly_played_opening() {
    let (state, first) = setup().await;
    let key = &first.user_info.session_key;
    complete(&state, key, 1000).await;
    complete(&state, key, 10000).await;
    let mid = login(&state).await;
    assert!(mid.sprk_opening_skip_offer);
    let _ = skip_opening(&state, key).await.unwrap();
    let after = login(&state).await;
    assert_eq!(after.heroes.len(), 4);
    let frey: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM heroes WHERE account_id=$1 AND hero_index=2")
        .bind(first.user_info.account_id).fetch_one(&state.db).await.unwrap();
    assert_eq!(frey, 1);
}

#[tokio::test]
async fn opening_skip_is_refused_after_progress_or_global_skip() {
    let (state, first) = setup().await;
    let key = first.user_info.session_key.clone();
    crate::db::query("INSERT INTO campaign_progress (account_id, chapter_id, dungeon_id, clear_count, best_star, is_unlocked, completed_time) VALUES ($1, 1, 5, 1, 3, 1, '2025-01-01 00:00:00')")
        .bind(first.user_info.account_id).execute(&state.db).await.unwrap();
    assert!(!login(&state).await.sprk_opening_skip_offer);
    assert!(skip_opening(&state, &key).await.is_err());
    let completed: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM tutorial_progress WHERE account_id=$1")
        .bind(first.user_info.account_id).fetch_one(&state.db).await.unwrap();
    assert_eq!(completed, 0);

    crate::db::query("DELETE FROM campaign_progress WHERE account_id=$1")
        .bind(first.user_info.account_id).execute(&state.db).await.unwrap();
    let _ = skip_tutorial(State(state.clone()), Form(request(&key, 0))).await.unwrap();
    let skipped = login(&state).await;
    assert!(!skipped.sprk_opening_skip_offer);
    assert!(skip_opening(&state, &skipped.user_info.session_key).await.is_err());
}
