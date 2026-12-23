use super::*;
use crate::api::account::user;
use std::sync::Arc;
async fn setup() -> (AppState, Value) {
    let db = crate::database::test_pool().await;
    let mut s = AppState::new(db, crate::tables::test_tables());
    s.battle_service_key = Arc::new(Some("test-battle-service-secret-32-characters".into()));
    let u = json!(
        user::test_login(State(s.clone()), Bytes::from("LoginId=services-test"))
            .await
            .unwrap()
            .0
    );
    (s, u)
}
fn form(u: &Value, args: &str) -> Bytes {
    Bytes::from(format!(
        "SessionKey={}&{args}",
        u["UserInfo"]["SessionKey"].as_str().unwrap()
    ))
}
fn aid(u: &Value) -> i64 {
    n(&u["UserInfo"], "AccountId")
}
async fn call(s: &AppState, u: &Value, path: &str, args: &str) -> Value {
    execute_request(s, path, &HeaderMap::new(), form(u, args))
        .await
        .unwrap()
}
fn ok(v: &Value) {
    assert_eq!(v["Result"], "Success", "{v}");
}
#[tokio::test]
async fn godking_recharge_accepts_free_paid_and_large_ruby_balances() {
    let (s,u)=setup().await;let a=aid(&u);
    for (free,paid) in [(1000_i64,0_i64),(0,1000),(3_000_000_000,0),(500,500)] {
        crate::db::query("UPDATE user_info SET gem=$1,pay_gem=$2 WHERE account_id=$3").bind(free).bind(paid).bind(a).execute(&s.db).await.unwrap();
        crate::db::query("DELETE FROM extension_state WHERE account_id=$1 AND kind='stamina_recharges'").bind(a).execute(&s.db).await.unwrap();
        crate::api::battle::put(&mut s.db.acquire().await.unwrap(),a,"key",21,&json!({"Count":0,"Day":crate::clock::now().format("%Y-%m-%d").to_string()})).await.unwrap();
        let out=call(&s,&u,"user/recharge_stamina","StaminaType=GodkingTrialKey").await;
        ok(&out);
        assert_eq!(out["CurrencyResult"]["AddValue"],-1000);
        assert_eq!(out["StaminaResult"]["NewValue"],1);
    }
}

#[tokio::test]
async fn arena_history_is_available_to_both_players_in_each_native_category() {
    let (s,u)=setup().await;let a=aid(&u);
    let other=json!(user::test_login(State(s.clone()),Bytes::from("LoginId=history-opponent")).await.unwrap().0);let b=aid(&other);
    let accounts=vec![json!({"UserInfo":{"AccountId":a,"Nick":"left","TeamLevel":100,"AvatarHeroIndex":15},"HeroInfos":{"1":{"HeroIndex":1,"Star":5}},"BattleInfo":{"MatchScore":1000,"TierIndex":11,"Rank":0}}),json!({"UserInfo":{"AccountId":b,"Nick":"right","TeamLevel":100,"AvatarHeroIndex":25},"HeroInfos":{"2":{"HeroIndex":2,"Star":5}},"BattleInfo":{"MatchScore":1000,"TierIndex":11,"Rank":0}})];
    for (kind,category) in [(0,"Arena"),(1,"BanPick")] {
        let mut db=s.db.acquire().await.unwrap();
        for _ in 0..2 {records::arena_history(&mut db,&s,a,kind,&accounts,&[a,b],true,1000,"native-logs").await.unwrap();}
        drop(db);
        for user in [&u,&other] {
            let out=call(&s,user,"replay/get_replay_list",&format!("Type={category}&Count=10")).await;
            ok(&out);assert_eq!(out["Replays"].as_array().unwrap().len(),1);
            let info:Value=serde_json::from_str(out["Replays"][0]["Info"].as_str().unwrap()).unwrap();
            assert_eq!(info["DungeonIndex"],if kind==1{2}else{1});
            assert_eq!(info["WinMatchScore"],20);assert_eq!(info["LoseMatchScore"],10);
        }
    }
}
async fn battle(s: &AppState, u: &Value, path: &str, args: &str) -> Value {
    crate::api::battle::execute_request(s, path, form(u, args))
        .await
        .unwrap()
}
fn headers(run: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(
        "x-battle-service-key",
        "test-battle-service-secret-32-characters".parse().unwrap(),
    );
    h.insert("x-battle-run-id", run.parse().unwrap());
    h
}
const ENTRY: &str = "ChapterIndex=1&DungeonIndex=1&DungeonDifficulty=1&HeroIndices=[1]";

#[tokio::test]
async fn every_automatic_entry_currency_publishes_a_future_timer_when_depleted() {
    let (s,u)=setup().await;
    let a=aid(&u);
    let now=crate::clock::now();
    let mut db=s.db.acquire().await.unwrap();
    crate::db::query("UPDATE user_info SET stamina=0,stamina_recharge_time=$1,sword=0,sword2=0,guild_raid_ticket=0,world_boss_ticket=0 WHERE account_id=$2")
        .bind(now.timestamp()).bind(a).execute(&mut *db).await.unwrap();
    for def in s.tables.services.rows("Stamina").iter().filter(|d|n(d,"UpdateType")>0) {
        let k=n(def,"StaminaType");
        // Seed a depletion in each currency's configured reset period.
        let policy = &s.tables.battle.rules["EntryRechargeOverrides"][def["AttributeName"].as_str().unwrap()];
        let calendar = now + chrono::Duration::seconds(n(policy,"UtcOffsetSeconds"));
        let period = crate::api::account::recharge::period(calendar.date_naive(), n(policy,"PeriodDays").max(1));
        crate::api::battle::put(&mut db,a,"key",k,&json!({"Count":0,"Day":period.to_string(),"RechargeTime":now.timestamp()})).await.unwrap();
    }
    for (kind, value) in [("tickets", json!({"Value":0,"RechargeTime":now.timestamp()})),
        ("guild_ticket", json!({"Day":now.date_naive().to_string(),"Count":0}))] {
        crate::db::query("INSERT INTO community_state(owner,kind,idx,data) VALUES($1,$2,0,$3) ON CONFLICT(owner,kind,idx) DO UPDATE SET data=excluded.data")
            .bind(a).bind(kind).bind(value.to_string()).execute(&mut *db).await.unwrap();
    }
    drop(db);
    for def in s.tables.services.rows("Stamina").iter().filter(|d|n(d,"UpdateType")>0) {
        let k=n(def,"StaminaType");
        let result=call(&s,&u,"user/get_stamina",&format!("StaminaType={k}")).await;
        ok(&result);
        if matches!(k, 11 | 18) {
            // World Boss attempts are unlimited, with a positive native entry balance.
            assert_eq!(result["StaminaResult"]["NewValue"],1,"type {k}: {result}");
            assert_eq!(result["StaminaResult"]["Type"],def["AttributeName"]);
            assert_eq!(result["StaminaResult"]["NextRechargeRemainTime"],0);
            assert_eq!(result["StaminaResult"]["FullRechargeRemainTime"],0);
            continue;
        }
        assert_eq!(result["StaminaResult"]["NewValue"],0,"type {k}: {result}");
        assert!(n(&result["StaminaResult"],"NextRechargeRemainTime")>0,"type {k}: {result}");
        assert_eq!(result["StaminaResult"]["Type"],if k == 1 { json!("Chicken") } else { def["AttributeName"].clone() });
    }
}

#[tokio::test]
async fn arcdim_ruby_recharge_limits_reset_weekly_and_preserve_the_countdown() {
    let (s,u)=setup().await;
    let a=aid(&u);
    let today=crate::clock::now().date_naive();
    let monday=crate::api::account::recharge::period(today,7);
    let mut db=s.db.acquire().await.unwrap();
    crate::api::battle::put(&mut db,a,"key",29,&json!({"Day":today.to_string(),"Count":0})).await.unwrap();
    crate::api::extensions::put(&mut db,a,"stamina_recharges",29,&json!({"Day":monday.to_string(),"Count":2})).await.unwrap();
    crate::db::query("UPDATE user_info SET gem=10000 WHERE account_id=$1").bind(a).execute(&mut *db).await.unwrap();
    drop(db);
    assert_ne!(call(&s,&u,"user/recharge_stamina","StaminaType=TechnoEnchantKey").await["Result"],"Success");
    let mut db=s.db.acquire().await.unwrap();
    crate::api::extensions::put(&mut db,a,"stamina_recharges",29,
        &json!({"Day":(monday-chrono::Duration::days(7)).to_string(),"Count":2})).await.unwrap();
    drop(db);
    for (balance,cost,counter) in [(5,-1000,1),(10,-1500,2)] {
        let result=call(&s,&u,"user/recharge_stamina","StaminaType=TechnoEnchantKey").await;
        ok(&result);
        assert_eq!(result["CurrencyResult"]["AddValue"],cost);
        assert_eq!(result["StaminaResult"]["NewValue"],balance);
        assert_eq!(result["StaminaResult"]["RechargeCount"],counter);
        assert!(n(&result["StaminaResult"],"NextRechargeRemainTime")>0);
    }
    assert_ne!(call(&s,&u,"user/recharge_stamina","StaminaType=TechnoEnchantKey").await["Result"],"Success");
    let result=call(&s,&u,"user/get_stamina","StaminaType=TechnoEnchantKey").await;
    assert_eq!(result["StaminaResult"]["NewValue"],10);
    assert_eq!(result["StaminaResult"]["RechargeCount"],2);
    assert_eq!(crate::db::query_scalar::<i64>("SELECT gem FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap(),7500);
}
#[tokio::test]
async fn stamina_prices_regeneration_limits_and_rollback() {
    let (s, u) = setup().await;
    crate::db::query(
        "UPDATE user_info SET stamina=0,stamina_recharge_time=CAST(strftime('%s','now') AS INTEGER)-65,gem=5000",
    )
    .execute(&s.db)
    .await
    .unwrap();
    let v = call(&s, &u, "user/get_stamina", "StaminaType=Chicken").await;
    ok(&v);
    assert_eq!(v["StaminaResult"]["NewValue"], 2);
    assert!(n(&v["StaminaResult"], "NextRechargeRemainTime") <= 25);
    let v = call(
        &s,
        &u,
        "user/buy_stamina",
        "StaminaType=1&Amount=2000000000",
    )
    .await;
    ok(&v);
    assert_eq!(v["StaminaResult"]["AddValue"], 150);
    assert_eq!(v["CurrencyResult"]["NewValue"], 4950);
    let v = call(
        &s,
        &u,
        "user/recharge_stamina",
        "StaminaType=UndergroundPrisonKey",
    )
    .await;
    ok(&v);
    assert_eq!(v["StaminaResult"]["NewValue"], 6);
    assert_eq!(v["CurrencyResult"]["AddValue"], -100);
    let v = call(&s, &u, "user/recharge_stamina", "StaminaType=5").await;
    ok(&v);
    assert_eq!(v["CurrencyResult"]["AddValue"], -200);
    assert_eq!(v["StaminaResult"]["RechargeCount"], 2);
    let v = call(
        &s,
        &u,
        "user/get_stamina_infos",
        "StaminaTypes=Chicken&StaminaTypes=UndergroundPrisonKey",
    )
    .await;
    ok(&v);
    assert_eq!(v["StaminaResults"][1]["NewValue"], 9);
    crate::db::query("UPDATE user_info SET gem=0")
        .execute(&s.db)
        .await
        .unwrap();
    assert_ne!(
        call(&s, &u, "user/recharge_stamina", "StaminaType=5").await["Result"],
        "Success"
    );
    let v = call(&s, &u, "user/get_stamina", "StaminaType=5").await;
    assert_eq!(v["StaminaResult"]["RechargeCount"], 2);
    assert_eq!(v["StaminaResult"]["NewValue"], 9);
    assert!(execute_request(
        &s,
        "user/get_stamina",
        &HeaderMap::new(),
        Bytes::from("StaminaType=1")
    )
    .await
    .is_err());
    assert!(
        crate::api::account::stamina::use_stamina(State(s.clone()), form(&u, "Amount=-5"))
            .await
            .is_err()
    );
    assert!(crate::api::account::stamina::restore_stamina(
        State(s.clone()),
        form(&u, "Amount=500")
    )
    .await
    .is_err());
}
#[tokio::test]
async fn replay_roundtrip_privacy_deduplication_and_retention() {
    let (mut s, u) = setup().await;
    Arc::make_mut(&mut Arc::make_mut(&mut s.tables).services).rules["ReplayLimitPerAccount"] =
        json!(2);
    let b = json!(
        user::test_login(State(s.clone()), Bytes::from("LoginId=other"))
            .await
            .unwrap()
            .0
    );
    let args = "Type=Arena&Info=%7B%22Test%22%3A1%7D&BattleLogs=opaque-lz4";
    let first = call(&s, &u, "replay/save_replay", args).await;
    ok(&first);
    assert_eq!(first, call(&s, &u, "replay/save_replay", args).await);
    let id = first["ReplayUid"].as_i64().unwrap();
    let v = call(&s, &u, "replay/get_replay", &format!("ReplayUid={id}")).await;
    ok(&v);
    assert_eq!(v["Replay"]["Data"], "opaque-lz4");
    assert_ne!(
        call(&s, &b, "replay/get_replay", &format!("ReplayUid={id}")).await["Result"],
        "Success"
    );
    assert_ne!(
        call(
            &s,
            &u,
            "replay/save_replay",
            &format!("{args}&AccountIds=[{},{}]", aid(&u), aid(&b))
        )
        .await["Result"],
        "Success"
    );
    for i in 2..4 {
        ok(&call(
            &s,
            &u,
            "replay/save_replay",
            &format!("Type=0&Info={{}}&BattleLogs=log{i}"),
        )
        .await);
    }
    let v = call(&s, &u, "replay/get_replay_list", "Type=0&Count=10").await;
    assert_eq!(v["Replays"].as_array().unwrap().len(), 2);
    assert_ne!(
        call(&s, &u, "replay/get_replay", &format!("ReplayUid={id}")).await["Result"],
        "Success"
    );
}
#[tokio::test]
async fn authoritative_campaign_requires_credentials_run_binding_and_applies_once() {
    let (s, u) = setup().await;
    let a = aid(&u);
    let begin = battle(&s, &u, "campaign/begin_campaign", ENTRY).await;
    ok(&begin);
    let id = begin["RunId"].as_str().unwrap();
    let request = Bytes::from(format!(
        "AccountId={a}&ChapterIndex=1&DungeonIndex=1&DungeonDifficulty=1"
    ));
    assert!(execute_request(
        &s,
        "internal/b2g_battle_start",
        &HeaderMap::new(),
        request.clone()
    )
    .await
    .is_err());
    assert_ne!(
        execute_request(
            &s,
            "internal/b2g_battle_start",
            &headers("old-run"),
            request.clone()
        )
        .await
        .unwrap()["Result"],
        "Success"
    );
    ok(
        &execute_request(&s, "internal/b2g_battle_start", &headers(id), request)
            .await
            .unwrap(),
    );
    let finish =
        "ChapterIndex=1&DungeonIndex=1&DungeonDifficulty=1&Completed=true&AliveHeroIndices=[1]";
    assert_ne!(
        battle(&s, &u, "campaign/end_campaign", finish).await["Result"],
        "Success"
    );
    let req = Bytes::from(format!(
        "AccountId={a}&Win=true&PlayTime=30&AliveHeroIndices=[1]&TotalDamage=100"
    ));
    let out = execute_request(
        &s,
        "internal/b2g_set_campaign_result",
        &headers(id),
        req.clone(),
    )
    .await
    .unwrap();
    ok(&out);
    let gold: i64 = crate::db::query_scalar("SELECT gold FROM user_info WHERE account_id=$1")
        .bind(a)
        .fetch_one(&s.db)
        .await
        .unwrap();
    ok(
        &execute_request(&s, "internal/b2g_set_campaign_result", &headers(id), req)
            .await
            .unwrap(),
    );
    assert_eq!(
        gold,
        crate::db::query_scalar::<i64>("SELECT gold FROM user_info WHERE account_id=$1")
            .bind(a)
            .fetch_one(&s.db)
            .await
            .unwrap()
    );
    let changed = Bytes::from(format!(
        "AccountId={a}&Win=true&PlayTime=30&AliveHeroIndices=[1]&TotalDamage=200"
    ));
    assert_ne!(
        execute_request(
            &s,
            "internal/b2g_set_campaign_result",
            &headers(id),
            changed
        )
        .await
        .unwrap()["Result"],
        "Success"
    );
    ok(&battle(&s, &u, "campaign/end_campaign", finish).await);
    let recovery = call(&s, &u, "battle/recover", "").await;
    assert_eq!(recovery["Battle"]["Completed"], true);
    assert!(recovery["Battle"]["Result"].is_object());
    let decks = call(
        &s,
        &u,
        "recommend_deck/get_recommend_deck_list",
        "ChapterIndex=1&DungeonIndex=1&Difficulty=1",
    )
    .await;
    ok(&decks);
    assert_eq!(decks["RecommendDecks"].as_array().unwrap().len(), 2);
    assert_eq!(decks["RecommendDecks"][0]["PlayTime"], 30);
    assert_ne!(
        execute_request(
            &s,
            "internal/b2m_get_simulation",
            &headers(id),
            Bytes::new()
        )
        .await
        .unwrap()["Result"],
        "Success"
    );
}
#[tokio::test]
async fn world_boss_honor_ranking_accepts_max_scores_on_multiple_days() {
    let (s,u)=setup().await;
    let a=aid(&u);
    for day in ["2026-10-27","2026-10-28"] {
        crate::db::query("INSERT INTO battle_scores(family,boss,season,account,day,score) VALUES('world_boss',3,43,$1,$2,$3)")
            .bind(a).bind(day).bind(i64::MAX).execute(&s.db).await.unwrap();
    }
    let v=call(&s,&u,"records_of_honor/get_records_of_honor_ranking_list","ContentType=1&Season=43").await;
    ok(&v);
    assert_eq!(v["ServerInfo"][0]["Score"],i64::MAX);
    assert_eq!(v["MyInfo"][0]["Rank"],0);
}

#[tokio::test]
async fn honor_ranking_uses_scores_and_deterministic_ties() {
    let (s, u) = setup().await;
    let a = aid(&u);
    crate::db::query(
        "INSERT INTO arena_scores(account,kind,season,score,wins,losses) VALUES($1,0,7,1234,4,2)",
    )
    .bind(a)
    .execute(&s.db)
    .await
    .unwrap();
    let v = call(
        &s,
        &u,
        "records_of_honor/get_records_of_honor_ranking_list",
        "ContentType=Match&Season=7",
    )
    .await;
    ok(&v);
    assert_eq!(v["ServerInfo"][0]["Score"], 1234);
    assert_eq!(v["MyInfo"][0]["Rank"], 0);
    assert_eq!(v["ServerInfo"][0]["Win"], 4);
    let v = call(
        &s,
        &u,
        "records_of_honor/get_contents_notice_popup_ranker_list",
        "ContentsType=Match&SeasonIndex=7",
    )
    .await;
    ok(&v);
    assert_eq!(v["ServerRankInfos"][0]["Score"], 1234);
    let v = call(
        &s,
        &u,
        "records_of_honor/get_records_of_honor_ranking_list",
        "ContentType=Match&Season=6",
    )
    .await;
    ok(&v);
    assert!(v["ServerInfo"].as_array().unwrap().is_empty());
}

async fn arena_score(s: &AppState, a: i64, kind: i64, season: i64, score: i64, wins: i64, losses: i64) {
    crate::db::query("INSERT INTO arena_scores(account,kind,season,score,wins,losses) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(account,kind,season) DO UPDATE SET score=excluded.score,wins=excluded.wins,losses=excluded.losses")
        .bind(a).bind(kind).bind(season).bind(score).bind(wins).bind(losses).execute(&s.db).await.unwrap();
}
#[tokio::test]
async fn honor_board_orders_ties_like_the_arena_and_shows_the_team_that_fought() {
    let (s, u) = setup().await;
    let other = json!(user::test_login(State(s.clone()), Bytes::from("LoginId=honor-tie")).await.unwrap().0);
    let (first, second) = (aid(&u), aid(&other));
    assert!(first < second);
    // The same score: more wins go first, though the account is newer.
    for kind in [0, 1] {
        arena_score(&s, first, kind, 7, 1390, 19, 0).await;
        arena_score(&s, second, kind, 7, 1390, 20, 2).await;
    }
    let heroes: serde_json::Map<String, Value> = (1..=16).map(|h| (h.to_string(), json!({"HeroIndex":h,"Star":5,"Level":100}))).collect();
    let data = json!({"Season":7,"DuelType":0,"Heroes":[4,9,2,16],"Register":{}});
    let run: i64 = crate::db::query_scalar("INSERT INTO arena_runs(account,kind,status,started,data) VALUES($1,1,'complete',1,$2) RETURNING id")
        .bind(second).bind(data.to_string()).fetch_one(&s.db).await.unwrap();
    crate::db::query("INSERT INTO arena_snapshots(run,data) VALUES($1,$2)").bind(run).bind(json!({"HeroInfos":heroes}).to_string()).execute(&s.db).await.unwrap();
    for kind in [3, 4] {
        let v = call(&s, &u, "records_of_honor/get_records_of_honor_ranking_list", &format!("ContentType={kind}&Season=7")).await;
        ok(&v);
        assert_eq!((v["ServerInfo"][0]["Id"].as_i64(), v["ServerInfo"][1]["Id"].as_i64()), (Some(second), Some(first)));
        assert_eq!(v["MyInfo"][0]["Rank"], 1);
        if kind == 4 {
            let team: Vec<i64> = v["ServerInfo"][0]["Deck"].as_array().unwrap().iter().map(|h| n(h, "Index")).collect();
            assert_eq!(team, [4, 9, 2, 16]);
            assert_eq!(v["ServerInfo"][0]["Deck"][0]["Level"], 100);
        }
    }
}

#[tokio::test]
async fn honor_statues_are_this_seasons_best_players() {
    let (s, u) = setup().await;
    let other = json!(user::test_login(State(s.clone()), Bytes::from("LoginId=honor-statue")).await.unwrap().0);
    let (me, bot) = (aid(&u), aid(&other));
    let arena = crate::api::community::arena::season(&s).0;
    let top = || async { records::top(State(s.clone()), form(&u, "")).await.unwrap().0["RecordsOfHonorTopInfos"].clone() };
    // Everybody starts a season at the same score: nobody is its best before a match.
    arena_score(&s, me, 1, arena, 1000, 0, 0).await;
    arena_score(&s, bot, 1, arena, 1000, 0, 0).await;
    arena_score(&s, bot, 1, arena - 1, 5000, 9, 0).await;
    assert_eq!(top().await, json!([]));
    crate::db::query("UPDATE user_info SET avatar_hero_index=855 WHERE account_id=$1").bind(bot).execute(&s.db).await.unwrap();
    // One lost match counts, below the untouched 1000 of the others.
    arena_score(&s, bot, 1, arena, 990, 0, 1).await;
    let v = top().await;
    assert_eq!((v.as_array().unwrap().len(), &v[0]["ContentType"], &v[0]["AvatarHeroIndex"], &v[0]["Score"]), (1, &json!("BanPick"), &json!(855), &json!(990)));
    // The player, by more wins.
    arena_score(&s, bot, 1, arena, 1390, 20, 1).await;
    arena_score(&s, me, 1, arena, 1390, 21, 3).await;
    assert_eq!(top().await[0]["Name"], u["UserInfo"]["Nick"]);
    crate::db::query("INSERT INTO battle_scores(family,boss,season,account,day,score) VALUES('world_boss',3,$1,$2,'2026-11-13',777)")
        .bind(crate::api::battle::world_boss_season_index(&s)).bind(bot).execute(&s.db).await.unwrap();
    let g: i64 = crate::db::query_scalar("INSERT INTO guilds(name,master_account_id) VALUES('Statue guild',$1) RETURNING guild_id").bind(bot).fetch_one(&s.db).await.unwrap();
    // Two sessions of the season now add up; one of another season does not.
    let first = 10041 + 8 * (crate::api::community::conquest::season_index(&s) - 1);
    for (session, score) in [(first, 5), (first + 7, 6), (first + 8, 100)] {
        crate::db::query("INSERT INTO guild_battle_scores(guild_id,account,kind,season,stage,score) VALUES($1,$2,'suppress',$3,1,$4)")
            .bind(g).bind(bot).bind(session).bind(score).execute(&s.db).await.unwrap();
    }
    let v = top().await;
    assert_eq!(v.as_array().unwrap().iter().map(|t| t["ContentType"].as_str().unwrap()).collect::<Vec<_>>(), ["BanPick", "WorldBoss", "GuildSuppress"]);
    assert_eq!((&v[1]["Score"], &v[2]["Score"], &v[2]["Name"], &v[2]["AvatarHeroIndex"]), (&json!(777), &json!(11), &json!("Statue guild"), &json!(855)));
    // The login carries the same statues.
    let again = json!(user::test_login(State(s.clone()), Bytes::from("LoginId=services-test")).await.unwrap().0);
    assert_eq!(again["RecordsOfHonorTopInfos"], v);
    // The board shows the season (not its session) and the guild's logo.
    crate::db::query("INSERT INTO community_state(owner,kind,idx,data) VALUES($1,'guild',0,'{\"Logo\":6}') ON CONFLICT(owner,kind,idx) DO UPDATE SET data=excluded.data").bind(g).execute(&s.db).await.unwrap();
    let season = crate::api::community::conquest::season_index(&s);
    let v = call(&s, &again, "records_of_honor/get_records_of_honor_ranking_list", &format!("ContentType=2&Season={season}")).await;
    // The client knows the board by its name only.
    assert_eq!((&v["SeasonInfo"][0]["ContentType"], &v["ServerInfo"][0]["ContentType"]), (&json!("GuildSuppress"), &json!("GuildSuppress")));
    ok(&v);
    assert_eq!(v["SeasonInfo"][0]["Season"], json!([season + 1, season]));
    assert_eq!((&v["ServerInfo"][0]["Season"], &v["ServerInfo"][0]["PictureIndex"], &v["ServerInfo"][0]["Score"]), (&json!(season), &json!(6), &json!(11)));
}

#[tokio::test]
async fn honor_ranking_wire_indices_start_at_zero_in_every_category() {
    let (s, u) = setup().await;
    let other = json!(user::test_login(State(s.clone()), Bytes::from("LoginId=honor-second")).await.unwrap().0);
    let third = json!(user::test_login(State(s.clone()), Bytes::from("LoginId=honor-third")).await.unwrap().0);
    let accounts = [aid(&u), aid(&other), aid(&third)];
    let mut guilds = vec![];
    for (i, account) in accounts.into_iter().enumerate() {
        let score = if i < 2 { 2000_i64 } else { 1000 };
        for arena_kind in [0_i64, 1] {
            crate::db::query("INSERT INTO arena_scores(account,kind,season,score,wins,losses) VALUES($1,$2,7,$3,4,2)")
                .bind(account).bind(arena_kind).bind(score).execute(&s.db).await.unwrap();
        }
        crate::db::query("INSERT INTO battle_scores(family,boss,season,account,day,score) VALUES('world_boss',3,7,$1,'2026-11-13',$2)")
            .bind(account).bind(score).execute(&s.db).await.unwrap();
        let guild = crate::db::query_scalar::<i64>("INSERT INTO guilds(name,master_account_id) VALUES($1,$2) RETURNING guild_id")
            .bind(format!("Honor ranking {i}")).bind(account).fetch_one(&s.db).await.unwrap();
        guilds.push(guild);
        crate::db::query("INSERT INTO guild_members(guild_id,account_id) VALUES($1,$2)")
            .bind(guild).bind(account).execute(&s.db).await.unwrap();
        crate::db::query("INSERT INTO guild_battle_scores(guild_id,account,kind,season,stage,score) VALUES($1,$2,'suppress',10089,1,$3)")
            .bind(guild).bind(account).bind(score).execute(&s.db).await.unwrap();
    }
    for kind in 1..=4 {
        let response = call(&s, &u, "records_of_honor/get_records_of_honor_ranking_list", &format!("ContentType={kind}&Season=7")).await;
        ok(&response);
        for list in ["ServerInfo", "WorldInfo"] {
            assert_eq!(response[list].as_array().unwrap().len(), 3);
            for rank in 0..3 {
                assert_eq!(response[list][rank]["Rank"], rank as i64, "{kind} {list}: {response}");
                assert_eq!(response[list][rank]["Id"], if kind == 2 { guilds[rank] } else { accounts[rank] });
            }
        }
        for mine in response["MyInfo"].as_array().unwrap() { assert_eq!(mine["Rank"], 0); }
        let second = call(&s, &other, "records_of_honor/get_records_of_honor_ranking_list", &format!("ContentType={kind}&Season=7")).await;
        for mine in second["MyInfo"].as_array().unwrap() { assert_eq!(mine["Rank"], 1); }
        let popup = call(&s, &u, "records_of_honor/get_contents_notice_popup_ranker_list", &format!("ContentsType={}&SeasonIndex={}", kind - 1, if kind == 2 { 10089 } else { 7 })).await;
        ok(&popup);
        for rank in 0..3 { assert_eq!(popup["RankerInfos"][rank]["Rank"], rank as i64); }
        assert_eq!(popup["ServerRankInfos"][0]["Rank"], 0);
    }

    // Keep the 100-entry cap while retaining a player's true rank outside it.
    crate::db::query("WITH RECURSIVE seq(g) AS (SELECT 1 UNION ALL SELECT g+1 FROM seq WHERE g<104) INSERT INTO accounts(login_id,nick) SELECT 'honor-limit-'||g,'Ranker '||g FROM seq")
        .execute(&s.db).await.unwrap();
    crate::db::query("INSERT INTO user_info(account_id) SELECT account_id FROM accounts WHERE login_id LIKE 'honor-limit-%'")
        .execute(&s.db).await.unwrap();
    crate::db::query("INSERT INTO arena_scores(account,kind,season,score,wins,losses) SELECT account_id,0,7,10000-account_id,0,0 FROM accounts WHERE login_id LIKE 'honor-limit-%'")
        .execute(&s.db).await.unwrap();
    let capped = call(&s, &u, "records_of_honor/get_records_of_honor_ranking_list", "ContentType=3&Season=7").await;
    ok(&capped);
    assert_eq!(capped["ServerInfo"].as_array().unwrap().len(), 100);
    assert_eq!(capped["ServerInfo"][0]["Rank"], 0);
    assert_eq!(capped["ServerInfo"][99]["Rank"], 99);
    assert_eq!(capped["MyInfo"][0]["Rank"], 104);
}

#[tokio::test]
async fn arena_service_claim_blocks_client_results_and_callback_retries_do_not_pay_twice() {
    let (s, u) = setup().await;
    let a = aid(&u);
    crate::db::query("UPDATE user_info SET team_level=60 WHERE account_id=$1")
        .bind(a)
        .execute(&s.db)
        .await
        .unwrap();
    let args = form(&u, "ArenaType=0&HeroIndices=[1]&LeaderHeroIndex=1");
    let v = crate::api::community::execute_request(&s, "match/register_match", args)
        .await
        .unwrap();
    ok(&v);
    let v = crate::api::community::execute_request(
        &s,
        "match/wait_match",
        form(&u, "ArenaType=0&PlayOfflineMatch=true"),
    )
    .await
    .unwrap();
    assert_eq!(v["Result"], "WaitMore");
    let row = crate::db::query("SELECT id,data FROM arena_runs WHERE account=$1 AND status='battle'")
        .bind(a)
        .fetch_one(&s.db)
        .await
        .unwrap();
    let id = row.get::<i64, _>("id");
    let data: Value = serde_json::from_str(&row.get::<String, _>("data")).unwrap();
    let season = n(&data, "Season");
    ok(&execute_request(
        &s,
        "internal/b2m_get_match_info",
        &headers(""),
        Bytes::from(format!("MatchUid={id}")),
    )
    .await
    .unwrap());
    let fields=format!("AccountId={a}&MatchUid={id}&SeasonIndex={season}&ArenaType=Normal&Win=1&PlayTime=10&AliveHeroIndices=[1]");
    let client = crate::api::community::execute_request(
        &s,
        "match/set_offline_match_result",
        form(&u, &fields),
    )
    .await
    .unwrap();
    assert_ne!(client["Result"], "Success");
    let v = execute_request(
        &s,
        "internal/b2g_set_match_result",
        &headers(""),
        Bytes::from(fields.clone()),
    )
    .await
    .unwrap();
    ok(&v);
    let coins: i64 = crate::db::query_scalar("SELECT pvp_coin FROM user_info WHERE account_id=$1")
        .bind(a)
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(
        v,
        execute_request(
            &s,
            "internal/b2g_set_match_result",
            &headers(""),
            Bytes::from(fields)
        )
        .await
        .unwrap()
    );
    assert_eq!(
        coins,
        crate::db::query_scalar::<i64>("SELECT pvp_coin FROM user_info WHERE account_id=$1")
            .bind(a)
            .fetch_one(&s.db)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn authoritative_cancel_refunds_pve_reservations_once() {
    let (s, u) = setup().await;
    let a = aid(&u);
    crate::api::battle::put(
        &mut s.db.acquire().await.unwrap(),
        a,
        "entry_policy",
        0,
        &json!({"RefundPveDefeats":true}),
    )
    .await
    .unwrap();
    let before: i64 = crate::db::query_scalar("SELECT stamina FROM user_info WHERE account_id=$1")
        .bind(a)
        .fetch_one(&s.db)
        .await
        .unwrap();
    let begin = battle(&s, &u, "campaign/begin_campaign", ENTRY).await;
    ok(&begin);
    let run = begin["RunId"].as_str().unwrap();
    let started = execute_request(
        &s,
        "internal/b2g_battle_start",
        &headers(run),
        form(&u, &format!("AccountId={a}&{ENTRY}")),
    )
    .await
    .unwrap();
    ok(&started);
    let canceled = execute_request(
        &s,
        "internal/b2g_battle_cancel",
        &headers(run),
        form(&u, &format!("AccountId={a}&{ENTRY}")),
    )
    .await
    .unwrap();
    ok(&canceled);
    let result = execute_request(
        &s,
        "internal/b2g_battle_cancel",
        &headers(run),
        form(&u, &format!("AccountId={a}&{ENTRY}")),
    )
    .await
    .unwrap();
    assert_ne!(result["Result"], "Success");
    assert_eq!(
        crate::db::query_scalar::<i64>("SELECT stamina FROM user_info WHERE account_id=$1")
            .bind(a)
            .fetch_one(&s.db)
            .await
            .unwrap(),
        before
    );
}

#[tokio::test]
async fn recommended_decks_keep_only_the_served_ranking_and_use_indexes() {
    let db = crate::database::test_pool().await;
    let ranked = |kind: i64| {
        let db = db.clone();
        async move {
            crate::db::query_scalar::<i64>("SELECT account FROM service_decks WHERE chapter=1 AND dungeon=2 AND difficulty=0 AND kind=$1 ORDER BY metric,account")
                .bind(kind).fetch_all(&db).await.unwrap()
        }
    };
    let clear = |account: i64, seconds: i64| {
        let db = db.clone();
        async move {
            let entry = json!({"ChapterIndex":1,"DungeonIndex":2,"DungeonDifficulty":0,"DeckSnapshot":{"Heroes":[{"Level":account}]}});
            let mut conn = db.acquire().await.unwrap();
            records::record_clear(&mut conn, account, &entry, seconds).await.unwrap();
        }
    };
    for account in 1..=15 { clear(account, 100 + account).await; }
    let top: Vec<i64> = (1..=10).collect();
    assert_eq!((ranked(0).await, ranked(1).await), (top.clone(), top));
    // A pruned account that later improves enters the ranking and displaces the last entry.
    clear(15, 1).await;
    assert_eq!(ranked(1).await, [15, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    let plan = |sql: String| {
        let db = db.clone();
        async move {
            crate::database::explain(&db, &sql).await
        }
    };
    let decks = plan("SELECT data FROM service_decks WHERE chapter=1 AND dungeon=2 AND difficulty=0 AND kind=0 ORDER BY metric,account LIMIT 10".into()).await;
    assert!(decks.contains("service_deck_rank") && !decks.contains("Sort"), "{decks}");
    let dispatch = plan(format!("SELECT account,idx FROM battle_state WHERE {} ORDER BY account,idx", crate::api::battle::PENDING_DISPATCH_SIMULATION)).await;
    assert!(dispatch.contains("battle_state_dispatch_pending"), "{dispatch}");
}

#[tokio::test]
async fn honor_tickets_recharge_like_victory_at_double_the_ruby_price() {
    let (s,u)=setup().await;let a=aid(&u);
    let price=|k:i64| s.tables.services.find("Stamina",&[("StaminaType",k)]).unwrap()["RechargeGemValue"][0]
        .as_str().unwrap().parse::<i64>().unwrap();
    // Honor holds 20 tickets to Victory's 10, so a full refill costs twice as much.
    assert_eq!(price(13),price(2)*2);
    crate::db::query("UPDATE user_info SET sword2=0,gem=1000,pay_gem=0 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let v=call(&s,&u,"user/recharge_stamina","StaminaType=Sword2").await;
    ok(&v);
    assert_eq!(v["StaminaResult"]["Type"],"Sword2");
    assert_eq!(v["StaminaResult"]["NewValue"],20);
    assert_eq!(v["CurrencyResult"]["AddValue"],-price(13));
    let stored:i64=crate::db::query_scalar("SELECT sword2 FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(stored,20);
    // Recharging again after spending keeps working, with no daily cap.
    crate::db::query("UPDATE user_info SET sword2=0 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    ok(&call(&s,&u,"user/recharge_stamina","StaminaType=Sword2").await);
    // Without enough rubies the recharge fails and grants nothing.
    crate::db::query("UPDATE user_info SET sword2=0,gem=0,pay_gem=0 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    assert_ne!(call(&s,&u,"user/recharge_stamina","StaminaType=Sword2").await["Result"],"Success");
    let stored:i64=crate::db::query_scalar("SELECT sword2 FROM user_info WHERE account_id=$1").bind(a).fetch_one(&s.db).await.unwrap();
    assert_eq!(stored,0);
}

/// Hero Info 3B: the team snapshot taken at battle entry keeps the ring, and
/// the battle service's Hero info rebuilds EquipItemInfo11 from it.
#[tokio::test]
async fn team_snapshot_and_battle_hero_info_carry_ring_slot_eleven() {
    let (s, u) = setup().await;
    let a = aid(&u);
    let ring = crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES($1,50001) RETURNING slot_index").bind(a).fetch_one(&s.db).await.unwrap();
    crate::db::query("UPDATE heroes SET equip_item_slot_index_11=$1 WHERE account_id=$2 AND hero_index=$3").bind(ring).bind(a).bind(1).execute(&s.db).await.unwrap();
    let mut db = s.db.acquire().await.unwrap();
    let snap = records::snapshot(&mut db, a, &[1]).await.unwrap();
    drop(db);
    assert_eq!(snap["Heroes"][0]["EquipItemSlotIndex11"], ring);
    assert!(snap["EquipItems"].as_array().unwrap().iter().any(|e| n(e, "SlotIndex") == ring), "{snap}");
    let begin = battle(&s, &u, "campaign/begin_campaign", ENTRY).await;
    ok(&begin);
    let id = begin["RunId"].as_str().unwrap();
    let info = execute_request(&s, "internal/b2g_get_hero_info", &headers(id),
        Bytes::from(format!("AccountId={a}&ChapterIndex=1&DungeonIndex=1&DungeonDifficulty=1&HeroIndices=[1]")))
        .await.unwrap();
    let hero = &info["HeroInfos"][0];
    assert_eq!(hero["EquipItemInfo11"]["SlotIndex"], ring, "{info}");
    assert_eq!(hero["EquipItemInfo11"]["ItemIndex"], 50001);
}
