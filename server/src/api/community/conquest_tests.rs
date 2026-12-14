use super::*;
use super::tests::{setup, login, call, create};
fn clock(s: &mut AppState, offset: i64) {
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut s.tables).arena_guild).rules["GuildConquestTestTime"]=json!(1767628800+offset);
}
async fn battle(s:&AppState,u:&Value,path:&str,args:&str)->Value {
    crate::api::battle::execute_request(s,path,Bytes::from(format!("SessionKey={}&{args}",u["UserInfo"]["SessionKey"].as_str().unwrap())))
        .await.unwrap()
}
/// A first result as its retry replays it: gear levels and Team Level buffs
/// that the first one synchronized are not synchronized again.
fn replayed(first:&Value)->Value {
    let mut v=first.clone();
    for key in ["ReservedUpdatedEquipItemInfos","ReserveTeamLevelBuffInfos"] { v.as_object_mut().unwrap().remove(key); }
    v
}
fn begin(level:i64)->String { format!("ChapterIndex=9900&DungeonIndex={level}&DungeonDifficulty=0&RaidIndex=90001&RaidLevel={level}&HeroIndices=[1]") }
fn ending(level:i64,hp:i64,damage:i64,win:bool)->String {
    let boss=if level==101 {11301} else if level==102 {8803} else {8801};
    let creatures=json!([{"Index":1,"TeamId":0,"Hp":"1","GivedDamage":damage.to_string(),"Key":"1_0_0"},
        {"Index":boss,"TeamId":1,"Hp":hp.to_string(),"GivedDamage":damage.to_string(),"Key":format!("{boss}_0_1")}]);
    format!("ChapterIndex=9900&DungeonIndex={level}&DungeonDifficulty=0&Completed={win}&Star={}&AliveHeroIndices=[1]&CreatureInfoString={}",
        if win {3}else{0},urlencoding::encode(&creatures.to_string()))
}
async fn prepared()->(AppState,Value,i64) {
    let mut s=setup().await;clock(&mut s,3600);
    let u=login(&s,"conquest-gameplay").await;let g=create(&s,&u,"ConquestTest",1).await;
    assert_eq!(call(&s,&u,"guild_suppress/apply_guild_suppress","").await["Result"],"Success");
    clock(&mut s,50*3600);(s,u,g)
}
#[tokio::test]
async fn conquest_defeat_records_damage_consumes_keys_and_retries_are_idempotent() {
    let (s,u,_)=prepared().await;
    let start=battle(&s,&u,"campaign/begin_campaign",&begin(101)).await;
    assert_eq!(start["Result"],"Success","{start}");
    assert_eq!(start["StaminaResult"]["NewValue"],0);
    let hp=n(&start["GuildSuppressInfo"],"MonsterHp0");
    assert_eq!(start["GuildSuppressInfo"]["Level"],101);
    assert_eq!(battle(&s,&u,"campaign/begin_campaign",&begin(101)).await,start);
    let end=battle(&s,&u,"campaign/end_campaign",&ending(101,hp-12345,12345,false)).await;
    assert_eq!(end["Result"],"Success","{end}");
    assert_eq!(end["GuildSuppressScoreInfo"]["TotalDamage"],12345);
    assert_eq!(end["GuildSuppressPlayInfo"]["MonsterHp0"],hp-12345);
    assert_eq!(end["StaminaResult"]["NewValue"],0);
    assert_eq!(battle(&s,&u,"campaign/end_campaign",&ending(101,hp-12345,12345,false)).await,replayed(&end));
    let board=call(&s,&u,"guild_suppress/get_guild_suppress_status_board","").await;
    assert_eq!(board["GuildSuppressGroupRankerInfos"][0]["Score"],12345);
    assert_eq!(board["GuildSuppressStatusBoardInfos"][0]["GuildSuppressMemberPlayHistorys"].as_array().unwrap().len(),1);
    assert_ne!(battle(&s,&u,"campaign/begin_campaign",&begin(101)).await["Result"],"Success");
}
#[tokio::test]
async fn conquest_boss_kill_mails_once_and_final_boss_uses_native_boss_damage() {
    let (mut s,u,g)=prepared().await;
    let start=battle(&s,&u,"campaign/begin_campaign",&begin(101)).await;
    assert_eq!(start["Result"],"Success","{start}");
    let hp=n(&start["GuildSuppressInfo"],"MonsterHp0");
    let kill=battle(&s,&u,"campaign/end_campaign",&ending(101,0,hp,true)).await;
    assert_eq!(kill["Result"],"Success","{kill}");assert_eq!(kill["GuildSuppressPlayInfo"]["MonsterHp0"],-1);
    assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM mails WHERE title='Guild Conquest boss defeated'").fetch_one(&s.db).await.unwrap(),1);
    assert_eq!(battle(&s,&u,"campaign/end_campaign",&ending(101,0,hp,true)).await,replayed(&kill));
    clock(&mut s,74*3600);
    assert_ne!(battle(&s,&u,"campaign/begin_campaign",&begin(101)).await["Result"],"Success");
    let start=battle(&s,&u,"campaign/begin_campaign",&begin(103)).await;assert_eq!(start["Result"],"Success","{start}");
    let hp=n(&start["GuildSuppressInfo"],"MonsterHp0");
    let end=battle(&s,&u,"campaign/end_campaign",&ending(103,hp,654321,false)).await;
    assert_eq!(end["Result"],"Success","{end}");assert_eq!(end["GuildSuppressScoreInfo"]["TotalDamage"],654321);
    assert_eq!(end["GuildSuppressPlayInfo"]["MonsterHp0"],hp);
    clock(&mut s,7*86400+3600);
    let refreshed=call(&s,&u,"guild_suppress/get_guild_suppress_session_info","").await;
    assert_eq!(refreshed["GuildSuppressSessionInfo"]["SessionIndex"],10001);assert_eq!(refreshed["GuildSuppressPlayInfos"][0]["TotalDamage"],0);
    call(&s,&u,"guild_suppress/get_guild_suppress_session_info","").await;
    assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM mails WHERE title='Guild Conquest session reward'").fetch_one(&s.db).await.unwrap(),1);
    // Rank 1: 1,000 base Conquest Points + 1,000 x 100% participation, credited once.
    let points=||crate::db::query_scalar::<i64>("SELECT json_extract(data,'$.SuppressPoint') FROM community_state WHERE kind='guild' AND owner=$1 AND idx=0").bind(g);
    assert_eq!(points().fetch_one(&s.db).await.unwrap(),2000);
    login(&s,"conquest-gameplay").await;
    assert_eq!(points().fetch_one(&s.db).await.unwrap(),2000);
}
#[tokio::test]
async fn conquest_invalid_requests_do_not_spend_or_score() {
    let (s,u,g)=prepared().await;
    let wrong=begin(101).replace("RaidIndex=90001","RaidIndex=80001");
    assert_ne!(battle(&s,&u,"campaign/begin_campaign",&wrong).await["Result"],"Success");
    assert_eq!(call(&s,&u,"guild_suppress/get_guild_suppress_session_info","").await["StaminaResult"]["NewValue"],2);
    let start=battle(&s,&u,"campaign/begin_campaign",&begin(101)).await;let hp=n(&start["GuildSuppressInfo"],"MonsterHp0");
    assert_ne!(battle(&s,&u,"campaign/end_campaign",&ending(101,hp+1,10,false)).await["Result"],"Success");
    assert_eq!(call(&s,&u,"guild_suppress/get_guild_suppress_status_board","").await["GuildSuppressGroupRankerInfos"][0]["Score"],0);
    crate::db::query("DELETE FROM guild_members WHERE guild_id=$1").bind(g).execute(&s.db).await.unwrap();
    assert_ne!(battle(&s,&u,"campaign/end_campaign",&ending(101,hp-1,1,false)).await["Result"],"Success");
    assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM guild_battle_scores WHERE kind='suppress'").fetch_one(&s.db).await.unwrap(),0);
}
#[test]
fn conquest_calendar_matches_archived_weekly_boundaries() {
    assert_eq!(super::conquest::calendar_for_test(1767628800),vec![(10000,"Apply"),(10000,"ApplyEnded"),(10000,"Battle"),(10000,"Ended"),(10001,"Apply")]);
}
// The first season week is 41 weeks after the calendar epoch (session 10041).
const SEASON_ONE:i64=41*7*86400;
#[tokio::test]
async fn conquest_seasons_group_eight_weeks_and_rotate_archived_bans() {
    let mut s=setup().await;clock(&mut s,SEASON_ONE+2*7*86400+3600);
    let u=login(&s,"conquest-seasons").await;create(&s,&u,"CqSeason",1).await;
    // The third season week is Season 1, Round 3.
    let info=call(&s,&u,"guild_suppress/get_guild_suppress_session_info","").await;
    assert_eq!(info["GuildSuppressBanInfo"],json!({"SeasonIndex":1,"SessionIndex":10043}));
    assert_eq!(info["GuildSuppressSeasonInfo"]["SeasonIndex"],1);
    // Season 0 (weeks before the first season) is also sent as the previous week's season.
    let definitions:Vec<Value>=info["SPRKConquestSessionDefinitions"].as_array().unwrap().iter()
        .filter(|v|v["SeasonIndex"]==1).cloned().collect();
    // The ban list shows one row per week of the season, each with its own bans.
    assert_eq!(definitions.len(),8);
    let mut bans=BTreeSet::new();
    for (week,definition) in definitions.iter().enumerate() {
        assert_eq!(definition["SessionIndex"],10041+week as i64);assert_eq!(definition["SeasonIndex"],1);
        assert_eq!(definition["ViewSession"],week as i64+1);assert_eq!(definition["PortalViewSession"],week as i64+1);
        for dungeon in definition["SuppressDungeonIndex"].as_array().unwrap() {
            let dungeon=s.tables.arena_guild.find("GuildSuppressDungeon",&[("Index",dungeon.as_i64().unwrap())]).unwrap();
            assert!(s.tables.arena_guild.find("BanRule",&[("Index",n(dungeon,"BanIndex"))]).is_some());
            bans.insert(n(dungeon,"BanIndex"));
        }
    }
    // Archived season 3 had seven weeks; season 4 opened with week one's bans again.
    assert_eq!(bans.len(),21);
    // Round 1 replays the first archived three-boss week.
    let rotation=s.tables.arena_guild.rows("GuildSuppressRotation").to_vec();
    assert_eq!(rotation.len(),247);assert_eq!(rotation[0]["SourceSeasonIndex"],3);
    assert_eq!(definitions[0]["SuppressDungeonIndex"],rotation[0]["SuppressDungeonIndex"]);
    assert_eq!(definitions[7]["GlobalBattleEnd"],json!(time(1767628800+SEASON_ONE+8*7*86400-3600-1)));
    // Week nine starts season 2; the previous season stays available for history.
    clock(&mut s,SEASON_ONE+8*7*86400+3600);
    let next=call(&s,&u,"guild_suppress/get_guild_suppress_session_info","").await;
    assert_eq!(next["GuildSuppressBanInfo"],json!({"SeasonIndex":2,"SessionIndex":10049}));
    let sessions:Vec<i64>=next["SPRKConquestSessionDefinitions"].as_array().unwrap().iter().map(|v|n(v,"SessionIndex")).collect();
    assert_eq!(sessions,(10041..10057).collect::<Vec<_>>());
    // The archived rotation repeats after its last week.
    clock(&mut s,SEASON_ONE+247*7*86400+3600);
    let wrapped=call(&s,&u,"guild_suppress/get_guild_suppress_session_info","").await;
    let week=wrapped["SPRKConquestSessionDefinitions"].as_array().unwrap().iter().find(|v|v["SessionIndex"]==10041+247).unwrap().clone();
    assert_eq!(week["SuppressDungeonIndex"],definitions[0]["SuppressDungeonIndex"]);
}
#[tokio::test]
async fn conquest_entry_enforces_the_current_weeks_bans() {
    let mut s=setup().await;
    let code=s.tables.battle.find("BattleHero",&[("Index",1)]).unwrap()["CodeName"].as_str().unwrap().to_string();
    let rotation=s.tables.arena_guild.rows("GuildSuppressRotation").to_vec();
    let banned=|week:usize,level:usize| {
        let dungeon=s.tables.arena_guild.find("GuildSuppressDungeon",&[("Index",rotation[week]["SuppressDungeonIndex"][level-1].as_i64().unwrap())]).unwrap();
        let rule=s.tables.arena_guild.find("BanRule",&[("Index",n(dungeon,"BanIndex"))]).unwrap();
        rule["BanValue2"].as_str().unwrap().split(',').any(|v|v==code)
    };
    let (week,level)=(0..rotation.len()).flat_map(|w|(1..=3).map(move|l|(w,l))).find(|&(w,l)|banned(w,l)).expect("Hero 1 is banned in some archived week");
    let allowed=(0..rotation.len()).find(|&w|w!=week && !banned(w,level)).unwrap();
    let u=login(&s,"conquest-bans").await;create(&s,&u,"CqBans",1).await;
    for (target,expected) in [(week,false),(allowed,true)] {
        clock(&mut s,SEASON_ONE+target as i64*7*86400+3600);
        assert_eq!(call(&s,&u,"guild_suppress/apply_guild_suppress","").await["Result"],"Success");
        clock(&mut s,SEASON_ONE+target as i64*7*86400+50*3600);
        let start=battle(&s,&u,"campaign/begin_campaign",&begin(100+level as i64)).await;
        assert_eq!(start["Result"]=="Success",expected,"week {target}, boss {level}: {start}");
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
/// A Conquest attack that hurt the boss pays one Linh hồn tình yêu kết tinh when a wife
/// fought, even when time ran out; its retry replays the saved reply without paying again.
#[tokio::test]
async fn conquest_attack_with_a_wife_gives_one_crystal_once() {
    let (s,u,_)=prepared().await;
    let a=wed_hero_one(&s,&u).await;
    let start=battle(&s,&u,"campaign/begin_campaign",&begin(101)).await;
    assert_eq!(start["Result"],"Success","{start}");
    let hp=n(&start["GuildSuppressInfo"],"MonsterHp0");
    let end=battle(&s,&u,"campaign/end_campaign",&ending(101,hp-12345,12345,false)).await;
    assert_eq!(end["Result"],"Success","{end}");
    assert!(end["ItemResults"].as_array().unwrap().iter().any(|i| n(i,"ItemIndex")==i64::from(crate::tables::wedding_rings::MATERIAL) && n(i,"NewCount")==1),"{end}");
    assert_eq!(crystals(&s,a).await,1);
    assert_eq!(battle(&s,&u,"campaign/end_campaign",&ending(101,hp-12345,12345,false)).await,replayed(&end));
    assert_eq!(crystals(&s,a).await,1);
}
/// Without a wife in the party a Conquest attack pays no crystal.
#[tokio::test]
async fn conquest_attack_without_a_wife_gives_no_crystal() {
    let (s,u,_)=prepared().await;
    let a=n(&u["UserInfo"],"AccountId");
    let start=battle(&s,&u,"campaign/begin_campaign",&begin(101)).await;
    let hp=n(&start["GuildSuppressInfo"],"MonsterHp0");
    let end=battle(&s,&u,"campaign/end_campaign",&ending(101,hp-12345,12345,false)).await;
    assert_eq!(end["Result"],"Success","{end}");
    assert_eq!(crystals(&s,a).await,0);
}
