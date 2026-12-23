use super::*;
use crate::api::heroes;
use std::collections::BTreeSet;

pub(crate) async fn arena_history(db:&mut DbConn,s:&AppState,owner:i64,kind:i64,accounts:&[Value],participants:&[i64],win_left:bool,play_ms:i64,logs:&str)->Result<()> {
    if logs.is_empty() || accounts.len()!=2 {return Ok(());}
    let winner=usize::from(!win_left);let loser=1-winner;
    let before=|side:usize|accounts[side]["BattleInfo"]["MatchScore"].as_i64().unwrap_or(0);
    let win_score=(before(winner)+s.tables.arena_guild.rules["ArenaWinScore"].as_i64().unwrap_or(20)).clamp(0,i32::MAX as i64)-before(winner);
    let lose_score=before(loser)-(before(loser)-s.tables.arena_guild.rules["ArenaLossScore"].as_i64().unwrap_or(10)).clamp(0,i32::MAX as i64);
    let team=|v:&Value,side:&str| json!({"AccountId":v["UserInfo"]["AccountId"],"Level":v["UserInfo"]["TeamLevel"],"NickName":v["UserInfo"]["Nick"],"AvaterIndex":v["UserInfo"]["AvatarHeroIndex"],"MatchScore":v["BattleInfo"]["MatchScore"].as_i64().unwrap_or(0),"TierIndex":v["BattleInfo"]["TierIndex"].as_i64().unwrap_or(0),"TierRank":v["BattleInfo"]["Rank"].as_i64().unwrap_or(0),"TeamType":side,"HeroInfos":v["HeroInfos"].as_object().into_iter().flat_map(|h|h.values()).map(|h|json!({"Index":h["HeroIndex"],"Star":h["Star"]})).collect::<Vec<_>>()});
    let info=json!({"ChapterIndex":1000,"DungeonIndex":if kind==1{2}else{1},"Difficulty":"Easy","LeftTeam":team(&accounts[0],"Left"),"RightTeam":team(&accounts[1],"Right"),"WinTeam":if win_left{"Left"}else{"Right"},"WinMatchScore":win_score,"LoseMatchScore":lose_score,"PlayTimeMs":play_ms,"RecordedTime":crate::clock::now().format("%Y-%m-%d %H:%M:%S").to_string(),"ArenaType":if kind==1{"BanPick"}else{"Normal"}});
    let req=Request([("Type".into(),if kind==1{"2"}else{"0"}.into()),("Info".into(),info.to_string()),("BattleLogs".into(),logs.into()),("AccountIds".into(),json!(participants).to_string())].into());
    save(db,s,owner,&req,true).await?;
    Ok(())
}

pub(super) async fn execute(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    path: &str,
    trusted: bool,
) -> Result<Value> {
    match path {
        "replay/save_replay" | "internal/b2m_save_replay" => save(db, s, a, r, trusted).await,
        "replay/get_replay" => {
            let row=crate::db::query("SELECT r.* FROM service_replays r JOIN service_replay_accounts p ON p.replay=r.id WHERE r.id=$1 AND p.account=$2")
                .bind(r.number("ReplayUid",0)?).bind(a).fetch_optional(db).await?.ok_or_else(||rule("Fail"))?;
            Ok(json!({"Replay":replay(&row,true)}))
        }
        "replay/get_replay_list" => {
            let kind = r.number("Type", 0)?;
            if !(0..=2).contains(&kind) {
                return Err(rule("Fail"));
            }
            let count = r.number("Count", 20)?;
            if !(1..=100).contains(&count) {
                return Err(rule("Fail"));
            }
            let rows=crate::db::query("SELECT r.id,r.info FROM service_replays r JOIN service_replay_accounts p ON p.replay=r.id WHERE p.account=$1 AND r.kind=$2 ORDER BY r.id DESC LIMIT $3").bind(a).bind(kind).bind(count).fetch_all(db).await?;
            Ok(json!({"Replays":rows.iter().map(|r|replay(r,false)).collect::<Vec<_>>()}))
        }
        "recommend_deck/get_recommend_deck_list" => {
            let c = r.number("ChapterIndex", 0)?;
            let d = r.number("DungeonIndex", 0)?;
            let diff = r.number("Difficulty", 0)?;
            if s.tables
                .battle
                .find(
                    "CampaignDungeon",
                    &[("ChapterIndex", c), ("DungeonIndex", d)],
                )
                .is_none()
                || !(0..=3).contains(&diff)
            {
                return Err(rule("ResourceNotFoundError"));
            }
            let mut out = vec![];
            for kind in 0..=1 {
                let rows=crate::db::query("SELECT data FROM service_decks WHERE chapter=$1 AND dungeon=$2 AND difficulty=$3 AND kind=$4 ORDER BY metric,account LIMIT $5").bind(c).bind(d).bind(diff).bind(kind).bind(RECOMMENDED_DECKS).fetch_all(&mut *db).await?;
                for (i, row) in rows.iter().enumerate() {
                    let mut v: Value =
                        serde_json::from_str(&row.get::<String, _>("data")).map_err(|_| rule("Fail"))?;
                    v["Type"] = json!(if kind == 0 { "Level" } else { "Time" });
                    v["Rank"] = json!(i + 1);
                    out.push(v);
                }
            }
            Ok(json!({"RecommendDecks":out}))
        }
        _ => honor(db, s, a, r, path).await,
    }
}
fn replay(r: &crate::database::DbRow, data: bool) -> Value {
    json!({"Uid":r.get::<i64,_>("id"),"Info":r.get::<String,_>("info"),"Data":if data{Some(r.get::<String,_>("data"))}else{None}})
}
async fn save(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    trusted: bool,
) -> Result<Value> {
    let kind = r.number("Type", 0)?;
    if !(0..=2).contains(&kind) {
        return Err(rule("TypeError"));
    }
    let info = r.text("Info");
    let logs = r.text("BattleLogs");
    if info.len() > setting(s, "ReplayInfoMaxBytes", 131072).clamp(1, 1048576) as usize
        || logs.is_empty()
        || logs.len() > setting(s, "ReplayMaxBytes", 1048576).clamp(1, 1048576) as usize
    {
        return Err(rule("InfoError"));
    }
    if !info.is_empty() && !serde_json::from_str::<Value>(info).is_ok_and(|v| v.is_object()) {
        return Err(rule("InfoError"));
    }
    let mut accounts = r.ids("AccountIds")?;
    if trusted {
        if accounts.is_empty() || accounts.len() > 16 {
            return Err(rule("AccountIdsError"));
        }
    } else {
        if accounts.is_empty() {
            accounts.push(a);
        }
        if accounts != [a] {
            return Err(rule("AccountIdsError"));
        }
    }
    for id in &accounts {
        let exists: bool = crate::db::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE account_id=$1 AND is_banned=0)",
        )
        .bind(id)
        .fetch_one(&mut *db)
        .await?;
        if !exists {
            return Err(rule("AccountIdsError"));
        }
    }
    let owner = if trusted { accounts[0] } else { a };
    let old:Option<i64>=crate::db::query_scalar("SELECT id FROM service_replays WHERE owner=$1 AND kind=$2 AND data=$3 ORDER BY id DESC LIMIT 1").bind(owner).bind(kind).bind(logs).fetch_optional(&mut *db).await?;
    let id = match old {
        Some(id) => id,
        None => crate::db::query_scalar::<i64>(
            "INSERT INTO service_replays(owner,kind,info,data,created) VALUES($1,$2,$3,$4,$5) RETURNING id",
        )
        .bind(owner)
        .bind(kind)
        .bind(info)
        .bind(logs)
        .bind(now())
        .fetch_one(&mut *db)
        .await?
        ,
    };
    for id2 in accounts {
        crate::db::query("INSERT INTO service_replay_accounts(replay,account) VALUES($1,$2) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(id2)
            .execute(&mut *db)
            .await?;
    }
    crate::db::query("DELETE FROM service_replays WHERE id IN (SELECT id FROM service_replays WHERE owner=$1 ORDER BY id DESC LIMIT -1 OFFSET $2)").bind(owner).bind(setting(s,"ReplayLimitPerAccount",100).clamp(1,1000)).execute(db).await?;
    Ok(json!({"ReplayUid":id}))
}
/// Snapshot at entry so later level-ups, selling, and equipment changes do not rewrite a recommendation.
/// Three statements for the whole party: heroes, rune options and equipment.
pub(crate) async fn snapshot(db: &mut DbConn, a: i64, party: &[i64]) -> Result<Value> {
    let mut hs = heroes::infos(db, a, party).await?;
    let options = crate::api::extensions::punishment::options_for(db, a, &hs).await?;
    let mut slots = vec![];
    let mut seen = BTreeSet::new();
    for (h, options) in hs.iter_mut().zip(options) {
        h["PunishmentRuneOptionInfos"] = options;
        for part in 1..=crate::models::hero::EQUIP_PARTS as i64 {
            let slot = n(h, &format!("EquipItemSlotIndex{part}"));
            if slot > 0 && seen.insert(slot) { slots.push(slot); }
        }
    }
    let mut stored = std::collections::HashMap::new();
    if !slots.is_empty() {
        let list = serde_json::to_string(&slots).map_err(|e| ServerError::Internal(e.to_string()))?;
        for r in crate::db::query("SELECT * FROM equip_items WHERE account_id=$1 AND inventory_type=0 AND slot_index IN (SELECT value FROM json_each($2))")
            .bind(a).bind(list).fetch_all(&mut *db).await? {
            let eq = crate::models::equip::EquipItemInfo::from_row(&r);
            stored.insert(eq.slot_index as i64, eq);
        }
    }
    let equips = slots.iter().map(|slot| stored.get(slot).map(|eq| json!(eq)).ok_or_else(|| rule("EquipItemNotFound")))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"AccountId":a.to_string(),"Heroes":hs,"EquipItems":equips}))
}
/// Recommended decks served per dungeon, difficulty and ranking kind.
pub(crate) const RECOMMENDED_DECKS: i64 = 10;

pub(crate) async fn record_clear(
    db: &mut DbConn,
    a: i64,
    entry: &Value,
    seconds: i64,
) -> Result<()> {
    let mut v = entry["DeckSnapshot"].clone();
    if !v.is_object() || seconds <= 0 || seconds > 86400 {
        return Ok(());
    }
    v["PlayTime"] = json!(seconds);
    let levels = v["Heroes"]
        .as_array()
        .map(|v| v.iter().map(|h| n(h, "Level")).sum::<i64>())
        .unwrap_or(0);
    let (chapter, dungeon, difficulty) = (n(entry,"ChapterIndex"), n(entry,"DungeonIndex"), n(entry,"DungeonDifficulty"));
    // Only the ranked prefix (RECOMMENDED_DECKS by metric, account) is ever
    // served, so a record is stored only when it would rank there: fewer than
    // that many rows are ahead of it. Both kinds in one statement; most clears
    // neither rank nor improve and write nothing.
    let stored: Vec<i64> = crate::db::query_scalar("INSERT INTO service_decks(account,chapter,dungeon,difficulty,kind,metric,data) \
        SELECT $1,$2,$3,$4,r.kind,r.metric,$7 FROM (SELECT 0 AS kind, $5 AS metric UNION ALL SELECT 1 AS kind, $6 AS metric) r \
        WHERE (SELECT COUNT(*) FROM service_decks d WHERE d.chapter=$2 AND d.dungeon=$3 AND d.difficulty=$4 AND d.kind=r.kind AND (d.metric,d.account)<(r.metric,$1))<$8 \
        ON CONFLICT(account,chapter,dungeon,difficulty,kind) DO UPDATE SET metric=excluded.metric,data=excluded.data WHERE excluded.metric<service_decks.metric RETURNING kind")
        .bind(a).bind(chapter).bind(dungeon).bind(difficulty).bind(levels).bind(seconds).bind(v.to_string()).bind(RECOMMENDED_DECKS)
        .fetch_all(&mut *db).await?;
    // A stored record may push the last ranked row out: keep the prefix only,
    // which bounds storage per dungeon without changing recommendations.
    for kind in stored {
        crate::db::query("DELETE FROM service_decks WHERE chapter=$1 AND dungeon=$2 AND difficulty=$3 AND kind=$4 AND account NOT IN (SELECT account FROM service_decks WHERE chapter=$1 AND dungeon=$2 AND difficulty=$3 AND kind=$4 ORDER BY metric,account LIMIT $5)")
            .bind(chapter).bind(dungeon).bind(difficulty).bind(kind).bind(RECOMMENDED_DECKS).execute(&mut *db).await?;
    }
    Ok(())
}
/// Where each Records of Honor board comes from: 1 World Boss, 2 Guild Conquest,
/// 3 League of Victory, 4 League of Honor. Rank source is persisted server score
/// state; no ranking payload is accepted from clients. Guild Conquest scores are
/// kept per weekly session; the board adds up the sessions of a season.
fn board(kind: i64) -> String {
    match kind {
        1=>"SELECT account AS id,season,MAX(score) AS score,0 AS wins,0 AS losses,MAX(boss) AS idx FROM battle_scores WHERE family='world_boss' GROUP BY account,season".into(),
        2=>format!("SELECT guild_id AS id,{season} AS season,SUM(score) AS score,0 AS wins,0 AS losses,0 AS idx FROM guild_battle_scores WHERE kind='suppress' GROUP BY guild_id,{season}", season=crate::api::community::conquest::SEASON_OF_SESSION),
        3=>"SELECT account AS id,season,score,wins,losses,0 AS idx FROM arena_scores WHERE kind=0".into(),
        _=>"SELECT account AS id,season,score,wins,losses,0 AS idx FROM arena_scores WHERE kind=1".into(),
    }
}
/// The boards' names on the wire (the client's RecordsOfHonorContentType).
const BOARDS: [&str; 4] = ["WorldBoss", "GuildSuppress", "Match", "BanPick"];
/// The order of every board, the same as the Arena's own (`arena::RANKED_ORDER`).
const BOARD_ORDER: &str = "ORDER BY score DESC,wins DESC,id";
/// Name (with its tag), team level and avatar of an account.
async fn profile(db: &mut DbConn, a: i64) -> Result<Option<(String, i64, i64)>> {
    let u=crate::db::query("SELECT (CASE WHEN a.nick IS NULL OR a.nick = '' THEN a.nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = a.account_id), '') || a.nick END) AS nick,u.team_level,u.avatar_hero_index FROM accounts a JOIN user_info u USING(account_id) WHERE a.account_id=$1").bind(a).fetch_optional(&mut *db).await?;
    Ok(u.map(|u| (u.get::<Option<String>, _>("nick").unwrap_or_default(), u.get::<i64, _>("team_level"), u.get::<i64, _>("avatar_hero_index"))))
}
/// This season's best of the League of Honor, World Boss and Guild Conquest: the
/// statues before the Records of Honor in Orvel. A board nobody has played this
/// season has none (everyone starts an Arena season at the same score). A
/// guild's statue is its master's avatar.
pub(crate) async fn tops(db: &mut DbConn, s: &AppState) -> Result<Vec<Value>> {
    let mut out = vec![];
    for (kind, season, played) in [
        (4, crate::api::community::arena::season(s).0, "wins+losses>0"),
        (1, crate::api::battle::world_boss_season_index(s), "score>0"),
        (2, crate::api::community::conquest::season_index(s), "score>0"),
    ] {
        let best = crate::db::query_as::<(i64, i64)>(sqlx::AssertSqlSafe(format!("SELECT id,score FROM ({}) WHERE season=$1 AND {played} {BOARD_ORDER} LIMIT 1", board(kind))))
            .bind(season).fetch_optional(&mut *db).await?;
        let Some((id, score)) = best else { continue; };
        let (guild, account) = if kind == 2 {
            match crate::db::query_as::<(String, i64)>("SELECT name,master_account_id FROM guilds WHERE guild_id=$1").bind(id).fetch_optional(&mut *db).await? {
                Some((name, master)) => (Some(name), master),
                None => continue,
            }
        } else { (None, id) };
        let Some((nick, _, avatar)) = profile(db, account).await? else { continue; };
        out.push(json!({"ContentType":BOARDS[kind as usize - 1],"CountryCode":"","Name":guild.unwrap_or(nick),"AvatarHeroIndex":avatar,"Score":score}));
    }
    Ok(out)
}
/// `/sprk/honor/top`: the statues again for a lobby entered long after login.
/// Three small reads on the reader pool, never the boards themselves.
pub(crate) async fn top(State(s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    Request::parse(&body)?.account(&s)?;
    let mut db = s.reads.acquire().await?;
    let infos = tops(&mut db, &s).await?;
    Ok(Json(json!({"BaseResult":"Success","Result":"Success","SprkHonor":1,"RecordsOfHonorTopInfos":infos})))
}
async fn honor(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    path: &str,
) -> Result<Value> {
    let popup = path.ends_with("get_contents_notice_popup_ranker_list");
    let kind = if popup {
        r.number("ContentsType", 0)? + 1
    } else {
        r.number("ContentType", 0)?
    };
    let season = r.number(if popup { "SeasonIndex" } else { "Season" }, 0)?;
    if !(1..=4).contains(&kind) || season < 0 {
        return Err(rule("Fail"));
    }
    // The client reads the board by its name; a number is no board to it and hides
    // the season list, the score and the guild's logo.
    let content = BOARDS[kind as usize - 1];
    // The season-result popup asks for one Guild Conquest session, not a season.
    let source = if popup && kind == 2 {
        "SELECT guild_id AS id,season,SUM(score) AS score,0 AS wins,0 AS losses,0 AS idx FROM guild_battle_scores WHERE kind='suppress' GROUP BY guild_id,season".to_owned()
    } else { board(kind) };
    let seasons: Vec<i64> = crate::db::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT season FROM ({source}) ORDER BY season DESC"
    )))
    .fetch_all(&mut *db)
    .await?;
    let selected = if season == 0 {
        seasons.first().copied().unwrap_or(0)
    } else {
        season
    };
    let rows=crate::db::query(sqlx::AssertSqlSafe(format!("SELECT *,ROW_NUMBER() OVER({BOARD_ORDER}) AS ranking FROM ({source}) WHERE season=$1 {BOARD_ORDER}"))).bind(selected).fetch_all(&mut *db).await?;
    let group = s.tables.services.rules["ServerGroup"]
        .as_str()
        .unwrap_or("Local");
    let me = if kind == 2 {
        crate::db::query_scalar::<i64>("SELECT guild_id FROM guild_members WHERE account_id=$1")
            .bind(a)
            .fetch_optional(&mut *db)
            .await?
            .unwrap_or(0)
    } else {
        a
    };
    let mut server = vec![];
    let mut my = vec![];
    let mut total = 0i64;
    for row in rows {
        let id = row.get::<i64, _>("id");
        let rank = row.get::<i64, _>("ranking");
        // Native Records of Honor and contents-notice widgets add one for display.
        let wire_rank = rank - 1;
        let score = row.get::<i64, _>("score");
        total = total.saturating_add(score);
        if id == me {
            for typ in ["Server", "World"] {
                my.push(
                    json!({"ContentType":content,"RankingType":typ,"Season":selected,"Rank":wire_rank}),
                );
            }
        }
        if rank > 100 {
            continue;
        }
        let (name, level, picture) = if kind == 2 {
            // The picture of a guild is its logo (1 until the master picks one).
            let guild = crate::db::query_as::<(String, i64, i64)>("SELECT g.name,g.level,COALESCE((SELECT json_extract(c.data,'$.Logo') FROM community_state c WHERE c.owner=g.guild_id AND c.kind='guild' AND c.idx=0),1) FROM guilds g WHERE g.guild_id=$1")
                .bind(id).fetch_optional(&mut *db).await?;
            match guild { Some(v) => v, None => continue }
        } else {
            match profile(db, id).await? { Some(v) => v, None => continue }
        };
        // The team that fought, as on the Arena's own board: an Honor
        // registration holds every eligible Hero, not the four of the match.
        let deck = if matches!(kind, 3 | 4) && !popup {
            crate::api::community::arena::ranking_deck(db, s, id, selected, kind - 3).await?
        } else { json!([]) };
        server.push(json!({"ContentType":content,"RankingType":"Server","Season":selected,"Rank":wire_rank,"ServerGroup":group,"Id":id,"Name":name,"Level":level,"PictureIndex":picture,"CountryCode":"","Score":score,"MasterAvatarIndex":picture.to_string(),"Win":row.get::<i64,_>("wins"),"Lose":row.get::<i64,_>("losses"),"SuccessiveWin":0,"Deck":deck,"Index":row.get::<i64,_>("idx")}));
    }
    if popup {
        return Ok(
            json!({"ChapterIndex":0,"DungeonIndex":0,"RankerInfos":server.iter().map(|v|json!({"Rank":v["Rank"],"Nick":v["Name"],"Score":v["Score"],"AvatarHeroIndex":v["PictureIndex"],"CountryCode":"","ServerGroup":group})).collect::<Vec<_>>(),"ServerRankInfos":if server.is_empty(){json!([])}else{json!([{"Rank":0,"ServerGroup":group,"Score":total}])}}),
        );
    }
    let world: Vec<_> = server
        .iter()
        .map(|v| {
            let mut v = v.clone();
            v["RankingType"] = json!("World");
            v
        })
        .collect();
    Ok(
        json!({"SeasonInfo":[{"ContentType":content,"Season":seasons}],"ServerInfo":server,"WorldInfo":world,"MyInfo":my}),
    )
}
