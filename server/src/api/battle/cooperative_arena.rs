//! Arena uses the same authenticated native worker and ordered-log transport.
use super::*;
use crate::api::community::arena::online;

pub(crate) async fn arena_worker(s:&AppState)->Option<String> {
    s.conquest.pick_worker(Placement::Live,|w|w.arena_version>=1).await.map(|(id,_,_)|id)
}

pub(crate) fn create_arena(s:&AppState,worker:String,info:Value) {
    let uid=number(&info,"Uid");
    let id=format!("arena:{uid}");
    let members=info["AccountInfos"].as_array().unwrap().iter().map(|v|number(&v["UserInfo"],"AccountId")).collect::<Vec<_>>();
    // ArenaContext.GetDifficulty hardcodes Easy (0). Normal (1) selects the
    // PvE DefeatAllEnemy rules instead of Victory's MoreCreatureAlive rules,
    // changing combat state and ending the worker while the replay still fights.
    let mut payload=json!({"RunId":id,"ArenaMatch":true,"MatchUid":uid,"MatchInfo":info,"BossHp":0,"BossIndex":0,"Seed":rand::random::<u32>()%i32::MAX as u32,
        "Simulation":{"Uid":uid.to_string(),"ChapterIndex":info["ChapterIndex"],"DungeonIndex":info["DungeonIndex"],"DungeonDifficulty":0,"RepeatCount":1,"RemainCount":1,"AccountInfos":info["AccountInfos"]}});
    if info["ArenaType"]=="BanPick" {payload["Draft"]=honor::initial(&members);}
    s.conquest.runs.insert(id.clone(),Arc::new(Mutex::new(Run{id,worker,master:members[0],room:0,members,payload,
        entered:BTreeSet::new(),ready:BTreeSet::new(),sent:BTreeSet::new(),departed:BTreeSet::new(),offline:BTreeSet::new(),cancelled:BTreeSet::new(),
        disconnect_cutoffs:Default::default(),logs:vec![],pending_actions:vec![],result:None,started:false,wave_started:false,prepared:false,created:now(),time_ms:0})));
}

pub(super) async fn charge(s:&AppState,run:&Run)->Result<()> {
    let mut db=crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *db, run.master).await?;
    crate::postgres::lock_arena_queue(&mut *db).await?;
    online::charge(&mut db,s,number(&run.payload,"MatchUid")).await?;
    db.commit().await?;
    Ok(())
}

pub(super) fn player_result(run:&Run,a:i64,result:&Value)->Value {
    if run.payload["ArenaMatch"]!=true {return result.clone();}
    let alive=result["Creatures"].as_array().into_iter().flatten().filter(|v|number(v,"AccountId")==a && number(v,"Hp")>0)
        .map(|v|json!(number(v,"Index"))).collect::<Vec<_>>();
    json!({"Win":number(result,"WinnerAccountId")==a,"Star":0,"Dropped":result["Canceled"]==true || result["GiveUp"]==true,
        "KillCount":{},"AliveHeroIndices":alive,"MaxWaveIndex":1})
}

pub(super) async fn finish(s:&AppState,run:&mut Run,body:&Value,give_up:Option<i64>)->Result<()> {
    if run.result.is_some() {return Ok(());}
    let winner = if let Some(loser)=give_up {
        *run.members.iter().find(|v|**v!=loser).ok_or_else(||rule("WrongMember"))?
    } else {
        // A native time-limit draw is cancelled without score/reward changes.
        if body["Winner"].as_str().is_some_and(|v|!matches!(v,"Left"|"Right")) {return cancel(s,run).await;}
        run.members[if body["Win"]==true {0}else{1}]
    };
    let uid=number(&run.payload,"MatchUid");
    let mut db=crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *db, run.master).await?;
    crate::postgres::lock_arena_queue(&mut *db).await?;
    let valid:bool=crate::db::query_scalar("SELECT count(*)=2 FROM arena_runs WHERE status='battle' AND json_extract(data,'$.OnlineMatchUid')=$1 AND json_extract(data,'$.Season')=$2")
        .bind(uid).bind(crate::api::community::arena::season(s).0).fetch_one(&mut *db).await?;
    if !valid {
        drop(db);
        if sync_finished(s,run).await? {return Ok(());}
        return cancel(s,run).await;
    }
    online::finish(&mut db,s,uid,winner,body,give_up).await?;
    save_history(&mut db,s,run,winner,body,give_up.is_some()).await?;
    db.commit().await?;
    run.result=Some(json!({"WinnerAccountId":winner,"Creatures":body["Creatures"],"GiveUp":give_up.is_some()}));
    // ArenaContext waits for the replay to finish after BattleResultNot. Do
    // not wait for a post-wave heartbeat: the native play loop can stop those
    // at the end, leaving an otherwise settled match frozen on screen.
    let delivered=notify_result(s,run,run.result.as_ref().unwrap());
    run.sent.extend(delivered);
    if give_up.is_some() {
        let _=s.conquest.send_worker(&run.worker,"WorkerCancel",json!({"RunId":run.id})).await;
    }
    Ok(())
}

/// The transport already retains the trusted worker's native BaseBattleLogs.
/// On forfeit freeze that prefix here, before cancelling the worker, and append
/// the native terminal event so playback ends even though heroes remain alive.
fn forfeit_logs(run:&Run,winner:i64)->String {
    use base64::Engine;
    let (time,count)=forfeit_cutoff(run,winner);
    let mut logs:Vec<Value>=run.logs.iter().take(count).filter(|(name,_)|name=="BattleLogNot")
        .flat_map(|(_,packet)|packet["BattleLogs"].as_array().into_iter().flatten().cloned()).collect();
    if !run.started || logs.is_empty() {return String::new();}
    // Match BattleLogContainer.GetAllBattleLogList's sequence ordering.
    logs.sort_by_key(|v|number(v,"No"));
    if !logs.iter().any(|v|v["Type"]=="WaveEnd") {
        let no=logs.last().map(|v|number(v,"No")+1).unwrap_or(0);
        logs.push(json!({"No":no.to_string(),"GlobalTimeMs":time.to_string(),"Type":"WaveEnd",
            "Data":json!({"winner":if winner==run.members[0]{"Left"}else{"Right"},"_winDecider":"MoreCreatureAlive","_withdraw":"True"}).to_string()}));
    }
    let bytes=serde_json::to_vec(&logs).expect("native log JSON");
    // Build 1558 uses the legacy LZ4Stream framing (varint flags, original
    // length, compressed length), rather than the newer LZ4 frame format.
    fn varint(out:&mut Vec<u8>,mut value:usize) {
        while value>=128 {out.push((value as u8 & 127)|128);value>>=7;}
        out.push(value as u8);
    }
    let mut framed=Vec::new();
    for block in bytes.chunks(1024*1024) {
        let compressed=lz4_flex::block::compress(block);
        let smaller=compressed.len()<block.len();
        varint(&mut framed,usize::from(smaller));varint(&mut framed,block.len());
        if smaller {varint(&mut framed,compressed.len());framed.extend(compressed);} else {framed.extend(block);}
    }
    base64::engine::general_purpose::STANDARD.encode(framed)
}

fn forfeit_cutoff(run:&Run,winner:i64)->(i64,usize) {
    run.members.iter().find(|a|**a!=winner).and_then(|a|run.disconnect_cutoffs.get(a)).copied()
        .unwrap_or((run.time_ms,run.logs.len()))
}

async fn save_history(db:&mut DbConn,s:&AppState,run:&Run,winner:i64,body:&Value,forfeit:bool)->Result<()> {
    let friendly:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM arena_runs WHERE json_extract(data,'$.OnlineMatchUid')=$1 AND json_extract(data,'$.DuelType')=1)")
        .bind(number(&run.payload,"MatchUid")).fetch_one(&mut *db).await?;
    if let Some(accounts)=run.payload["Simulation"]["AccountInfos"].as_array().filter(|_|!friendly) {
        let logs=if forfeit {forfeit_logs(run,winner)} else {body["ReplayLogs"].as_str().unwrap_or("").to_owned()};
        crate::api::services::records::arena_history(db,s,run.master,
            if run.payload["MatchInfo"]["ArenaType"]=="BanPick"{1}else{0},accounts,&run.members,
            winner==run.members[0],if forfeit{forfeit_cutoff(run,winner).0}else{number(body,"TimeMs")},&logs).await?;
    }
    Ok(())
}

fn notify_result(s:&AppState,run:&Run,result:&Value)->BTreeSet<i64> {
    let mut delivered=BTreeSet::new();
    for a in &run.members {
        if let Some(peer)=s.conquest.peers.get(a) {
            if peer.run==run.id && s.conquest.deliver(&peer,"BattleResultNot",player_result(run,*a,result)) {
                delivered.insert(*a);
            }
        }
    }
    delivered
}

pub(super) async fn depart(s:&AppState,run:&mut Run,a:i64)->Result<()> {
    if run.payload["Draft"].is_object() && !run.started {
        // Leaving an accepted draft is a forfeit. Charge once even though the
        // combat loading barrier has not been reached yet.
        charge(s,run).await?;
        return finish(s,run,&json!({"Creatures":[],"TimeMs":0}),Some(a)).await;
    }
    if !run.started {return cancel(s,run).await;}
    finish(s,run,&json!({"Creatures":[],"TimeMs":run.time_ms}),Some(a)).await
}

pub(super) async fn cancel(s:&AppState,run:&Run)->Result<()> {
    let mut db=crate::database::begin(&s.db).await?;
    crate::postgres::lock_account(&mut *db, run.master).await?;
    crate::postgres::lock_arena_queue(&mut *db).await?;
    online::cancel(&mut db,s,number(&run.payload,"MatchUid")).await?;
    db.commit().await?;
    let _=notify_result(s,run,&json!({"Canceled":true}));
    let _=s.conquest.send_worker(&run.worker,"WorkerCancel",json!({"RunId":run.id})).await;
    s.conquest.runs.remove(&run.id);
    Ok(())
}

/// Called after the HTTP cancellation transaction commits, so lock ordering
/// stays run -> DB throughout the battle transport.
pub(crate) async fn http_cancelled(s:&AppState,a:i64)->Result<()> {
    let handles:Vec<_>=s.conquest.runs.iter().map(|v|v.value().clone()).collect();
    for handle in handles {
        let mut run=handle.lock().await;
        if run.payload["ArenaMatch"]==true && run.members.contains(&a) && run.result.is_none() {
            sync_finished(s,&mut run).await?;
        }
    }
    Ok(())
}

pub(super) async fn sync_finished(s:&AppState,run:&mut Run)->Result<bool> {
    let rows:Vec<(i64,String)>=crate::db::query_as("SELECT account,data FROM arena_runs WHERE status='complete' AND json_extract(data,'$.OnlineMatchUid')=$1")
        .bind(number(&run.payload,"MatchUid")).fetch_all(&s.db).await?;
    if rows.len()!=2 {return Ok(false);}
    let mut winner=0;let mut canceled=false;
    for (a,raw) in rows {
        let data:Value=read_json(&raw)?;
        canceled |= data["End"]["MatchResult"]["Canceled"]==true;
        if data["End"]["MatchResult"]["Win"]==true {winner=a;}
    }
    if canceled {cancel(s,run).await?;} else {
        let mut db=crate::database::begin(&s.db).await?;
        save_history(&mut db,s,run,winner,&Value::Null,true).await?;
        db.commit().await?;
        run.result=Some(json!({"WinnerAccountId":winner,"Creatures":[],"GiveUp":true}));
        let delivered=notify_result(s,run,run.result.as_ref().unwrap());
        run.sent.extend(delivered);
        let _=s.conquest.send_worker(&run.worker,"WorkerCancel",json!({"RunId":run.id})).await;
    }
    Ok(true)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::api::community::tests::{setup,login,call};
    use crate::websocket::tests::{server,Client};

    async fn fixture()->(AppState,Vec<Value>,mpsc::Receiver<Packet>) {
        let s=setup().await;
        let users=vec![login(&s,"arena-live-a").await,login(&s,"arena-live-b").await,login(&s,"arena-live-c").await];
        let (tx,rx)=mpsc::channel(100);
        *s.conquest.workers.write().await=vec!(Worker{id:"arena-worker".into(),sender:tx,arena_version:1,challenge_version:0,dispatch_version:0});
        (s,users,rx)
    }

    #[tokio::test]
    async fn dispatch_duel_pair_revalidates_both_queued_rosters_without_starting_or_charging() {
        for invalid in [0,1] {
            let (s,users,mut rx)=fixture().await;
            let accounts=users.iter().map(|u|number(&u["UserInfo"],"AccountId")).collect::<Vec<_>>();
            let group=accounts[0];
            crate::db::query("INSERT INTO friendly_duels VALUES($1,$2,$3,'accepted',$4)")
                .bind(group).bind(accounts[0]).bind(accounts[1]).bind(now()+900).execute(&s.db).await.unwrap();
            let args=format!("ArenaType=Normal&DuelType=Friendly&GroupId={group}&HeroIndices=1&LeaderHeroIndex=1");
            for u in &users[..2] {assert_eq!(call(&s,u,"match/register_match",&args).await["Result"],"Success");}
            let swords:Vec<i64>=crate::db::query_scalar("SELECT sword FROM user_info ORDER BY account_id").fetch_all(&s.db).await.unwrap();
            crate::db::query("INSERT INTO battle_state VALUES($1,'dispatch',1,$2)")
                .bind(accounts[invalid]).bind(json!({"SlotIndex":1,"State":"Prepare","HeroIndices":"[1]"}).to_string()).execute(&s.db).await.unwrap();
            for u in &users[..2] {assert_eq!(call(&s,u,"match/wait_match","PlayOfflineMatch=true").await["Result"],"Canceled");}
            assert_eq!(crate::db::query_scalar::<i64>("SELECT count(*) FROM arena_runs WHERE status IN ('waiting','battle')").fetch_one(&s.db).await.unwrap(),0);
            assert!(s.conquest.runs.is_empty());assert!(rx.try_recv().is_err());
            assert_eq!(crate::db::query_scalar::<i64>("SELECT sword FROM user_info ORDER BY account_id").fetch_all(&s.db).await.unwrap(),swords);
        }
    }

    #[tokio::test]
    async fn friendly_duels_pair_only_the_invited_accounts_and_keep_tickets_and_scores() {
        let (s,users,_worker)=fixture().await;
        let a=number(&users[0]["UserInfo"],"AccountId");let b=number(&users[1]["UserInfo"],"AccountId");
        crate::db::query("INSERT INTO friendly_duels VALUES(123,$1,$2,'accepted',$3)").bind(a).bind(b).bind(now()+900).execute(&s.db).await.unwrap();
        crate::db::query("UPDATE user_info SET sword=0 WHERE account_id IN ($1,$2)").bind(a).bind(b).execute(&s.db).await.unwrap();
        register(&s,&users[2]).await;
        let entry="ArenaType=Normal&DuelType=Friendly&GroupId=123&HeroIndices=1&LeaderHeroIndex=1";
        for u in &users[..2] {assert_eq!(call(&s,u,"match/register_match",entry).await["Result"],"Success");}
        let matched=call(&s,&users[0],"match/wait_match","PlayOfflineMatch=true").await;
        assert_eq!(matched["Result"],"Success","{matched}");
        assert_eq!(matched["MatchInfo"]["AccountInfos"][1]["UserInfo"]["AccountId"],b);
        let uid=number(&matched["MatchInfo"],"Uid");let mut db=s.db.acquire().await.unwrap();
        online::charge(&mut db,&s,uid).await.unwrap();
        online::finish(&mut db,&s,uid,a,&json!({"Creatures":[],"TimeMs":1000}),None).await.unwrap();
        drop(db);
        for u in &users[..2] {
            assert_eq!(sword(&s,u).await,0);
            let result=call(&s,u,"match/get_match_result",&format!("MatchUid={uid}")).await;
            assert_eq!(result["MatchResult"]["GainedMatchScore"],0);
            assert_eq!(result["MatchResult"]["CurrencyResults"],json!([]));
        }
    }
    #[tokio::test]
    async fn queue_polls_touch_only_last_poll_and_keep_progression_cached() {
        let (s,users,_worker)=fixture().await;
        // No worker: a poll only refreshes the queue entry.
        s.conquest.workers.write().await.clear();
        register(&s,&users[0]).await;
        let a=number(&users[0]["UserInfo"],"AccountId");
        let row=|s:AppState|async move {
            crate::db::query_as::<(String,Option<i64>,i64)>("SELECT data,last_poll,(SELECT revision FROM response_revisions WHERE scope='progression' AND account=$1) FROM arena_runs WHERE account=$2 AND status='waiting'")
                .bind(a).bind(a).fetch_one(&s.db).await.unwrap()
        };
        let (data,_,revision)=row(s.clone()).await;
        crate::db::query("UPDATE arena_runs SET last_poll=last_poll-60 WHERE account=$1").bind(a).execute(&s.db).await.unwrap();
        assert_eq!(call(&s,&users[0],"match/wait_match","PlayOfflineMatch=false").await["Result"],"WaitMore");
        let (after,poll,after_revision)=row(s.clone()).await;
        assert_eq!(after,data);
        assert!(poll.unwrap()>=now()-5);
        assert_eq!(after_revision,revision);
    }
    async fn register(s:&AppState,u:&Value) {
        let out=call(s,u,"match/register_match","ArenaType=Normal&HeroIndices=1&LeaderHeroIndex=1").await;
        assert_eq!(out["Result"],"Success","{out}");
    }
    async fn pair(s:&AppState,users:&[Value])->Value {
        register(s,&users[0]).await;register(s,&users[1]).await;
        let matched=call(s,&users[0],"match/wait_match","PlayOfflineMatch=true").await;
        assert_eq!(matched["Result"],"Success","{matched}");
        matched
    }
    async fn sword(s:&AppState,u:&Value)->i64 {
        crate::db::query_scalar("SELECT sword FROM user_info WHERE account_id=$1").bind(number(&u["UserInfo"],"AccountId")).fetch_one(&s.db).await.unwrap()
    }
    async fn transport(s:&AppState,users:&[Value],matched:&Value)->(crate::websocket::tests::Server,Vec<Client>) {
        let server=server(s.clone()).await;
        let uid=number(&matched["MatchInfo"],"Uid");
        let mut clients=vec![];
        for u in users.iter().take(2) {
            let mut c=Client::connect(&server,"battle").await;
            c.send("BattleLoginReq",json!({"AccountId":u["UserInfo"]["AccountId"],"SessionKey":u["UserInfo"]["SessionKey"],"MatchUid":uid,"RequestId":1})).await;
            assert_eq!(c.recv("BattleLoginRes").await["Result"],"Success");
            clients.push(c);
        }
        (server,clients)
    }
    async fn start(_s:&AppState,clients:&mut [Client],worker:&mut mpsc::Receiver<Packet>,uid:i64) {
        for c in clients.iter_mut() {
            c.send("BattleEnterReq",json!({"RequestId":2})).await;
            assert_eq!(c.recv("BattleEnterRes").await["Result"],"Success");
        }
        let prepare=worker.recv().await.unwrap();assert_eq!(prepare.0,"WorkerPrepare");
        assert_eq!(prepare.1["ArenaMatch"],true);
        assert_eq!(prepare.1["MatchInfo"]["DungeonDifficulty"],"Easy");
        assert_eq!(prepare.1["Simulation"]["DungeonDifficulty"],0,
            "Worker must use ArenaContext's Easy ruleset, not the Normal PvE rules");
        let accounts=prepare.1["MatchInfo"]["AccountInfos"].as_array().unwrap();
        assert_eq!(accounts[0]["TeamType"],"Left");assert_eq!(accounts[1]["TeamType"],"Right");
        assert_eq!(accounts[0]["HeroInfos"],accounts[1]["HeroInfos"]); // shared hero IDs are valid on opposing teams
        for c in clients.iter_mut() {
            c.send("BattleStartReq",json!({"RequestId":3})).await;
            c.recv("BattleStartRes").await;
        }
        assert_eq!(worker.recv().await.unwrap(),("WorkerStart".into(),json!({"RunId":format!("arena:{uid}")})));
    }

    pub(in crate::api::battle::cooperative) async fn replay_prefix(s:&AppState,worker:&str,uid:i64,clients:&mut [Client]) {
        worker_packet(s,worker,"WorkerPacket",json!({"RunId":format!("arena:{uid}"),"Name":"BattleLogNot","Body":{
            "ServerTimeMs":1200,"BattleLogs":[{"No":"0","GlobalTimeMs":"0","Type":"WaveReady","Data":"{}"},
            {"No":"1","GlobalTimeMs":"1100","Type":"CreatureSetAi","Data":"{}"}]}})).await.unwrap();
        // Clock-only packets are deliberately not retained in run.logs.
        worker_packet(s,worker,"WorkerPacket",json!({"RunId":format!("arena:{uid}"),"Name":"BattleLogNot","Body":{
            "ServerTimeMs":1500,"BattleLogs":[]}})).await.unwrap();
        for client in clients {
            assert_eq!(client.recv("BattleLogNot").await["ServerTimeMs"],1200);
            assert_eq!(client.recv("BattleLogNot").await["ServerTimeMs"],1500);
        }
    }

    pub(in crate::api::battle::cooperative) async fn assert_forfeit_replay(s:&AppState,users:&[Value],kind:i64,winner:usize) {
        use base64::Engine;
        async fn replay_call(s:&AppState,u:&Value,path:&str,args:&str)->Value {
            crate::api::services::execute_request(s,path,&axum::http::HeaderMap::new(),
                Bytes::from(format!("SessionKey={}&{args}",u["UserInfo"]["SessionKey"].as_str().unwrap())))
                .await.unwrap()
        }
        let mut saved_uid=Value::Null;
        for u in users.iter().take(2) {
            let list=replay_call(s,u,"replay/get_replay_list",&format!("Type={kind}&Count=10")).await;
            let entries=list["Replays"].as_array().unwrap_or_else(||panic!("replay list: {list}"));
            assert_eq!(entries.len(),1,"Both participants must retain exactly one forfeit replay: {list}");
            if saved_uid.is_null(){saved_uid=entries[0]["Uid"].clone();}
            assert_eq!(entries[0]["Uid"],saved_uid);
            let info:Value=serde_json::from_str(entries[0]["Info"].as_str().unwrap()).unwrap();
            assert_eq!(info["WinTeam"],if winner==0{"Left"}else{"Right"});
            assert_eq!(info["PlayTimeMs"],1500);
            assert_eq!(info["ArenaType"],if kind==2{"BanPick"}else{"Normal"});
            let out=replay_call(s,u,"replay/get_replay",&format!("ReplayUid={saved_uid}")).await;
            let bytes=base64::engine::general_purpose::STANDARD.decode(out["Replay"]["Data"].as_str().unwrap()).unwrap();
            fn read(bytes:&[u8],cursor:&mut usize)->usize {
                let mut value=0;let mut shift=0;
                loop {let b=bytes[*cursor];*cursor+=1;value|=((b&127) as usize)<<shift;if b<128{return value;}shift+=7;}
            }
            let mut cursor=0;let mut decoded=vec![];
            while cursor<bytes.len() {
                let flags=read(&bytes,&mut cursor);let size=read(&bytes,&mut cursor);
                let stored=if flags&1==1{read(&bytes,&mut cursor)}else{size};
                let block=&bytes[cursor..cursor+stored];cursor+=stored;
                decoded.extend(if flags&1==1{lz4_flex::block::decompress(block,size).unwrap()}else{block.to_vec()});
            }
            let logs:Value=serde_json::from_slice(&decoded).unwrap();
            let logs=logs.as_array().unwrap();assert_eq!(logs.len(),3);
            assert_eq!(logs[1]["GlobalTimeMs"],"1100");
            assert_eq!(logs[2]["Type"],"WaveEnd");assert_eq!(logs[2]["No"],"2");
            assert_eq!(logs[2]["GlobalTimeMs"],"1500");
            let end:Value=serde_json::from_str(logs[2]["Data"].as_str().unwrap()).unwrap();
            assert_eq!(end["winner"],info["WinTeam"]);assert_eq!(end["_withdraw"],"True");
            if let Ok(path)=std::env::var("SPRK_FORFEIT_REPLAY_CAPTURE") {
                std::fs::write(path,out["Replay"]["Data"].as_str().unwrap()).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn arena_skills_clocks_and_logs_continue_while_database_is_busy() {
        let (s,users,mut worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let (_server,mut clients)=transport(&s,&users,&matched).await;
        start(&s,&mut clients,&mut worker,uid).await;
        // Fixture uses a single-connection pool. Hold it to simulate unrelated
        // HTTP/database work; the live Arena path must remain entirely in memory.
        let held=s.db.acquire().await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2),async {
            clients[0].send("ReserveOnSkillReq",json!({"RequestId":"41","CreatureUid":"1","SkillSlotIndex":"5","AutoReserved":"True"})).await;
            clients[0].recv("BaseCreatureActionRes").await;
            let (name,action)=worker.recv().await.unwrap();
            assert_eq!(name,"WorkerCommand");assert_eq!(action["Body"]["AutoReserved"],"True");
            assert_eq!(number(&action,"AccountId"),number(&users[0]["UserInfo"],"AccountId"));
            worker_packet(&s,"arena-worker","WorkerPacket",json!({"RunId":format!("arena:{uid}"),"Name":"BattleLogNot","Body":{"ServerTimeMs":1200,"BattleLogs":[]}})).await.unwrap();
            for client in &mut clients {
                assert_eq!(client.recv("BattleLogNot").await["ServerTimeMs"],1200);
                client.send("PingReq",json!({"RequestId":42,"ClientTimeMs":1100})).await;
                assert_eq!(client.recv("PingRes").await["ServerTimeMs"],1200);
            }
        }).await.expect("Live Arena traffic waited for the database");
        drop(held);
        call(&s,&users[1],"match/cancel_match","").await;
        for client in &mut clients {client.recv("BattleResultNot").await;}
    }

    #[tokio::test]
    async fn arena_completion_lookup_uses_match_index() {
        let (s,_,_worker)=fixture().await;
        let plan=crate::database::explain(&s.db,"SELECT account,data FROM arena_runs WHERE status='complete' AND json_extract(data,'$.OnlineMatchUid')=$1").await;
        assert!(plan.contains("arena_online_match_status"),"{plan}");
        // Account-scoped lookups must not fall back to the account index, which
        // JSON-parses every one of that player's runs (Honor rows are ~1.5 MB).
        for sql in [
            "SELECT EXISTS(SELECT 1 FROM arena_runs WHERE +account=$1 AND status IN ('battle','complete') AND json_extract(data,'$.OnlineMatchUid')=$2)",
            "SELECT kind FROM arena_runs WHERE +account=$1 AND (id=$2 OR json_extract(data,'$.OnlineMatchUid')=$3) ORDER BY id DESC LIMIT 1",
            "SELECT data FROM arena_runs WHERE id IN (SELECT id FROM arena_runs WHERE id=$1 UNION SELECT id FROM arena_runs WHERE json_extract(data,'$.OnlineMatchUid')=$2) AND +account=$3 AND status='complete' ORDER BY id DESC LIMIT 1",
            "SELECT data FROM arena_runs WHERE (id=$1 OR json_extract(data,'$.OnlineMatchUid')=$2) AND +account=$3 AND status='battle'",
            "UPDATE arena_runs SET data=json_set(data,'$.OnlineCharged',json('true')) WHERE +account=$1 AND status='battle' AND json_extract(data,'$.OnlineMatchUid')=$2",
        ] {
            let plan=crate::database::explain(&s.db,sql).await;
            assert!(plan.contains("arena_online_match_status"),"{sql}: {plan}");
            // The match uid is only read through its index, never by parsing each row.
            assert!(!plan.lines().any(|line|line.contains("SCAN")&&!line.contains("arena_online_match_status")&&!line.contains("SCAN CONSTANT ROW")),"{sql}: {plan}");
        }
    }

    #[tokio::test]
    async fn arena_reservations_are_forwarded_while_the_countdown_is_paused() {
        let (s,users,mut worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let (_server,mut clients)=transport(&s,&users,&matched).await;
        let id=format!("arena:{uid}");
        clients[0].send("ReserveOnSkillReq",json!({"RequestId":2,"CreatureUid":1,"SkillSlotIndex":1})).await;
        clients[0].recv("BaseCreatureActionRes").await;
        assert!(worker.try_recv().is_err(),"An unloaded worker cannot resolve creature ownership yet");
        for c in &mut clients {
            c.send("BattleEnterReq",json!({"RequestId":3})).await;c.recv("BattleEnterRes").await;
        }
        assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");
        assert!(worker.try_recv().is_err());
        worker_packet(&s,"arena-worker","WorkerPacket",json!({"RunId":id,"Name":"WaveReadyNot","Body":{"WaveIndex":0,"TotalWaveIndex":1}})).await.unwrap();
        for c in &mut clients {c.recv("WaveReadyNot").await;}
        let (name,action)=worker.recv().await.unwrap();
        assert_eq!(name,"WorkerCommand");assert_eq!(action["Name"],"ReserveOnSkillReq");
        for (request,name,slot) in [(4,"ReserveOffSkillReq",0),(5,"ReserveOnSkillReq",2)] {
            clients[0].send(name,json!({"RequestId":request,"CreatureUid":1,"SkillSlotIndex":slot})).await;
            clients[0].recv("BaseCreatureActionRes").await;
            let (kind,action)=worker.recv().await.unwrap();assert_eq!(kind,"WorkerCommand");assert_eq!(action["Name"],name);
        }
        let handle=s.conquest.runs.get(&id).unwrap().clone();
        {
            let run=handle.lock().await;
            assert!(!run.started && !run.wave_started && run.pending_actions.is_empty());
        }
        assert!(worker.try_recv().is_err(),"Reservations must not start combat or advance its clock");
        for c in &mut clients {c.send("BattleStartReq",json!({"RequestId":6})).await;c.recv("BattleStartRes").await;}
        assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
        assert!(worker.try_recv().is_err(),"Countdown inputs must not be applied twice at start");
    }

    #[tokio::test]
    async fn arena_clock_progresses_without_actions_or_replay_history_growth() {
        let (s,users,mut worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let (_server,mut clients)=transport(&s,&users,&matched).await;
        start(&s,&mut clients,&mut worker,uid).await;
        let id=format!("arena:{uid}");
        for time in [100,200,5000,10000] {
            let packet=json!({"BattleLogs":[],"ServerTimeMs":time});
            worker_packet(&s,"arena-worker","WorkerPacket",json!({"RunId":id,"Name":"BattleLogNot","Body":packet})).await.unwrap();
            for c in &mut clients {
                assert_eq!(c.recv("BattleLogNot").await,packet);
                c.send("PingReq",json!({"RequestId":time,"ClientTimeMs":time})).await;
                assert_eq!(c.recv("PingRes").await["ServerTimeMs"],time);
            }
        }
        let run=s.conquest.runs.get(&id).unwrap().clone();
        assert!(run.lock().await.logs.is_empty(),"Clock pulses must not exhaust the retained combat-log limit");
        let packet=json!({"BattleLogs":[{"No":"1","Type":"CreatureReserveOnSkill","GlobalTimeMs":"10100","Data":"{}"}],"ServerTimeMs":10100});
        worker_packet(&s,"arena-worker","WorkerPacket",json!({"RunId":id,"Name":"BattleLogNot","Body":packet})).await.unwrap();
        for c in &mut clients {assert_eq!(c.recv("BattleLogNot").await,packet);}
        assert_eq!(run.lock().await.logs,vec![("BattleLogNot".into(),packet)]);
    }

    #[tokio::test]
    async fn arena_online_first_shared_match_and_atomic_results() {
        let (s,users,mut worker)=fixture().await;
        let before=[sword(&s,&users[0]).await,sword(&s,&users[1]).await];
        let matched=pair(&s,&users).await;
        let uid=number(&matched["MatchInfo"],"Uid");
        assert!(matched["MatchedNpcInfo"].is_null());
        let again=call(&s,&users[1],"match/wait_match","PlayOfflineMatch=false").await;
        assert_eq!(again["MatchInfo"],matched["MatchInfo"]);
        assert_eq!(call(&s,&users[0],"match/wait_match","PlayOfflineMatch=true").await,matched);
        for i in 0..2 {assert_eq!(sword(&s,&users[i]).await,before[i]);}
        let forged=call(&s,&users[0],"match/set_offline_match_result","Win=1&PlayTime=1&AliveHeroIndices=1").await;
        assert_ne!(forged["Result"],"Success");
        let (_server,mut clients)=transport(&s,&users,&matched).await;
        start(&s,&mut clients,&mut worker,uid).await;
        for i in 0..2 {assert_eq!(sword(&s,&users[i]).await,before[i]-1);}
        let body=json!({"RunId":format!("arena:{uid}"),"Win":false,"Winner":"Right","TimeMs":10000,"MaxWaveIndex":1,
            "Creatures":[{"Index":"1","AccountId":users[0]["UserInfo"]["AccountId"],"TeamId":"0","Hp":"0"},
                         {"Index":"1","AccountId":users[1]["UserInfo"]["AccountId"],"TeamId":"1","Hp":"100"}]});
        worker_packet(&s,"arena-worker","WorkerResult",body.clone()).await.unwrap();
        worker_packet(&s,"arena-worker","WorkerResult",body).await.unwrap();
        for (i,c) in clients.iter_mut().enumerate() {
            c.send("PingReq",json!({"RequestId":4,"BattleStopped":true})).await;
            let result=c.recv("BattleResultNot").await;
            assert_eq!(result["Win"],i==1);
            assert_eq!(result["AliveHeroIndices"],if i==1{json!([1])}else{json!([])});
            c.recv("PingRes").await;
            let result=call(&s,&users[i],"match/get_match_result",&format!("MatchUid={uid}")).await;
            assert_eq!(result["Result"],"Success","{result}");
            assert_eq!(result["MatchResult"]["MatchUid"],uid);
            assert_eq!(result["MatchResult"]["NewMatchScore"],if i==1{1020}else{990});
            assert_eq!(sword(&s,&users[i]).await,before[i]-1);
        }
        let scores:Vec<(i64,i64)>=crate::db::query_as("SELECT wins,losses FROM arena_scores WHERE account IN ($1,$2) ORDER BY account")
            .bind(number(&users[0]["UserInfo"],"AccountId")).bind(number(&users[1]["UserInfo"],"AccountId")).fetch_all(&s.db).await.unwrap();
        assert_eq!(scores,vec![(0,1),(1,0)]);
    }

    #[tokio::test]
    async fn arena_terminal_result_is_pushed_without_a_final_heartbeat_and_replayed_on_reconnect() {
        let (s,users,mut worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let (server,mut clients)=transport(&s,&users,&matched).await;
        start(&s,&mut clients,&mut worker,uid).await;
        let id=format!("arena:{uid}");
        for c in &mut clients {
            c.send("PingReq",json!({"RequestId":4,"ClientTimeMs":71000,"ReplayWaveIndex":1,"BattleStopped":false})).await;
            c.recv("PingRes").await;
        }
        worker_packet(&s,"arena-worker","WorkerPacket",json!({"RunId":id,"Name":"WaveEndNot","Body":{"WaveIndex":1,"Winner":"Left"}})).await.unwrap();
        for c in &mut clients {c.recv("WaveEndNot").await;}
        let result=json!({"RunId":id,"Win":true,"Winner":"Left","TimeMs":71000,"Creatures":[]});
        worker_packet(&s,"arena-worker","WorkerResult",result.clone()).await.unwrap();
        worker_packet(&s,"arena-worker","WorkerResult",result).await.unwrap();
        // Native arena can finish with no further PingReq at all. Waiting for
        // BattleStopped=true used to leave both clients on the frozen field.
        for (i,c) in clients.iter_mut().enumerate() {
            assert_eq!(c.recv("BattleResultNot").await["Win"],i==0);
            c.send("PingReq",json!({"RequestId":5,"BattleStopped":true,"ReplayWaveIndex":1})).await;
            c.recv("PingRes").await; // no duplicate result
            let saved=call(&s,&users[i],"match/get_match_result",&format!("MatchUid={uid}")).await;
            assert_eq!(saved["MatchResult"]["Win"],i==0);
            assert_eq!(saved["MatchResult"]["GiveUp"],false);
        }
        let mut old=clients.remove(0);
        old.socket.close(None).await.unwrap();old.closed().await;
        let a=number(&users[0]["UserInfo"],"AccountId");
        tokio::time::timeout(std::time::Duration::from_secs(5),async {
            while s.conquest.peers.contains_key(&a) {tokio::time::sleep(std::time::Duration::from_millis(10)).await;}
        }).await.unwrap();
        let mut again=Client::connect(&server,"battle").await;
        again.send("BattleLoginReq",json!({"AccountId":a,"SessionKey":users[0]["UserInfo"]["SessionKey"],"MatchUid":uid,"RequestId":6})).await;
        again.recv("BattleLoginRes").await;
        again.send("BattleEnterReq",json!({"RequestId":7})).await;
        again.recv("WaveEndNot").await;
        assert_eq!(again.recv("BattleResultNot").await["Win"],true);
        again.recv("BattleEnterRes").await;
        again.send("PingReq",json!({"RequestId":8,"BattleStopped":true})).await;
        again.recv("PingRes").await;
    }

    #[tokio::test]
    async fn arena_emoticons_reach_both_players_without_disconnect_or_forfeit() {
        let (s,users,mut worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let (_server,mut clients)=transport(&s,&users,&matched).await;
        start(&s,&mut clients,&mut worker,uid).await;
        let before=[sword(&s,&users[0]).await,sword(&s,&users[1]).await];
        let outsider=login(&s,"arena-emote-outsider").await;
        let other_users=vec![users[2].clone(),outsider];
        let other_match=pair(&s,&other_users).await;
        let (_other_server,mut other_clients)=transport(&s,&other_users,&other_match).await;
        let receivers=users.iter().take(2).map(|u|u["UserInfo"]["AccountId"].clone()).collect::<Vec<_>>();
        for sender in 0..2 {
            clients[sender].send("BattleMessageReq",json!({"RequestId":"10","GroupType":"None","ReceiverIds":null,"Message":"1",
                "SenderId":other_users[0]["UserInfo"]["AccountId"]})).await;
            for c in &mut clients {
                let notification=c.recv("BattleMessageNot").await;
                assert_eq!(notification,json!({"SenderId":users[sender]["UserInfo"]["AccountId"],"GroupType":"None",
                    "ReceiverIds":receivers,"Type":"Emoticon","Content":"1"}));
            }
            let response=clients[sender].recv("BattleMessageRes").await;
            assert_eq!(response["RequestId"],"10");assert_eq!(response["Result"],"Success");
        }
        for invalid in [Value::Null,json!(1),json!(""),json!("0"),json!("-1"),json!("2147483648"),json!("hello"),json!("9".repeat(100))] {
            clients[0].send("BattleMessageReq",json!({"RequestId":11,"Message":invalid})).await;
            assert_eq!(clients[0].recv("BattleMessageRes").await["Result"],"Fail");
        }
        // Any accidental cross-match notification or disconnect fails these
        // heartbeat checks; neither match may be changed by the emotes.
        for c in clients.iter_mut().chain(other_clients.iter_mut()) {
            c.send("PingReq",json!({"RequestId":12,"ClientTimeMs":123})).await;
            assert_eq!(c.recv("PingRes").await["ClientTimeMs"],123);
        }
        assert!(worker.try_recv().is_err(),"Emotes must not command or stop the combat worker");
        let rows:Vec<(String,i64,i64)>=crate::db::query_as("SELECT r.status,s.wins,s.losses FROM arena_runs r JOIN arena_scores s ON s.account=r.account AND s.kind=0 AND s.season=json_extract(r.data,'$.Season') WHERE json_extract(r.data,'$.OnlineMatchUid')=$1 ORDER BY r.id")
            .bind(uid).fetch_all(&s.db).await.unwrap();
        assert_eq!(rows,vec![("battle".into(),0,0),("battle".into(),0,0)]);
        for i in 0..2 {assert_eq!(sword(&s,&users[i]).await,before[i]);}
        let body=json!({"RunId":format!("arena:{uid}"),"Win":false,"Winner":"Right","TimeMs":10000,"Creatures":[]});
        worker_packet(&s,"arena-worker","WorkerResult",body).await.unwrap();
        for (i,u) in users.iter().take(2).enumerate() {
            let result=call(&s,u,"match/get_match_result",&format!("MatchUid={uid}")).await;
            assert_eq!(result["MatchResult"]["Win"],i==1);
            assert_eq!(result["MatchResult"]["GiveUp"],false);
            assert_eq!(result["MatchResult"]["Canceled"],false);
        }
    }

    #[tokio::test]
    async fn arena_queue_stale_cancelled_and_worker_unavailable_fall_back() {
        let (s,users,_worker)=fixture().await;
        register(&s,&users[0]).await;register(&s,&users[1]).await;
        crate::db::query("UPDATE arena_runs SET last_poll=$1 WHERE account=$2")
            .bind(now()-30).bind(number(&users[1]["UserInfo"],"AccountId")).execute(&s.db).await.unwrap();
        assert_eq!(call(&s,&users[0],"match/wait_match","PlayOfflineMatch=false").await["Result"],"WaitMore");
        call(&s,&users[1],"match/cancel_match","").await;
        let bot=call(&s,&users[0],"match/wait_match","PlayOfflineMatch=true").await;
        assert_eq!(bot["MatchedNpcInfo"]["IsNpc"],true);
        register(&s,&users[1]).await;register(&s,&users[2]).await;
        s.conquest.workers.write().await.first_mut().unwrap().arena_version=0;
        let bot=call(&s,&users[1],"match/wait_match","PlayOfflineMatch=true").await;
        assert_eq!(bot["MatchedNpcInfo"]["IsNpc"],true);
        assert!(bot["MatchInfo"].is_null());
    }

    #[tokio::test]
    async fn arena_concurrent_polls_pair_once_and_reject_other_account_login() {
        let (s,users,_worker)=fixture().await;
        for u in &users {register(&s,u).await;}
        let (a,b)=tokio::join!(call(&s,&users[0],"match/wait_match","PlayOfflineMatch=true"),call(&s,&users[1],"match/wait_match","PlayOfflineMatch=true"));
        assert_eq!(a["MatchInfo"],b["MatchInfo"]);
        assert_eq!(a["Result"],"Success");
        let third=call(&s,&users[2],"match/wait_match","PlayOfflineMatch=false").await;
        assert_eq!(third["Result"],"WaitMore");
        let server=server(s.clone()).await;
        let mut c=Client::connect(&server,"battle").await;
        c.send("BattleLoginReq",json!({"AccountId":users[2]["UserInfo"]["AccountId"],"SessionKey":users[2]["UserInfo"]["SessionKey"],"MatchUid":a["MatchInfo"]["Uid"],"RequestId":1})).await;
        c.closed().await;
        assert_eq!(s.conquest.runs.len(),1);
    }

    #[tokio::test]
    async fn arena_cancellation_refunds_once_and_restart_recovers_matches() {
        let (s,users,_worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let before=[sword(&s,&users[0]).await,sword(&s,&users[1]).await];
        {let mut db=s.db.acquire().await.unwrap();online::charge(&mut db,&s,uid).await.unwrap();}
        let handle=s.conquest.runs.get(&format!("arena:{uid}")).unwrap().clone();
        cancel(&s,&*handle.lock().await).await.unwrap();
        call(&s,&users[0],"match/cancel_match","").await;
        for i in 0..2 {
            assert_eq!(sword(&s,&users[i]).await,before[i]);
            let out=call(&s,&users[i],"match/get_match_result",&format!("MatchUid={uid}")).await;
            assert_eq!(out["MatchResult"]["Canceled"],true);
            assert_eq!(out["MatchResult"]["GainedMatchScore"],0);
        }
        assert!(s.conquest.runs.is_empty());
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        {let mut db=s.db.acquire().await.unwrap();online::charge(&mut db,&s,uid).await.unwrap();}
        recover_orphaned(&s).await.unwrap();recover_orphaned(&s).await.unwrap();
        for i in 0..2 {assert_eq!(sword(&s,&users[i]).await,before[i]);}
    }

    #[tokio::test]
    async fn arena_quit_menu_acknowledges_and_settles_once_without_disconnect() {
        for quitter in 0..2 {
            let (s,users,mut worker)=fixture().await;
            let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
            let (_server,mut clients)=transport(&s,&users,&matched).await;
            start(&s,&mut clients,&mut worker,uid).await;
            let swords=[sword(&s,&users[0]).await,sword(&s,&users[1]).await];
            replay_prefix(&s,"arena-worker",uid,&mut clients).await;
            // The original Quit button sends only RequestId. Account IDs in
            // any extra fields must not let it forfeit on behalf of an opponent.
            clients[quitter].send("BattleGiveUpReq",json!({"RequestId":"4","AccountId":users[1-quitter]["UserInfo"]["AccountId"]})).await;
            for (i,c) in clients.iter_mut().enumerate() {
                let result=c.recv("BattleResultNot").await;
                assert_eq!(result["Win"],i!=quitter);
                if i==quitter {
                    assert_eq!(c.recv("BattleGiveUpRes").await,json!({"RequestId":"4","Result":"Success"}));
                }
            }
            assert_eq!(worker.recv().await.unwrap(),("WorkerCancel".into(),json!({"RunId":format!("arena:{uid}")})));
            clients[quitter].send("BattleGiveUpReq",json!({"RequestId":5})).await;
            assert_eq!(clients[quitter].recv("BattleGiveUpRes").await["Result"],"Success");
            worker_packet(&s,"arena-worker","WorkerResult",json!({"RunId":format!("arena:{uid}"),"Win":quitter==0,"Winner":if quitter==0{"Left"}else{"Right"},"Creatures":[],"TimeMs":10000})).await.unwrap();
            assert!(worker.try_recv().is_err(),"Duplicate Quit/result packets must not settle or cancel twice");
            assert_forfeit_replay(&s,&users,0,1-quitter).await;
            for (i,c) in clients.iter_mut().enumerate() {
                c.send("PingReq",json!({"RequestId":6,"ClientTimeMs":7000})).await;
                assert_eq!(c.recv("PingRes").await["ClientTimeMs"],7000,"Both sockets remain usable after intentional Quit");
                let saved=call(&s,&users[i],"match/get_match_result",&format!("MatchUid={uid}")).await;
                assert_eq!(saved["MatchResult"]["Win"],i!=quitter);
                assert_eq!(saved["MatchResult"]["GiveUp"],i==quitter);
                assert_eq!(saved["MatchResult"]["NewMatchScore"],if i==quitter{990}else{1020});
                assert_eq!(sword(&s,&users[i]).await,swords[i]);
            }
        }
    }

    #[tokio::test]
    async fn arena_withdrawal_settles_a_single_forfeit() {
        let (s,users,mut worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let (_server,mut clients)=transport(&s,&users,&matched).await;
        start(&s,&mut clients,&mut worker,uid).await;
        replay_prefix(&s,"arena-worker",uid,&mut clients).await;
        clients[1].send("WithdrawBattleReq",json!({"RequestId":4})).await;
        assert_eq!(clients[1].recv("BattleResultNot").await["Win"],false);
        clients[1].recv("WithdrawBattleRes").await;
        assert_eq!(clients[0].recv("BattleResultNot").await["Win"],true);
        let out=call(&s,&users[1],"match/get_match_result",&format!("MatchUid={uid}")).await;
        assert_eq!(out["MatchResult"]["GiveUp"],true);
        assert_eq!(out["MatchResult"]["NewMatchScore"],990);
        assert_forfeit_replay(&s,&users,0,0).await;
    }

    #[tokio::test]
    async fn arena_http_cancel_after_start_is_a_forfeit() {
        let (s,users,mut worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let before=sword(&s,&users[1]).await;
        let (_server,mut clients)=transport(&s,&users,&matched).await;
        start(&s,&mut clients,&mut worker,uid).await;
        replay_prefix(&s,"arena-worker",uid,&mut clients).await;
        call(&s,&users[1],"match/cancel_match","").await;
        assert_eq!(clients[0].recv("BattleResultNot").await["Win"],true);
        assert_eq!(clients[1].recv("BattleResultNot").await["Win"],false);
        assert_eq!(sword(&s,&users[1]).await,before-1);
        let out=call(&s,&users[1],"match/get_match_result",&format!("MatchUid={uid}")).await;
        assert_eq!(out["MatchResult"]["GiveUp"],true);
        assert_eq!(out["MatchResult"]["Canceled"],false);
        assert_eq!(out["MatchResult"]["MatchUid"],uid);
        // Settlement writes both players' End once, with the shared match uid.
        let winner=call(&s,&users[0],"match/get_match_result",&format!("MatchUid={uid}")).await;
        assert_eq!((winner["MatchResult"]["GiveUp"].clone(),winner["MatchResult"]["MatchUid"].clone()),(json!(false),json!(uid)));
        // Completed rows drop the shared copy of both registrations, keeping their own.
        let stored:Vec<String>=crate::db::query_scalar("SELECT data FROM arena_runs WHERE status='complete' AND json_extract(data,'$.OnlineMatchUid')=$1")
            .bind(uid).fetch_all(&s.db).await.unwrap();
        assert_eq!(stored.len(),2);
        for raw in stored {
            let data:Value=serde_json::from_str(&raw).unwrap();
            assert_eq!(data["Wait"]["MatchInfo"]["AccountInfos"],json!([]));
            assert_eq!(data["Wait"]["MatchInfo"]["Uid"],uid);
            assert!(data["Register"]["AccountInfo"]["HeroInfos"].as_object().is_some_and(|h|!h.is_empty()));
        }
        // Repeated HTTP cancellation must preserve the same replay.
        call(&s,&users[1],"match/cancel_match","").await;
        assert_forfeit_replay(&s,&users,0,0).await;
    }

    #[tokio::test]
    async fn arena_disconnect_retains_replay_at_disconnect() {
        let (s,users,mut worker)=fixture().await;
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let (_server,mut clients)=transport(&s,&users,&matched).await;
        start(&s,&mut clients,&mut worker,uid).await;
        replay_prefix(&s,"arena-worker",uid,&mut clients).await;
        drop(clients.pop());
        let handle=s.conquest.runs.get(&format!("arena:{uid}")).unwrap().clone();
        tokio::time::timeout(std::time::Duration::from_secs(2),async {
            while handle.lock().await.disconnect_cutoffs.is_empty(){tokio::time::sleep(std::time::Duration::from_millis(10)).await;}
        }).await.unwrap();
        // The reconnect grace must not extend the saved replay past quitting.
        worker_packet(&s,"arena-worker","WorkerPacket",json!({"RunId":format!("arena:{uid}"),"Name":"BattleLogNot","Body":{
            "ServerTimeMs":2500,"BattleLogs":[{"No":"2","GlobalTimeMs":"2400","Type":"CreatureSetAi","Data":"{}"}]}})).await.unwrap();
        clients[0].recv("BattleLogNot").await;
        assert_eq!(clients[0].recv("BattleResultNot").await["Win"],true);
        assert_forfeit_replay(&s,&users,0,0).await;
    }

    #[tokio::test]
    #[ignore = "requires SPRK_ARENA_NATIVE_EXECUTABLE pointing to a patched Unity worker"]
    async fn arena_native_worker_runs_opposing_teams_with_the_same_hero() {
        use tokio::io::{AsyncBufReadExt,BufReader};
        struct Native(std::process::Child);
        impl Drop for Native {fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
        let (mut s,users,_rx)=fixture().await;
        s.conquest.workers.write().await.clear();
        let key=uuid::Uuid::new_v4().to_string();s.battle_service_key=Arc::new(Some(key.clone()));
        crate::db::query("UPDATE heroes SET level=100,star=5,transcend=5 WHERE account_id=$1")
            .bind(number(&users[1]["UserInfo"],"AccountId")).execute(&s.db).await.unwrap();
        let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();let port=listener.local_addr().unwrap().port();
        let task=tokio::spawn(serve(listener,s.clone()));
        let executable=std::path::PathBuf::from(std::env::var("SPRK_ARENA_NATIVE_EXECUTABLE").expect("SPRK_ARENA_NATIVE_EXECUTABLE")).canonicalize().unwrap();
        std::fs::create_dir_all("target/arena-lab").unwrap();
        let mut command=std::process::Command::new(&executable);
        command.current_dir(executable.parent().unwrap()).args(["-batchmode","-nographics","-logFile"])
            .arg(std::env::current_dir().unwrap().join("target/arena-lab/native-worker.log"))
            .env("SPRK_CONQUEST_WORKER_KEY",key).env("SPRK_CONQUEST_WORKER_HOST","127.0.0.1")
            .env("SPRK_CONQUEST_WORKER_PORT",port.to_string());
        #[cfg(windows)] {use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
        let _native=Native(command.spawn().unwrap());
        tokio::time::timeout(std::time::Duration::from_secs(60),async {
            while arena_worker(&s).await.is_none(){tokio::time::sleep(std::time::Duration::from_millis(100)).await;}
        }).await.expect("Native arena worker did not authenticate");
        let matched=pair(&s,&users).await;let uid=number(&matched["MatchInfo"],"Uid");
        let forfeit=std::env::var_os("SPRK_ARENA_NATIVE_FORFEIT").is_some();
        let mut clients=vec![];
        for (side,u) in users.iter().take(2).enumerate() {
            let socket=TcpStream::connect(("127.0.0.1",port)).await.unwrap();let (reader,mut writer)=socket.into_split();
            let mut reader=BufReader::new(reader);
            writer.write_all(&encode_packet("BattleLoginReq",&json!({"AccountId":u["UserInfo"]["AccountId"],"SessionKey":u["UserInfo"]["SessionKey"],"MatchUid":uid,"RequestId":1}))).await.unwrap();
            let mut line=String::new();reader.read_line(&mut line).await.unwrap();assert_eq!(decode_packet(line.as_bytes()).unwrap().0,"BattleLoginRes");
            writer.write_all(&encode_packet("BattleEnterReq",&json!({"RequestId":2}))).await.unwrap();
            clients.push(tokio::spawn(async move {
                let mut request_id=3;let mut logs=vec![];let mut reserved=false;let mut gave_up=false;
                loop {
                    let mut line=String::new();let count=tokio::time::timeout(std::time::Duration::from_secs(60),reader.read_line(&mut line)).await.unwrap().unwrap();
                    assert!(count>0,"Native arena socket closed before result");
                    let (name,body)=decode_packet(line.as_bytes()).unwrap();
                    if name=="BattleLogNot" {
                        logs.push(body.clone());
                        if forfeit && side==0 && !gave_up && number(&body,"ServerTimeMs")>=1500 {
                            gave_up=true;
                            writer.write_all(&encode_packet("BattleGiveUpReq",&json!({"RequestId":request_id}))).await.unwrap();request_id+=1;
                        }
                        if !reserved && body["BattleLogs"].as_array().unwrap().iter().any(|log| {
                            log["Type"]=="CreatureReserveOnSkill" && serde_json::from_str::<Value>(log["Data"].as_str().unwrap())
                                .is_ok_and(|data|number(&data,"CreatureUid")==side as i64+1)
                        }) {
                            assert_eq!(number(&body,"ServerTimeMs"),0,"Reservation must be replayed before countdown starts combat");
                            reserved=true;
                            writer.write_all(&encode_packet("BattleStartReq",&json!({"RequestId":request_id}))).await.unwrap();request_id+=1;
                            writer.write_all(&encode_packet("BattleWaveResumeReq",&json!({"RequestId":request_id}))).await.unwrap();request_id+=1;
                        }
                    }
                    if name=="WaveReadyNot" {
                        writer.write_all(&encode_packet("ReserveOnSkillReq",&json!({"RequestId":request_id,"CreatureUid":side+1,"SkillSlotIndex":1,"ManualTargetUid":0,"AutoReserved":true}))).await.unwrap();request_id+=1;
                    }
                    // Arena must receive its result as a notification, without
                    // manufacturing a final heartbeat after replay completion.
                    if name=="BattleResultNot" {assert!(reserved);return (logs,body);}
                }
            }));
        }
        let mut results=vec![];
        for client in clients {results.push(tokio::time::timeout(std::time::Duration::from_secs(120),client).await.unwrap().unwrap());}
        assert!(!results[0].0.is_empty());assert_eq!(results[0].0,results[1].0);
        assert!(results[0].0.iter().any(|packet|packet["BattleLogs"].as_array().is_some_and(|logs|logs.is_empty()) && number(packet,"ServerTimeMs")>0),
            "Native worker must publish advancing time between combat actions");
        let logs=results[0].0.iter().flat_map(|packet|packet["BattleLogs"].as_array().unwrap()).collect::<Vec<_>>();
        let ready:Value=serde_json::from_str(logs.iter().find(|log|log["Type"]=="WaveReady").unwrap()["Data"].as_str().unwrap()).unwrap();
        let reservations=logs.iter().filter(|log|log["Type"]=="CreatureReserveOnSkill").map(|log|serde_json::from_str::<Value>(log["Data"].as_str().unwrap()).unwrap()).collect::<Vec<_>>();
        assert_eq!(reservations.len(),2);
        assert!(reservations.iter().all(|data|data["AutoReserved"]=="True" || data["AutoReserved"]==true),"Worker must preserve native Auto reservations");
        assert_eq!(ready["Difficulty"],"Easy","Native worker and arena replay must use the same ruleset");
        if !forfeit {
            let end:Value=serde_json::from_str(logs.iter().find(|log|log["Type"]=="WaveEnd").unwrap()["Data"].as_str().unwrap()).unwrap();
            assert_eq!(end["_winDecider"],"MoreCreatureAlive","Victory must use its native PvP victory rules");
        }
        assert_eq!(results[0].1["Win"],false);assert_eq!(results[1].1["Win"],true);
        for (i,u) in users.iter().take(2).enumerate() {
            let result=call(&s,u,"match/get_match_result",&format!("MatchUid={uid}")).await;
            assert_eq!(result["MatchResult"]["Win"],i==1);
            assert_eq!(result["MatchResult"]["Canceled"],false);
        }
        std::fs::write("target/arena-lab/native-results.json",json!(results).to_string()).unwrap();
        if forfeit {
            let data:String=crate::db::query_scalar("SELECT data FROM service_replays").fetch_one(&s.db).await.unwrap();
            std::fs::write("target/arena-lab/native-forfeit-replay.txt",data).unwrap();
            let info:String=crate::db::query_scalar("SELECT info FROM service_replays").fetch_one(&s.db).await.unwrap();
            std::fs::write("target/arena-lab/native-forfeit-info.json",info).unwrap();
            assert_eq!(crate::db::query_scalar::<i64>("SELECT count(*) FROM service_replay_accounts").fetch_one(&s.db).await.unwrap(),2);
        }
        task.abort();
    }
}
