use super::*;
// The native enum parser accepts strings only. Keep numeric storage for server
// validation and encode enum fields at the client boundary.
pub(super) fn wire_room(room: &Value) -> Value {
    let mut out=room.clone();
    for key in ["DungeonType", "DungeonDifficulty"] {
        out[key]=json!(n(room,key).to_string());
    }
    out
}
pub(super) async fn remove_account(db: &mut DbConn, a: i64) -> Result<()> {
    leave(db, a, a, None).await
}

async fn room(db: &mut DbConn, id: i64, family: &str) -> Result<Value> {
    let v: Option<String> =
        crate::db::query_scalar("SELECT data FROM battle_rooms WHERE id=$1 AND family=$2")
            .bind(id)
            .bind(family)
            .fetch_optional(db)
            .await?;
    v.map(|s| read_json(&s))
        .unwrap_or_else(|| Err(rule("RoomNotExist")))
}
async fn members(db: &mut DbConn, id: i64) -> Result<Vec<i64>> {
    Ok(crate::db::query_scalar(
        "SELECT account FROM battle_room_members WHERE room=$1 ORDER BY joined,account",
    )
    .bind(id)
    .fetch_all(db)
    .await?)
}
async fn save(db: &mut DbConn, id: i64, v: &Value) -> Result<()> {
    crate::db::query("UPDATE battle_rooms SET master=$1,data=$2,updated=$3 WHERE id=$4")
        .bind(n(v, "MasterAccountId"))
        .bind(v.to_string())
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}
async fn prune(db: &mut DbConn, s: &AppState) -> Result<()> {
    let expired: Vec<i64> =
        crate::db::query_scalar("SELECT m.account FROM battle_room_members m JOIN battle_rooms r ON r.id=m.room WHERE m.updated<$1 AND COALESCE(json_extract(r.data,'$.Status'),0)!=2")
            .bind(now() - settings(s, "RoomTimeoutSeconds", 120))
            .fetch_all(&mut *db)
            .await?;
    for a in expired {
        leave(db, a, a, None).await?;
    }
    Ok(())
}
async fn leave(
    db: &mut DbConn,
    actor: i64,
    target: i64,
    requested: Option<i64>,
) -> Result<()> {
    let membership:Option<(i64,i64,String)>=crate::db::query_as("SELECT r.id,r.master,r.data FROM battle_room_members m JOIN battle_rooms r ON r.id=m.room WHERE m.account=$1").bind(actor).fetch_optional(&mut *db).await?;
    let (id, master, text) = membership.ok_or_else(|| rule("RoomNotExist"))?;
    if requested.is_some_and(|r| r != id) || actor != target && actor != master {
        return Err(rule("RoomNotExist"));
    }
    let count = crate::db::query("DELETE FROM battle_room_members WHERE room=$1 AND account=$2")
        .bind(id)
        .bind(target)
        .execute(&mut *db)
        .await?
        .rows_affected();
    if count != 1 {
        return Err(rule("RoomNotExist"));
    }
    crate::db::query("DELETE FROM battle_state WHERE account=$1 AND kind='party_member' AND idx=$2").bind(target).bind(id).execute(&mut *db).await?;
    let ids = members(db, id).await?;
    if ids.is_empty() {
        crate::db::query("DELETE FROM battle_rooms WHERE id=$1")
            .bind(id)
            .execute(db)
            .await?;
        return Ok(());
    }
    let mut v: Value = read_json(&text)?;
    v["CurPartyMember"] = json!(ids.len());
    if master == target {
        let next = ids[0];
        let nick: String = crate::db::query_scalar("SELECT (CASE WHEN nick IS NULL OR nick = '' THEN nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = accounts.account_id), '') || nick END) FROM accounts WHERE account_id=$1")
            .bind(next)
            .fetch_one(&mut *db)
            .await?;
        v["MasterAccountId"] = json!(next);
        v["MasterNick"] = json!(nick);
    }
    save(db, id, &v).await
}
async fn definition<'a>(db: &mut DbConn, s: &'a AppState, a: i64, r: &Request, family: &str) -> Result<&'a Value> {
    if family == "raid" {
        let v = row(
            s,
            "Raid",
            &[
                ("Index", int(r, "RaidIndex")?),
                ("Level", int(r, "RaidLevel")?),
            ],
        )?;
        if matches!(n(v,"Type"),7|9) { challenge::require_active(s,v)?; }
        if matches!(n(v,"Type"),0|2) {
            if v["IsOnlineSingle"]!=false {return Err(rule("NoRaidData"));}
            dungeons::require_dragon_unlock(db,s,a,v).await.map_err(|error|match error {
                ServerError::InvalidRequest(_)=>rule("NoRaidData"),
                other=>other,
            })?;
        } else if matches!(n(v,"Type"),12|14|16) {
            // Later tiers use earned raid progress instead of IsOpen alone.
            dungeons::require_raid_join_unlock(db,s,a,v).await.map_err(|error|match error {
                ServerError::InvalidRequest(_)=>rule("NoRaidData"),other=>other,
            })?;
        } else if v["IsOpen"] != true {
            return Err(rule("NoRaidData"));
        }
        Ok(v)
    } else {
        let v = row(
            s,
            "PartyDungeon",
            &[
                ("ChapterIndex", int(r, "ChapterIndex")?),
                ("DungeonIndex", int(r, "DungeonIndex")?),
            ],
        )?;
        let diff = int(r, "DungeonDifficulty")?;
        let key = ["None", "Easy", "Normal", "Hard", "Hell"]
            .get(diff as usize)
            .ok_or_else(|| rule("InvalidRoomInfo"))?;
        if v[*key] != true || n(v, "DungeonType") != int(r, "DungeonType")? {
            return Err(rule("InvalidRoomInfo"));
        }
        Ok(v)
    }
}
pub(super) async fn execute(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    path: &str,
) -> Result<Value> {
    if s.offline_mode {
        return Err(rule("ContentsDisabled"));
    }
    prune(db, s).await?;
    let (family, action) = path.split_once('/').unwrap();
    let mut out = item::success();
    if action.starts_with("create_") {
        let def = definition(db, s, a, r, family).await?;
        let existing: bool =
            crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM battle_room_members WHERE account=$1)")
                .bind(a)
                .fetch_one(&mut *db)
                .await?;
        if existing {
            return Err(rule("AlreadyJoined"));
        }
        let opened = int(r, "Opened")?;
        if opened > 1 {
            return Err(rule("InvalidRoomInfo"));
        }
        let nick: String = crate::db::query_scalar("SELECT (CASE WHEN nick IS NULL OR nick = '' THEN nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = accounts.account_id), '') || nick END) FROM accounts WHERE account_id=$1")
            .bind(a)
            .fetch_one(&mut *db)
            .await?;
        let mut v = json!({"RoomNo":0,"RaidIndex":int(r,"RaidIndex")?,"RaidLevel":int(r,"RaidLevel")?,"RaidMonsterLevel":int(r,"RaidMonsterLevel")?,"GoalIndex":int(r,"GoalIndex")?,"DungeonType":int(r,"DungeonType")?,"ChapterIndex":n(def,"ChapterIndex"),"DungeonIndex":n(def,"DungeonIndex"),"DungeonDifficulty":int(r,"DungeonDifficulty")?,"Opened":opened,"MasterAccountId":a,"MasterNick":nick,"CurPartyMember":1,"IsAutoRoot":false,"AffixIndices":ids(r,"AffixIndices",128)?,"Status":0,"Capacity":n(def,"PlayerCount").clamp(1,8)});
        let id =
            crate::db::query_scalar::<i64>("INSERT INTO battle_rooms(family,master,data,updated) VALUES($1,$2,$3,$4) RETURNING id")
                .bind(family)
                .bind(a)
                .bind(v.to_string())
                .bind(now())
                .fetch_one(&mut *db)
                .await?
                ;
        v["RoomNo"] = json!(id);
        save(db, id, &v).await?;
        crate::db::query("INSERT INTO battle_room_members(account,room,joined,updated) VALUES($1,$2,$3,$4)")
            .bind(a)
            .bind(id)
            .bind(now())
            .bind(now())
            .execute(db)
            .await?;
        out["RoomNo"] = json!(id);
        return Ok(out);
    }
    if action.starts_with("search_") || action.starts_with("wait_") {
        let texts: Vec<String> = crate::db::query_scalar(
            "SELECT data FROM battle_rooms WHERE family=$1 ORDER BY id LIMIT 100",
        )
        .bind(family)
        .fetch_all(&mut *db)
        .await?;
        let rooms: Vec<Value> = texts.iter().map(|v| read_json(v)).collect::<Result<_>>()?;
        let rooms: Vec<Value> = rooms
            .into_iter()
            .filter(|v| {
                n(v, "Opened") == 1
                    && n(v, "Status") == 0
                    && n(v, "CurPartyMember") < n(v, "Capacity")
                    && ["RaidIndex", "ChapterIndex", "DungeonIndex", "DungeonType"]
                        .iter()
                        .all(|key| {
                            r.number(key, 0).unwrap_or(0) == 0
                                || r.number(key, 0).ok() == Some(n(v, key))
                        })
            })
            .collect();
        if action.starts_with("wait_") {
            let v = rooms.first().ok_or_else(|| rule("RoomNotExist"))?;
            out["JoinedRaidRoomInfo"] = wire_room(&join(db, s, a, n(v, "RoomNo"), family).await?);
        } else {
            out["RoomInfos"] = json!(rooms.iter().map(wire_room).collect::<Vec<_>>());
            out["RepeatCoolTime"] = json!(1);
        }
        return Ok(out);
    }
    let id = r.number("RoomNo", 0)?;
    let mut v = room(db, id, family).await?;
    if action.starts_with("join_") {
        out["JoinedRaidRoomInfo"] = wire_room(&join(db, s, a, id, family).await?);
        return Ok(out);
    }
    if !members(db, id).await?.contains(&a) {
        return Err(rule("RoomNotExist"));
    }
    if action.starts_with("ping_") {
        crate::db::query("UPDATE battle_room_members SET updated=$1 WHERE account=$2")
            .bind(now())
            .bind(a)
            .execute(db)
            .await?;
        return Ok(out);
    }
    if action.starts_with("leave_") {
        let target = r.number("AccountId", a)?;
        leave(db, a, if target == 0 { a } else { target }, Some(id)).await?;
        return Ok(out);
    }
    if action.starts_with("report_") {
        let reason = int(r, "Reason")?;
        put(
            db,
            a,
            "room_report",
            id,
            &json!({"Reason":reason,"Time":time(now())}),
        )
        .await?;
        return Ok(out);
    }
    if n(&v, "MasterAccountId") != a {
        return Err(rule("RoomNotExist"));
    }
    if action.starts_with("delegate_") {
        let target = r.number("CurMasterId", 0)?;
        if r.number("PrevMasterId", 0)? != a || !members(db, id).await?.contains(&target) {
            return Err(rule("NotDelegateAccountId"));
        }
        v["MasterAccountId"] = json!(target);
        v["MasterNick"] = json!(
            crate::db::query_scalar::<String>("SELECT (CASE WHEN nick IS NULL OR nick = '' THEN nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = accounts.account_id), '') || nick END) FROM accounts WHERE account_id=$1")
                .bind(target)
                .fetch_one(&mut *db)
                .await?
        );
    } else if action.starts_with("change_") {
        if n(&v, "Status") != 0 {
            return Err(rule("InvalidRoomInfo"));
        }
        let mut args = r.0.clone();
        // Native Room Settings changes the level within the current raid.
        // The battle route comes from that raid row, never the old room or
        // optional chapter/dungeon fields supplied by a client.
        if family == "raid" { args.insert("RaidIndex".into(),n(&v,"RaidIndex").to_string()); }
        for key in [
            "RaidIndex",
            "RaidLevel",
            "DungeonType",
            "ChapterIndex",
            "DungeonIndex",
            "DungeonDifficulty",
        ] {
            args.entry(key.into())
                .or_insert_with(|| n(&v, key).to_string());
        }
        let req = Request(args);
        let def = definition(db, s, a, &req, family).await?;
        let previous=v.clone();
        for key in [
            "RaidLevel",
            "RaidMonsterLevel",
            "GoalIndex",
            "DungeonType",
            "ChapterIndex",
            "DungeonIndex",
            "DungeonDifficulty",
            "Status",
        ] {
            if req.0.contains_key(key) {
                v[key] = json!(int(&req, key)?);
            }
        }
        if family == "raid" {
            v["ChapterIndex"]=json!(n(def,"ChapterIndex"));
            v["DungeonIndex"]=json!(n(def,"DungeonIndex"));
            if r.0.contains_key("AffixIndices") { v["AffixIndices"]=json!(ids(r,"AffixIndices",128)?); }
        }
        if n(&v, "Status") > 1 {
            return Err(rule("InvalidRoomInfo"));
        }
        v["Capacity"] = json!(n(def, "PlayerCount").clamp(1, 8));
        if n(&v, "CurPartyMember") > n(&v, "Capacity") {
            return Err(rule("InvalidRoomInfo"));
        }
        let changed=if family=="raid" {
            previous["RaidLevel"]!=v["RaidLevel"] || previous["AffixIndices"]!=v["AffixIndices"]
        }else{
            ["ChapterIndex","DungeonIndex","DungeonDifficulty","DungeonType"].iter().any(|key|previous[*key]!=v[*key])
        };
        if changed {
            // Native settings handlers clear guest readiness but preserve the
            // selected heroes. Persist the same boundary before battle entry.
            for member in members(db,id).await?.into_iter().filter(|member|*member!=a) {
                let mut state=get(db,member,"party_member",id).await?;
                if state.is_object() {
                    state["IsBattleReady"]=json!(false);
                    put(db,member,"party_member",id,&state).await?;
                }
            }
        }
    } else {
        return Err(rule("Fail"));
    }
    save(db, id, &v).await?;
    Ok(out)
}
pub(super) async fn require_join_unlock(db:&mut DbConn,s:&AppState,a:i64,v:&Value,family:&str)->Result<()> {
    if family=="raid" {
        let raid=row(s,"Raid",&[("Index",n(v,"RaidIndex")),("Level",n(v,"RaidLevel"))])?;
        dungeons::require_raid_join_unlock(db,s,a,raid).await?;
    } else if family=="party_dungeon" {
        campaign::require_story_join_unlock(db,s,a,v).await?;
    }
    Ok(())
}

pub(super) async fn join(db: &mut DbConn, s:&AppState, a: i64, id: i64, family: &str) -> Result<Value> {
    let mut v = room(db, id, family).await?;
    require_join_unlock(db,s,a,&v,family).await.map_err(|error|match error {
        ServerError::InvalidRequest(_)=>rule("DungeonLocked"),other=>other,
    })?;
    if family=="raid" && n(&v,"RaidIndex")==90001 {
        let same:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM guild_members a JOIN guild_members b ON a.guild_id=b.guild_id WHERE a.account_id=$1 AND b.account_id=$2)")
            .bind(a).bind(n(&v,"MasterAccountId")).fetch_one(&mut *db).await?;
        if !same {return Err(rule("WrongMember"));}
    }
    let old: Option<i64> =
        crate::db::query_scalar("SELECT room FROM battle_room_members WHERE account=$1")
            .bind(a)
            .fetch_optional(&mut *db)
            .await?;
    if old == Some(id) {
        return Ok(v);
    }
    if old.is_some() {
        return Err(rule("AlreadyJoined"));
    }
    let count = members(db, id).await?.len() as i64;
    let invitation = get(db, a, "party_invite", id).await?;
    let invited = n(&invitation, "Master") == n(&v, "MasterAccountId")
        && now() - n(&invitation, "Time") <= 120;
    if count >= n(&v, "Capacity") || n(&v, "Status") != 0 || (n(&v, "Opened") != 1 && !invited) {
        return Err(rule("InvalidRoomInfo"));
    }
    crate::db::query("INSERT INTO battle_room_members(account,room,joined,updated) VALUES($1,$2,$3,$4)")
        .bind(a)
        .bind(id)
        .bind(now())
        .bind(now())
        .execute(&mut *db)
        .await?;
    v["CurPartyMember"] = json!(count + 1);
    crate::db::query("DELETE FROM battle_state WHERE account=$1 AND kind='party_member'").bind(a).execute(&mut *db).await?;
    save(db, id, &v).await?;
    Ok(v)
}
pub(super) async fn validate_battle(
    db: &mut DbConn,
    _s: &AppState,
    a: i64,
    r: &Request,
) -> Result<()> {
    let id = r.number("RaidRoomNo", 0)?.max(r.number("MultiRoomNo", 0)?);
    if id > 0 {
        let valid: bool = crate::db::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM battle_room_members WHERE account=$1 AND room=$2)",
        )
        .bind(a)
        .bind(id)
        .fetch_one(db)
        .await?;
        if !valid {
            return Err(rule("WrongMember"));
        }
    }
    // The extracted client requires a separate real-time battle service for multiplayer.
    // Do not charge entry or grant results until that service can confirm the match.
    if id > 0
        || r.number("MultiplayMasterId", 0)? > 0
        || !matches!(r.text("MultiplayMemberIds"), "" | "[]" | "null")
    {
        return Err(rule("BattleServerNotFound"));
    }
    Ok(())
}
pub(super) async fn finish(
    _db: &mut DbConn,
    _s: &AppState,
    _a: i64,
    _r: &Request,
    _won: bool,
    _out: &mut Value,
) -> Result<()> {
    Ok(())
}
pub(super) async fn reward(
    _db: &mut DbConn,
    _s: &AppState,
    _a: i64,
    _r: &Request,
    _action: &str,
) -> Result<Value> {
    Err(rule("MultiplayInfoNotFound"))
}
