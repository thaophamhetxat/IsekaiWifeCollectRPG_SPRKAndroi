use super::*;
use crate::api::account::user;
pub(crate) async fn setup() -> AppState {
    let db = crate::database::test_pool().await;
    AppState::new(db, crate::tables::test_tables())
}
pub(crate) async fn login(s: &AppState, id: &str) -> Value {
    let u = json!(
        user::test_login(State(s.clone()), Bytes::from(format!("LoginId={id}")))
            .await
            .unwrap()
            .0
    );
    crate::db::query("UPDATE user_info SET team_level=60,gold=100000000,gem=100000 WHERE account_id=$1")
        .bind(n(&u["UserInfo"], "AccountId"))
        .execute(&s.db)
        .await
        .unwrap();
    u
}
pub(crate) async fn call(s: &AppState, u: &Value, path: &str, args: &str) -> Value {
    execute_request(
        s,
        path,
        Bytes::from(format!(
            "SessionKey={}&{args}",
            u["UserInfo"]["SessionKey"].as_str().unwrap()
        )),
    )
    .await
    .unwrap()
}
pub(crate) async fn create(s: &AppState, u: &Value, name: &str, way: i64) -> i64 {
    let v = call(
        s,
        u,
        "guild/create_guild",
        &format!("name={name}&logo=1&logoBackground=1&joinWay={way}&reqTeamLevel=1&countryCode=VESPA"),
    )
    .await;
    assert_eq!(v["Result"], "Success", "{v}");
    n(&v, "GuildId")
}
#[tokio::test]
async fn guild_applications_roles_and_master_transfer_validate_ownership() {
    let s = setup().await;
    let u = login(&s, "master").await;
    let v = login(&s, "member").await;
    let w = login(&s, "outsider").await;
    let g = create(&s, &u, "GuildOne", 2).await;
    let a = n(&v["UserInfo"], "AccountId");
    assert_eq!(
        call(&s, &v, "guild/request_join_guild", &format!("GuildId={g}")).await["JoinWay"],
        2
    );
    assert_ne!(
        call(
            &s,
            &w,
            "guild/accept_join_request",
            &format!("AccountId={a}")
        )
        .await["Result"],
        "Success"
    );
    assert_eq!(
        call(
            &s,
            &u,
            "guild/accept_join_request",
            &format!("AccountId={a}")
        )
        .await["Result"],
        "Success"
    );
    let members = call(
        &s,
        &u,
        "guild/get_all_guild_member_info",
        &format!("GuildId={g}"),
    )
    .await;
    assert_eq!(members["MemberInfos"][0]["Rank"], 1);
    assert_eq!(members["MemberInfos"][1]["Rank"], 3);
    assert_ne!(
        call(&s, &v, "guild/destroy_guild", "").await["Result"],
        "Success"
    );
    assert_eq!(
        call(
            &s,
            &u,
            "guild/delegate_master",
            &format!("DelegateAccountId={a}")
        )
        .await["Result"],
        "Success"
    );
    assert_ne!(
        call(&s, &u, "guild/kick_guildmember", &format!("AccountId={a}")).await["Result"],
        "Success"
    );
    assert_eq!(
        call(&s, &u, "guild/withdraw_guild", "").await["Result"],
        "Success"
    );
    assert_eq!(
        call(&s, &v, "guild/destroy_guild", "").await["Result"],
        "Success"
    );
}
#[tokio::test]
async fn guild_contribution_limits_and_attendance_are_persistent() {
    let s = setup().await;
    let u = login(&s, "donor").await;
    create(&s, &u, "Donators", 1).await;
    {let a=n(&u["UserInfo"],"AccountId");let mut db=s.db.acquire().await.unwrap();put(&mut db,a,"guild_point_daily",0,&json!({"Day":crate::clock::now().format("%Y-%m-%d").to_string(),"Acc":300})).await.unwrap();}
    for _ in 0..5 {
        let v = call(&s, &u, "guild/contribute_guild", "").await;
        assert_eq!(v["Result"], "Success", "{v}");
        // Donations do not count toward the stamina cap but must report it.
        assert_eq!(v["GuildPointResult"]["AddDailyAccValue"], 0, "{v}");
        assert_eq!(v["GuildPointResult"]["NewDailyAccValue"], 300, "{v}");
    }
    assert_ne!(
        call(&s, &u, "guild/contribute_guild", "").await["Result"],
        "Success"
    );
    assert_eq!(
        call(&s, &u, "guild/set_guild_attendance", "").await["Result"],
        "Success"
    );
    assert_ne!(
        call(&s, &u, "guild/set_guild_attendance", "").await["Result"],
        "Success"
    );
    let first = call(&s, &u, "guild/send_guild_attendance_reward", "").await;
    assert_eq!(first["Result"], "Success", "{first}");
    call(&s, &u, "guild/send_guild_attendance_reward", "").await;
    let count: i64 =
        crate::db::query_scalar("SELECT count(*) FROM mails WHERE title='Guild attendance reward'")
            .fetch_one(&s.db)
            .await
            .unwrap();
    assert_eq!(count, 1);
    let relog = login(&s, "donor").await;
    assert_eq!(relog["UserInfo"]["GuildPoint"], 600);
    assert_eq!(
        call(&s, &relog, "guild/get_guild_attendance", "").await["GuildAttendanceInfo"]["Daily"],
        1
    );
    assert_eq!(
        call(&s, &relog, "guild/destroy_guild", "").await["Result"],
        "Success"
    );
    create(&s, &relog, "NextGuild", 1).await;
    assert_ne!(
        call(&s, &relog, "guild/contribute_guild", "").await["Result"],
        "Success"
    );
    let body = Bytes::from(format!(
        "SessionKey={}&ChapterIndex=6002&DungeonIndex=1&DungeonDifficulty=1&HeroIndices=[1]",
        relog["UserInfo"]["SessionKey"].as_str().unwrap()
    ));
    let blocked = super::super::battle::execute_request(&s, "campaign/begin_campaign", body)
        .await
        .unwrap();
    assert_ne!(blocked["Result"], "Success");
}
#[tokio::test]
async fn arena_rankings_share_standings_and_show_only_the_competitive_season_squad() {
    let s = setup().await;
    let users = [login(&s,"ranking-viewer-a").await,login(&s,"ranking-viewer-b").await];
    let a = n(&users[0]["UserInfo"],"AccountId");
    let b = n(&users[1]["UserInfo"],"AccountId");
    let season = arena::season(&s).0;
    for u in &users { call(&s,u,"match/get_match_rank","ArenaType=BanPick").await; }
    crate::db::query("UPDATE arena_scores SET score=CASE WHEN account=$1 THEN 1040 ELSE 1000 END WHERE kind=0")
        .bind(b).execute(&s.db).await.unwrap();
    crate::db::query("UPDATE arena_scores SET score=CASE WHEN account=$1 THEN 1500 ELSE 1100 END WHERE kind=1")
        .bind(a).execute(&s.db).await.unwrap();
    // Snapshot stars/levels must describe the saved formation, not today's hero.
    let snapshot = json!({"1":{"Star":5,"Level":100},"2":{"Star":4,"Level":90},"3":{"Star":3,"Level":80},"4":{"Star":2,"Level":70}});
    for (kind, saved_season, status, duel, heroes) in [
        (0,season,"complete",0,json!([2,1])),
        (1,season,"complete",0,json!([4,3,2,1])),
        (0,season-1,"complete",0,json!([3])),
        (0,season,"complete",1,json!([4])),
        (0,season,"canceled",0,json!([3])),
        (1,season,"complete",0,json!((1..=12).collect::<Vec<_>>())),
    ] {
        // Honor registrations live in arena_snapshots; Victory rows keep theirs inline.
        let separate = kind == 1;
        let register = if separate { Value::Null } else { json!({"HeroInfos":snapshot}) };
        let data = json!({"Season":saved_season,"DuelType":duel,"Heroes":heroes,"Register":{"AccountInfo":register}});
        let run = crate::db::query_scalar::<i64>("INSERT INTO arena_runs(account,kind,status,started,data) VALUES($1,$2,$3,$4,$5) RETURNING id")
            .bind(a).bind(kind).bind(status).bind(now()).bind(data.to_string()).fetch_one(&s.db).await.unwrap();
        if separate {
            crate::db::query("INSERT INTO arena_snapshots(run,data) VALUES($1,$2)")
                .bind(run).bind(json!({"HeroInfos":snapshot}).to_string()).execute(&s.db).await.unwrap();
        }
    }
    for (mode, first, expected) in [("Normal",b,json!([2,1])),("BanPick",a,json!([4,3,2,1]))] {
        let args = format!("ArenaType={mode}&StartRank=0&EndRank=99");
        let left = call(&s,&users[0],"global_arena/get_world_ranker",&args).await;
        let right = call(&s,&users[1],"global_arena/get_world_ranker",&args).await;
        assert_eq!(left["Rankers"],right["Rankers"]);
        assert_eq!(left["Rankers"][0]["UserInfo"]["AccountId"],first);
        let ranks = left["Rankers"].as_array().unwrap();
        let mine = ranks.iter().find(|r|r["UserInfo"]["AccountId"]==a).unwrap();
        assert_eq!(mine["HeroInfos"].as_array().unwrap().iter().map(|h|h["Index"].clone()).collect::<Vec<_>>(),expected.as_array().unwrap().clone());
        assert_eq!(mine["HeroInfos"].as_array().unwrap().iter().find(|h|h["Index"]==1).unwrap()["Star"],5);
        assert!(ranks.iter().find(|r|r["UserInfo"]["AccountId"]==b).unwrap()["HeroInfos"].as_array().unwrap().is_empty());
        let previous = call(&s,&users[1],"global_arena/get_world_ranker",&format!("{args}&SeasonIndex={}",season-1)).await;
        assert!(previous["Rankers"].as_array().unwrap().is_empty());
    }
    // Formations are cached per completed run: a newer run replaces the old one.
    let data = json!({"Season":season,"DuelType":0,"Heroes":[1],"Register":{"AccountInfo":{"HeroInfos":snapshot}}});
    crate::db::query("INSERT INTO arena_runs(account,kind,status,started,data) VALUES($1,0,'complete',$2,$3)")
        .bind(a).bind(now()).bind(data.to_string()).execute(&s.db).await.unwrap();
    let newer = call(&s,&users[0],"global_arena/get_world_ranker","ArenaType=Normal&StartRank=0&EndRank=99").await;
    let mine = newer["Rankers"].as_array().unwrap().iter().find(|r|r["UserInfo"]["AccountId"]==a).unwrap();
    assert_eq!(mine["HeroInfos"].as_array().unwrap().iter().map(|h|h["Index"].clone()).collect::<Vec<_>>(),vec![json!(1)]);
}

#[tokio::test]
async fn arena_honor_rank_is_separate_from_victory_and_requires_full_roster() {
    let s = setup().await;
    let u = login(&s, "honor-ranker").await;
    let a = n(&u["UserInfo"], "AccountId");
    crate::db::query("UPDATE arena_scores SET score=1600,wins=7 WHERE account=$1 AND kind=0")
        .bind(a).execute(&s.db).await.unwrap();
    let honor = call(&s, &u, "match/get_match_rank", "ArenaType=BanPick").await;
    assert_eq!(honor["Result"], "Success", "{honor}");
    assert!(honor["BattleInfo"].is_null());
    assert_eq!(honor["BattleBanPickInfo"]["MatchScore"], 1000);
    assert_eq!(honor["BattleBanPickInfo"]["SeasonWin"], 0);
    let tier = n(&honor["BattleBanPickInfo"], "TierIndex");
    assert!(s.tables.arena_guild.rows("GlobalBanPickTier").iter().any(|v| n(v, "Index") == tier));
    crate::db::query("UPDATE arena_scores SET score=1234,wins=2 WHERE account=$1 AND kind=1")
        .bind(a).execute(&s.db).await.unwrap();
    let ranks = call(&s, &u, "global_arena/get_world_ranker", "ArenaType=BanPick&StartRank=0&EndRank=0").await;
    assert_eq!(ranks["Rankers"][0]["MatchScore"], 1234, "{ranks}");
    let normal = call(&s, &u, "match/get_match_rank", "ArenaType=Normal").await;
    assert_eq!(normal["BattleInfo"]["MatchScore"], 1600);
    assert_eq!(normal["BattleInfo"]["SeasonWin"], 7);
    assert_ne!(call(&s, &u, "match/register_match", "ArenaType=BanPick&HeroIndices=1").await["Result"], "Success");
    let relogged = login(&s, "honor-ranker").await;
    let honor = call(&s, &relogged, "match/get_match_rank", "ArenaType=BanPick").await;
    assert_eq!(honor["BattleBanPickInfo"]["MatchScore"], 1234);
}
#[tokio::test]
async fn arena_offline_flow_rejects_unentered_and_replayed_results() {
    let s = setup().await;
    let u = login(&s, "arena-one").await;
    let _v = login(&s, "arena-two").await;
    let end = "Win=1&PlayTime=30&AliveHeroIndices=[1]&BattleLogs=native-compressed-replay";
    assert_ne!(
        call(&s, &u, "match/set_offline_match_result", end).await["Result"],
        "Success"
    );
    let entry = "ArenaType=Normal&HeroIndices=1&LeaderHeroIndex=1";
    let first = call(&s, &u, "match/register_match", entry).await;
    assert_eq!(first["Result"], "Success", "{first}");
    assert_eq!(call(&s, &u, "match/register_match", entry).await, first);
    let wait = call(&s, &u, "match/wait_match", "PlayOfflineMatch=true").await;
    assert_eq!(wait["Result"], "WaitMore", "{wait}");
    assert_eq!(wait["SwordResult"]["AddValue"], -1);
    // Replay creation dereferences the opponent's battle snapshot after combat.
    assert_eq!(wait["MatchedNpcInfo"]["BattleInfo"]["MatchScore"], 1000);
    assert!(wait["MatchedNpcInfo"]["TierIndex"].as_i64().unwrap() > 0);
    assert_eq!(wait["MatchedNpcInfo"]["TierIndex"], wait["MatchedNpcInfo"]["BattleInfo"]["TierIndex"]);
    assert_eq!(
        call(&s, &u, "match/wait_match", "PlayOfflineMatch=true").await,
        wait
    );
    assert_ne!(
        call(
            &s,
            &u,
            "match/set_offline_match_result",
            "Win=1&AliveHeroIndices=[2]"
        )
        .await["Result"],
        "Success"
    );
    let result = call(&s, &u, "match/set_offline_match_result", end).await;
    assert_eq!(result["Result"], "Success", "{result}");
    assert_eq!(result["MatchResult"]["GainedMatchScore"], 20);
    assert_eq!(result["MatchResult"]["NewTotalRank"], 0);
    assert_eq!(result["MatchResult"]["NewTierRank"], 0);
    assert_eq!(result["BattleInfo"]["Rank"], 0);
    let saved: (i64,String)=crate::db::query_as("SELECT kind,data FROM service_replays WHERE owner=$1")
        .bind(n(&u["UserInfo"],"AccountId")).fetch_one(&s.db).await.unwrap();
    assert_eq!(saved,(0,"native-compressed-replay".into()));
    let snapshot: String = crate::db::query_scalar("SELECT data FROM community_state WHERE owner=$1 AND kind='arena_daily'")
        .bind(n(&u["UserInfo"], "AccountId")).fetch_one(&s.db).await.unwrap();
    assert_eq!(serde_json::from_str::<Value>(&snapshot).unwrap()["Rank"], 1);
    assert_ne!(
        call(&s, &u, "match/set_offline_match_result", end).await["Result"],
        "Success"
    );
    let u = login(&s, "arena-one").await;
    assert_eq!(u["BattleInfo"]["MatchScore"], 1020);
}

#[tokio::test]
async fn arena_defense_keeps_the_saved_short_deck_and_soul_weapon() {
    let s=setup().await;let u=login(&s,"saved-defense").await;let a=n(&u["UserInfo"],"AccountId");
    let out=call(&s,&u,"match/register_match","ArenaType=Normal&HeroIndices=1&LeaderHeroIndex=1").await;
    assert_eq!(out["Result"],"Success");
    let mut db=s.db.acquire().await.unwrap();
    assert_eq!(arena::defense_heroes(&mut db,a).await.unwrap(),vec![1]);
    let mut rewards=Rewards::default();
    item::give(&mut db,&s,a,crate::models::item::ItemGrant{index:1001,count:1,star:0,custom:0},&mut rewards).await.unwrap();
    let slot=rewards.equipment[0].slot_index as i64;
    crate::db::query("UPDATE heroes SET equip_item_slot_index_1=$1 WHERE account_id=$2 AND hero_index=1").bind(slot).bind(a).execute(&mut *db).await.unwrap();
    crate::api::extensions::put(&mut db,a,"soul",slot,&json!({"SlotIndex":slot,"Grade":2})).await.unwrap();
    let hero=cached_hero(&mut db,a,1).await.unwrap();
    assert_eq!(hero["EquipItemInfo1"]["SoulWeaponInfo"]["Grade"],2);
}
#[tokio::test]
async fn arena_mirror_opponent_has_distinct_battle_identity() {
    let s = setup().await;
    let u = login(&s, "arena-only-account").await;
    let entry = call(&s, &u, "match/register_match", "HeroIndices=1&LeaderHeroIndex=1").await;
    assert_eq!(entry["Result"], "Success");
    let wait = call(&s, &u, "match/wait_match", "PlayOfflineMatch=true").await;
    assert_eq!(wait["MatchedNpcInfo"]["UserInfo"]["AccountId"], -n(&u["UserInfo"], "AccountId"));
    assert!(!wait["MatchedNpcInfo"]["HeroInfos"].as_object().unwrap().is_empty());
    assert_eq!(call(&s, &u, "match/wait_match", "PlayOfflineMatch=true").await, wait);
}
#[tokio::test]
async fn guild_raid_damage_advances_shared_boss_and_charges_once() {
    let s = setup().await;
    let u = login(&s, "raider").await;
    let g = create(&s, &u, "Raiders", 1).await;
    // A member who never attacks still shares the guild's kill reward.
    let idle = login(&s, "raid-idle").await;
    let joined = call(&s, &idle, "guild/request_join_guild", &format!("GuildId={g}")).await;
    assert_eq!(joined["Result"], "Success", "{joined}");
    let idle_account = n(&idle["UserInfo"], "AccountId");
    assert_eq!(crate::db::query_scalar::<i64>("SELECT count(*) FROM guild_members WHERE guild_id=$1 AND account_id=$2").bind(g).bind(idle_account).fetch_one(&s.db).await.unwrap(), 1);
    let initial = call(&s,&u,"guild_raid/get_guild_raid_list","").await;
    let boss=initial["GuildRaidInfos"].as_array().unwrap().iter().find(|v|n(v,"ChapterIndex")==6002).unwrap();
    assert_eq!(boss["MonsterHp0"],53_372_402_134i64);
    let scores=call(&s,&u,"guild_raid/get_guild_raid_member_score_list","").await;
    assert_eq!(scores["GuildRaidMemberTotalScores"][0]["Score"],0);
    let invoke = |path: &str, args: &str| {
        let s = s.clone();
        let body = Bytes::from(format!(
            "SessionKey={}&{args}",
            u["UserInfo"]["SessionKey"].as_str().unwrap()
        ));
        let path = path.to_owned();
        async move {
            super::super::battle::execute_request(&s, &path, body)
                .await
                .unwrap()
        }
    };
    let entry = "ChapterIndex=6002&DungeonIndex=1&DungeonDifficulty=1&HeroIndices=[1]";
    let first = invoke("campaign/begin_campaign", entry).await;
    assert_eq!(first["Result"], "Success", "{first}");
    assert_eq!(first["StaminaResult"]["AddValue"], -1);
    assert_eq!(invoke("campaign/begin_campaign", entry).await, first);
    // Match Unity's zero TotalDamage, string-valued creature fields and extra
    // URL escaping. Invalid/duplicate boss records must not consume the entry.
    for creatures in [
        json!([{"Index":"900","Key":"900_0_1","TeamId":"1","Hp":"-1"}]),
        json!([{"Index":"900","Key":"900_0_1","TeamId":"1","Hp":"0"},{"Index":"900","Key":"900_0_1","TeamId":"1","Hp":"0"}]),
    ] {
        let encoded = serde_urlencoded::to_string([("CreatureInfoString", creatures.to_string())]).unwrap();
        let result = invoke("campaign/end_campaign", &format!("ChapterIndex=6002&DungeonIndex=1&DungeonDifficulty=1&Completed=true&TotalDamage=0&{encoded}")).await;
        assert_ne!(result["Result"], "Success", "{result}");
    }
    let creatures = json!([{"Index":"900","Key":"900_0_1","TeamId":"1","Hp":"0"}]).to_string();
    let encoded = serde_urlencoded::to_string([("CreatureInfoString", urlencoding::encode(&creatures).to_string())]).unwrap();
    let end = format!("ChapterIndex=6002&DungeonIndex=1&DungeonDifficulty=1&Completed=true&TotalDamage=0&{encoded}");
    let result = invoke("campaign/end_campaign", &end).await;
    assert_eq!(result["Result"], "Success", "{result}");
    assert_eq!(result["GuildRaidMemberTotalScoreInfo"]["Score"],53_372_402_134i64);
    assert_ne!(
        invoke("campaign/end_campaign", &end).await["Result"],
        "Success"
    );
    let list = call(&s, &u, "guild_raid/get_guild_raid_list", "").await;
    let current = list["GuildRaidInfos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| n(v, "ChapterIndex") == 6002)
        .unwrap();
    assert_eq!(current["DungeonIndex"], 2);
    assert_eq!(current["MonsterHp0"],104_803_241_581i64);
    // The archived GuildRaidShop has no static catalog. Boss loot is its stock;
    // verify that a real raid clear populates it and that stock can be bought.
    let stock = call(&s, &u, "guild_raid/get_guild_raid_all_booty_items", "").await;
    assert_eq!(stock["Result"], "Success", "{stock}");
    let drops: Vec<&Value> = stock["ItemInfos"].as_array().unwrap().iter()
        .chain(stock["EquipItemInfos"].as_array().unwrap().iter()).collect();
    assert!(!drops.is_empty(), "Defeated raid boss did not stock the raid shop: {stock}");
    {
        let mut db = s.db.acquire().await.unwrap();
        hero::currency(&mut db, n(&u["UserInfo"], "AccountId"), "GuildPoint", 1_000_000).await.unwrap();
    }
    let drop = drops[0];
    let args = format!("Id={}&ShopIndex=20&ItemIndex={}&Count=1", n(drop,"Id"), n(drop,"ItemIndex"));
    let bought = call(&s, &u, "guild_raid/buy_guild_raid_booty_item", &args).await;
    assert_eq!(bought["Result"], "Success", "{bought}");
    assert!(n(&bought["GuildPointResult"], "AddValue") < 0, "{bought}");
    let count: i64 =
        crate::db::query_scalar("SELECT count(*) FROM mails WHERE title='Guild raid boss defeated'")
            .fetch_one(&s.db)
            .await
            .unwrap();
    assert_eq!(count, 2);
    // Kill rewards pay GuildRaidKillGuildPointMultiplier times the table's GuildPoint.
    let def = row(&s, "GuildRaidDungeon", &[("ChapterIndex", 6002), ("DungeonIndex", 1)]).unwrap();
    let base: i64 = s.tables.get_reward(n(def, "KillRewardIndex") as i32).unwrap()
        .roll_items(&s.tables.reward_string_pool).into_iter()
        .filter(|d| d.item_code == "GuildPoint").map(|d| d.count as i64).sum();
    assert!(base > 0);
    let multiplier = settings(&s, "GuildRaidKillGuildPointMultiplier", 1);
    assert_eq!(multiplier, 10);
    for a in [n(&u["UserInfo"], "AccountId"), idle_account] {
        let saved: String=crate::db::query_scalar("SELECT reward_currencies FROM mails WHERE account_id=$1 AND title='Guild raid boss defeated'").bind(a).fetch_one(&s.db).await.unwrap();
        let saved: Value = serde_json::from_str(&saved).unwrap();
        let paid: i64 = saved.as_array().unwrap().iter().filter(|c| c["CurrencyType"] == "GuildPoint").map(|c| n(c, "Amount")).sum();
        assert_eq!(paid, base * multiplier, "account {a}: {saved}");
    }
}

#[tokio::test]
async fn guild_member_list_shows_live_level_and_avatar_after_donating() {
    let s = setup().await;
    let master = login(&s, "profile-master").await;
    let g = create(&s, &master, "Profiles", 1).await;
    let u = login(&s, "profile-donor").await;
    assert_eq!(call(&s, &u, "guild/request_join_guild", &format!("GuildId={g}")).await["Result"], "Success");
    let a = n(&u["UserInfo"], "AccountId");
    // Donating saves member state; it must not snapshot the profile.
    let donated = call(&s, &u, "guild/contribute_guild", "").await;
    assert_eq!(donated["Result"], "Success", "{donated}");
    // A row written by an older server already holds a stale snapshot.
    {
        let mut db = s.db.acquire().await.unwrap();
        let mut m = get(&mut db, a, "guild_member", g).await.unwrap();
        assert!(m.get("TeamLevel").is_none() && m.get("AvatarHeroIndex").is_none(), "{m}");
        m["TeamLevel"] = json!(60); m["AvatarHeroIndex"] = json!(1); m["Nick"] = json!("old");
        put(&mut db, a, "guild_member", g, &m).await.unwrap();
    }
    crate::db::query("UPDATE user_info SET team_level=200,avatar_hero_index=7 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
    let list = call(&s, &master, "guild/get_all_guild_member_info", &format!("GuildId={g}")).await;
    let row = list["MemberInfos"].as_array().unwrap().iter().find(|v| n(v, "AccountId") == a).unwrap();
    assert_eq!(row["TeamLevel"], 200, "{row}");
    assert_eq!(row["AvatarHeroIndex"], 7, "{row}");
    assert_eq!(row["Nick"], u["UserInfo"]["Nick"], "{row}");
    let mut db = s.db.acquire().await.unwrap();
    let stored = get(&mut db, a, "guild_member", g).await.unwrap();
    assert!(stored.get("TeamLevel").is_none(), "stale snapshot not cleaned: {stored}");
}

#[tokio::test]
async fn guild_raid_placeholder_health_migrates_once_and_dead_boss_stays_dead() {
    let s=setup().await;let u=login(&s,"hp-migrate").await;let g=create(&s,&u,"Migrate",1).await;
    call(&s,&u,"guild_raid/get_guild_raid_list","").await;
    crate::db::query("UPDATE community_state SET data=json_remove(json_set(data,'$.MonsterHp0',500000000),'$.HpSchema') WHERE owner=$1 AND kind='guild_raid' AND idx=6002").bind(g).execute(&s.db).await.unwrap();
    crate::db::query("UPDATE community_state SET data=json_remove(json_set(json_set(data,'$.MonsterHp0',0),'$.IsOngoing',0),'$.HpSchema') WHERE owner=$1 AND kind='guild_raid' AND idx=6003").bind(g).execute(&s.db).await.unwrap();
    for _ in 0..2 {
        let v=call(&s,&u,"guild_raid/get_guild_raid_list","").await;
        let bosses=v["GuildRaidInfos"].as_array().unwrap();
        assert_eq!(bosses.iter().find(|v|n(v,"ChapterIndex")==6002).unwrap()["MonsterHp0"],26_686_201_067i64);
        assert_eq!(bosses.iter().find(|v|n(v,"ChapterIndex")==6003).unwrap()["MonsterHp0"],-1);
    }
}

#[tokio::test]
async fn guild_booty_can_be_bought_from_both_native_shops_and_persists() {
    let s=setup().await;let u=login(&s,"booty-buyer").await;let g=create(&s,&u,"Booty",1).await;
    let a=n(&u["UserInfo"],"AccountId");
    let id=s.tables.get_item_index("STAMINA_POTION_S").unwrap();
    {
        let mut db=s.db.acquire().await.unwrap();hero::currency(&mut db,a,"GuildPoint",10000).await.unwrap();put(&mut db,a,"guild_point_daily",0,&json!({"Day":crate::clock::now().format("%Y-%m-%d").to_string(),"Acc":300})).await.unwrap();
        for (key,equip) in [(1,false),(2,false)] {
            put(&mut db,g,"guild_booty",key,&json!({"Id":key,"ShopIndex":4,"ItemIndex":id,"ItemCount":3,"Count":3,"Equipment":equip,"Price":10,"Expires":now()+86400,"CreatedTime":time(now())})).await.unwrap();
        }
    }
    for (key,shop) in [(1,20),(2,4)] {
        let args=format!("Id={key}&ShopIndex={shop}&ItemIndex={id}&Count=3");
        let bad=call(&s,&u,"guild_raid/buy_guild_raid_booty_item",&format!("Id={key}&ShopIndex={shop}&ItemIndex={id}&Count=4")).await;
        assert_ne!(bad["Result"],"Success");
        let bought=call(&s,&u,"guild_raid/buy_guild_raid_booty_item",&args).await;
        assert_eq!(bought["Result"],"Success","{bought}");
        assert_eq!(bought["GuildPointResult"]["AddValue"],-30);
        assert_eq!(bought["GuildPointResult"]["NewDailyAccValue"],300,"{bought}");
        assert_ne!(call(&s,&u,"guild_raid/buy_guild_raid_booty_item",&args).await["Result"],"Success");
    }
    assert_eq!(call(&s,&u,"guild_raid/get_guild_raid_all_booty_items","").await["ItemInfos"],json!([]));
    let qty:i64=crate::db::query_scalar("SELECT SUM(json_extract(data,'$.ItemCount')) FROM community_state WHERE owner=$1 AND kind='guild_booty'").bind(g).fetch_one(&s.db).await.unwrap();
    assert_eq!(qty,0);
}

#[tokio::test]
async fn guild_restored_shop_stock_matches_current_building_level_and_prices() {
    let s=setup().await;let u=login(&s,"guild-shop-buyer").await;create(&s,&u,"Shopper",1).await;
    let a=n(&u["UserInfo"],"AccountId");
    {let mut db=s.db.acquire().await.unwrap();for currency in ["GuildPoint","GuildArenaPoint"] {hero::currency(&mut db,a,currency,1_000_000).await.unwrap();}put(&mut db,a,"guild_point_daily",0,&json!({"Day":crate::clock::now().format("%Y-%m-%d").to_string(),"Acc":300})).await.unwrap();}
    let request=|shop|Bytes::from(format!("SessionKey={}&ShopIndex={shop}",u["UserInfo"]["SessionKey"].as_str().unwrap()));
    for shop in [4,20,21,27] {
        let v=crate::api::inventory::shop::get_shop_list(State(s.clone()),request(shop)).await.unwrap().0;
        assert_eq!(v["Result"],"Success","{v}");
        let items=v["ShopItems"].as_array().unwrap();
        if shop==20 {assert!(items.is_empty());continue;}
        assert!(!items.is_empty());
        if shop==27 {assert_eq!(items.len(),10);}
        if shop==4 {for row in items {let index=n(row,"ListNo");let def=s.tables.hero_shop.shop_items.iter().find(|v|n(v,"ShopIndex")==4&&n(v,"Index")==index).unwrap();assert_eq!(def["GroupIndex"],1);}}
        let row=items.iter().find(|v|v["ItemCode"]=="STAMINA_POTION_S"||v["ItemCode"]=="PRESENT_NPC_COMMON_3"||v["ItemCode"]=="CRYSTAL_1").unwrap_or(&items[0]);
        let body=Bytes::from(format!("SessionKey={}&ShopIndex={shop}&ShopItemIndex={}&ShopItemPurchaseCount=1",u["UserInfo"]["SessionKey"].as_str().unwrap(),n(row,"ListNo")));
        let bought=crate::api::inventory::shop::buy_shop_item(State(s.clone()),body).await.unwrap().0;
        assert_eq!(bought["Result"],"Success","shop {shop}: {bought}");
        if !bought["GuildPointResult"].is_null() {assert_eq!(bought["GuildPointResult"]["NewDailyAccValue"],300,"shop {shop}: {bought}");}
        if shop==4 {assert!(!bought["GuildPointResult"].is_null(),"the guild shop sells for Guild Coins: {bought}");}
        let again=crate::api::inventory::shop::get_shop_list(State(s.clone()),request(shop)).await.unwrap().0;
        assert_eq!(again["ShopItems"].as_array().unwrap().iter().find(|v|n(v,"ListNo")==n(row,"ListNo")).unwrap()["Purchased"],1);
    }
}
#[tokio::test]
async fn guild_building_invest_allowed_below_required_guild_level() {
    let s = setup().await;
    let u = login(&s, "early-investor").await;
    let g = create(&s, &u, "Investors", 1).await;
    {
        let mut db = s.db.acquire().await.unwrap();
        let mut v = guild::state(&mut db, &s, g).await.unwrap();
        v["Wood"] = json!(10000);
        v["Stone"] = json!(10000);
        v["Metal"] = json!(10000);
        guild::save(&mut db, g, &v).await.unwrap();
    }
    // Training Center level 1 needs guild level 2; a level 1 guild may still invest.
    let invest = call(&s, &u, "guild/invest_guild_building", "BuildingIndex=2&Wood=3300&Stone=4400&Metal=2600").await;
    assert_eq!(invest["Result"], "Success", "{invest}");
    assert_eq!(invest["GuildBuildingInfo"]["Stone"], 4400);
    assert_eq!(invest["Stone"], 5600);
    let level = call(&s, &u, "guild/level_up_guild_building", "BuildingIndex=2&BuildingLevel=2").await;
    assert_eq!(level["Result"], "InvalidGuildLevel", "{level}");
}

#[tokio::test]
async fn guild_construction_donation_trades_rubies_for_any_material() {
    let s = setup().await;
    let master = login(&s, "stone-master").await;
    let g = create(&s, &master, "Quarry", 1).await;
    // Plain members may donate; only investing is admin-only.
    let u = login(&s, "stone-donor").await;
    assert_eq!(call(&s, &u, "guild/request_join_guild", &format!("GuildId={g}")).await["Result"], "Success");
    let rules = &s.tables.arena_guild.rules["GuildDonateConstruction"];
    let (cost, amount) = (n(rules, "Gem"), n(rules, "Amount"));
    let gem_before = 100000;
    let donate = |resource: &str| format!("Gem={cost}&Resource={resource}");
    // A price the client did not show, or an unknown or missing material, is refused without charging.
    for body in [format!("Gem={}&Resource=Stone", cost + 1), donate("Gold"), format!("Gem={cost}")] {
        let v = call(&s, &u, "guild/sprk_donate_construction", &body).await;
        assert_eq!(v["Result"], "Fail", "{body}: {v}");
    }
    let v = call(&s, &u, "guild/sprk_donate_construction", &donate("Stone")).await;
    assert_eq!(v["Result"], "Success", "{v}");
    assert_eq!(v["CurrencyResult"]["CurrencyType"], "Gem", "{v}");
    assert_eq!(n(&v["CurrencyResult"], "NewValue"), gem_before - cost, "{v}");
    assert_eq!((n(&v, "Wood"), n(&v, "Stone"), n(&v, "Metal")), (0, amount, 0), "{v}");
    let v = call(&s, &u, "guild/sprk_donate_construction", &donate("Stone")).await;
    assert_eq!(n(&v, "Stone"), 2 * amount, "{v}");
    let v = call(&s, &u, "guild/sprk_donate_construction", &donate("Wood")).await;
    assert_eq!((n(&v, "Wood"), n(&v, "Stone"), n(&v, "Metal")), (amount, 2 * amount, 0), "{v}");
    let v = call(&s, &u, "guild/sprk_donate_construction", &donate("Metal")).await;
    assert_eq!((n(&v, "Wood"), n(&v, "Stone"), n(&v, "Metal")), (amount, 2 * amount, amount), "{v}");
    assert_eq!(n(&v["CurrencyResult"], "NewValue"), gem_before - 4 * cost, "{v}");
    let info = call(&s, &master, "guild/get_guildbasicinfo", "").await;
    assert_eq!((n(&info["info"], "Wood"), n(&info["info"], "Stone"), n(&info["info"], "Metal")), (amount, 2 * amount, amount), "{info}");
    let members = call(&s, &master, "guild/get_all_guild_member_info", &format!("GuildId={g}")).await;
    let donor = members["MemberInfos"].as_array().unwrap().iter()
        .find(|m| m["AccountId"] == u["UserInfo"]["AccountId"]).unwrap().clone();
    assert_eq!((n(&donor, "AccWood"), n(&donor, "AccStone"), n(&donor, "AccMetal")), (amount, 2 * amount, amount), "{donor}");
    // Not enough Rubies: nothing is charged or added.
    crate::db::query("UPDATE user_info SET gem=$1 WHERE account_id=$2")
        .bind(cost - 1).bind(n(&u["UserInfo"], "AccountId")).execute(&s.db).await.unwrap();
    let v = call(&s, &u, "guild/sprk_donate_construction", &donate("Wood")).await;
    assert_eq!(v["Result"], "NotEnoughGem", "{v}");
    let info = call(&s, &master, "guild/get_guildbasicinfo", "").await;
    assert_eq!(n(&info["info"], "Wood"), amount, "{info}");
}

#[tokio::test]
async fn guild_levels_buildings_and_skills_charge_target_level_once() {
    let s = setup().await;
    let u = login(&s, "builder").await;
    let g = create(&s, &u, "Builders", 1).await;
    {
        let mut db = s.db.acquire().await.unwrap();
        let mut v = guild::state(&mut db, &s, g).await.unwrap();
        v["ActivityPoint"] = json!(10000000);
        v["Wood"] = json!(1000000);
        v["Stone"] = json!(1000000);
        v["Metal"] = json!(1000000);
        guild::save(&mut db, g, &v).await.unwrap();
    }
    let level = call(&s, &u, "guild/level_up_guild", "Level=2").await;
    assert_eq!(level["Result"], "Success", "{level}");
    assert_ne!(
        call(&s, &u, "guild/level_up_guild", "Level=2").await["Result"],
        "Success"
    );
    let shop = call(
        &s,
        &u,
        "guild/level_up_guild_building",
        "BuildingIndex=3&BuildingLevel=2",
    )
    .await;
    assert_eq!(shop["Result"], "Success", "{shop}");
    assert_ne!(
        call(
            &s,
            &u,
            "guild/level_up_guild_building",
            "BuildingIndex=3&BuildingLevel=2"
        )
        .await["Result"],
        "Success"
    );
    assert_eq!(
        call(
            &s,
            &u,
            "guild/level_up_guild_building",
            "BuildingIndex=2&BuildingLevel=2"
        )
        .await["Result"],
        "Success"
    );
    let skill = call(
        &s,
        &u,
        "guild/level_up_guild_skill",
        "SkillIndex=1&SkillLevel=2",
    )
    .await;
    assert_eq!(skill["Result"], "Success", "{skill}");
    {
        let mut db = s.db.acquire().await.unwrap();
        let info = guild::state(&mut db, &s, g).await.unwrap();
        assert_eq!(info["Skill1Level"], 2);
        let skill = info["SkillInfos"].as_array().unwrap().iter().find(|v| n(v,"SkillIndex")==1).unwrap();
        assert_eq!(skill["ActivitySpent"], 100000);
        assert_eq!(skill["EffectSkillIndex"], 70000002);
        assert_eq!(guild_reward_boost(&mut db, &s, n(&u["UserInfo"],"AccountId")).await.unwrap(), (3,3));
    }
    assert_ne!(
        call(
            &s,
            &u,
            "guild/level_up_guild_skill",
            "SkillIndex=1&SkillLevel=2"
        )
        .await["Result"],
        "Success"
    );
    assert_eq!(
        call(&s, &u, "guild/init_guild_skill", "").await["Result"],
        "Success"
    );
    assert_ne!(
        call(&s, &u, "guild/init_guild_skill", "").await["Result"],
        "Success"
    );
}
#[tokio::test]
async fn guild_arena_decks_matches_and_replay_protection() {
    let mut s = setup().await;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut s.tables).arena_guild).rules
        ["GuildApplyDays"] = json!(0);
    let u = login(&s, "attacker").await;
    let v = login(&s, "defender").await;
    let g = create(&s, &u, "Attackers", 1).await;
    let enemy = create(&s, &v, "Defenders", 1).await;
    let season = arena::season(&s).0;
    for player in [&u, &v] {
        let empty = call(&s, player, "guild_arena/get_guild_arena_deck", &format!("SeasonIndex={season}")).await;
        assert_eq!(empty["DeckInfos"].as_array().unwrap().len(), 5);
        assert_eq!(empty["DeckInfos"][0]["HeroIndices"], json!([]));
        let d = call(
            &s,
            player,
            "guild_arena/set_guild_arena_deck",
            &format!("SeasonIndex={season}&HeroIndices1=1"),
        )
        .await;
        assert_eq!(d["Result"], "Success", "{d}");
        let skills = call(&s, player, "guild_arena/set_guild_arena_deck_skill",
            &format!("SeasonIndex={season}&SkillSlotIndices1=0&SkillSlotIndices1=2")).await;
        assert_eq!(skills["Result"], "Success", "{skills}");
        let saved = call(&s, player, "guild_arena/get_guild_arena_deck",
            &format!("SeasonIndex={season}")).await;
        assert_eq!(saved["DeckInfos"][0]["SkillSlotIndices"], json!([0, 2]));
        assert_eq!(
            call(
                &s,
                player,
                "guild_arena/apply_guild_arena",
                &format!("SessionIndex={season}")
            )
            .await["Result"],
            "Success"
        );
    }
    let entry=format!("SessionIndex={season}&EnemyGuildId={enemy}&EnemyAccountId={}&EnemyDeckIndex=1&HeroIndices=[1]",n(&v["UserInfo"],"AccountId"));
    let start = call(&s, &u, "guild_arena/match_guild_arena", &entry).await;
    assert_eq!(start["Result"], "Success", "{start}");
    assert_eq!(
        call(&s, &u, "guild_arena/match_guild_arena", &entry).await,
        start
    );
    let result = call(
        &s,
        &u,
        "guild_arena/set_guild_arena_match_result",
        "Win=1&PlayTime=10&AliveHeroIndices=[1]",
    )
    .await;
    assert_eq!(result["Result"], "Success", "{result}");
    assert_ne!(
        call(&s, &u, "guild_arena/set_guild_arena_match_result", "Win=1").await["Result"],
        "Success"
    );
    let rank = call(
        &s,
        &u,
        "guild_arena/get_guild_arena_ranker",
        &format!("SeasonIndex={season}&PageNo=0"),
    )
    .await;
    assert_eq!(rank["MyRankerInfo"]["GuildId"], g);
    assert_eq!(rank["MyRankerInfo"]["SessionScore"], 1);
    let records = call(
        &s,
        &u,
        "guild_arena/get_guild_arena_member_record",
        &format!("SessionIndex={season}&PageNo=0"),
    )
    .await;
    assert_eq!(records["MemberRecords"].as_array().unwrap().len(), 1);
    assert_eq!(
        records["MemberRecords"][0]["LeftTeam"]["AccountId"],
        u["UserInfo"]["AccountId"]
    );
    let old_start = arena::season(&s).1;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut s.tables).arena_guild).rules
        ["SeasonEpoch"] = json!(time(old_start - season * 7 * 86400));
    let _ = login(&s, "attacker").await;
    let _ = login(&s, "attacker").await;
    let count: i64 =
        crate::db::query_scalar("SELECT COUNT(*) FROM mails WHERE title='Guild arena season reward'")
            .fetch_one(&s.db)
            .await
            .unwrap();
    assert_eq!(count, 1);
    let history = call(
        &s,
        &login(&s, "attacker").await,
        "guild_arena/get_guild_arena_ranker_record",
        &format!("SeasonIndex={season}&PageNo=0"),
    )
    .await;
    assert_eq!(history["RankerRecords"][0]["Win"], 1);
}

#[tokio::test]
async fn arena_pages_and_reward_rollover_are_persistent() {
    let s = setup().await;
    let u = login(&s, "rollover").await;
    let a = n(&u["UserInfo"], "AccountId");
    let first = call(&s, &u, "match/get_match_ranker", "StartRank=0&EndRank=0").await;
    assert_eq!(first["MatchRankers"].as_array().unwrap().len(), 1);
    assert_eq!(first["MatchRankers"][0]["UserInfo"]["AccountId"], a);
    assert!(
        call(&s, &u, "match/get_match_ranker", "StartRank=1&EndRank=1").await["MatchRankers"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    {
        let mut db = s.db.acquire().await.unwrap();
        put(
            &mut db,
            a,
            "arena_daily",
            now() / 86400 - 1,
            &json!({"Day":time(now()-86400)[..10],"Rank":1,"TierIndex":70}),
        )
        .await
        .unwrap();
        crate::db::query(
            "INSERT INTO arena_scores(account,kind,season,score,wins) VALUES($1,0,$2,1100,1)",
        )
        .bind(a)
        .bind(arena::season(&s).0 - 1)
        .execute(&mut *db)
        .await
        .unwrap();
    }
    login(&s, "rollover").await;
    login(&s, "rollover").await;
    let count: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM mails WHERE sender='Arena'")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(count, 2);
    let mails: Vec<(String, String)> = crate::db::query_as(
        "SELECT reward_items,reward_currencies FROM mails WHERE sender='Arena'",
    ).fetch_all(&s.db).await.unwrap();
    for (items, currencies) in mails {
        assert!(parse::<Value>(&items).unwrap().as_array().unwrap().iter()
            .all(|item| !crate::models::item::disabled_reward(n(item,"ItemIndex") as i32)));
        assert!(!parse::<Value>(&currencies).unwrap().as_array().unwrap().is_empty());
    }
}

#[tokio::test]
async fn conquest_registration_and_native_session_are_available() {
    let mut s = setup().await;
    // Week 41 after the calendar epoch is the server's first season week.
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut s.tables).arena_guild).rules["GuildConquestTestTime"]=json!(1767628800+41*604800+3600);
    let u = login(&s, "suppression").await;
    create(&s, &u, "Conquest", 1).await;
    let info = call(&s, &u, "guild_suppress/get_guild_suppress_session_info", "").await;
    assert_eq!(info["GuildSuppressSessionInfo"]["State"], "Apply");
    assert_eq!(info["GuildSuppressApplied"], false);
    assert_eq!(info["GuildSuppressPlayInfos"].as_array().unwrap().len(),3);
    assert_eq!(info["GuildSuppressPlayInfos"][0]["MonsterHp0"],100001423152872_i64);
    let definitions = info["SPRKConquestSessionDefinitions"].as_array().unwrap();
    // The first season week also sends season 0, the previous week's season.
    assert_eq!(definitions.len(), 16, "every week of seasons 0 and 1");
    let definition = &definitions[8];
    assert_eq!(definition["SessionIndex"], 10041);
    assert_eq!(definition["SeasonIndex"], 1);
    assert_eq!(definition["ViewRankSeason"], 1);
    assert_eq!(definition["GlobalApplyStart"], "2026-10-19 16:00:00");
    assert_eq!(definition["GlobalApplyEnd"], info["GuildSuppressSessionInfo"]["ApplyEndTime"]);
    assert_eq!(definition["GlobalBattleStart"], info["GuildSuppressSessionInfo"]["BattleStartedTime"]);
    assert_eq!(definition["GlobalBattleEnd"], info["GuildSuppressSessionInfo"]["BattleEndTime"]);
    assert_eq!(definition["SuppressDungeonIndex"], s.tables.arena_guild.rows("GuildSuppressRotation")[0]["SuppressDungeonIndex"]);
    assert_eq!(definition["Level"], json!([1,2,3]));
    assert_eq!(definition["SingleLevel"], json!([101,102,103]));
    assert_eq!(
        call(&s, &u, "guild_suppress/apply_guild_suppress", "").await["Result"],
        "Success"
    );
    assert_eq!(call(&s,&u,"guild_suppress/get_guild_suppress_session_info","").await["GuildSuppressApplied"],true);
    assert_eq!(call(&s,&u,"guild_suppress/apply_guild_suppress","").await["Result"],"AlreadyApplied");
    // Weekly rollover remains unbounded on the server; archived requests also
    // carry their definitions so the client never needs a generated table row.
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut s.tables).arena_guild).rules["GuildConquestTestTime"]=json!(1767628800+44*604800+3600);
    let later = call(&s, &u, "guild_suppress/get_guild_suppress_session_info", "SessionIndex=10041").await;
    let definitions = later["SPRKConquestSessionDefinitions"].as_array().unwrap();
    assert_eq!(definitions.iter().map(|v|n(v,"SessionIndex")).collect::<Vec<_>>(), (10041..10049).collect::<Vec<_>>(), "the requested week shares the current season");
    assert_eq!(definitions[3]["GlobalApplyStart"], "2026-11-09 16:00:00");
    assert_eq!(definitions[3]["GlobalApplyEnd"], later["GuildSuppressSessionInfo"]["ApplyEndTime"]);
}

#[tokio::test]
async fn portal_guild_raid_polling_without_membership_is_empty() {
    let s = setup().await;
    let u = login(&s, "portal_no_guild").await;
    for _ in 0..2 {
        let list = call(&s, &u, "guild_raid/get_guild_raid_list", "").await;
        assert_eq!(list["Result"], "Success", "{list}");
        assert_eq!(list["GuildRaidInfos"], json!([]));
        // Native RequestGuildRaidInfo chains this request after the raid list.
        let scores = call(&s, &u, "guild_raid/get_guild_raid_member_score_list", "").await;
        assert_eq!(scores["Result"], "Success", "{scores}");
        assert_eq!(scores["GuildRaidMemberTotalScores"], json!([]));
    }
    let denied = call(&s, &u, "guild_raid/ping_guild_raid", "").await;
    assert_ne!(denied["Result"], "Success", "{denied}");
    let count: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM community_state WHERE kind='guild_raid'")
        .fetch_one(&s.db).await.unwrap();
    assert_eq!(count, 0);
    create(&s, &u, "Portal", 1).await;
    let list = call(&s, &u, "guild_raid/get_guild_raid_list", "").await;
    assert_eq!(list["Result"], "Success", "{list}");
    assert!(!list["GuildRaidInfos"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn arena_ranks_are_zero_based_and_pages_keep_first_player() {
    let s = setup().await;
    let first = login(&s, "rank-first").await;
    let second = login(&s, "rank-second").await;
    for (user, rank) in [(&first, 0), (&second, 1)] {
        let info = call(&s, user, "match/get_match_rank", "").await;
        assert_eq!(info["RankResult"]["TotalRank"], rank, "{info}");
        assert_eq!(info["BattleInfo"]["TierRank"], rank);
        let page = call(&s, user, "match/get_match_ranker", &format!("StartRank={rank}&EndRank={rank}")).await;
        assert_eq!(page["MatchRankers"].as_array().unwrap().len(), 1);
        assert_eq!(page["MatchRankers"][0]["Rank"], rank);
        assert_eq!(page["MatchRankers"][0]["AccountId"], user["UserInfo"]["AccountId"]);
    }
    let registered = call(&s, &second, "match/register_match", "ArenaType=Normal&HeroIndices=1&LeaderHeroIndex=1").await;
    assert_eq!(registered["AccountInfo"]["Rank"], 1);
}

/// Hero Info 3B: Honor/inspection snapshots carry position 11 (wedding ring)
/// as EquipItemInfo11; an empty ring position stays null like other parts.
#[tokio::test]
async fn cached_hero_snapshot_carries_ring_slot_eleven() {
    let s = setup().await;
    let u = login(&s, "ring-snapshot").await;
    let a = n(&u["UserInfo"], "AccountId");
    let mut db = s.db.acquire().await.unwrap();
    let empty = cached_hero(&mut db, a, 1).await.unwrap();
    assert!(empty["EquipItemInfo11"].is_null(), "{}", empty["EquipItemInfo11"]);
    let ring = crate::db::query_scalar::<i64>("INSERT INTO equip_items(account_id,item_index) VALUES($1,50001) RETURNING slot_index").bind(a).fetch_one(&mut *db).await.unwrap();
    crate::db::query("UPDATE heroes SET equip_item_slot_index_11=$1 WHERE account_id=$2 AND hero_index=$3").bind(ring).bind(a).bind(1).execute(&mut *db).await.unwrap();
    let hero = cached_hero(&mut db, a, 1).await.unwrap();
    assert_eq!(hero["EquipItemSlotIndex11"], ring);
    assert_eq!(hero["EquipItemInfo11"]["SlotIndex"], ring);
    assert_eq!(hero["EquipItemInfo11"]["ItemIndex"], 50001);
    for part in 1..=10 {
        let key = format!("EquipItemInfo{part}");
        assert_eq!(hero[&key], empty[&key], "{key} changed");
    }
}

/// Hero Info 5B: Hero 1 is a wife (sprk_home Married), the only check the reward makes.
async fn wed_hero_one(s:&AppState,u:&Value)->i64 {
    let a=n(&u["UserInfo"],"AccountId");
    let mut db=s.db.acquire().await.unwrap();
    crate::api::extensions::put(&mut db,a,"sprk_home",1,&json!({"Married":true})).await.unwrap();
    a
}
async fn crystals(s:&AppState,a:i64)->i64 {
    crate::db::query_scalar("SELECT COALESCE(SUM(count),0) FROM items WHERE account_id=$1 AND item_index=$2")
        .bind(a).bind(crate::tables::wedding_rings::MATERIAL).fetch_one(&s.db).await.unwrap()
}
/// A Guild Raid attack that hurt the boss pays one Linh hồn tình yêu kết tinh when a wife
/// fought; a second ending of the same run is refused and pays nothing.
#[tokio::test]
async fn guild_raid_attack_with_a_wife_gives_one_crystal_once() {
    let s = setup().await;
    let u = login(&s, "raid-wife").await;
    create(&s, &u, "RaidWife", 1).await;
    let a = wed_hero_one(&s, &u).await;
    let invoke = |path: &str, args: &str| {
        let s = s.clone();
        let body = Bytes::from(format!("SessionKey={}&{args}", u["UserInfo"]["SessionKey"].as_str().unwrap()));
        let path = path.to_owned();
        async move { super::super::battle::execute_request(&s, &path, body).await.unwrap() }
    };
    let first = invoke("campaign/begin_campaign", "ChapterIndex=6002&DungeonIndex=1&DungeonDifficulty=1&HeroIndices=[1]").await;
    assert_eq!(first["Result"], "Success", "{first}");
    // Time ran out (Completed=false) with the boss hurt: 1,000 damage.
    let creatures = json!([{"Index":"900","Key":"900_0_1","TeamId":"1","Hp":"53372401134"}]).to_string();
    let encoded = serde_urlencoded::to_string([("CreatureInfoString", creatures)]).unwrap();
    let end = format!("ChapterIndex=6002&DungeonIndex=1&DungeonDifficulty=1&Completed=false&TotalDamage=1000&{encoded}");
    let result = invoke("campaign/end_campaign", &end).await;
    assert_eq!(result["Result"], "Success", "{result}");
    assert_eq!(result["GuildRaidMemberTotalScoreInfo"]["Score"], 1000);
    assert!(result["ItemResults"].as_array().unwrap().iter().any(|i| n(i, "ItemIndex") == i64::from(crate::tables::wedding_rings::MATERIAL) && n(i, "NewCount") == 1), "{result}");
    assert_eq!(crystals(&s, a).await, 1);
    assert_ne!(invoke("campaign/end_campaign", &end).await["Result"], "Success");
    assert_eq!(crystals(&s, a).await, 1);
}
