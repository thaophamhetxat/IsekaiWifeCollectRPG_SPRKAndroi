//! Authenticated native Conquest battle transport. A separate trusted Unity
//! worker runs the original combat engine; players receive ordered native logs.
use super::*;
use crate::api::community::{chat::{decode_packet,encode_packet},conquest};
use dashmap::DashMap;
use std::sync::Arc;
use tokio::{io::{AsyncReadExt,AsyncWriteExt},net::{TcpListener,TcpStream},sync::{mpsc,Mutex,RwLock}};
#[path = "cooperative_party.rs"]
mod party;
#[path = "cooperative_arena.rs"]
mod arena;
#[path = "cooperative_honor.rs"]
mod honor;
#[path = "cooperative_dispatch.rs"]
pub(super) mod dispatch_worker;
#[path = "cooperative_retry.rs"]
mod retry;
pub(crate) use dispatch_worker::start as start_dispatch_preparation;
#[cfg(test)]
#[path = "raid_party_tests.rs"]
mod raid_tests;
pub(crate) use arena::{arena_worker, create_arena, http_cancelled as arena_http_cancelled};
pub(super) use party::begin_party;

type Packet=(String,Value);
type Sender=mpsc::Sender<Packet>;
pub(super) struct Worker {id:String,sender:Sender,arena_version:i64,challenge_version:i64,dispatch_version:i64}
struct Peer {id:String,run:String,sender:Sender}
pub(crate) struct BattleHub {
    /// Authenticated native workers. Each simulates its runs on its own Unity
    /// main thread, so live fights and dispatch spread across processes.
    workers:RwLock<Vec<Worker>>,
    max_workers:usize,
    dispatch:Mutex<std::collections::HashMap<String,dispatch_worker::Pending>>,
    peers:DashMap<i64,Peer>,
    disconnects:DashMap<String,tokio::sync::watch::Sender<bool>>,
    heartbeats:DashMap<i64,(i64,i64)>, // account -> (room, latest observed time)
    runs:DashMap<String,Arc<Mutex<Run>>>,
    /// Connection id -> live packets held back while that connection receives
    /// its log history outside the run lock. Flushed in order after the replay.
    replays:DashMap<String,Vec<Packet>>,
    pub port:u16,
    pub address:String,
}
/// How far behind the server's battle clock players replay, sent in
/// BattleLoginRes so the server decides it for every platform. Logs are
/// applied at the player's own clock, so headroom keeps late-arriving logs
/// from landing later than the worker applied them. The client allows 0-200.
fn replay_buffer_ms(arena:bool)->i64 {
    let name=if arena {"SPRK_ARENA_REPLAY_BUFFER_MS"} else {"SPRK_COOP_REPLAY_BUFFER_MS"};
    std::env::var(name).ok().and_then(|v|v.trim().parse().ok()).unwrap_or(100_i64).clamp(0,200)
}
/// Number of native worker processes started and accepted (`BATTLE_WORKERS`).
pub(crate) fn worker_count()->usize {
    std::env::var("BATTLE_WORKERS").ok().and_then(|v|v.trim().parse().ok()).unwrap_or(1_usize).clamp(1,64)
}
/// Live packets a reconnecting player may accumulate while its history replays.
const REPLAY_BACKLOG:usize=20000;
impl Default for BattleHub {
    fn default()->Self {Self{workers:RwLock::new(vec![]),max_workers:worker_count(),dispatch:Mutex::new(std::collections::HashMap::new()),peers:DashMap::new(),disconnects:DashMap::new(),heartbeats:DashMap::new(),runs:DashMap::new(),replays:DashMap::new(),
        port:std::env::var("BATTLE_PORT").ok().and_then(|v|v.parse().ok()).unwrap_or(9002),
        address:crate::websocket::public_url("battle")}}
}
/// What a new run or dispatch simulation is placed by.
#[derive(Clone,Copy,PartialEq)]
pub(super) enum Placement {Live,Dispatch}
struct Run {
    id:String,worker:String,master:i64,room:i64,members:Vec<i64>,payload:Value,
    entered:BTreeSet<i64>,ready:BTreeSet<i64>,sent:BTreeSet<i64>,
    departed:BTreeSet<i64>,offline:BTreeSet<i64>,cancelled:BTreeSet<i64>,
    disconnect_cutoffs:std::collections::BTreeMap<i64,(i64,usize)>,
    logs:Vec<Packet>,pending_actions:Vec<Value>,result:Option<Value>,started:bool,wave_started:bool,prepared:bool,created:i64,time_ms:i64,
}
impl BattleHub {
    pub(crate) async fn readiness(&self) -> axum::http::StatusCode {
        let workers = self.workers.read().await;
        if workers.iter().any(|w| !w.sender.is_closed() && w.challenge_version >= 1 && w.arena_version >= 1 && w.dispatch_version >= 1) {
            axum::http::StatusCode::OK
        } else {
            axum::http::StatusCode::SERVICE_UNAVAILABLE
        }
    }
    /// Sends to the worker that owns a run. Runs never move between workers:
    /// a worker's in-memory engine is the only copy of its battles.
    async fn send_worker(&self,worker:&str,name:&str,body:Value)->Result<()> {
        let workers=self.workers.read().await;
        let worker=workers.iter().find(|w|w.id==worker).ok_or_else(||rule("BattleServerNotFound"))?;
        worker.sender.try_send((name.into(),body)).map_err(|_|rule("BattleServerNotFound"))
    }
    /// Unfinished live runs per worker. This never waits: placement can happen
    /// while the caller holds a run lock (Party Retry), so a run that is busy
    /// at this instant is left out of the estimate.
    fn live_runs(&self)->std::collections::HashMap<String,usize> {
        let mut counts=std::collections::HashMap::new();
        for entry in self.runs.iter() {
            if let Ok(run)=entry.value().try_lock() {
                if run.result.is_none() {*counts.entry(run.worker.clone()).or_insert(0)+=1;}
            }
        }
        counts
    }
    /// Chooses the least loaded worker that satisfies `eligible`.
    /// Live fights go where the fewest live fights and then the fewest
    /// dispatch simulations run. Dispatch prefers the worker with the fewest
    /// live fights and, among equals, the last one, so with several workers
    /// background simulations stay away from the worker live fights start on.
    pub(super) async fn pick_worker(&self,placement:Placement,eligible:impl Fn(&Worker)->bool)->Option<(String,Sender,i64)> {
        let live=self.live_runs();
        let mut dispatch=std::collections::HashMap::<String,usize>::new();
        for pending in self.dispatch.lock().await.values() {*dispatch.entry(pending.worker.clone()).or_insert(0)+=1;}
        let workers=self.workers.read().await;
        let candidates=workers.iter().enumerate().filter(|(_,w)|!w.sender.is_closed() && eligible(w));
        let load=|w:&Worker|(live.get(&w.id).copied().unwrap_or(0),dispatch.get(&w.id).copied().unwrap_or(0));
        let chosen=match placement {
            Placement::Live => candidates.min_by_key(|(index,w)|(load(w),*index)),
            Placement::Dispatch => candidates.min_by_key(|(index,w)|(load(w).0,std::cmp::Reverse(*index))),
        };
        chosen.map(|(_,w)|(w.id.clone(),w.sender.clone(),w.dispatch_version))
    }
    pub(super) async fn worker_active(&self,worker:&str)->bool {
        self.workers.read().await.iter().any(|w|w.id==worker && !w.sender.is_closed())
    }
    fn notify(&self,run:&Run,name:&str,body:Value) {
        for a in &run.members {
            if let Some(peer)=self.peers.get(a) {if peer.run==run.id {self.deliver(&peer,name,body.clone());}}
        }
    }
    fn deliver(&self,peer:&Peer,name:&str,body:Value)->bool {
        if let Some(mut held)=self.replays.get_mut(&peer.id) {
            // Keep live packets behind the history this connection is receiving.
            if held.len()<REPLAY_BACKLOG {held.push((name.into(),body));return true;}
            drop(held);
            tracing::warn!(run=%peer.run, protocol=name, "Battle replay backlog full; reconnect required");
            if let Some(close)=self.disconnects.get(&peer.id) {let _=close.send(true);}
            return false;
        }
        if peer.sender.try_send((name.into(),body)).is_ok() {return true;}
        // Never continue a live replay after silently losing an ordered log.
        // Close only this connection; authenticated reconnect replays its history.
        tracing::warn!(run=%peer.run, protocol=name, "Battle delivery queue unavailable; reconnect required");
        if let Some(close)=self.disconnects.get(&peer.id) {let _=close.send(true);}
        false
    }
}

// Persist liveness without a match lock or socket handler waiting on the database.
// Keep failed/newer observations for retry; never touch a replacement room or
// move a timestamp backwards after a concurrent HTTP/settlement update.
async fn flush_heartbeats(s:&AppState)->Result<()> {
    let pending:Vec<_>=s.conquest.heartbeats.iter().map(|entry|(*entry.key(),*entry.value())).collect();
    if pending.is_empty() {return Ok(());}
    let mut db=s.db.acquire().await?;
    for (account,(room,observed)) in pending {
        crate::db::query("UPDATE battle_room_members SET updated=MAX(updated,$1) WHERE account=$2 AND room=$3")
            .bind(observed).bind(account).bind(room).execute(&mut *db).await?;
        s.conquest.heartbeats.remove_if(&account,|_,value|*value==(room,observed));
    }
    Ok(())
}

fn number(v:&Value,key:&str)->i64 {v[key].as_i64().or_else(||v[key].as_str().and_then(|v|v.parse().ok())).unwrap_or(0)}
fn request(fields:Value)->Request {
    Request(fields.as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string()))).collect())
}
pub(super) async fn begin(db:&mut DbConn,s:&AppState,a:i64,r:&Request)->Result<Value> {
    let level=r.number("RaidLevel",0)?;
    let solo=(101..=103).contains(&level);
    if r.number("RaidIndex",0)?!=90001 || r.number("ChapterIndex",0)?!=9900
        || r.number("DungeonIndex",0)?!=level || !(1..=3).contains(&level) && !solo {
        return Err(rule("InvalidRoomInfo"));
    }
    let room_id=if solo {0} else {r.number("RaidRoomNo",0)?};
    let mut room:Value=if solo {
        json!({"MasterAccountId":a,"RaidIndex":90001,"RaidLevel":level,"Status":0})
    } else {
    let raw:String=crate::db::query_scalar("SELECT data FROM battle_rooms WHERE id=$1 AND family='raid' AND EXISTS(SELECT 1 FROM battle_room_members WHERE room=$2 AND account=$3)")
        .bind(room_id).bind(room_id).bind(a).fetch_optional(&mut *db).await?.ok_or_else(||rule("RoomNotExist"))?;
    read_json(&raw)?
    };
    let master=n(&room,"MasterAccountId");
    if r.number("MultiplayMasterId",0)?!=master || n(&room,"RaidIndex")!=90001 || n(&room,"RaidLevel")!=r.number("RaidLevel",0)? {
        return Err(rule("InvalidRoomInfo"));
    }
    if solo {
        let saved:Option<(String,String)>=crate::db::query_as("SELECT entry,begin_response FROM battle_runs WHERE account=$1 AND completed=0")
            .bind(a).fetch_optional(&mut *db).await?;
        if let Some((raw,out))=saved {
            let entry:Value=read_json(&raw)?;
            let req=request(entry["Request"].clone());
            if entry["CoopRunId"].as_str().is_some_and(|id|s.conquest.runs.contains_key(id))
                && entry["DungeonIndex"]==level && ids(&req,"HeroIndices",3)?==ids(r,"HeroIndices",3)?
                && ids(&req,"AiHeroIndices",3)?==ids(r,"AiHeroIndices",3)?
                && entry["DungeonDifficulty"]==r.number("DungeonDifficulty",0)? {
                return read_json(&out);
            }
            return Err(rule("AlreadyOnBattleHero"));
        }
    }
    if let Some(id) = room["ConquestRunId"].as_str() {
        let saved: Option<(String, String)> =
            crate::db::query_as("SELECT entry,begin_response FROM battle_runs WHERE account=$1")
                .bind(a)
                .fetch_optional(&mut *db)
                .await?;
        if let Some((entry, response)) = saved {
            if read_json::<Value>(&entry)?["CoopRunId"] == id {
                return read_json(&response);
            }
        }
        return Err(rule("AlreadyOnBattleHero"));
    }
    if a!=master || n(&room,"Status")!=0 {return Err(rule("WrongMember"));}
    let worker_id=s.conquest.pick_worker(Placement::Live,|_|true).await.ok_or_else(||rule("BattleServerNotFound"))?.0;
    let members:Vec<i64>=if solo {vec![a]} else {crate::db::query_scalar("SELECT account FROM battle_room_members WHERE room=$1 ORDER BY joined,account")
        .bind(room_id).fetch_all(&mut *db).await?};
    if members.is_empty() || members.len()>3 || ids(r,"MultiplayMemberIds",3)?.into_iter().collect::<BTreeSet<_>>() != members.iter().copied().collect() {
        return Err(rule("WrongMember"));
    }
    let guild:i64=crate::db::query_scalar("SELECT guild_id FROM guild_members WHERE account_id=$1").bind(a).fetch_one(&mut *db).await?;
    let selected=ids(r,"HeroIndices",3)?;
    // AccountIds pairs with HeroIndices and legitimately repeats for each of
    // a player's heroes. Hero-index uniqueness must not be applied to owners.
    let owner_values:Vec<Value>=read_json(r.text("AccountIds")).map_err(|_|rule("WrongMember"))?;
    let owners:Vec<i64>=owner_values.iter().map(|v|v.as_i64().or_else(||v.as_str().and_then(|v|v.parse().ok())).ok_or_else(||rule("WrongMember"))).collect::<Result<_>>()?;
    // The original PartyManager sends only the requester's deck. Followers'
    // decks come from their ready state, never from the host's request.
    if selected.len()!=owners.len() || selected.is_empty() || owners.iter().any(|v|*v!=master) {return Err(rule("NotMatchHeroIndices"));}
    let support=if solo {ids(r,"AiHeroIndices",3)?} else {vec![]};
    if !ids(r,"GroupHeroIndices",32)?.is_empty() || !solo && !ids(r,"AiHeroIndices",32)?.is_empty() {
        return Err(rule("NotMatchHeroIndices"));
    }
    let ticket_cost=if solo {2} else {1};
    let id=uuid::Uuid::new_v4().to_string();let mut accounts=vec![];let mut entries=vec![];let mut all=BTreeSet::new();
    let def=row(s,"Raid",&[("Index",90001),("Level",n(&room,"RaidLevel"))])?;
    for member in &members {
        let same:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM guild_members WHERE account_id=$1 AND guild_id=$2)").bind(member).bind(guild).fetch_one(&mut *db).await?;
        if !same {return Err(rule("WrongMember"));}
        let active:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM battle_runs WHERE account=$1 AND completed=0)").bind(member).fetch_one(&mut *db).await?;
        if active {return Err(rule("AlreadyOnBattleHero"));}
        let state=get(db,*member,"party_member",room_id).await?;
        let main:Vec<i64>=if *member==master {selected.clone()}else {
            state["DeckHeros"].as_object().ok_or_else(||rule("WrongMember"))?.keys()
                .map(|key|key.parse::<i64>().map_err(|_|rule("NotMatchHeroIndices"))).collect::<Result<_>>()?
        };
        if main.is_empty() || main.len()>3 {return Err(rule("NotMatchHeroIndices"));}
        if *member!=master && state["IsBattleReady"]!=true {
            return Err(rule("WrongMember"));
        }
        let mut own=main.clone();own.extend(&support);
        let req=request(json!({"RaidIndex":90001,"RaidLevel":n(&room,"RaidLevel"),"ChapterIndex":9900,"DungeonIndex":n(&room,"RaidLevel"),
            "HeroIndices":main,"AiHeroIndices":support,"DungeonDifficulty":r.number("DungeonDifficulty",0)?}));
        let ban=conquest::validate(db,s,*member,&req).await?;
        let mut heroes=serde_json::Map::new();
        for hero in &own {
            if !all.insert(*hero) {return Err(rule("DuplicatedHero"));}
            super::dispatch::ensure_available(db,*member,&[*hero],None).await?;
            let h=special::cached_hero(db,*member,*hero as i32).await?;
            if n(&h,"Level")<n(def,"ReqHeroLevel") {return Err(rule("NotAvailableHero"));}
            ensure_ban(s,ban,*hero)?;
            heroes.insert(hero.to_string(),h);
        }
        // Validate balances before anyone is charged. The actual debit occurs
        // together, only once all players have loaded the combat scene.
        if n(&conquest::tickets(db,s,*member,0).await?,"NewValue")<ticket_cost {return Err(rule("NotEnoughDungeonKey"));}
        let user=crate::db::query("SELECT (CASE WHEN a.nick IS NULL OR a.nick = '' THEN a.nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = a.account_id), '') || a.nick END) AS nick,u.team_level,u.avatar_hero_index FROM accounts a JOIN user_info u USING(account_id) WHERE a.account_id=$1")
            .bind(member).fetch_one(&mut *db).await?;
        let mut account=conquest::combat_buffs(db,s,*member).await?;
        account["UserInfo"]=json!({"AccountId":member,"Nick":user.get::<String,_>("nick"),"TeamLevel":user.get::<i64,_>("team_level"),"AvatarHeroIndex":user.get::<i64,_>("avatar_hero_index")});
        // The worker marks GroupHeroInfos as the support formation while
        // HeroInfos retains every owned actor for combat and result ownership.
        let sub= support.iter().map(|h|(h.to_string(),heroes[&h.to_string()].clone())).collect::<serde_json::Map<_,_>>();
        account["HeroInfos"]=json!(heroes);account["AiHeroInfos"]=json!({});
        account["GroupHeroInfos"]=json!(sub);accounts.push(account);
        let mut entry=json!({"RunId":id,"CoopRunId":id,"CoopMaster":master,"CoopCharged":false,"ConquestTicketCost":ticket_cost,"ServiceOwned":true,
            "ChapterIndex":9900,"DungeonIndex":n(&room,"RaidLevel"),"DungeonDifficulty":r.number("DungeonDifficulty",0)?,"Heroes":own,"Request":req.0});
        let mut out=response(s,"campaign/begin_campaign");conquest::enter(db,s,*member,&req,&mut entry,&mut out).await?;
        out["BattleServerAddress"]=json!(s.conquest.address);out["BattleServerPort"]=json!(s.conquest.port);
        out["MasterServerAddress"]=json!(s.conquest.address);out["MasterServerPort"]=json!(s.conquest.port);
        out["StaminaResult"]=conquest::tickets(db,s,*member,0).await?;out["MultiplayRewardItems"]=json!([]);
        entries.push((*member,entry,out));
    }
    if all.len()>7 {return Err(rule("NotMatchHeroIndices"));}
    let payload=json!({"RunId":id,"ConquestTicketCost":ticket_cost,"BossHp":entries[0].1["ConquestBossHp"],"BossIndex":entries[0].1["ConquestBossIndex"],"Seed":(now()%i32::MAX as i64),
        "Simulation":{"Uid":id,"ChapterIndex":9900,"DungeonIndex":n(&room,"RaidLevel"),"DungeonDifficulty":r.number("DungeonDifficulty",0)?,"RepeatCount":1,"RemainCount":1,"AccountInfos":accounts}});
    let result=entries.iter().find(|v|v.0==a).unwrap().2.clone();
    for (member,entry,out) in entries {
        crate::db::query("INSERT INTO battle_runs(account,run_id,started,completed,entry,begin_response) VALUES($1,$2,$3,0,$4,$5) ON CONFLICT(account) DO UPDATE SET run_id=excluded.run_id,started=excluded.started,completed=0,entry=excluded.entry,begin_response=excluded.begin_response")
            .bind(member).bind(format!("{id}:{member}")).bind(now()).bind(entry.to_string()).bind(out.to_string()).execute(&mut *db).await?;
    }
    room["Status"]=json!(2);room["ConquestRunId"]=json!(id);
    crate::db::query("UPDATE battle_rooms SET data=$1,updated=$2 WHERE id=$3").bind(room.to_string()).bind(now()).bind(room_id).execute(&mut *db).await?;
    s.conquest.runs.insert(id.clone(),Arc::new(Mutex::new(Run{id,worker:worker_id,master,room:room_id,members,payload,
        entered:BTreeSet::new(),ready:BTreeSet::new(),sent:BTreeSet::new(),departed:BTreeSet::new(),offline:BTreeSet::new(),cancelled:BTreeSet::new(),disconnect_cutoffs:Default::default(),logs:vec![],pending_actions:vec![],result:None,started:false,wave_started:false,prepared:false,created:now(),time_ms:0})));
    Ok(result)
}
fn ensure_ban(s:&AppState,ban:i64,hero:i64)->Result<()> {
    let code=s.tables.battle.find("BattleHero",&[("Index",hero)]).and_then(|v|v["CodeName"].as_str()).unwrap_or("");
    if s.tables.arena_guild.rows("BanRule").iter().any(|v|n(v,"Index")==ban && v["BanValue2"].as_str().unwrap_or("").split(',').any(|name|name==code)) {
        return Err(rule("NotAvailableHero"));
    }
    Ok(())
}

pub(crate) async fn party_start(db:&mut DbConn,s:&AppState,a:i64,room:&Value)->Result<Value> {
    let id=room["ConquestRunId"].as_str().or_else(||room["CoopRunId"].as_str()).ok_or_else(||rule("InvalidRoomInfo"))?;
    if !s.conquest.runs.contains_key(id) {return Err(rule("BattleServerNotFound"));}
    if n(room,"MasterAccountId")!=a {return Err(rule("WrongMember"));}
    let members:Vec<i64>=crate::db::query_scalar("SELECT account FROM battle_room_members WHERE room=$1 ORDER BY joined,account").bind(n(room,"RoomNo")).fetch_all(&mut *db).await?;
    let mut heroes=vec![];let mut owners=vec![];
    for member in &members {
        let raw:String=crate::db::query_scalar("SELECT entry FROM battle_runs WHERE account=$1").bind(member).fetch_one(&mut *db).await?;
        let entry:Value=read_json(&raw)?;
        // A member who exited to the room is not part of a retried run.
        if entry["CoopRunId"]!=json!(id) {continue;}
        for hero in entry["Heroes"].as_array().unwrap() {heroes.push(hero.clone());owners.push(json!(member));}
    }
    Ok(json!({"BattleServerAddress":s.conquest.address,"BattleServerPort":s.conquest.port,"MasterServerAddress":s.conquest.address,"MasterServerPort":s.conquest.port,
        "RaidIndex":room["RaidIndex"],"RaidLevel":room["RaidLevel"],"RewardItems":[],"OnetimeBooster":false,"HeroIndices":heroes,"AccountIds":owners}))
}

pub(crate) async fn serve(listener:TcpListener,s:AppState)->std::io::Result<()> {
    let liveness=s.clone();crate::database::spawn_labelled("task:conquest-liveness",async move {
        let mut interval=tokio::time::interval(std::time::Duration::from_secs(5));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {interval.tick().await;
            if let Err(error)=flush_heartbeats(&liveness).await {tracing::warn!(%error,"Battle room heartbeat persistence failed; will retry");}
        }
    });
    let cleanup=s.clone();crate::database::spawn_labelled("task:conquest-cleanup",async move {
        let mut interval=tokio::time::interval(std::time::Duration::from_secs(2));
        loop {interval.tick().await;
            let handles:Vec<_>=cleanup.conquest.runs.iter().map(|v|v.value().clone()).collect();
            for handle in handles {let mut run=handle.lock().await;
                if let Err(error)=honor::tick(&cleanup,&mut run).await {tracing::warn!(%error,"Honor draft timer failed");}
                if run.result.is_some() && now()-run.created>1800 {cleanup.conquest.runs.remove(&run.id);}
                else if run.result.is_none() && now()-run.created>if run.started {1200}else{120} {
                    if let Err(error)=cancel(&cleanup,&run).await {tracing::warn!(%error,"Conquest cleanup failed");}
                }
            }
        }
    });
    loop {let (socket,_)=listener.accept().await?;let s=s.clone();crate::database::spawn_labelled("task:battle-connection",async move {
        if let Err(error)=connection(socket,s).await {tracing::debug!(%error,"Conquest connection closed");}
    });}
}
// A process restart cannot resume a native worker's in-memory engine. Recover
// only unfinished Conquest service runs, atomically and once; ordinary runs and
// already committed scores are left intact.
pub(crate) async fn recover_orphaned(s:&AppState)->Result<()> {
    let mut db=crate::database::begin(&s.db).await?;
    crate::api::community::arena::online::recover(&mut db,s).await?;
    crate::db::query("UPDATE battle_runs SET started=started WHERE completed=0 AND json_extract(entry,'$.CoopRunId') IS NOT NULL").execute(&mut *db).await?;
    let entries:Vec<(i64,String)>=crate::db::query_as("SELECT account,entry FROM battle_runs WHERE completed=0 AND json_extract(entry,'$.CoopRunId') IS NOT NULL").fetch_all(&mut *db).await?;
    for (a,raw) in entries {
        let entry:Value=read_json(&raw)?;
        if entry["PartyCampaign"] == true {
            let mut entry = entry.clone();
            super::entry_costs::settle(&mut db,s,a,&mut entry,false,&mut json!({})).await?;
        } else if entry["CoopCharged"]==true {
            crate::db::query("UPDATE community_state SET data=json_set(data,'$.Count',json_extract(data,'$.Count')+$1) WHERE owner=$2 AND kind='guild_conquest_keys' AND idx=0").bind(n(&entry,"ConquestTicketCost").max(1)).bind(a).execute(&mut *db).await?;
        }
        crate::db::query("UPDATE battle_runs SET completed=1,entry=json_set(entry,'$.CoopCancelled',json('true')) WHERE account=$1 AND completed=0").bind(a).execute(&mut *db).await?;
    }
    crate::db::query("UPDATE battle_rooms SET data=json_remove(json_set(data,'$.Status',0),'$.ConquestRunId') WHERE json_extract(data,'$.ConquestRunId') IS NOT NULL").execute(&mut *db).await?;
    crate::db::query("UPDATE battle_rooms SET data=json_remove(json_set(data,'$.Status',0),'$.CoopRunId') WHERE json_extract(data,'$.CoopRunId') IS NOT NULL").execute(&mut *db).await?;
    db.commit().await?;Ok(())
}
async fn connection(socket:TcpStream,s:AppState)->Result<()> {
    socket.set_nodelay(true).map_err(|_|rule("InvalidValue"))?;
    connection_stream(socket,s,true).await
}
pub(crate) async fn connection_stream<S>(socket:S,s:AppState,allow_worker:bool)->Result<()>
where S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static {
    let (mut reader,mut writer)=tokio::io::split(socket);
    let (tx,mut rx)=mpsc::channel::<Packet>(1024);let connection_id=uuid::Uuid::new_v4().to_string();
    let (close_tx,mut close_rx)=tokio::sync::watch::channel(false);
    s.conquest.disconnects.insert(connection_id.clone(),close_tx.clone());
    let writer_task=tokio::spawn(async move {
        while let Some((name,body))=rx.recv().await {
            if !matches!(tokio::time::timeout(std::time::Duration::from_secs(5),writer.write_all(&encode_packet(&name,&body))).await,Ok(Ok(()))) {break;}
        }
        let _=close_tx.send(true);
    });
    let mut buffer=vec![];let mut chunk=[0_u8;16384];let mut account=0;let mut worker=false;let mut battle_run=None;let mut session_key=String::new();
    let outcome=async {
        loop {
            let count=tokio::time::timeout(std::time::Duration::from_secs(90),reader.read(&mut chunk)).await.map_err(|_|rule("SessionExpired"))?.map_err(|_|rule("InvalidValue"))?;
            if count==0 {return Ok(());}
            buffer.extend_from_slice(&chunk[..count]);if buffer.len()>8*1024*1024 {return Err(rule("InvalidValue"));}
            while let Some(end)=buffer.iter().position(|v|*v==b'\n') {
                let frame:Vec<_>=buffer.drain(..=end).collect();let (name,body)=decode_packet(&frame)?;
                if account==0 && !worker {
                    if name=="WorkerLogin" {
                        if !allow_worker {return Err(rule("Unauthorized"));}
                        let key=s.battle_service_key.as_ref().as_ref().ok_or_else(||rule("Unauthorized"))?;
                        let supplied=body["Key"].as_str().unwrap_or("");
                        if key.len()!=supplied.len() || !key.as_bytes().iter().zip(supplied.as_bytes()).fold(0_u8,|v,(a,b)|v|(a^b)).eq(&0) {return Err(rule("Unauthorized"));}
                        let mut active=s.conquest.workers.write().await;
                        active.retain(|w|!w.sender.is_closed());
                        if active.len()>=s.conquest.max_workers {return Err(rule("AlreadyOnBattleHero"));}
                        active.push(Worker{id:connection_id.clone(),sender:tx.clone(),arena_version:number(&body,"ArenaVersion"),challenge_version:number(&body,"ChallengeRaidVersion"),dispatch_version:number(&body,"DispatchVersion")});worker=true;
                        let workers=active.len();drop(active);
                        tracing::info!(arena_version=number(&body,"ArenaVersion"), challenge_raid_version=number(&body,"ChallengeRaidVersion"), workers, "Native battle worker authenticated");
                        tx.send(("WorkerLoginRes".into(),json!({"Result":"Success"}))).await.map_err(|_|rule("InvalidValue"))?;
                    } else if name=="BattleLoginReq" {
                        let session=s.get_session(body["SessionKey"].as_str().unwrap_or("")).ok_or_else(||rule("SessionExpired"))?;
                        account=session.account_id;session_key=session.session_key.clone();
                        if account<=0 || account!=number(&body,"AccountId") {return Err(rule("WrongMember"));}
                        let mut db=s.db.acquire().await?;
                        let match_uid=number(&body,"MatchUid");
                        let id = if match_uid>0 {
                            let valid:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM arena_runs WHERE +account=$1 AND status IN ('battle','complete') AND json_extract(data,'$.OnlineMatchUid')=$2)")
                                .bind(account).bind(match_uid).fetch_one(&mut *db).await?;
                            if !valid {return Err(rule("WrongMember"));}
                            format!("arena:{match_uid}")
                        } else {
                            let entry:Option<String>=crate::db::query_scalar("SELECT entry FROM battle_runs WHERE account=$1").bind(account).fetch_optional(&mut *db).await?;
                            let entry:Value=read_json(&entry.ok_or_else(||rule("MultiplayInfoNotFound"))?)?;
                            if n(&entry,"CoopMaster")!=number(&body,"MasterId") {return Err(rule("WrongMember"));}
                            entry["CoopRunId"].as_str().ok_or_else(||rule("MultiplayInfoNotFound"))?.to_owned()
                        };
                        // Packet handling locks the run before using the DB.
                        // Login must release its connection before that lock,
                        // or a concurrent heartbeat/start can deadlock loading.
                        drop(db);
                        let handle=s.conquest.runs.get(&id).ok_or_else(||rule("BattleServerNotFound"))?.clone();let run=handle.lock().await;
                        if !run.members.contains(&account) {return Err(rule("WrongMember"));}
                        // The previous battle's socket can finish closing after
                        // the next authenticated entry has already been made.
                        match s.conquest.peers.entry(account) {
                            dashmap::mapref::entry::Entry::Occupied(mut peer) => {
                                if peer.get().run==id && !peer.get().sender.is_closed() {return Err(rule("AlreadyOnBattleHero"));}
                                peer.insert(Peer{id:connection_id.clone(),run:id.clone(),sender:tx.clone()});
                            }
                            dashmap::mapref::entry::Entry::Vacant(peer) => {peer.insert(Peer{id:connection_id.clone(),run:id.clone(),sender:tx.clone()});}
                        }
                        battle_run=Some(id.to_owned());
                        tx.send(("BattleLoginRes".into(),json!({"Result":"Success","RequestId":body["RequestId"],"ReplayBufferMs":replay_buffer_ms(match_uid>0)}))).await.map_err(|_|rule("InvalidValue"))?;
                        if honor::drafting(&run) {
                            tx.send(("BattleBanPickStartNot".into(),json!({}))).await.map_err(|_|rule("InvalidValue"))?;
                        }
                    } else {return Err(rule("Unauthorized"));}
                } else if worker {
                    let run_id=body["RunId"].as_str().map(str::to_owned);
                    if let Err(error) = worker_packet(&s,&connection_id,&name,body).await {
                        // One run's bad packet or failed settlement ends that run
                        // only; every other battle on this worker keeps going.
                        let Some(run_id)=run_id else {
                            tracing::warn!(%error, protocol=%name, "Native battle worker packet rejected"); return Err(error);
                        };
                        tracing::warn!(%error, protocol=%name, run=%run_id, "Native battle worker packet rejected; ending that run");
                        if let Err(error)=fail_run(&s,&connection_id,&run_id).await {
                            tracing::warn!(%error, run=%run_id, "Ending the rejected run failed");
                        }
                    }
                } else {
                    if !s.conquest.peers.get(&account).is_some_and(|peer|peer.id==connection_id) {return Err(rule("WrongMember"));}
                    // A login on another device ends this session (user::login).
                    if s.get_session(&session_key).is_none() {return Err(rule("SessionExpired"));}
                    if let Err(error) = player_packet_for_run(&s,account,battle_run.as_deref().unwrap(),&name,body,&tx).await {
                        tracing::warn!(%error, protocol=%name, account, "Battle player packet rejected"); return Err(error);
                    }
                }
            }
        }
    };
    let outcome:Result<()>=tokio::select! {
        result=outcome => result,
        _=close_rx.changed()=>Err(rule("InvalidValue")),
    };
    if worker {
        s.conquest.workers.write().await.retain(|v|v.id!=connection_id);
        let handles:Vec<_>=s.conquest.runs.iter().map(|v|v.value().clone()).collect();
        for handle in handles {let run=handle.lock().await;if run.worker==connection_id && run.result.is_none() {let _=cancel(&s,&run).await;}}
    } else if account>0 {
        s.conquest.peers.remove_if(&account,|_,v|v.id==connection_id);
        if let Some(id)=battle_run {
            if let Some(handle)=s.conquest.runs.get(&id).map(|v|v.value().clone()) {
                let mut run=handle.lock().await;
                if run.payload["ArenaMatch"]==true && run.result.is_none() && !s.conquest.peers.contains_key(&account) {
                    let cutoff=(run.time_ms,run.logs.len());
                    run.disconnect_cutoffs.insert(account,cutoff);
                }
            }
            let s=s.clone();crate::database::spawn_labelled("task:battle-disconnect",async move {
                // Permit a brief transport reconnect, then release abandoned
                // entries instead of blocking the next party for 2–20 minutes.
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                if let Err(error)=cancel_abandoned(&s,&id,Some(account)).await {tracing::warn!(%error,"Abandoned party cleanup failed");}
            });
        }
    }
    s.conquest.disconnects.remove(&connection_id);s.conquest.replays.remove(&connection_id);
    writer_task.abort();outcome
}
/// Ends one run after its worker sent something the server cannot accept,
/// refunding entries exactly like any other cancellation.
async fn fail_run(s:&AppState,worker:&str,id:&str)->Result<()> {
    if id.starts_with("dispatch:") {
        // Dropping the reply makes that repeat retry on a later turn.
        let mut pending=s.conquest.dispatch.lock().await;
        if pending.get(id).is_some_and(|p|p.worker==worker) {pending.remove(id);}
        return Ok(());
    }
    let Some(handle)=s.conquest.runs.get(id).map(|v|v.value().clone()) else {return Ok(());};
    let run=handle.lock().await;
    if run.worker!=worker || run.result.is_some() {return Ok(());}
    cancel(s,&run).await
}
#[cfg(test)]
async fn player_packet(s:&AppState,a:i64,name:&str,body:Value,tx:&Sender)->Result<()> {
    let id=s.conquest.peers.get(&a).ok_or_else(||rule("WrongMember"))?.run.clone();
    player_packet_for_run(s,a,&id,name,body,tx).await
}
async fn player_packet_for_run(s:&AppState,a:i64,id:&str,name:&str,body:Value,tx:&Sender)->Result<()> {
    let received=std::time::Instant::now();
    let handle=s.conquest.runs.get(id).ok_or_else(||rule("BattleServerNotFound"))?.clone();let mut run=handle.lock().await;
    tracing::debug!(run=id, protocol=name, lock_wait_us=received.elapsed().as_micros() as u64,"Battle input received");
    // HTTP cancellations synchronize explicitly after commit. Skills and clock
    // pulses must not wait on the database while holding the live match lock.
    if name.starts_with("BattleBanPick") {return honor::packet(s,&mut run,a,name,&body,tx).await;}
    if matches!(name,"PingReq"|"PingIdleReq") {honor::tick(s,&mut run).await?;}
    let response_name=if matches!(name,"ReserveOnSkillReq"|"ReserveOffSkillReq"|"FireNextSkillReq"|"SetManualTargetReq"|"SetManualMoveReq") {"BaseCreatureActionRes".into()}else{name.strip_suffix("Req").map(|n|format!("{n}Res")).ok_or_else(||rule("InvalidRequest"))?};
    let mut reply=json!({"Result":"Success","RequestId":body["RequestId"]});
    // History to send once the run lock is released: (connection, packets).
    let mut replay:Option<(Option<String>,Vec<Packet>)>=None;
    match name {
        "BattleEnterReq" => {
            if honor::drafting(&run) {reply["Result"]=json!("Fail");}
            else {
            if run.departed.contains(&a) { return Err(rule("WrongMember")); }
            if run.payload["PartyCampaign"] == true {
                let pending: bool = crate::db::query_scalar("SELECT COALESCE(json_extract(entry,'$.PartyResourceChoicePending'),0) FROM battle_runs WHERE account=$1 AND json_extract(entry,'$.CoopRunId')=$2")
                    .bind(a).bind(id).fetch_one(&s.db).await?;
                if pending { return Err(rule("NotCompletedBattle")); }
            }
            // Replay only this participant's current battle, never another room.
            // A long fight's history can take seconds to reach a slow player,
            // so it is copied here and sent after the lock is released. Live
            // packets for this connection are held until it has been sent.
            let connection=s.conquest.peers.get(&a).filter(|peer|peer.run==id).map(|peer|peer.id.clone());
            if let Some(connection)=&connection {s.conquest.replays.insert(connection.clone(),vec![]);}
            let mut history=run.logs.clone();
            run.entered.insert(a);
            run.offline.remove(&a);
            run.disconnect_cutoffs.remove(&a);
            prepare_wave(s,&mut run).await?;
            start_wave(s,&mut run).await?;
            if run.payload["ArenaMatch"]==true {
                if let Some(result)=run.result.as_ref() {
                    // A reconnect must receive the terminal notification after
                    // its log replay even if the old socket received it too.
                    history.push(("BattleResultNot".into(),arena::player_result(&run,a,result)));
                    run.sent.insert(a);
                }
            }
            replay=Some((connection,history));
            }
        }
        "BattleStartReq" => {
            if honor::drafting(&run) {reply["Result"]=json!("Fail");}
            else {
            run.ready.insert(a);
            start_wave(s,&mut run).await?;
            }
        }
        "BattleWaveResumeReq"=>{
            if honor::drafting(&run) {reply["Result"]=json!("Fail");}
            else {s.conquest.send_worker(&run.worker,"WorkerResume",json!({"RunId":id})).await?;}
        }
        "BattleMessageReq" if body["Message"].as_str().is_some_and(|v|v.starts_with(retry::PREFIX)) => {
            // Party Retry votes share the native battle message transport.
            let text=body["Message"].as_str().unwrap_or_default().to_owned();
            if text.len()>64 || !retry::message(s,&mut run,a,&text).await? {reply["Result"]=json!("Fail");}
        }
        "BattleMessageReq" => {
            // Arena emotes are presentation messages, not combat commands. The
            // native client displays its own emote from the notification too.
            let emoticon=body["Message"].as_str().filter(|v|v.len()<=10)
                .and_then(|v|v.parse::<i32>().ok()).filter(|v|*v>0);
            if let Some(emoticon)=emoticon.filter(|_|run.result.is_none() && run.entered.contains(&a) && !run.departed.contains(&a)) {
                // Sender and recipients come from the authenticated match;
                // client-supplied IDs cannot impersonate or message outsiders.
                s.conquest.notify(&run,"BattleMessageNot",json!({"SenderId":a,"GroupType":"None",
                    "ReceiverIds":run.members,"Type":"Emoticon","Content":emoticon.to_string()}));
            } else {
                // A bad or late emote must not close the socket and forfeit.
                reply["Result"]=json!("Fail");
            }
        }
        "PingReq"|"PingIdleReq"=> {
            reply["ClientTimeMs"]=body["ClientTimeMs"].clone();reply["ServerTimeMs"]=json!(run.time_ms);
            if run.payload["ArenaMatch"]!=true && run.room>0 {
                s.conquest.heartbeats.insert(a,(run.room,now()));
            }
            let replay_wave = body.get("ReplayWaveIndex").is_none()
                || number(&body,"ReplayWaveIndex") == number(&run.payload,"ReplayWaveIndex");
            if body["BattleStopped"]==true && replay_wave && !run.sent.contains(&a) {
                if let Some(result)=run.result.clone() {tx.try_send(("BattleResultNot".into(),arena::player_result(&run,a,&result))).map_err(|_|rule("InvalidValue"))?;run.sent.insert(a);}
            }
        }
        "ReserveOnSkillReq"|"ReserveOffSkillReq"|"FireNextSkillReq"|"SetManualTargetReq"|"SetManualMoveReq" => {
            if name=="ReserveOnSkillReq" && ![1,2,3,4,5,10].contains(&number(&body,"SkillSlotIndex")) {return Err(rule("InvalidValue"));}
            // Native clients allow manual reservations during the countdown.
            // Once WaveReady confirms creature creation, apply them while the
            // worker is still paused so the replay can show/cancel the selection.
            // They also replay behind the worker and can send a final action
            // after its result. Neither boundary is a transport failure.
            if run.result.is_none() && !run.departed.contains(&a) && !honor::drafting(&run) {
                let action=json!({"RunId":id,"AccountId":a,"Name":name,"Body":body,"QueuedAtUnixMs":chrono::Utc::now().timestamp_millis()});
                if run.started || (run.prepared && run.payload.get("ReplayWaveIndex").is_some()) {
                    s.conquest.send_worker(&run.worker,"WorkerCommand",action).await?;
                }
                else {
                    if run.pending_actions.len()>=512 {return Err(rule("InvalidValue"));}
                    run.pending_actions.push(action);
                }
            }
        }
        "BattleGiveUpReq" => {
            // The native Victory Quit menu uses this PvP packet, rather than
            // the cooperative WithdrawBattleReq. Acknowledge it normally so
            // an intentional forfeit never becomes a socket protocol error.
            if run.payload["ArenaMatch"]==true {depart_player(s,&mut run,a).await?;}
            else {reply["Result"]=json!("Fail");}
        }
        "WithdrawBattleReq" => {
            depart_player(s,&mut run,a).await?;
        }
        "BattleLeaveReq"|"BattleEndReq"=>{depart_player(s,&mut run,a).await?;},
        _=>return Err(rule("InvalidRequest")),
    }
    // Never wait on this player's socket while holding the match lock: the
    // worker and every other participant need it for the next packet.
    drop(run);
    if let Some((connection,history))=replay {
        let sent=send_replay(s,connection.as_deref(),history,tx).await;
        if sent.is_err() {if let Some(connection)=&connection {s.conquest.replays.remove(connection);}}
        sent?;
    }
    tx.send((response_name,reply)).await.map_err(|_|rule("InvalidValue"))?;Ok(())
}
/// Sends a copied history, then the live packets held for this connection
/// meanwhile, in order. The hold ends atomically once nothing is left, so a
/// later live packet can never overtake a held one.
async fn send_replay(s:&AppState,connection:Option<&str>,history:Vec<Packet>,tx:&Sender)->Result<()> {
    for packet in history {tx.send(packet).await.map_err(|_|rule("InvalidValue"))?;}
    let Some(connection)=connection else {return Ok(());};
    loop {
        if s.conquest.replays.remove_if(connection,|_,held|held.is_empty()).is_some() {return Ok(());}
        let held=match s.conquest.replays.get_mut(connection) {Some(mut held)=>std::mem::take(&mut *held),None=>return Ok(())};
        for packet in held {tx.send(packet).await.map_err(|_|rule("InvalidValue"))?;}
    }
}

/// The original roster remains authoritative for ownership and settlement.
/// Only participants still playing gate loading and every wave, including the first.
async fn prepare_wave(s:&AppState,run:&mut Run)->Result<()> {
    if run.result.is_some() || run.prepared {return Ok(());}
    if honor::drafting(run) {return Ok(());}
    let active:Vec<_>=run.members.iter().filter(|a|!run.departed.contains(a) && !run.offline.contains(a)).collect();
    if active.is_empty() || !active.iter().all(|a|run.entered.contains(a)) {return Ok(());}
    s.conquest.send_worker(&run.worker,"WorkerPrepare",run.payload.clone()).await?;
    run.prepared=true;
    // Preserve the original heroes and settlement roster. Departures recorded
    // before preparation must reach the worker after it has created the run.
    for a in &run.departed {
        s.conquest.send_worker(&run.worker,"WorkerWithdraw",json!({"RunId":run.id,"AccountId":a})).await?;
    }
    Ok(())
}

async fn start_wave(s:&AppState,run:&mut Run)->Result<()> {
    if run.result.is_some() || run.wave_started || !run.prepared {return Ok(());}
    let active=|a:&&i64| !run.departed.contains(*a) && !run.offline.contains(*a);
    if !run.members.iter().any(|a| !run.departed.contains(a) && !run.offline.contains(a))
        || !run.members.iter().filter(active).all(|a|run.ready.contains(a)) {
        return Ok(());
    }
    if !run.started {
        if run.payload["ArenaMatch"] == true {
            arena::charge(s,run).await?;
        } else {
        let mut cancelled=vec![];
        let mut db=crate::database::begin(&s.db).await?;
        crate::postgres::lock_account(&mut *db, run.master).await?;
        for member in &run.members {
            if run.payload["PartyCampaign"] == true {
                // A guest who leaves before BeginCampaign never confirmed its
                // resource choice. Cancel its provisional entry without loot.
                let raw:String=crate::db::query_scalar("SELECT entry FROM battle_runs WHERE account=$1 AND json_extract(entry,'$.CoopRunId')=$2")
                    .bind(member).bind(&run.id).fetch_one(&mut *db).await?;
                let mut entry:Value=read_json(&raw)?;
                if entry["PartyResourceChoicePending"] == true {
                    super::entry_costs::settle(&mut db,s,*member,&mut entry,false,&mut json!({})).await?;
                    entry["CoopCancelled"]=json!(true);
                    crate::db::query("UPDATE battle_runs SET completed=1,entry=$1 WHERE account=$2 AND json_extract(entry,'$.CoopRunId')=$3")
                        .bind(entry.to_string()).bind(member).bind(&run.id).execute(&mut *db).await?;
                    cancelled.push(*member);
                    continue;
                }
            }
            if run.payload["PartyCampaign"] != true {conquest::tickets(&mut db,s,*member,number(&run.payload,"ConquestTicketCost").max(1)).await?;}
            crate::db::query("UPDATE battle_runs SET entry=json_set(entry,'$.CoopCharged',json('true')) WHERE account=$1 AND completed=0 AND json_extract(entry,'$.CoopRunId')=$2")
                .bind(member).bind(&run.id).execute(&mut *db).await?;
        }
        db.commit().await?;
        run.cancelled.extend(cancelled);
        }
    }
    s.conquest.send_worker(&run.worker,"WorkerStart",json!({"RunId":run.id})).await?;
    run.started=true;run.wave_started=true;
    for action in std::mem::take(&mut run.pending_actions) {s.conquest.send_worker(&run.worker,"WorkerCommand",action).await?;}
    Ok(())
}

async fn depart_player(s:&AppState,run:&mut Run,a:i64)->Result<()> {
    if run.payload["ArenaMatch"] == true && run.result.is_none() {
        return arena::depart(s,run,a).await;
    }
    if run.result.is_none() && !run.departed.contains(&a) {
        let who=retry::nick(run,a);retry::cancel_vote(s,run,"Left",&who);
        // The existing native worker hands this player's heroes to AI.
        if run.prepared {s.conquest.send_worker(&run.worker,"WorkerWithdraw",json!({"RunId":run.id,"AccountId":a})).await?;}
        run.departed.insert(a);
        run.pending_actions.retain(|action|number(action,"AccountId")!=a);
        if !run.started && run.members.iter().all(|a|run.departed.contains(a)) {return cancel(s,run).await;}
        prepare_wave(s,run).await?;
        start_wave(s,run).await?;
    }
    Ok(())
}

/// The native party exit button leaves the room over HTTP. Its battle socket
/// may remain connected while the client returns to the lobby.
pub(crate) async fn room_departed(s:&AppState,a:i64,room:i64)->Result<()> {
    let raw:Option<String>=crate::db::query_scalar("SELECT entry FROM battle_runs WHERE account=$1 AND completed=0")
        .bind(a).fetch_optional(&s.db).await?;
    let Some(raw)=raw else {return Ok(());};let entry:Value=read_json(&raw)?;
    let Some(id)=entry["CoopRunId"].as_str() else {return Ok(());};
    let Some(handle)=s.conquest.runs.get(id).map(|v|v.value().clone()) else {return Ok(());};
    let mut run=handle.lock().await;
    if run.room==room && run.members.contains(&a) {depart_player(s,&mut run,a).await?;}
    Ok(())
}
async fn worker_packet(s:&AppState,worker:&str,name:&str,body:Value)->Result<()> {
    if name=="WorkerPing" {return Ok(());}
    let id=body["RunId"].as_str().ok_or_else(||rule("InvalidValue"))?;
    if id.starts_with("dispatch:") {return dispatch_worker::packet(s,worker,name,&body).await;}
    let Some(handle)=s.conquest.runs.get(id).map(|v|v.value().clone()) else {return Ok(());};let mut run=handle.lock().await;
    if run.worker!=worker {return Err(rule("Unauthorized"));}
    if run.result.is_some() {return Ok(());}
    if name=="WorkerPacket" {
        let name=body["Name"].as_str().ok_or_else(||rule("InvalidValue"))?;
        if !matches!(name,"BattleLogNot"|"WaveReadyNot"|"WaveEndNot"|"SetNextTeamNot") {return Err(rule("InvalidValue"));}
        let packet=body["Body"].clone();
        if name=="SetNextTeamNot" {
            let raid=row(s,"Raid",&[("Index",number(&run.payload,"RaidIndex")),("Level",number(&run.payload,"RaidLevel"))])?;
            if run.payload["PartyCampaign"]!=true || n(raid,"Type")!=16
                || number(&packet,"ChatperIndex")!=number(&run.payload["Simulation"],"ChapterIndex")
                || number(&packet,"DungeonIndex")!=number(&run.payload["Simulation"],"DungeonIndex")
                || number(&packet,"DeckIndex")!=1 {return Err(rule("InvalidValue"));}
        }
        if name=="WaveReadyNot" {
            run.ready.clear(); run.wave_started=false;
            run.payload["ReplayWaveIndex"] = json!(number(&packet,"WaveIndex"));
            // Inputs received while heroes were loading are now safe to apply;
            // waiting for WorkerStart would hide reservations until combat.
            for action in std::mem::take(&mut run.pending_actions) {s.conquest.send_worker(&run.worker,"WorkerCommand",action).await?;}
        }
        if name=="BattleLogNot" {
            run.time_ms=number(&packet,"ServerTimeMs");
            if packet["BattleLogs"].as_array().is_some_and(|logs|logs.is_empty()) {
                // Clock-only updates keep live replays responsive, but carry no
                // combat history to retain or resend on a later reconnect.
                s.conquest.notify(&run,name,packet);
                return Ok(());
            }
        }
        if run.logs.len()>20000 {return Err(rule("InvalidValue"));}
        run.logs.push((name.into(),packet.clone()));s.conquest.notify(&run,name,packet);
    } else if name=="WorkerResult" {
        if !run.started {return Err(rule("InvalidValue"));}
        if run.payload["ArenaMatch"] == true {
            return arena::finish(s,&mut run,&body,None).await;
        }
        retry::cancel_vote(s,&mut run,"Ended","");
        #[cfg(test)]
        if let Some(path)=s.tables.arena_guild.rules["NativeConquestCapturePath"].as_str() {std::fs::write(path,body.to_string()).unwrap();}
        settle(s,&run,&body).await?;
        let alive=body["Creatures"].as_array().ok_or_else(||rule("InvalidValue"))?.iter().filter(|v|number(v,"TeamId")==0 && number(v,"Hp")>0).map(|v|json!(number(v,"Index"))).collect::<Vec<_>>();
        let result=json!({"Win":body["Win"],"Star":if body["Win"]==true {number(&run.payload["Simulation"],"DungeonDifficulty")*10+3}else{0},"Dropped":false,"KillCount":{},"AliveHeroIndices":alive,"MaxWaveIndex":body["MaxWaveIndex"]});
        // Wait for each client's replay to reach the final wave end. The native
        // result handler then stops its thread before reading the final instance.
        run.result=Some(result);
    } else {return Err(rule("InvalidRequest"));}
    Ok(())
}
async fn settle(s:&AppState,run:&Run,body:&Value)->Result<()> {
    if run.payload["PartyCampaign"] == true { return party::settle_party(s,run,body).await; }
    let creatures=body["Creatures"].as_array().ok_or_else(||rule("InvalidValue"))?;
    let boss=number(&run.payload,"BossIndex");let hp=number(&run.payload,"BossHp");
    let boss_report=creatures.iter().find(|v|number(v,"TeamId")==1 && number(v,"Index")==boss).ok_or_else(||rule("InvalidValue"))?;
    let end_hp=number(boss_report,"Hp");
    if end_hp<0 || end_hp>hp {return Err(rule("InvalidValue"));}
    let contributions=body["AccountDamage"].as_object().ok_or_else(||rule("InvalidValue"))?;
    if contributions.len()!=run.members.len() {return Err(rule("InvalidValue"));}
    for a in &run.members {
        let damage=contributions.get(&a.to_string()).and_then(Value::as_i64).ok_or_else(||rule("InvalidValue"))?;if damage<0 {return Err(rule("InvalidValue"));}
    }
    // The party's score is shared by the number of heroes each player brought,
    // not by damage dealt (a carry would otherwise take nearly all of it).
    let accounts=run.payload["Simulation"]["AccountInfos"].as_array().ok_or_else(||rule("InvalidValue"))?;
    let heroes=|a:i64| accounts.iter().find(|v|number(&v["UserInfo"],"AccountId")==a)
        .and_then(|v|v["HeroInfos"].as_object()).map_or(0,|h|h.len() as i64);
    let total:i64=run.members.iter().map(|a|heroes(*a)).sum();
    let lost_hp=if matches!(number(&run.payload["Simulation"],"DungeonIndex"),3|103) {number(boss_report,"GivedDamage")} else {hp-end_hp};
    if lost_hp<0 {return Err(rule("InvalidValue"));}let mut assigned=0_i64;
    let mut db=crate::database::begin(&s.db).await?;crate::postgres::lock_account(&mut *db, run.master).await?;
    for (index,a) in run.members.iter().enumerate() {
        let (completed,raw):(i64,String)=crate::db::query_as("SELECT completed,entry FROM battle_runs WHERE account=$1").bind(a).fetch_one(&mut *db).await?;
        let mut entry:Value=read_json(&raw)?;
        if entry["CoopRunId"]!=run.id || entry["CoopCharged"]!=true {return Err(rule("InvalidValue"));}
        if completed>0 {continue;}
        let own=creatures.iter().filter(|v|number(v,"TeamId")==0 && number(v,"AccountId")==*a).cloned().collect::<Vec<_>>();
        let sum=heroes(*a);
        let portion=if index==run.members.len()-1 {lost_hp-assigned}else if total>0 {(lost_hp as i128*sum as i128/total as i128) as i64}else{lost_hp/run.members.len() as i64};assigned+=portion;
        let mut report=own;report.push(json!({"Index":boss,"TeamId":1,"Hp":if number(&entry,"ConquestLevel")==3 {end_hp}else{hp-portion},"GivedDamage":portion}));
        let request=request(json!({"CreatureInfoString":json!(report).to_string(),"Completed":body["Win"],"PureBattleTime":number(body,"TimeMs")/1000}));
        let mut out=response(s,"campaign/end_campaign");conquest::finish(&mut db,s,*a,&request,&entry,&mut out).await?;
        crate::api::progression::worker_defeats(&mut db,s,*a,body).await?;
        out["CampaignResults"]=json!([]);entry["ConquestEndResponse"]=out;
        crate::db::query("UPDATE battle_runs SET completed=1,entry=$1 WHERE account=$2 AND completed=0").bind(entry.to_string()).bind(a).execute(&mut *db).await?;
    }
    crate::db::query("UPDATE battle_rooms SET data=json_remove(json_set(data,'$.Status',0),'$.ConquestRunId'),updated=$1 WHERE id=$2 AND json_extract(data,'$.ConquestRunId')=$3")
        .bind(now()).bind(run.room).bind(&run.id).execute(&mut *db).await?;
    crate::db::query("UPDATE battle_room_members SET updated=MAX(updated,$1) WHERE room=$2")
        .bind(now()).bind(run.room).execute(&mut *db).await?;
    db.commit().await?;Ok(())
}
async fn cancel(s:&AppState,run:&Run)->Result<()> {
    if run.payload["ArenaMatch"] == true {return arena::cancel(s,run).await;}
    let mut db=crate::database::begin(&s.db).await?;crate::postgres::lock_account(&mut *db, run.master).await?;
    for a in &run.members {
        let raw:Option<String>=crate::db::query_scalar("SELECT entry FROM battle_runs WHERE account=$1 AND completed=0 AND json_extract(entry,'$.CoopRunId')=$2").bind(a).bind(&run.id).fetch_optional(&mut *db).await?;
        if let Some(raw)=raw {
            let entry:Value=read_json(&raw)?;
            if entry["PartyCampaign"] == true {
                let mut entry = entry.clone();
                super::entry_costs::settle(&mut db,s,*a,&mut entry,false,&mut json!({})).await?;
            } else if entry["CoopCharged"]==true {
                crate::db::query("UPDATE community_state SET data=json_set(data,'$.Count',json_extract(data,'$.Count')+$1) WHERE owner=$2 AND kind='guild_conquest_keys' AND idx=0").bind(n(&entry,"ConquestTicketCost").max(1)).bind(a).execute(&mut *db).await?;
            }
            crate::db::query("UPDATE battle_runs SET completed=1,entry=json_set(entry,'$.CoopCancelled',json('true')) WHERE account=$1").bind(a).execute(&mut *db).await?;
        }
    }
    crate::db::query("UPDATE battle_rooms SET data=json_remove(json_set(data,'$.Status',0),'$.ConquestRunId'),updated=$1 WHERE id=$2 AND json_extract(data,'$.ConquestRunId')=$3")
        .bind(now()).bind(run.room).bind(&run.id).execute(&mut *db).await?;
    crate::db::query("UPDATE battle_rooms SET data=json_remove(json_set(data,'$.Status',0),'$.CoopRunId'),updated=$1 WHERE id=$2 AND json_extract(data,'$.CoopRunId')=$3")
        .bind(now()).bind(run.room).bind(&run.id).execute(&mut *db).await?;
    crate::db::query("UPDATE battle_room_members SET updated=MAX(updated,$1) WHERE room=$2")
        .bind(now()).bind(run.room).execute(&mut *db).await?;
    db.commit().await?;
    s.conquest.notify(run,"BattleEndNot",json!({"Reason":"MasterLogOff"}));
    let _=s.conquest.send_worker(&run.worker,"WorkerCancel",json!({"RunId":run.id})).await;s.conquest.runs.remove(&run.id);Ok(())
}

async fn cancel_abandoned(s:&AppState,id:&str,disconnected:Option<i64>)->Result<()> {
    let Some(handle)=s.conquest.runs.get(id).map(|v|v.value().clone()) else {return Ok(());};
    let mut run=handle.lock().await;
    if run.result.is_none() {
        let connected:BTreeSet<_>=s.conquest.peers.iter()
            .filter(|peer|peer.run==id && !peer.sender.is_closed()).map(|peer|*peer.key()).collect();
        if run.payload["ArenaMatch"] == true {
            if connected.is_empty() || (!run.started && run.payload["Draft"].is_null()) {return cancel(s,&run).await;}
            if let Some(a)=disconnected.filter(|a|!connected.contains(a)) {return arena::depart(s,&mut run,a).await;}
            return Ok(());
        }
        if connected.is_empty() && run.started && run.payload["PartyCampaign"]!=true {
            // Conquest tickets were charged when the fight started. Losing every
            // socket must not refund them and erase the damage already dealt
            // (closing the game would reroll a bad run). Treat it like every
            // player leaving: the worker ends the fight and it settles normally.
            let remaining:Vec<i64>=run.members.iter().copied().filter(|a|!run.departed.contains(a)).collect();
            for a in remaining {depart_player(s,&mut run,a).await?;}
        } else if connected.is_empty() {
            cancel(s,&run).await?;
        } else {
            run.offline.retain(|a|!connected.contains(a));
            if let Some(a)=disconnected.filter(|a|!connected.contains(a)) {run.offline.insert(a);}
            // This also releases a barrier whose other players became ready
            // before the disconnected player's reconnect grace elapsed.
            prepare_wave(s,&mut run).await?;
            start_wave(s,&mut run).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn battle_delivery_failure_closes_the_transport_and_removes_its_registration() {
        use super::*;
        let s=crate::api::community::tests::setup().await;
        let (protocol,mut client)=tokio::io::duplex(64);
        let state=s.clone();let task=tokio::spawn(connection_stream(protocol,state,false));
        tokio::time::timeout(std::time::Duration::from_secs(2),async {
            while s.conquest.disconnects.is_empty() {tokio::task::yield_now().await;}
        }).await.unwrap();
        let close=s.conquest.disconnects.iter().next().unwrap().value().clone();
        close.send(true).unwrap();
        assert!(tokio::time::timeout(std::time::Duration::from_secs(2),task).await.unwrap().unwrap().is_err());
        assert!(s.conquest.disconnects.is_empty());
        let mut byte=[0];
        assert_eq!(tokio::time::timeout(std::time::Duration::from_secs(2),client.read(&mut byte)).await.unwrap().unwrap(),0);
    }

    #[tokio::test]
    async fn battle_queue_overflow_disconnects_only_the_slow_peer() {
        use super::*;
        let hub=BattleHub::default();
        let (slow,mut slow_rx)=mpsc::channel(1);
        let (healthy,mut healthy_rx)=mpsc::channel(4);
        let (close,close_rx)=tokio::sync::watch::channel(false);
        hub.disconnects.insert("slow".into(),close);
        let slow=Peer{id:"slow".into(),run:"match".into(),sender:slow};
        let healthy=Peer{id:"healthy".into(),run:"match".into(),sender:healthy};
        assert!(hub.deliver(&slow,"BattleLogNot",json!({"No":1})));
        assert!(!hub.deliver(&slow,"BattleLogNot",json!({"No":2})));
        assert!(*close_rx.borrow(),"Overflow must close the stream, never silently continue with a missing log");
        assert!(hub.deliver(&healthy,"BattleLogNot",json!({"No":1})));
        assert!(hub.deliver(&healthy,"BattleLogNot",json!({"No":2})));
        assert_eq!(healthy_rx.recv().await.unwrap().1["No"],1);
        assert_eq!(healthy_rx.recv().await.unwrap().1["No"],2);
        assert_eq!(slow_rx.recv().await.unwrap().1["No"],1);
    }

    #[tokio::test]
    async fn readiness_requires_live_worker_and_supported_capabilities() {
        use super::*;
        use axum::http::StatusCode;
        let hub = BattleHub::default();
        assert_eq!(hub.readiness().await, StatusCode::SERVICE_UNAVAILABLE);
        let (sender, receiver) = mpsc::channel(1);
        *hub.workers.write().await=vec!(Worker { id: "health-test".into(), sender,
            arena_version: 1, challenge_version: 0, dispatch_version:0 });
        assert_eq!(hub.readiness().await, StatusCode::SERVICE_UNAVAILABLE);
        hub.workers.write().await.first_mut().unwrap().challenge_version = 1;
        hub.workers.write().await.first_mut().unwrap().dispatch_version = 1;
        assert_eq!(hub.readiness().await, StatusCode::OK);
        drop(receiver);
        assert_eq!(hub.readiness().await, StatusCode::SERVICE_UNAVAILABLE);
    }
    use super::*;
    use crate::api::community::tests::{setup,login,call,create};
    #[tokio::test]
    async fn conquest_online_solo_accepts_separate_subdeck_and_refunds_both_keys() {
        for mode in 0..3 {
            let mut s=setup().await;
            Arc::make_mut(&mut Arc::make_mut(&mut s.tables).arena_guild).rules["GuildConquestTestTime"]=json!(1767628800+3600);
            let u=login(&s,"conquest-online-solo").await;let a=n(&u["UserInfo"],"AccountId");
            create(&s,&u,"SoloGuild",1).await;
            assert_eq!(call(&s,&u,"guild_suppress/apply_guild_suppress","").await["Result"],"Success");
            Arc::make_mut(&mut Arc::make_mut(&mut s.tables).arena_guild).rules["GuildConquestTestTime"]=json!(1767628800+50*3600);
            for hero in 1..=6 {
                crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,level,star) VALUES($1,$2,$3,100,5) ON CONFLICT DO NOTHING")
                    .bind(a).bind(hero).bind(hero).execute(&s.db).await.unwrap();
            }
            crate::db::query("UPDATE heroes SET level=100 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
            let (tx,mut worker)=mpsc::channel(100);
            *s.conquest.workers.write().await=vec!(Worker{id:"solo-worker".into(),sender:tx,arena_version:0,challenge_version:0,dispatch_version:0});
            let prefix=format!("SessionKey={}&ChapterIndex=9900&DungeonIndex=101&DungeonDifficulty=0&RaidIndex=90001&RaidLevel=101&MultiplayMasterId={a}&MultiplayMemberIds=[{a}]&AccountIds=[{a},{a},{a}]",u["UserInfo"]["SessionKey"].as_str().unwrap());
            for invalid in ["HeroIndices=[1,2,3,4]&AiHeroIndices=[5,6]","HeroIndices=[1,2,3]&AiHeroIndices=[3,4,5]","HeroIndices=[1,2,3]&AiHeroIndices=[4,5,99999]","HeroIndices=[1,2,3]&AiHeroIndices=[4,5,6]&GroupHeroIndices=[4]"] {
                let out=crate::api::battle::execute_request(&s,"campaign/begin_campaign",Bytes::from(format!("{prefix}&{invalid}"))).await.unwrap();
                assert_ne!(out["Result"],"Success","{out}");
                assert!(s.conquest.runs.is_empty());
                assert_eq!(conquest::tickets(&mut s.db.acquire().await.unwrap(),&s,a,0).await.unwrap()["NewValue"],2);
            }
            let args=format!("{prefix}&HeroIndices=1&HeroIndices=2&HeroIndices=3&AiHeroIndices=4&AiHeroIndices=5&AiHeroIndices=6");
            let begun=crate::api::battle::execute_request(&s,"campaign/begin_campaign",Bytes::from(args.clone())).await.unwrap();
            assert_eq!(begun["Result"],"Success","{begun}");
            assert_eq!(crate::api::battle::execute_request(&s,"campaign/begin_campaign",Bytes::from(args)).await.unwrap(),begun);
            assert_eq!(begun["StaminaResult"]["NewValue"],2);
            let id=s.conquest.runs.iter().next().unwrap().key().clone();
            let (tx,_rx)=mpsc::channel(100);s.conquest.peers.insert(a,Peer{id:"solo".into(),run:id.clone(),sender:tx.clone()});
            player_packet(&s,a,"BattleEnterReq",json!({"RequestId":1}),&tx).await.unwrap();
            let (name,payload)=worker.recv().await.unwrap();assert_eq!(name,"WorkerPrepare");
            assert_eq!(payload["Simulation"]["AccountInfos"][0]["HeroInfos"].as_object().unwrap().len(),6);
            assert_eq!(payload["Simulation"]["AccountInfos"][0]["GroupHeroInfos"].as_object().unwrap().len(),3);
            player_packet(&s,a,"BattleStartReq",json!({"RequestId":2}),&tx).await.unwrap();
            assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
            assert_eq!(conquest::tickets(&mut s.db.acquire().await.unwrap(),&s,a,0).await.unwrap()["NewValue"],0);
            if mode==2 {
                let hp=number(&payload,"BossHp");
                let result=json!({"RunId":id,"Win":false,"TimeMs":10000,"MaxWaveIndex":1,
                    "Creatures":[{"Index":11301,"TeamId":1,"Hp":hp-600},{"Index":6,"TeamId":0,"AccountId":a,"Hp":0,"GivedDamage":600}],
                    "AccountDamage":{a.to_string():600}});
                worker_packet(&s,"solo-worker","WorkerResult",result.clone()).await.unwrap();
                worker_packet(&s,"solo-worker","WorkerResult",result).await.unwrap();
                assert_eq!(crate::db::query_scalar::<i64>("SELECT score FROM guild_battle_scores WHERE account=$1 AND kind='suppress'").bind(a).fetch_one(&s.db).await.unwrap(),600);
                assert_eq!(conquest::tickets(&mut s.db.acquire().await.unwrap(),&s,a,0).await.unwrap()["NewValue"],0);
                continue;
            }
            if mode==1 {recover_orphaned(&s).await.unwrap();recover_orphaned(&s).await.unwrap();}
            else {let handle=s.conquest.runs.get(&id).unwrap().clone();let run=handle.lock().await;cancel(&s,&run).await.unwrap();cancel(&s,&run).await.unwrap();}
            assert_eq!(conquest::tickets(&mut s.db.acquire().await.unwrap(),&s,a,0).await.unwrap()["NewValue"],2);
        }
    }
    async fn fixture()->(AppState,Vec<Value>,i64,mpsc::Receiver<Packet>,Vec<mpsc::Receiver<Packet>>) {
        fixture_level(1).await
    }
    async fn fixture_level(level:i64)->(AppState,Vec<Value>,i64,mpsc::Receiver<Packet>,Vec<mpsc::Receiver<Packet>>) {
        let mut s=setup().await;
        Arc::make_mut(&mut Arc::make_mut(&mut s.tables).arena_guild).rules["GuildConquestTestTime"]=json!(1767628800+3600);
        let mut users=vec![];
        for i in 0..if level>100 {1}else{3} {users.push(login(&s,&format!("conquest-coop-{i}")).await);}
        let g=create(&s,&users[0],"CoopGuild",1).await;
        for u in users.iter().skip(1) {assert_eq!(call(&s,u,"guild/request_join_guild",&format!("GuildId={g}")).await["Result"],"Success");}
        assert_eq!(call(&s,&users[0],"guild_suppress/apply_guild_suppress","").await["Result"],"Success");
        Arc::make_mut(&mut Arc::make_mut(&mut s.tables).arena_guild).rules["GuildConquestTestTime"]=json!(1767628800+50*3600);
        let members=users.iter().map(|u|n(&u["UserInfo"],"AccountId")).collect::<Vec<_>>();
        let room=json!({"RoomNo":1,"MasterAccountId":members[0],"RaidIndex":90001,"RaidLevel":level,"ChapterIndex":9900,"DungeonIndex":level,"Status":0,"Capacity":3,"Opened":1});
        crate::db::query("INSERT INTO battle_rooms(id,family,master,data,updated) VALUES(1,'raid',$1,$2,$3)").bind(members[0]).bind(room.to_string()).bind(now()).execute(&s.db).await.unwrap();
        for (i,a) in members.iter().enumerate() {
            for hero in 2..=if level>100 {6}else{4} {crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,level,star) VALUES($1,$2,$3,1,2) ON CONFLICT DO NOTHING").bind(a).bind(hero).bind(hero).execute(&s.db).await.unwrap();}
            crate::db::query("UPDATE heroes SET level=100,star=5,transcend=5 WHERE account_id=$1").bind(a).execute(&s.db).await.unwrap();
            crate::db::query("INSERT INTO battle_room_members(room,account,joined,updated) VALUES(1,$1,$2,$3)").bind(a).bind(now()).bind(now()).execute(&s.db).await.unwrap();
            let mut db=s.db.acquire().await.unwrap();
            put(&mut db,*a,"party_member",1,&json!({"IsBattleReady":true,"DeckHeros":{(i+1).to_string():{"HeroIndex":i+1}},"SubDeckHeros":{}})).await.unwrap();
        }
        let (worker,rx)=mpsc::channel(100);*s.conquest.workers.write().await=vec!(Worker{id:"test-worker".into(),sender:worker,arena_version:0,challenge_version:0,dispatch_version:0});
        let mut db=crate::database::begin(&s.db).await.unwrap();
        let args=request(json!({"RaidRoomNo":1,"RaidIndex":90001,"RaidLevel":level,"ChapterIndex":9900,"DungeonIndex":level,"DungeonDifficulty":0,
            "MultiplayMasterId":members[0],"MultiplayMemberIds":members,"HeroIndices":if level>100 {vec![1,2,3]}else{vec![1,4]},
            "AiHeroIndices":if level>100 {vec![4,5,6]}else{vec![]},"AccountIds":if level>100 {vec![members[0];3]}else{vec![members[0];2]}}));
        let begun=begin(&mut db,&s,members[0],&args).await.unwrap();assert_eq!(begun["StaminaResult"]["NewValue"],2);db.commit().await.unwrap();
        let id=s.conquest.runs.iter().next().unwrap().key().clone();let mut receivers=vec![];
        for a in &members {let (tx,rx)=mpsc::channel(100);s.conquest.peers.insert(*a,Peer{id:a.to_string(),run:id.clone(),sender:tx});receivers.push(rx);}
        (s,users,g,rx,receivers)
    }
    async fn start(s:&AppState)->String {
        let id=s.conquest.runs.iter().next().unwrap().key().clone();let handle=s.conquest.runs.get(&id).unwrap().clone();
        let members=handle.lock().await.members.clone();
        for a in &members {let tx=s.conquest.peers.get(a).unwrap().sender.clone();player_packet(s,*a,"BattleEnterReq",json!({"RequestId":1}),&tx).await.unwrap();}
        for a in &members {let tx=s.conquest.peers.get(a).unwrap().sender.clone();player_packet(s,*a,"BattleStartReq",json!({"RequestId":2}),&tx).await.unwrap();}
        id
    }
    #[tokio::test]
    async fn coop_heartbeats_do_not_block_combat_and_persist_room_liveness_safely() {
        let (s,users,_,mut worker,mut clients)=fixture().await;
        let id=start(&s).await;
        while worker.try_recv().is_ok() {}
        for client in &mut clients {while client.try_recv().is_ok() {}}
        let account=n(&users[0]["UserInfo"],"AccountId");
        let tx=s.conquest.peers.get(&account).unwrap().sender.clone();
        // Every pooled connection is occupied by unrelated database work.
        let mut held=vec![];
        for _ in 0..crate::database::TEST_POOL_SIZE {held.push(s.db.acquire().await.unwrap());}
        tokio::time::timeout(std::time::Duration::from_secs(2),async {
            for name in ["PingReq","PingIdleReq"] {
                player_packet(&s,account,name,json!({"RequestId":40,"ClientTimeMs":10}),&tx).await.unwrap();
                assert_eq!(clients[0].recv().await.unwrap().1["ClientTimeMs"],10);
            }
            player_packet(&s,account,"ReserveOnSkillReq",json!({"RequestId":41,"CreatureUid":1,"SkillSlotIndex":1}),&tx).await.unwrap();
            assert_eq!(clients[0].recv().await.unwrap().0,"BaseCreatureActionRes");
            assert_eq!(worker.recv().await.unwrap().0,"WorkerCommand");
            worker_packet(&s,"test-worker","WorkerPacket",json!({"RunId":id,"Name":"BattleLogNot","Body":{"ServerTimeMs":1200,"BattleLogs":[]}})).await.unwrap();
            for client in &mut clients {assert_eq!(client.recv().await.unwrap().1["ServerTimeMs"],1200);}
        }).await.expect("Co-op combat waited for the database");
        let (room,observed)=*s.conquest.heartbeats.get(&account).unwrap();
        assert_eq!(room,1);
        // Poll a flush until it waits for the database, then publish a newer heartbeat.
        // Completion of the old snapshot must not discard that newer observation.
        let flush=flush_heartbeats(&s);tokio::pin!(flush);
        assert!(tokio::time::timeout(std::time::Duration::from_millis(50),&mut flush).await.is_err());
        s.conquest.heartbeats.insert(account,(room,observed+1));
        player_packet(&s,account,"PingReq",json!({"RequestId":42,"ClientTimeMs":11}),&tx).await.unwrap();
        clients[0].recv().await.unwrap();
        // Use a distinct value after the real heartbeat's current-time update.
        s.conquest.heartbeats.insert(account,(room,observed+1));
        drop(held);
        tokio::time::timeout(std::time::Duration::from_secs(2),&mut flush).await.unwrap().unwrap();
        assert_eq!(*s.conquest.heartbeats.get(&account).unwrap(),(room,observed+1));
        flush_heartbeats(&s).await.unwrap();
        assert!(s.conquest.heartbeats.is_empty());
        assert!(crate::db::query_scalar::<i64>("SELECT updated FROM battle_room_members WHERE account=$1")
            .bind(account).fetch_one(&s.db).await.unwrap()>=observed+1);
        s.conquest.heartbeats.insert(account,(room,observed-10));
        flush_heartbeats(&s).await.unwrap();
        assert!(crate::db::query_scalar::<i64>("SELECT updated FROM battle_room_members WHERE account=$1")
            .bind(account).fetch_one(&s.db).await.unwrap()>=observed+1,"Delayed persistence rolled liveness backwards");
        // A queued heartbeat for the old room must not refresh a new membership.
        crate::db::query("INSERT INTO battle_rooms(id,family,master,data,updated) VALUES(2,'raid',$1,'{}',0)")
            .bind(account).execute(&s.db).await.unwrap();
        crate::db::query("UPDATE battle_room_members SET room=2,updated=0 WHERE account=$1").bind(account).execute(&s.db).await.unwrap();
        s.conquest.heartbeats.insert(account,(room,observed));
        flush_heartbeats(&s).await.unwrap();
        assert_eq!(crate::db::query_scalar::<i64>("SELECT updated FROM battle_room_members WHERE account=$1")
            .bind(account).fetch_one(&s.db).await.unwrap(),0);
        // A persistence failure retains observations for the next flush.
        crate::database::fail_trigger(&s.db, "fail_heartbeat", "BEFORE UPDATE ON battle_room_members", None, "test busy").await;
        s.conquest.heartbeats.insert(account,(2,observed));
        assert!(flush_heartbeats(&s).await.is_err());
        assert!(s.conquest.heartbeats.contains_key(&account));
        crate::database::drop_fail_trigger(&s.db, "fail_heartbeat", "battle_room_members").await;
        flush_heartbeats(&s).await.unwrap();
        assert!(s.conquest.heartbeats.is_empty());
    }

    #[tokio::test]
    async fn initial_wave_survives_leave_before_enter_or_before_ready() {
        for leave_before_enter in [true,false] {
            let (s,users,_,mut worker,_clients)=fixture().await;
            let id=s.conquest.runs.iter().next().unwrap().key().clone();
            let leaving=n(&users[0]["UserInfo"],"AccountId");
            for user in &users {
                let a=n(&user["UserInfo"],"AccountId");
                if a==leaving && leave_before_enter {continue;}
                let tx=s.conquest.peers.get(&a).unwrap().sender.clone();
                player_packet(&s,a,"BattleEnterReq",json!({"RequestId":1}),&tx).await.unwrap();
            }
            if !leave_before_enter {assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");}
            for user in &users[1..] {
                let a=n(&user["UserInfo"],"AccountId");let tx=s.conquest.peers.get(&a).unwrap().sender.clone();
                player_packet(&s,a,"BattleStartReq",json!({"RequestId":2}),&tx).await.unwrap();
            }
            assert!(worker.try_recv().is_err());
            let tx=s.conquest.peers.get(&leaving).unwrap().sender.clone();
            player_packet(&s,leaving,"WithdrawBattleReq",json!({"RequestId":3}),&tx).await.unwrap();
            if leave_before_enter {assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");}
            assert_eq!(worker.recv().await.unwrap().0,"WorkerWithdraw");
            assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
            player_packet(&s,leaving,"BattleLeaveReq",json!({"RequestId":4}),&tx).await.unwrap();
            assert!(worker.try_recv().is_err());
            let handle=s.conquest.runs.get(&id).unwrap().clone();let run=handle.lock().await;
            assert!(run.started);assert_eq!(run.members.len(),3);
            for user in &users {
                let mut db=s.db.acquire().await.unwrap();
                assert_eq!(conquest::tickets(&mut db,&s,n(&user["UserInfo"],"AccountId"),0).await.unwrap()["NewValue"],1);
            }
        }
    }

    #[tokio::test]
    async fn initial_wave_survives_disconnect_before_enter_after_reconnect_grace() {
        use crate::websocket::tests::{server,Client};
        let (s,users,_,mut worker,_clients)=fixture().await;s.conquest.peers.clear();
        let server=server(s.clone()).await;let master=n(&users[0]["UserInfo"],"AccountId");let mut clients=vec![];
        for (i,user) in users.iter().enumerate() {
            let mut client=Client::connect(&server,"battle").await;
            client.send("BattleLoginReq",json!({"AccountId":n(&user["UserInfo"],"AccountId"),"SessionKey":user["UserInfo"]["SessionKey"],"MasterId":master,"RequestId":1})).await;
            let login=client.recv("BattleLoginRes").await;assert_eq!(login["Result"],"Success");
            // Co-op players get the server's replay headroom (default 100 ms).
            assert_eq!(login["ReplayBufferMs"],100);
            if i>0 {
                client.send("BattleEnterReq",json!({"RequestId":2})).await;
                assert_eq!(client.recv("BattleEnterRes").await["Result"],"Success");
                client.send("BattleStartReq",json!({"RequestId":3})).await;
                assert_eq!(client.recv("BattleStartRes").await["Result"],"Success");
            }
            clients.push(client);
        }
        assert!(worker.try_recv().is_err());drop(clients.remove(0));
        let packet=tokio::time::timeout(std::time::Duration::from_secs(6),worker.recv()).await.unwrap().unwrap();
        assert_eq!(packet.0,"WorkerPrepare");assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
        assert!(worker.try_recv().is_err());
    }

    #[tokio::test]
    async fn withdrawn_player_does_not_block_later_waves_or_restart_the_worker_twice() {
        let (s,users,_,mut worker,_clients)=fixture().await;
        let id=start(&s).await;
        assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");
        assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
        let leaving=n(&users[2]["UserInfo"],"AccountId");
        for wave in [2,3] {
            worker_packet(&s,"test-worker","WorkerPacket",json!({"RunId":id,"Name":"WaveReadyNot","Body":{"WaveIndex":wave}})).await.unwrap();
            for user in &users[..2] {
                let a=n(&user["UserInfo"],"AccountId");let tx=s.conquest.peers.get(&a).unwrap().sender.clone();
                player_packet(&s,a,"BattleStartReq",json!({"RequestId":wave}),&tx).await.unwrap();
            }
            if wave==2 {
                assert!(worker.try_recv().is_err(),"An active participant must still become ready");
                let tx=s.conquest.peers.get(&leaving).unwrap().sender.clone();
                player_packet(&s,leaving,"WithdrawBattleReq",json!({"RequestId":10}),&tx).await.unwrap();
                let (name,body)=worker.recv().await.unwrap();assert_eq!(name,"WorkerWithdraw");assert_eq!(body["AccountId"],leaving);
            }
            assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
            let tx=s.conquest.peers.get(&leaving).unwrap().sender.clone();
            player_packet(&s,leaving,"BattleLeaveReq",json!({"RequestId":11}),&tx).await.unwrap();
            assert!(worker.try_recv().is_err(),"Duplicate leave cannot start or withdraw again");
        }
        let handle=s.conquest.runs.get(&id).unwrap().clone();let run=handle.lock().await;
        assert_eq!(run.members.len(),3,"Original ownership/settlement roster is retained");
        assert_eq!(run.departed,BTreeSet::from([leaving]));
    }

    #[tokio::test]
    async fn disconnected_host_releases_waiting_wave_after_reconnect_grace() {
        use crate::websocket::tests::{server,Client};
        let (s,users,_,mut worker,_clients)=fixture().await;s.conquest.peers.clear();
        let server=server(s.clone()).await;let master=n(&users[0]["UserInfo"],"AccountId");let mut clients=vec![];
        for user in &users {
            let a=n(&user["UserInfo"],"AccountId");let mut client=Client::connect(&server,"battle").await;
            client.send("BattleLoginReq",json!({"AccountId":a,"SessionKey":user["UserInfo"]["SessionKey"],"MasterId":master,"RequestId":1})).await;
            assert_eq!(client.recv("BattleLoginRes").await["Result"],"Success");
            client.send("BattleEnterReq",json!({"RequestId":2})).await;
            assert_eq!(client.recv("BattleEnterRes").await["Result"],"Success");clients.push(client);
        }
        assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");
        for client in &mut clients {client.send("BattleStartReq",json!({"RequestId":3})).await;assert_eq!(client.recv("BattleStartRes").await["Result"],"Success");}
        assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
        let id=s.conquest.runs.iter().next().unwrap().key().clone();drop(clients.remove(0));
        for wave in [2,3] {
            worker_packet(&s,"test-worker","WorkerPacket",json!({"RunId":id,"Name":"WaveReadyNot","Body":{"WaveIndex":wave}})).await.unwrap();
            for client in &mut clients {
                assert_eq!(client.recv("WaveReadyNot").await["WaveIndex"],wave);
                client.send("BattleStartReq",json!({"RequestId":wave+10})).await;
                assert_eq!(client.recv("BattleStartRes").await["Result"],"Success");
            }
            if wave==2 {assert!(worker.try_recv().is_err(),"Keep the reconnect grace before skipping the missing host");}
            let (name,_)=tokio::time::timeout(std::time::Duration::from_secs(6),worker.recv()).await.unwrap().unwrap();
            assert_eq!(name,"WorkerStart");assert!(worker.try_recv().is_err());
        }
        let handle=s.conquest.runs.get(&id).unwrap().clone();let run=handle.lock().await;
        assert!(run.offline.contains(&master));assert!(run.result.is_none());
    }
    #[tokio::test]
    async fn native_skill_actions_are_queued_before_start_and_ignored_after_result() {
        let (s,users,_,mut worker,mut clients)=fixture().await;
        for (index,user) in users.iter().enumerate() {
            let a=n(&user["UserInfo"],"AccountId");let tx=s.conquest.peers.get(&a).unwrap().sender.clone();
            player_packet(&s,a,"ReserveOnSkillReq",json!({"RequestId":10+index,"CreatureUid":index+1,"SkillSlotIndex":1}),&tx).await.unwrap();
            let (name,reply)=clients[index].recv().await.unwrap();assert_eq!(name,"BaseCreatureActionRes");assert_eq!(reply["Result"],"Success");
        }
        assert!(worker.try_recv().is_err(),"No command before worker preparation/start");
        let id=start(&s).await;
        assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");
        assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
        for user in &users {
            let (name,action)=worker.recv().await.unwrap();assert_eq!(name,"WorkerCommand");assert_eq!(action["AccountId"],user["UserInfo"]["AccountId"]);
        }
        let handle=s.conquest.runs.get(&id).unwrap().clone();handle.lock().await.result=Some(json!({"Win":true}));
        for (index,user) in users.iter().enumerate() {
            while clients[index].try_recv().is_ok() {}
            let a=n(&user["UserInfo"],"AccountId");let tx=s.conquest.peers.get(&a).unwrap().sender.clone();
            player_packet(&s,a,"ReserveOnSkillReq",json!({"RequestId":20,"CreatureUid":index+1,"SkillSlotIndex":1}),&tx).await.unwrap();
            assert_eq!(clients[index].recv().await.unwrap().0,"BaseCreatureActionRes");
            player_packet(&s,a,"PingReq",json!({"RequestId":21}),&tx).await.unwrap();
            assert_eq!(clients[index].recv().await.unwrap().0,"PingRes");
        }
        assert!(worker.try_recv().is_err(),"Finished combat must not receive replay-late commands");
    }
    #[tokio::test]
    async fn websocket_battle_closes_after_the_account_logs_in_elsewhere() {
        use crate::websocket::tests::{server,Client};
        let (s,users,_,_worker,_clients)=fixture().await;s.conquest.peers.clear();
        let server=server(s.clone()).await;let a=n(&users[0]["UserInfo"],"AccountId");
        let key=users[0]["UserInfo"]["SessionKey"].as_str().unwrap().to_owned();
        let mut battle=Client::connect(&server,"battle").await;
        battle.send("BattleLoginReq",json!({"AccountId":a,"SessionKey":key,"MasterId":a,"RequestId":1})).await;
        assert_eq!(battle.recv("BattleLoginRes").await["Result"],"Success");
        battle.send("PingReq",json!({"RequestId":2,"ClientTimeMs":7})).await;
        assert_eq!(battle.recv("PingRes").await["ClientTimeMs"],7);
        // What user::login does for a login on another device.
        s.sessions.retain(|_,session|session.account_id!=a);
        battle.send("PingReq",json!({"RequestId":3})).await;
        battle.closed().await;
    }
    #[tokio::test]
    async fn websocket_next_battle_replaces_old_peer_without_old_socket_controlling_it() {
        use crate::websocket::tests::{server,Client};
        let (s,users,_,_worker,_clients)=fixture().await;s.conquest.peers.clear();
        let server=server(s.clone()).await;let a=n(&users[0]["UserInfo"],"AccountId");
        let auth=json!({"AccountId":a,"SessionKey":users[0]["UserInfo"]["SessionKey"],"MasterId":a,"RequestId":1});
        let mut old=Client::connect(&server,"battle").await;old.send("BattleLoginReq",auth.clone()).await;
        assert_eq!(old.recv("BattleLoginRes").await["Result"],"Success");
        let old_id=s.conquest.peers.get(&a).unwrap().run.clone();
        // Establish the saved completed-entry boundary without closing its socket.
        s.conquest.runs.get(&old_id).unwrap().lock().await.result=Some(json!({"Win":true}));
        crate::db::query("UPDATE battle_runs SET completed=1").execute(&s.db).await.unwrap();
        crate::db::query("UPDATE battle_rooms SET data=json_remove(json_set(data,'$.Status',0),'$.ConquestRunId')").execute(&s.db).await.unwrap();
        let members:Vec<_>=users.iter().map(|u|n(&u["UserInfo"],"AccountId")).collect();
        let args=request(json!({"RaidRoomNo":1,"RaidIndex":90001,"RaidLevel":1,"ChapterIndex":9900,"DungeonIndex":1,"DungeonDifficulty":0,
            "MultiplayMasterId":a,"MultiplayMemberIds":members,"HeroIndices":[1,4],"AccountIds":[a,a]}));
        let mut db=crate::database::begin(&s.db).await.unwrap();begin(&mut db,&s,a,&args).await.unwrap();db.commit().await.unwrap();
        let mut next=Client::connect(&server,"battle").await;next.send("BattleLoginReq",auth).await;
        assert_eq!(next.recv("BattleLoginRes").await["Result"],"Success");
        let next_id=s.conquest.peers.get(&a).unwrap().run.clone();assert_ne!(old_id,next_id);
        old.send("PingReq",json!({"RequestId":2})).await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        next.send("PingReq",json!({"RequestId":3,"ClientTimeMs":345})).await;
        assert_eq!(next.recv("PingRes").await["ClientTimeMs"],345);
        assert_eq!(s.conquest.peers.get(&a).unwrap().run,next_id);
    }
    #[tokio::test]
    async fn websocket_three_player_battle_and_reconnect() {
        use crate::websocket::tests::{server, Client};
        let (s,users,_,mut worker,_clients)=fixture().await;
        s.conquest.peers.clear();
        let server=server(s.clone()).await;
        let master=users[0]["UserInfo"]["AccountId"].clone();
        let auth=|u:&Value|json!({"AccountId":u["UserInfo"]["AccountId"],"SessionKey":u["UserInfo"]["SessionKey"],"MasterId":master,"RequestId":1});
        let mut clients=vec![];
        for u in &users {
            let mut c=Client::connect(&server,"battle").await;
            c.send("BattleLoginReq",auth(u)).await;
            assert_eq!(c.recv("BattleLoginRes").await["Result"],"Success");
            c.send("BattleEnterReq",json!({"RequestId":2})).await;
            assert_eq!(c.recv("BattleEnterRes").await["Result"],"Success");
            clients.push(c);
        }
        assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");
        for c in &mut clients {
            c.send("BattleStartReq",json!({"RequestId":3})).await;
            assert_eq!(c.recv("BattleStartRes").await["Result"],"Success");
        }
        assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
        let id=s.conquest.runs.iter().next().unwrap().key().clone();
        worker_packet(&s,"test-worker","WorkerPacket",json!({"RunId":id,"Name":"BattleLogNot","Body":{"ServerTimeMs":42,"Logs":[]}})).await.unwrap();
        for c in &mut clients {assert_eq!(c.recv("BattleLogNot").await["ServerTimeMs"],42);}
        clients[0].send("PingReq",json!({"RequestId":4,"ClientTimeMs":123})).await;
        assert_eq!(clients[0].recv("PingRes").await["ClientTimeMs"],123);
        let lost=clients.pop().unwrap(); drop(lost);
        let account=users[2]["UserInfo"]["AccountId"].as_i64().unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5),async {
            while s.conquest.peers.contains_key(&account) {tokio::time::sleep(std::time::Duration::from_millis(10)).await;}
        }).await.unwrap();
        let mut again=Client::connect(&server,"battle").await;
        again.send("BattleLoginReq",auth(&users[2])).await;
        assert_eq!(again.recv("BattleLoginRes").await["Result"],"Success");
        again.send("BattleEnterReq",json!({"RequestId":5})).await;
        assert_eq!(again.recv("BattleLogNot").await["ServerTimeMs"],42);
        assert_eq!(again.recv("BattleEnterRes").await["Result"],"Success");
        assert!(worker.try_recv().is_err(),"reconnect must not start the battle twice");
        worker_packet(&s,"test-worker","WorkerPacket",json!({"RunId":id,"Name":"WaveReadyNot","Body":{"WaveIndex":2}})).await.unwrap();
        for c in &mut clients {
            assert_eq!(c.recv("WaveReadyNot").await["WaveIndex"],2);
            c.send("BattleStartReq",json!({"RequestId":6})).await;assert_eq!(c.recv("BattleStartRes").await["Result"],"Success");
        }
        tokio::time::sleep(std::time::Duration::from_millis(3200)).await;
        assert!(worker.try_recv().is_err(),"A reconnected player is still required for the next wave");
        assert_eq!(again.recv("WaveReadyNot").await["WaveIndex"],2);
        again.send("BattleStartReq",json!({"RequestId":6})).await;assert_eq!(again.recv("BattleStartRes").await["Result"],"Success");
        assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
    }
    #[tokio::test]
    #[ignore = "Exports a trusted fixture for the isolated native engine integration test"]
    async fn conquest_native_worker_fixture() {
        let (s,_,_,_worker,_clients)=fixture().await;
        let path=std::env::var("CONQUEST_FIXTURE_PATH").expect("CONQUEST_FIXTURE_PATH is required");
        let handle=s.conquest.runs.iter().next().unwrap().value().clone();
        std::fs::write(path,handle.lock().await.payload.to_string()).unwrap();
    }
    #[tokio::test]
    #[ignore = "Requires the patched native Unity worker executable in CONQUEST_NATIVE_EXECUTABLE"]
    async fn conquest_native_tcp_battle() {
        use tokio::io::{AsyncBufReadExt,BufReader};
        struct Native(std::process::Child);
        impl Drop for Native {fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
        let level=std::env::var("CONQUEST_NATIVE_LEVEL").ok().and_then(|v|v.parse().ok()).unwrap_or(1);
        let (mut s,users,g,_worker,_clients)=fixture_level(level).await;
        Arc::make_mut(&mut Arc::make_mut(&mut s.tables).arena_guild).rules["NativeConquestCapturePath"]=json!(format!("target/conquest-lab/native-result-{level}.json"));
        let key=uuid::Uuid::new_v4().to_string();s.battle_service_key=Arc::new(Some(key.clone()));
        s.conquest.workers.write().await.clear();s.conquest.peers.clear();
        let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();let port=listener.local_addr().unwrap().port();
        let server=tokio::spawn(serve(listener,s.clone()));
        let executable=std::env::var("CONQUEST_NATIVE_EXECUTABLE").expect("CONQUEST_NATIVE_EXECUTABLE");
        let executable=std::path::Path::new(&executable).canonicalize().unwrap();
        let mut command=std::process::Command::new(&executable);
        command.current_dir(executable.parent().unwrap()).args(["-batchmode","-nographics","-logFile"])
            .arg(std::env::current_dir().unwrap().join("target/conquest-lab/native-tcp.log"))
            .env("SPRK_CONQUEST_WORKER_KEY",key).env("SPRK_CONQUEST_WORKER_HOST","127.0.0.1").env("SPRK_CONQUEST_WORKER_PORT",port.to_string());
        #[cfg(windows)] {use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
        let _native=Native(command.spawn().unwrap());
        tokio::time::timeout(std::time::Duration::from_secs(90),async {
            while s.conquest.workers.read().await.is_empty(){tokio::time::sleep(std::time::Duration::from_millis(100)).await;}
        }).await.expect("Native worker did not authenticate");
        let handle=s.conquest.runs.iter().next().unwrap().value().clone();
        handle.lock().await.worker=s.conquest.workers.read().await.first().unwrap().id.clone();
        let initial_hp=number(&handle.lock().await.payload,"BossHp");
        let master=n(&users[0]["UserInfo"],"AccountId");let mut clients=vec![];
        for user in &users {
            let socket=TcpStream::connect(("127.0.0.1",port)).await.unwrap();let (reader,mut writer)=socket.into_split();let mut reader=BufReader::new(reader);
            writer.write_all(&encode_packet("BattleLoginReq",&json!({"AccountId":n(&user["UserInfo"],"AccountId"),"MasterId":master,"SessionKey":user["UserInfo"]["SessionKey"],"RequestId":1}))).await.unwrap();
            let mut line=String::new();reader.read_line(&mut line).await.unwrap();assert_eq!(decode_packet(line.as_bytes()).unwrap().0,"BattleLoginRes");
            writer.write_all(&encode_packet("BattleEnterReq",&json!({"RequestId":2}))).await.unwrap();
            clients.push(tokio::spawn(async move {
                let mut logs=vec![];let mut request_id=3;let mut ended=false;
                loop {
                    let mut line=String::new();let count=tokio::time::timeout(std::time::Duration::from_secs(60),reader.read_line(&mut line)).await.unwrap().unwrap();assert!(count>0,"Battle transport closed before result");
                    let (name,body)=decode_packet(line.as_bytes()).unwrap();
                    if name=="BattleLogNot" {logs.push(body.clone());}
                    if name=="WaveReadyNot" {
                        writer.write_all(&encode_packet("BattleStartReq",&json!({"RequestId":request_id}))).await.unwrap();request_id+=1;
                        writer.write_all(&encode_packet("BattleWaveResumeReq",&json!({"RequestId":request_id}))).await.unwrap();request_id+=1;
                    }
                    if name=="WaveEndNot" {ended=true;}
                    if ended && (name=="WaveEndNot" || name=="PingRes") {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        writer.write_all(&encode_packet("PingReq",&json!({"RequestId":request_id,"BattleStopped":true,"ClientTimeMs":0}))).await.unwrap();request_id+=1;
                    }
                    if name=="BattleResultNot" {return(logs,body);}
                }
            }));
        }
        let mut completed=vec![];
        for client in clients {completed.push(tokio::time::timeout(std::time::Duration::from_secs(90),client).await.unwrap().unwrap());}
        assert!(!completed[0].0.is_empty());for result in &completed[1..] {assert_eq!(completed[0],*result);}
        if level>100 {
            let report:Value=read_json(&std::fs::read_to_string(format!("target/conquest-lab/native-result-{level}.json")).unwrap()).unwrap();
            let heroes=report["Creatures"].as_array().unwrap().iter().filter(|v|number(v,"TeamId")==0).map(|v|number(v,"Index")).collect::<BTreeSet<_>>();
            assert_eq!(heroes,(1..=6).collect(),"Every main and support hero must enter native combat");
        }
        let total:i64=crate::db::query_scalar("SELECT SUM(score) FROM guild_battle_scores WHERE guild_id=$1 AND kind='suppress'").bind(g).fetch_one(&s.db).await.unwrap();assert!(total>0,"Native battle must deal nonzero damage");
        let board=call(&s,&users[0],"guild_suppress/get_guild_suppress_status_board","").await;
        assert_eq!(board["GuildSuppressStatusBoardInfos"][0]["GuildSuppressPlayInfos"][((level-1)%100) as usize]["MonsterHp0"],if level%100==3 {initial_hp}else{initial_hp-total});
        for user in users {let mut db=s.db.acquire().await.unwrap();assert_eq!(conquest::tickets(&mut db,&s,n(&user["UserInfo"],"AccountId"),0).await.unwrap()["NewValue"],if level>100 {0}else{1});}
        server.abort();
    }
    #[tokio::test]
    async fn conquest_invited_guests_receive_return_session_in_entry_and_victory_for_all_bosses() {
        for level in 1..=3 {
            let(s,users,_,mut worker,_clients)=fixture_level(level).await;
            let id=start(&s).await;
            assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
            let handle=s.conquest.runs.get(&id).unwrap().clone();let run=handle.lock().await;
            let hp=number(&run.payload,"BossHp");let boss=number(&run.payload,"BossIndex");drop(run);
            let mut creatures=vec![json!({"Index":boss,"TeamId":1,"Hp":hp-600})];
            for(i,u)in users.iter().enumerate() {
                creatures.push(json!({"Index":i+1,"TeamId":0,"AccountId":n(&u["UserInfo"],"AccountId"),"Hp":100,"GivedDamage":0,"DealtDamage":(i+1)*100}));
            }
            let damage=users.iter().enumerate().map(|(i,u)|(n(&u["UserInfo"],"AccountId").to_string(),json!((i+1)*100))).collect::<serde_json::Map<_,_>>();
            worker_packet(&s,"test-worker","WorkerResult",json!({"RunId":id,"Win":true,"Creatures":creatures,"AccountDamage":damage,"TimeMs":10000,"MaxWaveIndex":1})).await.unwrap();
            for(i,u)in users.iter().enumerate() {
                let a=n(&u["UserInfo"],"AccountId");
                let raw:String=crate::db::query_scalar("SELECT begin_response FROM battle_runs WHERE account=$1").bind(a).fetch_one(&s.db).await.unwrap();
                let begin:Value=read_json(&raw).unwrap();
                let end=crate::api::battle::execute_request(&s,"campaign/end_campaign",Bytes::from(format!("SessionKey={}&ChapterIndex=9900&DungeonIndex={level}&DungeonDifficulty=0&Completed=true",u["UserInfo"]["SessionKey"].as_str().unwrap()))).await.unwrap();
                for(label,response)in [("begin",&begin),("end",&end)] {
                    assert_eq!(response["Result"],"Success");
                    let session=response["GuildSuppressPlayInfo"]["SessionIndex"].as_i64().unwrap();
                    let definition=response["SPRKConquestSessionDefinitions"].as_array().unwrap().iter().find(|v|v["SessionIndex"]==session).unwrap();
                    let dungeon=definition["SuppressDungeonIndex"][(level-1)as usize].as_i64().unwrap();
                    assert_eq!(dungeon,conquest::party_dungeon_index(&s,level).unwrap());
                    if i==1 {if let Ok(directory)=std::env::var("SPRK_CONQUEST_RETURN_CAPTURE_DIR") {
                        std::fs::create_dir_all(&directory).unwrap();
                        std::fs::write(std::path::Path::new(&directory).join(format!("guest-{label}-{level}.json")),response.to_string()).unwrap();
                    }}
                }
            }
        }
    }
    #[tokio::test]
    async fn conquest_coop_settles_shared_hp_once_and_scores_each_participant() {
        let (s,users,g,mut worker,_clients)=fixture().await;let id=start(&s).await;
        assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
        let handle=s.conquest.runs.get(&id).unwrap().clone();let run=handle.lock().await;let hp=number(&run.payload,"BossHp");drop(run);
        let mut creatures=vec![json!({"Index":11301,"TeamId":1,"Hp":hp-600})];
        for (i,u) in users.iter().enumerate() {
            creatures.push(json!({"Index":i+1,"TeamId":0,"AccountId":n(&u["UserInfo"],"AccountId"),"Hp":0,"GivedDamage":0,"DealtDamage":(i+1)*100}));
            let a=n(&u["UserInfo"],"AccountId");let mut db=s.db.acquire().await.unwrap();assert_eq!(conquest::tickets(&mut db,&s,a,0).await.unwrap()["NewValue"],1);
        }
        let damage=users.iter().enumerate().map(|(i,u)|(n(&u["UserInfo"],"AccountId").to_string(),json!((i+1)*100))).collect::<serde_json::Map<_,_>>();
        let result=json!({"RunId":id,"Win":false,"Creatures":creatures,"AccountDamage":damage,"TimeMs":10000,"MaxWaveIndex":1});
        worker_packet(&s,"forged-worker","WorkerResult",result.clone()).await.unwrap_err();
        worker_packet(&s,"test-worker","WorkerResult",result.clone()).await.unwrap();worker_packet(&s,"test-worker","WorkerResult",result).await.unwrap();
        let total:i64=crate::db::query_scalar("SELECT SUM(score) FROM guild_battle_scores WHERE guild_id=$1 AND kind='suppress'").bind(g).fetch_one(&s.db).await.unwrap();assert_eq!(total,600);
        // Shared by hero count (host 2, guests 1 each), not by the 100/200/300 damage.
        for (u,expected) in users.iter().zip([300_i64,150,150]) {
            let a=n(&u["UserInfo"],"AccountId");let score:i64=crate::db::query_scalar("SELECT score FROM guild_battle_scores WHERE account=$1 AND kind='suppress'").bind(a).fetch_one(&s.db).await.unwrap();assert_eq!(score,expected);
            let end=crate::api::battle::execute_request(&s,"campaign/end_campaign",Bytes::from(format!("SessionKey={}&ChapterIndex=9900&DungeonIndex=1&DungeonDifficulty=0&Completed=false",u["UserInfo"]["SessionKey"].as_str().unwrap()))).await.unwrap();
            assert_eq!(end["Result"],"Success","{end}");assert_eq!(end["GuildSuppressScoreInfo"]["TotalDamage"],score);
        }
        let board=call(&s,&users[0],"guild_suppress/get_guild_suppress_status_board","").await;
        assert_eq!(board["GuildSuppressStatusBoardInfos"][0]["GuildSuppressPlayInfos"][0]["MonsterHp0"],hp-600);
    }
    #[tokio::test]
    async fn conquest_coop_service_failure_restores_only_its_consumed_tickets_once() {
        let (s,users,_,_worker,_clients)=fixture().await;let id=start(&s).await;let handle=s.conquest.runs.get(&id).unwrap().clone();let run=handle.lock().await;
        cancel(&s,&run).await.unwrap();cancel(&s,&run).await.unwrap();
        for u in users {let mut db=s.db.acquire().await.unwrap();assert_eq!(conquest::tickets(&mut db,&s,n(&u["UserInfo"],"AccountId"),0).await.unwrap()["NewValue"],2);}
        assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM guild_battle_scores WHERE kind='suppress'").fetch_one(&s.db).await.unwrap(),0);
    }
    #[tokio::test]
    async fn conquest_coop_losing_every_socket_after_start_settles_instead_of_refunding() {
        let (s,users,g,mut worker,_clients)=fixture().await;let id=start(&s).await;
        assert_eq!(worker.recv().await.unwrap().0,"WorkerPrepare");assert_eq!(worker.recv().await.unwrap().0,"WorkerStart");
        let members=users.iter().map(|u|n(&u["UserInfo"],"AccountId")).collect::<Vec<_>>();
        // Every player closes the game mid-fight.
        s.conquest.peers.clear();
        cancel_abandoned(&s,&id,Some(members[0])).await.unwrap();
        for a in &members {
            let (name,body)=worker.recv().await.unwrap();assert_eq!(name,"WorkerWithdraw");assert_eq!(body["AccountId"],*a);
        }
        assert!(s.conquest.runs.contains_key(&id),"The fight must reach its worker result");
        for a in &members {
            let mut db=s.db.acquire().await.unwrap();
            assert_eq!(conquest::tickets(&mut db,&s,*a,0).await.unwrap()["NewValue"],1,"A started fight keeps its ticket");
        }
        let handle=s.conquest.runs.get(&id).unwrap().clone();let hp=number(&handle.lock().await.payload,"BossHp");
        let mut creatures=vec![json!({"Index":11301,"TeamId":1,"Hp":hp-300})];
        for (i,a) in members.iter().enumerate() {creatures.push(json!({"Index":i+1,"TeamId":0,"AccountId":a,"Hp":0,"GivedDamage":0}));}
        let damage=members.iter().map(|a|(a.to_string(),json!(100))).collect::<serde_json::Map<_,_>>();
        worker_packet(&s,"test-worker","WorkerResult",json!({"RunId":id,"Win":false,"Creatures":creatures,"AccountDamage":damage,"TimeMs":5000,"MaxWaveIndex":1})).await.unwrap();
        let total:i64=crate::db::query_scalar("SELECT SUM(score) FROM guild_battle_scores WHERE guild_id=$1 AND kind='suppress'").bind(g).fetch_one(&s.db).await.unwrap();
        assert_eq!(total,300);
        for a in &members {
            let mut db=s.db.acquire().await.unwrap();
            assert_eq!(conquest::tickets(&mut db,&s,*a,0).await.unwrap()["NewValue"],1);
        }
    }
    #[tokio::test]
    async fn conquest_coop_restart_recovers_once_without_changing_completed_scores() {
        let (s,users,_,_worker,_clients)=fixture().await;start(&s).await;
        recover_orphaned(&s).await.unwrap();recover_orphaned(&s).await.unwrap();
        for u in users {let mut db=s.db.acquire().await.unwrap();assert_eq!(conquest::tickets(&mut db,&s,n(&u["UserInfo"],"AccountId"),0).await.unwrap()["NewValue"],2);}
        assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM battle_runs WHERE completed=0").fetch_one(&s.db).await.unwrap(),0);
    }
}

#[cfg(test)]
mod relay_isolation_tests {
    use super::*;
    use crate::api::community::tests::setup;

    fn live_run(id:&str,worker:&str,members:Vec<i64>,logs:usize)->Arc<Mutex<Run>> {
        Arc::new(Mutex::new(Run{id:id.into(),worker:worker.into(),master:members[0],room:0,members,payload:json!({"RunId":id}),
            entered:BTreeSet::new(),ready:BTreeSet::new(),sent:BTreeSet::new(),departed:BTreeSet::new(),offline:BTreeSet::new(),cancelled:BTreeSet::new(),
            disconnect_cutoffs:Default::default(),
            logs:(0..logs).map(|no|("BattleLogNot".to_owned(),json!({"No":no,"BattleLogs":[{"No":no}],"ServerTimeMs":no}))).collect(),
            pending_actions:vec![],result:None,started:true,wave_started:true,prepared:true,created:now(),time_ms:0}))
    }

    async fn login_worker(s:&AppState,key:&str)->(tokio::task::JoinHandle<Result<()>>,tokio::io::DuplexStream) {
        let (socket,mut worker)=tokio::io::duplex(1<<20);
        let task=tokio::spawn(connection_stream(socket,s.clone(),true));
        worker.write_all(&encode_packet("WorkerLogin",&json!({"Key":key,"ArenaVersion":1,"ChallengeRaidVersion":1,"DispatchVersion":2}))).await.unwrap();
        (task,worker)
    }

    /// A reconnect into a long fight (thousands of logs) to a player whose
    /// socket drains slowly must not hold the match lock: the worker's next
    /// packet for that run, and therefore every other run on the worker,
    /// must go through at once. The player still receives the full history,
    /// then the live packets sent meanwhile, then its reply, in order.
    #[tokio::test]
    async fn slow_reconnect_replay_does_not_block_the_worker() {
        let s=setup().await;
        let (worker_tx,_worker_rx)=mpsc::channel(16);
        *s.conquest.workers.write().await=vec![Worker{id:"w".into(),sender:worker_tx,arena_version:1,challenge_version:1,dispatch_version:1}];
        s.conquest.runs.insert("velkazar".into(),live_run("velkazar","w",vec![7],3000));
        let (tx,mut rx)=mpsc::channel(8);
        s.conquest.peers.insert(7,Peer{id:"slow".into(),run:"velkazar".into(),sender:tx.clone()});
        let state=s.clone();
        let enter=tokio::spawn(async move {player_packet(&state,7,"BattleEnterReq",json!({"RequestId":1}),&tx).await});
        // The replay is now parked on the full 8-packet player channel.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(!enter.is_finished());
        tokio::time::timeout(std::time::Duration::from_secs(1),
            worker_packet(&s,"w","WorkerPacket",json!({"RunId":"velkazar","Name":"BattleLogNot","Body":{"BattleLogs":[{"No":"live"}],"ServerTimeMs":3000}})))
            .await.expect("worker packet waited on a player's replay").unwrap();
        let mut received=vec![];
        while received.len()<3002 {received.push(rx.recv().await.unwrap());}
        enter.await.unwrap().unwrap();
        for (no,(name,body)) in received[..3000].iter().enumerate() {assert_eq!((name.as_str(),&body["No"]),("BattleLogNot",&json!(no)));}
        assert_eq!(received[3000].1["BattleLogs"][0]["No"],"live");
        assert_eq!(received[3001].0,"BattleEnterRes");
        // The hold ended: later packets go straight to the socket.
        assert!(s.conquest.replays.is_empty());
        let run=s.conquest.runs.get("velkazar").unwrap().clone();
        s.conquest.notify(&*run.lock().await,"BattleLogNot",json!({"No":"after"}));
        assert_eq!(rx.recv().await.unwrap().1["No"],"after");
    }

    /// A worker packet the server rejects ends that run only. The worker stays
    /// connected and its other battles continue.
    #[tokio::test]
    async fn rejected_worker_packet_ends_only_its_run() {
        let mut s=setup().await;
        let key=uuid::Uuid::new_v4().to_string();s.battle_service_key=Arc::new(Some(key.clone()));
        let (task,mut worker)=login_worker(&s,&key).await;
        let id=tokio::time::timeout(std::time::Duration::from_secs(2),async {
            loop {
                if let Some(w)=s.conquest.workers.read().await.first() {break w.id.clone();}
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        let broken=live_run("broken",&id,vec![8],0);broken.lock().await.started=false;
        s.conquest.runs.insert("broken".into(),broken);
        s.conquest.runs.insert("healthy".into(),live_run("healthy",&id,vec![9],0));
        let (tx,mut rx)=mpsc::channel(8);
        s.conquest.peers.insert(9,Peer{id:"player".into(),run:"healthy".into(),sender:tx});
        // A result before the run started is rejected (InvalidValue).
        worker.write_all(&encode_packet("WorkerResult",&json!({"RunId":"broken","Win":true,"Creatures":[]}))).await.unwrap();
        worker.write_all(&encode_packet("WorkerPacket",&json!({"RunId":"healthy","Name":"BattleLogNot","Body":{"BattleLogs":[{"No":1}],"ServerTimeMs":100}}))).await.unwrap();
        let packet=tokio::time::timeout(std::time::Duration::from_secs(5),rx.recv()).await.unwrap().unwrap();
        assert_eq!(packet.1["BattleLogs"][0]["No"],1);
        assert!(!s.conquest.runs.contains_key("broken"),"the rejected run must end");
        assert!(s.conquest.runs.contains_key("healthy"));
        assert!(!task.is_finished(),"the worker connection must stay open");
        assert!(s.conquest.worker_active(&id).await);
        task.abort();
    }

    /// Live fights go to the worker running the fewest live fights; dispatch
    /// simulations prefer the last worker so they stay off the one live fights
    /// start on.
    #[tokio::test]
    async fn placement_spreads_live_fights_and_keeps_dispatch_apart() {
        let s=setup().await;
        let (a,_ra)=mpsc::channel(4);let (b,_rb)=mpsc::channel(4);
        *s.conquest.workers.write().await=vec![
            Worker{id:"a".into(),sender:a,arena_version:1,challenge_version:1,dispatch_version:2},
            Worker{id:"b".into(),sender:b,arena_version:0,challenge_version:1,dispatch_version:2}];
        assert_eq!(s.conquest.pick_worker(Placement::Live,|_|true).await.unwrap().0,"a");
        assert_eq!(s.conquest.pick_worker(Placement::Dispatch,|_|true).await.unwrap().0,"b");
        s.conquest.runs.insert("one".into(),live_run("one","a",vec![1],0));
        assert_eq!(s.conquest.pick_worker(Placement::Live,|_|true).await.unwrap().0,"b");
        assert_eq!(s.conquest.pick_worker(Placement::Dispatch,|_|true).await.unwrap().0,"b");
        // Capabilities still decide: only "a" runs online arena.
        assert_eq!(s.conquest.pick_worker(Placement::Live,|w|w.arena_version>=1).await.unwrap().0,"a");
        // Finished runs (kept for late result delivery) are not load.
        s.conquest.runs.get("one").unwrap().lock().await.result=Some(json!({}));
        assert_eq!(s.conquest.pick_worker(Placement::Live,|_|true).await.unwrap().0,"a");
    }

    /// BATTLE_WORKERS processes may authenticate; one more is refused.
    #[tokio::test]
    async fn worker_logins_are_limited_to_the_configured_count() {
        let mut s=setup().await;
        let key=uuid::Uuid::new_v4().to_string();s.battle_service_key=Arc::new(Some(key.clone()));
        s.conquest=Arc::new(BattleHub{max_workers:2,..Default::default()});
        let mut sockets=vec![];let mut tasks=vec![];
        for _ in 0..3 {
            let (task,worker)=login_worker(&s,&key).await;
            tasks.push(task);sockets.push(worker);
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(s.conquest.workers.read().await.len(),2);
        assert!(tokio::time::timeout(std::time::Duration::from_secs(2),tasks.pop().unwrap()).await.unwrap().unwrap().is_err());
        for task in tasks {assert!(!task.is_finished());task.abort();}
    }
}
