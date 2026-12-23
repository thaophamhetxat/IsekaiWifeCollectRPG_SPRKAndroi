use super::*;
#[path = "arena_online.rs"]
pub(crate) mod online;
#[path = "arena_honor_rewards.rs"]
pub(crate) mod honor_rewards;
#[path = "arena_daily_rewards.rs"]
mod daily_rewards;
pub(crate) async fn defense_heroes(db: &mut DbConn, a: i64) -> Result<Vec<i64>> {
    let saved: Option<String> = crate::db::query_scalar("SELECT data FROM arena_runs WHERE account=$1 AND kind=0 AND json_extract(data,'$.DuelType') IS NOT 1 ORDER BY id DESC LIMIT 1")
        .bind(a).fetch_optional(&mut *db).await?;
    if let Some(saved) = saved {
        let saved: Value = parse(&saved)?;
        let mut heroes = vec![];
        for id in saved["Heroes"].as_array().into_iter().flatten().filter_map(Value::as_i64).take(4) {
            let owned: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM heroes WHERE account_id=$1 AND hero_index=$2)")
                .bind(a).bind(id).fetch_one(&mut *db).await?;
            if owned && !heroes.contains(&id) { heroes.push(id); }
        }
        if !heroes.is_empty() { return Ok(heroes); }
    }
    Ok(crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1 ORDER BY RANDOM() LIMIT 4")
        .bind(a).fetch_all(db).await?)
}
/// A player's latest formation in a league: Victory's defense team, or the
/// four Heroes of the newest completed Honor run.
pub(super) async fn defense_heroes_kind(db: &mut DbConn, a: i64, kind: i64) -> Result<Vec<i64>> {
    if kind == 0 { return defense_heroes(db, a).await; }
    let raw: Option<String> = crate::db::query_scalar("SELECT json_extract(data,'$.Heroes') FROM arena_runs WHERE account=$1 AND kind=$2 AND status='complete' AND squad=1 ORDER BY id DESC LIMIT 1")
        .bind(a).bind(kind).fetch_optional(&mut *db).await?.flatten();
    Ok(raw.map(|v| parse::<Vec<i64>>(&v)).transpose()?.unwrap_or_default())
}
pub(crate) fn season(s: &AppState) -> (i64, i64, i64) {
    season_at(s, now())
}
fn season_at(s: &AppState, at: i64) -> (i64, i64, i64) {
    let epoch = s.tables.arena_guild.rules["SeasonEpoch"]
        .as_str()
        .and_then(|v| chrono::NaiveDateTime::parse_from_str(v, "%Y-%m-%d %H:%M:%S").ok())
        .map(|v| v.and_utc().timestamp())
        .unwrap_or(1767571200);
    let length = settings(s, "SeasonDays", 7).clamp(1, 365) * 86400;
    let index = (at - epoch).max(0) / length + 1;
    (index, epoch + (index - 1) * length, epoch + index * length)
}
/// When season `index` ends (exclusive).
pub(super) fn season_end(s: &AppState, index: i64) -> i64 {
    let (current, start, end) = season(s);
    end - (current - index) * (end - start)
}
pub(super) fn season_info(s: &AppState, kind: i64) -> Value {
    let (index, start, end) = season(s);
    let name = [
        "Normal",
        "BanPick",
        "WorldBanPick",
        "GuildArena",
        "Arena3",
        "Ordeal",
        "Lucky",
    ]
    .get(kind as usize)
    .copied()
    .unwrap_or("Normal");
    json!({"Index":index,"Name":"Local arena season","Begin":time(start),"End":time(end),"Description":"","SeasonIndex":index,"ShowSeasonIndex":index,"ArenaType":name,"MatchSeasonType":"Regular","IsTakeReward":false,"PlayTimeBegin":"00:00:00","PlayTimeEnd":"23:59:59","LimitedHeroStar":0,"LimitedHeroLevel":0,"LimitedHeroCount":if kind==1{constant(s,"MatchingBanPickHeroCountMin",12)}else{4},"ActiveTier":true})
}
pub(crate) async fn match_tickets(db:&mut DbConn,s:&AppState,a:i64,kind:i64,amount:i64)->Result<Value> {
    if kind==1 {
        if amount>0 {crate::api::account::stamina::refund(db,s,a,13,amount).await}
        else {crate::api::battle::charge_key(db,s,a,13,-amount).await}
    } else {tickets(db,s,a,"Sword",amount).await}
}
pub(crate) async fn tickets(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    kind: &str,
    amount: i64,
) -> Result<Value> {
    let mut v = get(db, a, "tickets", if kind == "Sword" { 0 } else { 1 }).await?;
    let stored = v.clone();
    if kind == "Sword" {
        let current:i64 = crate::db::query_scalar("SELECT sword FROM user_info WHERE account_id=$1")
            .bind(a).fetch_one(&mut *db).await?;
        v["Count"] = json!(current);
        let def = s.tables.services.find("Stamina", &[("StaminaType",2)])
            .ok_or_else(||rule("InvalidStaminaType"))?;
        let overrides = &s.tables.battle.rules["EntryRechargeOverrides"][kind];
        let (mut saved, mut result) = crate::api::account::recharge::at(
            &v, def, overrides, current, crate::clock::now(), (-amount).max(0))?;
        if amount > 0 {
            let value = n(&saved,"Count").checked_add(amount)
                .ok_or_else(||rule("MaxStamina"))?;
            saved["Count"] = json!(value);
            let added = n(&result,"AddValue") + amount;
            let refreshed = crate::api::account::recharge::at(&saved,def,overrides,value,crate::clock::now(),0)?;
            saved = refreshed.0; result = refreshed.1;
            result["AddValue"] = json!(added);
        }
        saved["Value"] = saved["Count"].clone();
        // Reading the balance writes only when the recharge changed it.
        if n(&saved,"Count") != current {
            crate::db::query("UPDATE user_info SET sword=$1 WHERE account_id=$2")
                .bind(n(&saved,"Count")).bind(a).execute(&mut *db).await?;
        }
        if saved != stored { put(db,a,"tickets",0,&saved).await?; }
        return Ok(result);
    }
    let defaults = settings(
        s,
        if kind == "Sword" {
            "ArenaDailyTickets"
        } else {
            "GuildArenaDailyTickets"
        },
        5,
    );
    let current = if kind == "Sword" {
        crate::db::query_scalar::<i64>("SELECT sword FROM user_info WHERE account_id=$1")
            .bind(a)
            .fetch_one(&mut *db)
            .await?
    } else {
        n(&v, "Value")
    };
    let current = if v["Day"] != day() {
        current.max(defaults)
    } else {
        current
    };
    let value = current
        .checked_add(amount)
        .filter(|v| *v >= 0)
        .ok_or_else(|| {
            rule(if kind == "Sword" {
                "NotEnoughSword"
            } else {
                "NotEnoughGuildArenaKey"
            })
        })?;
    v = json!({"Day":day(),"Value":value});
    put(db, a, "tickets", if kind == "Sword" { 0 } else { 1 }, &v).await?;
    if kind == "Sword" {
        crate::db::query("UPDATE user_info SET sword=$1 WHERE account_id=$2")
            .bind(value)
            .bind(a)
            .execute(db)
            .await?;
    }
    Ok(
        json!({"Type":kind,"AddValue":amount,"NewValue":value,"StaminaRechargeTime":time(now()),"NextRechargeRemainTime":0,"FullRechargeRemainTime":0,"RechargeCount":0,"IsHide":false}),
    )
}
pub(super) async fn owned(db: &mut DbConn, a: i64, heroes: &[i64]) -> Result<()> {
    if heroes.is_empty() {
        return Err(rule("NoHeroes"));
    }
    // One query for the whole selection (Honor registers up to 200 Heroes):
    // every requested Hero must exist exactly once for this account.
    let counts: std::collections::HashMap<i64, i64> = crate::db::query_as(
        "SELECT hero_index,count(*) FROM heroes WHERE account_id=$1 AND hero_index IN (SELECT value FROM json_each($2)) GROUP BY hero_index",
    )
    .bind(a)
    .bind(json!(heroes).to_string())
    .fetch_all(&mut *db)
    .await?
    .into_iter()
    .collect();
    if heroes.iter().any(|id| counts.get(id) != Some(&1)) {
        return Err(rule("InvalidHero"));
    }
    let active: Option<String> = crate::db::query_scalar(
        "SELECT entry FROM battle_runs WHERE account=$1 AND completed=0 AND started>=$2",
    )
    .bind(a)
    .bind(now() - 14400)
    .fetch_optional(&mut *db)
    .await?;
    if let Some(v) = active {
        let v: Value = parse(&v)?;
        if v["Heroes"]
            .as_array()
            .is_some_and(|v| heroes.iter().any(|id| v.contains(&json!(id))))
        {
            return Err(rule("CannotPlayInBattle"));
        }
    }
    let dispatches: Vec<String> =
        crate::db::query_scalar("SELECT data FROM battle_state WHERE account=$1 AND kind='dispatch'")
            .bind(a)
            .fetch_all(db)
            .await?;
    for v in dispatches {
        let v: Value = parse(&v)?;
        if matches!(v["State"].as_str(), Some("Complete" | "Cancel")) {
            continue;
        }
        let ids: Vec<i64> = parse(v["HeroIndices"].as_str().unwrap_or("[]"))?;
        if ids.iter().any(|id| heroes.contains(id)) {
            return Err(rule("CannotPlayInBattle"));
        }
    }
    Ok(())
}
pub(super) async fn account(
    db: &mut DbConn,
    a: i64,
    heroes: &[i64],
    npc: bool,
) -> Result<Value> {
    account_with(db, a, heroes, npc, Default::default()).await
}
/// `account`, reusing Hero snapshots the caller already built in this
/// transaction (Honor validation snapshots the whole registered collection).
async fn account_with(
    db: &mut DbConn,
    a: i64,
    heroes: &[i64],
    npc: bool,
    mut built: std::collections::HashMap<i64, Value>,
) -> Result<Value> {
    let u = user(db, a).await?;
    let mut map = serde_json::Map::new();
    for id in heroes {
        let hero = match built.remove(id) {
            Some(hero) => hero,
            None => cached_hero(db, a, *id).await?,
        };
        map.insert(id.to_string(), hero);
    }
    Ok(
        json!({"UserInfo":u,"HeroInfos":map,"AiHeroInfos":{},"GroupHeroInfos":{},"DeckInfos":{},"Host":"","ServerGroup":"local","MatchServerHost":"","IsNpc":npc,"ArenaType":"Normal","TeamType":if npc{"Right"}else{"Left"},"Mmr":1000,"FightingPower":0,"Rank":0,"LeaderHeroIndex":heroes.first().copied().unwrap_or(0),"GuildInfo":[],"GuildSkills":[],"AccountBuffs":[],"ClassBuffDataBases":[],"GuildArenaBuffDataBases":[],"ExtraStatDataBases":[],"PetStatDataBases":[],"BattleInfo":null,"AvgFightingPower":0,"LuckyDeckIndex":0}),
    )
}
/// A run's registered AccountInfo. Honor keeps it in `arena_snapshots` (the
/// run JSON holds null); older rows and Victory keep it inline.
pub(crate) async fn registered_account(db: &mut DbConn, run: i64, data: &Value) -> Result<Value> {
    let inline = &data["Register"]["AccountInfo"];
    if !inline.is_null() { return Ok(inline.clone()); }
    let raw: Option<String> = crate::db::query_scalar("SELECT data FROM arena_snapshots WHERE run=$1")
        .bind(run).fetch_optional(&mut *db).await?;
    parse(&raw.ok_or_else(|| rule("MatchingAborted"))?)
}
/// The stored `wait_match` reply of a paired run. Honor stores it without the
/// two registrations (AccountInfos is []); rebuild them from the snapshots,
/// in pairing order (lower run id on the left).
async fn stored_wait(db: &mut DbConn, data: &Value) -> Result<Value> {
    let mut wait = data["Wait"].clone();
    let (Some(uid), Some(true)) = (data["OnlineMatchUid"].as_i64(), wait["MatchInfo"]["AccountInfos"].as_array().map(Vec::is_empty)) else {
        return Ok(wait);
    };
    let rows: Vec<String> = crate::db::query_scalar("SELECT p.data FROM arena_runs r JOIN arena_snapshots p ON p.run=r.id WHERE json_extract(r.data,'$.OnlineMatchUid')=$1 AND r.status IN ('waiting','battle') ORDER BY r.id")
        .bind(uid).fetch_all(&mut *db).await?;
    if rows.len() == 2 {
        let mut accounts = rows.iter().map(|raw| parse::<Value>(raw)).collect::<Result<Vec<_>>>()?;
        accounts[0]["TeamType"] = json!("Left");
        accounts[1]["TeamType"] = json!("Right");
        if let Some(rules) = data["SkillRulesByAccount"].as_array().filter(|v| v.len() == 2) {
            for (account, rules) in accounts.iter_mut().zip(rules) {
                if !rules.is_null() { account["SkillRules"] = rules.clone(); }
            }
        }
        wait["MatchInfo"]["AccountInfos"] = json!(accounts);
    }
    Ok(wait)
}
/// Honor registration snapshots the whole requested collection (~30 queries
/// per Hero, up to 200 Heroes). Build them on a reader before the writer is
/// taken; registration validates ownership and limits under the writer and
/// rebuilds any Hero missing here.
pub(super) async fn prebuild(s: &AppState, a: i64, r: &Request, action: &str) -> Result<std::collections::HashMap<i64, Value>> {
    let mut built = std::collections::HashMap::new();
    if action != "register_match" || int(r, "ArenaType").ok() != Some(1) { return Ok(built); }
    let Ok(heroes) = ids(r, "HeroIndices", 200) else { return Ok(built); };
    let mut db = s.reads.acquire().await?;
    for id in heroes {
        if let Ok(hero) = cached_hero(&mut db, a, id).await { built.insert(id, hero); }
    }
    Ok(built)
}
async fn ensure_kind(db: &mut DbConn, s: &AppState, a: i64, kind: i64) -> Result<()> {
    crate::db::query("INSERT INTO arena_scores(account,kind,season,score) VALUES($1,$2,$3,$4) ON CONFLICT DO NOTHING")
        .bind(a)
        .bind(kind)
        .bind(season(s).0)
        .bind(constant(s, "InitialMatchScore", 1000))
        .execute(db)
        .await?;
    Ok(())
}
fn tier(s: &AppState, kind: i64, rank: i64, score: i64) -> i64 {
    s.tables
        .arena_guild
        .rows(if kind == 1 { "GlobalBanPickTier" } else { "MatchTier" })
        .iter()
        .find(|v| {
            rank >= n(v, "MinRank")
                && (n(v, "MaxRank") == 0 || rank <= n(v, "MaxRank"))
                && score >= n(v, "MinScore")
                && score <= n(v, "MaxScore")
        })
        .map(|v| n(v, "Index"))
        .unwrap_or_else(|| {
            if kind == 1 { return 11; }
            s.tables
                .arena_guild
                .rows("MatchReward")
                .iter()
                .find(|v| rank >= n(v, "MinRank") && rank <= n(v, "MaxRank"))
                .map(|v| n(v, "TierIndex"))
                .unwrap_or(11)
        })
}
/// The leaderboard's ordering. Rows past `RANKED_LIMIT` are not ranked.
const RANKED_ORDER: &str = "ORDER BY score DESC,wins DESC,account";
const RANKED_LIMIT: i64 = 10000;
/// The whole leaderboard; the reference the paged/single-row helpers match.
#[cfg(test)]
async fn ranking_kind(db: &mut DbConn, s: &AppState, season: i64, kind: i64) -> Result<Vec<Value>> {
    ranking_page(db, s, season, kind, 0, RANKED_LIMIT - 1).await
}
/// Zero-based, inclusive leaderboard rows `from..=to`, identical to the same
/// slice of `ranking_kind` without building every other player's row.
async fn ranking_page(db: &mut DbConn, s: &AppState, season: i64, kind: i64, from: i64, to: i64) -> Result<Vec<Value>> {
    let to = to.min(RANKED_LIMIT - 1);
    if from > to { return Ok(vec![]); }
    let rows: Vec<(i64,i64,i64,i64)> = crate::db::query_as(sqlx::AssertSqlSafe(format!("SELECT account,score,wins,losses FROM arena_scores WHERE kind=$1 AND season=$2 {RANKED_ORDER} LIMIT $3 OFFSET $4")))
        .bind(kind).bind(season).bind(to - from + 1).bind(from).fetch_all(&mut *db).await?;
    let mut out = vec![];
    for (i, (account, score, wins, losses)) in rows.into_iter().enumerate() {
        out.push(ranked_row(db, s, season, kind, from + i as i64, account, score, wins, losses).await?);
    }
    Ok(out)
}
#[allow(clippy::too_many_arguments)]
async fn ranked_row(db: &mut DbConn, s: &AppState, season: i64, kind: i64, rank: i64, account: i64, score: i64, wins: i64, losses: i64) -> Result<Value> {
    let mut u = user(db, account).await?;
    // Native Arena ranks are zero-based; table tiers and rewards are one-based.
    merge(
        &mut u,
        json!({"Rank":rank,"TotalRank":rank,"TierRank":rank,"TierIndex":tier(s,kind,rank+1,score),"MatchScore":score,"SeasonWin":wins,"SeasonLose":losses,"ServerGroup":"local","CountryCode":"US"}),
    );
    u["UserInfo"] = u.clone();
    u["HeroInfos"] = ranking_deck(db, s, account, season, kind).await?;
    Ok(u)
}
/// One account's leaderboard row (as in `ranking_kind`), or None when it is
/// not ranked. Counts the rows ahead of it instead of building the board.
async fn ranked(db: &mut DbConn, s: &AppState, season: i64, kind: i64, a: i64) -> Result<Option<Value>> {
    let Some((score, wins, losses)) = crate::db::query_as::<(i64,i64,i64)>("SELECT score,wins,losses FROM arena_scores WHERE account=$1 AND kind=$2 AND season=$3")
        .bind(a).bind(kind).bind(season).fetch_optional(&mut *db).await? else { return Ok(None); };
    let rank: i64 = crate::db::query_scalar("SELECT count(*) FROM arena_scores WHERE kind=$1 AND season=$2 AND (score>$3 OR (score=$4 AND (wins>$5 OR (wins=$6 AND account<$7))))")
        .bind(kind).bind(season).bind(score).bind(score).bind(wins).bind(wins).bind(a).fetch_one(&mut *db).await?;
    if rank >= RANKED_LIMIT { return Ok(None); }
    Ok(Some(ranked_row(db, s, season, kind, rank, a, score, wins, losses).await?))
}
/// Number of ranked players (`ranking_kind(..).len()`).
async fn ranked_count(db: &mut DbConn, season: i64, kind: i64) -> Result<i64> {
    let count: i64 = crate::db::query_scalar("SELECT count(*) FROM arena_scores WHERE kind=$1 AND season=$2")
        .bind(kind).bind(season).fetch_one(db).await?;
    Ok(count.min(RANKED_LIMIT))
}
/// A completed run's formation with each Hero's registered (Star, Level), or
/// None for a Hero missing from its registration. A run's formation and
/// registration never change once it is complete, so this is cached per run.
pub(crate) type RegisteredDeck = std::sync::Arc<Vec<(i64, Option<(Value, Value)>)>>;
const REGISTERED_DECKS_KEPT: usize = 4096;

pub(crate) async fn ranking_deck(db: &mut DbConn, s: &AppState, account: i64, season: i64, kind: i64) -> Result<Value> {
    // Honor registration contains the eligible collection, not the final four.
    // Its draft persists the actual combat formation in Heroes before loading.
    // Never substitute another league/season, a friendly duel or a random team.
    // Filter on the trigger-kept `season`/`squad` columns (squad = non-friendly
    // with 1-4 Heroes); the newest run is found without parsing any JSON.
    let run: Option<i64> = crate::db::query_scalar("SELECT id FROM arena_runs WHERE account=$1 AND kind=$2 AND status='complete' AND season=$3 AND squad=1 ORDER BY id DESC LIMIT 1")
        .bind(account).bind(kind).bind(season).fetch_optional(&mut *db).await?;
    let Some(run) = run else { return Ok(json!([])); };
    let cached = s.registered_decks.lock().unwrap_or_else(|e| e.into_inner()).get(&run).cloned();
    let deck = match cached {
        Some(deck) => deck,
        None => {
            let deck = std::sync::Arc::new(registered_deck(db, run).await?);
            let mut decks = s.registered_decks.lock().unwrap_or_else(|e| e.into_inner());
            if decks.len() >= REGISTERED_DECKS_KEPT { decks.clear(); }
            decks.insert(run, deck.clone());
            deck
        }
    };
    let mut result = vec![];
    for (id, registered) in deck.iter() {
        if let Some((star, level)) = registered {
            result.push(json!({"Index":id,"Star":star,"Level":level}));
        } else if let Some((star,level)) = crate::db::query_as::<(i64,i64)>("SELECT star,level FROM heroes WHERE account_id=$1 AND hero_index=$2")
            .bind(account).bind(id).fetch_optional(&mut *db).await? {
            result.push(json!({"Index":id,"Star":star,"Level":level}));
        }
    }
    Ok(json!(result))
}
/// Read a completed run's formation and its Heroes' registered Star/Level.
async fn registered_deck(db: &mut DbConn, run: i64) -> Result<Vec<(i64, Option<(Value, Value)>)>> {
    // Older Honor rows hold whole collections inline (~1.5 MB; newer ones use
    // arena_snapshots): extract only the formation's Heroes.
    let heroes: Option<String> = crate::db::query_scalar("SELECT json_extract(data,'$.Heroes') FROM arena_runs WHERE id=$1")
        .bind(run).fetch_one(&mut *db).await?;
    let Some(heroes) = heroes else { return Ok(vec![]); };
    let heroes: Value = parse(&heroes)?;
    let mut seen = std::collections::BTreeSet::new();
    let ids: Vec<i64> = heroes.as_array().into_iter().flatten().filter_map(Value::as_i64)
        .filter(|id| *id > 0 && seen.insert(*id)).collect();
    if ids.is_empty() { return Ok(vec![]); }
    // One JSON array of the requested Heroes (null for a missing one), after a
    // leading null so indices start at 1. The document is parsed once.
    let paths = (1..=ids.len()).map(|i| format!("json(json_extract(doc,${i}))")).collect::<Vec<_>>().join(",");
    let run_param = ids.len() + 1;
    let sql = format!("SELECT json_array(NULL,{paths}) FROM (SELECT COALESCE(p.data,json_extract(r.data,'$.Register.AccountInfo'),'{{}}') AS doc FROM arena_runs r LEFT JOIN arena_snapshots p ON p.run=r.id WHERE r.id=${run_param})");
    let mut query = crate::db::query_scalar::<String>(sqlx::AssertSqlSafe(sql.as_str()));
    for id in &ids { query = query.bind(format!("$.HeroInfos.\"{id}\"")); }
    let registered: Value = parse(&query.bind(run).fetch_one(&mut *db).await?)?;
    Ok(ids.into_iter().enumerate().map(|(i, id)| {
        let hero = &registered[i + 1];
        (id, (!hero.is_null()).then(|| (hero["Star"].clone(), hero["Level"].clone())))
    }).collect())
}
pub(super) async fn battle_info(db: &mut DbConn, s: &AppState, a: i64) -> Result<Value> {
    battle_info_kind(db, s, a, 0).await
}
pub(super) async fn inspection_info(db: &mut DbConn, s: &AppState, a: i64) -> Result<Value> {
    // Inspecting another player must not enroll them in the current season.
    let season = season(s).0;
    let rank = ranked(db, s, season, 0, a).await?;
    let data: Option<String> = crate::db::query_scalar("SELECT data FROM arena_scores WHERE account=$1 AND kind=0 AND season=$2")
        .bind(a).bind(season).fetch_optional(&mut *db).await?;
    let data: Value = data.map(|v|parse(&v)).transpose()?.unwrap_or_else(||json!({}));
    let mut out = rank.unwrap_or_else(||json!({"Rank":-1,"TierIndex":0,"MatchScore":0,"SeasonWin":0,"SeasonLose":0}));
    out["SuccessiveWin"] = json!(n(&data,"SuccessiveWin"));
    Ok(out)
}
pub(crate) async fn battle_info_kind(db: &mut DbConn, s: &AppState, a: i64, kind: i64) -> Result<Value> {
    ensure_kind(db, s, a, kind).await?;
    let rank = ranked(db, s, season(s).0, kind, a)
        .await?
        .ok_or_else(|| rule("MatchResultNotFound"))?;
    let data: String =
        crate::db::query_scalar("SELECT data FROM arena_scores WHERE account=$1 AND kind=$2 AND season=$3")
            .bind(a)
            .bind(kind)
            .bind(season(s).0)
            .fetch_one(db)
            .await?;
    let mut out: Value = parse(&data)?;
    merge(&mut out, rank);
    out["WorldTierIndex"] = out["TierIndex"].clone();
    Ok(out)
}
/// Arena requests, with any Honor snapshots `prebuild` made on a reader.
pub(super) async fn execute_prebuilt(db:&mut DbConn,s:&AppState,a:i64,r:&Request,action:&str,prebuilt:std::collections::HashMap<i64,Value>)->Result<Value>{
    execute_inner(db,s,a,r,action,false,prebuilt).await
}
pub(crate) async fn service_result(db:&mut DbConn,s:&AppState,a:i64,r:&Request)->Result<Value>{
    complete_match(db,s,a,r,true).await
}
async fn execute_inner(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    action: &str,
    trusted: bool,
    mut prebuilt: std::collections::HashMap<i64, Value>,
) -> Result<Value> {
    // Native polls, cancellation and result requests omit ArenaType. Resolve
    // their durable run instead of accidentally operating on Victory's partition.
    let kind = if matches!(action,"wait_match"|"cancel_match"|"get_match_result") {
        let uid=r.number("MatchUid",0)?;
        // Separate statements so each uses its index. `+account` keeps the
        // planner on the match index instead of the account index, which
        // would JSON-parse every one of the account's runs (Honor rows are
        // ~1.5 MB each).
        let found=if uid==0 {
            crate::db::query_scalar::<i64>("SELECT kind FROM arena_runs WHERE account=$1 AND (status IN ('waiting','battle') OR (status='canceled' AND json_extract(data,'$.QueueCancelReason') IS NOT NULL)) ORDER BY id DESC LIMIT 1")
                .bind(a).fetch_optional(&mut *db).await?
        } else {
            crate::db::query_scalar::<i64>("SELECT kind FROM arena_runs WHERE +account=$1 AND (id=$2 OR json_extract(data,'$.OnlineMatchUid')=$3) ORDER BY id DESC LIMIT 1")
                .bind(a).bind(uid).bind(uid).fetch_optional(&mut *db).await?
        };
        found.unwrap_or(int(r,"ArenaType")?)
    } else {int(r,"ArenaType")?};
    if action == "get_season_info" {
        if kind == 5 {
            return Ok(json!({"SeasonData":super::super::battle::match_calendar(s)?}));
        }
        return Ok(json!({"SeasonData":season_info(s,kind)}));
    }
    if !(0..=1).contains(&kind) {
        return Err(rule("ContentsDisabled"));
    }
    honor_rewards::settle(db, s, a).await?;
    ensure_kind(db, s, a, kind).await?;
    crate::db::query("UPDATE arena_runs SET status='expired' WHERE account=$1 AND status IN ('waiting','battle') AND json_extract(data,'$.OnlineMatchUid') IS NULL AND started<$2").bind(a).bind(now()-settings(s,"ArenaMatchExpirySeconds",900)).execute(&mut *db).await?;
    let mut out = item::success();
    match action {
        "get_match_rank" => {
            let target = r.number("RankerAccountId", a)?;
            let target = if target == 0 { a } else { target };
            let rank = ranked(db, s, season(s).0, kind, target).await?;
            let total = ranked_count(db, season(s).0, kind).await?;
            let position = rank.as_ref().map(|v| n(v, "Rank")).unwrap_or(0);
            out[if kind == 1 { "BattleBanPickInfo" } else { "BattleInfo" }] = if target == a {
                battle_info_kind(db, s, a, kind).await?
            } else {
                rank.ok_or_else(|| rule("MatchResultNotFound"))?
            };
            out["RankResult"] =
                json!({"TierRank":position,"TotalRank":position,"TotalRankerCount":total});
        }
        "get_match_ranker" | "get_server_ranker" | "get_world_ranker" => {
            let old = r.number("SeasonIndex", season(s).0)?;
            let old = if old == 0 { season(s).0 } else { old };
            // The client sends zero-based, inclusive page boundaries.
            let from = r.number("StartRank", 0)?.max(0);
            let to = r.number("EndRank", from + 99)?.max(from);
            if to - from >= 1000 {
                return Err(rule("RankError"));
            }
            let ranks = ranking_page(db, s, old, kind, from, to).await?;
            out[if action == "get_match_ranker" {
                "MatchRankers"
            } else {
                "Rankers"
            }] = json!(ranks);
        }
        "get_server_group_ranker" => {
            let score: i64 = crate::db::query_scalar(
                "SELECT COALESCE(SUM(score),0) FROM arena_scores WHERE kind=$1 AND season=$2",
            )
            .bind(kind)
            .bind(season(s).0)
            .fetch_one(db)
            .await?;
            out["Rankers"] = json!([{"ServerGroup":"local","Rank":0,"Score":score}]);
        }
        "register_match" => {
            let duel=int(r,"DuelType")?;
            let group=r.number("GroupId",0)?;
            // A friendly duel registers in the league its invitation named.
            if !(0..=1).contains(&duel) || (duel==1 && super::duel::league(group)!=kind) {
                return Err(rule("ContentsDisabled"));
            }
            let invited=if duel==1 {super::duel::opponent(db,a,group).await?} else {0};
            if n(&user(db, a).await?, "TeamLevel") < constant(s, "ArenaOpenTeamLevel", 10) {
                return Err(rule("ContentsDisabled"));
            }
            let heroes = ids(r, "HeroIndices", if kind==1{200}else{4})?;
            owned(db, a, &heroes).await?;
            // Honor snapshots its whole collection here; registration reuses
            // them instead of rebuilding every Hero (~30 queries each).
            let mut built = std::collections::HashMap::new();
            if kind==1 {
                if heroes.len() < constant(s,"MatchingBanPickHeroCountMin",12) as usize {return Err(rule("NoHeroes"));}
                for id in &heroes {
                    let h=match prebuilt.remove(id) { Some(h)=>h, None=>cached_hero(db,a,*id).await? };
                    if n(&h,"Level")<constant(s,"MatchingBanPickHeroLevelMin",1) || n(&h,"Star")<constant(s,"MatchingBanPickHeroStarMin",1) {return Err(rule("InvalidHero"));}
                    built.insert(*id,h);
                }
                // Friendly duels never consume or require Honor tickets.
                if duel==0 && n(&match_tickets(db,s,a,kind,0).await?,"NewValue")<1 {return Err(rule("NotEnoughSword"));}
            }
            let leader = int(r, "LeaderHeroIndex")?;
            if kind==0 && leader > 0 && !heroes.contains(&leader) {
                return Err(rule("InvalidHero"));
            }
            let active = crate::db::query(
                "SELECT id,data FROM arena_runs WHERE account=$1 AND status IN ('waiting','battle')",
            )
            .bind(a)
            .fetch_optional(&mut *db)
            .await?;
            if let Some(active) = active {
                let data: Value = parse(&active.get::<String, _>("data"))?;
                if data["Heroes"] == json!(heroes) && n(&data, "Leader") == leader && n(&data,"DuelType")==duel && n(&data,"GroupId")==group {
                    let mut register = data["Register"].clone();
                    register["AccountInfo"] = registered_account(db, active.get("id"), &data).await?;
                    return Ok(register);
                }
                return Err(rule("WaitMore"));
            }
            super::ensure_available(db, a, &heroes).await?;
            let mut mine = account_with(db, a, &heroes, false, built).await?;
            mine["LeaderHeroIndex"] = json!(if leader == 0 { heroes[0] } else { leader });
            mine["ArenaType"]=json!(if kind==1{"BanPick"}else{"Normal"});
            mine["BattleInfo"] = battle_info_kind(db, s, a,kind).await?;
            mine["Rank"] = mine["BattleInfo"]["Rank"].clone();
            mine["TierIndex"] = mine["BattleInfo"]["TierIndex"].clone();
            out["AccountInfo"] = mine;
            out["SwordResult"] = match_tickets(db, s, a,kind,0).await?;
            // Honor registers the eligible collection, not a saved party deck.
            // Applying it as DeckInfo would replace the client's four-hero deck.
            out["DeckInfo"] = if kind==1 {Value::Null} else {
                json!({"HeroIndices":heroes,"LeaderHeroIndex":if leader==0{heroes[0]}else{leader}})
            };
            let mut data = json!({"Kind":kind,"DuelType":duel,"GroupId":group,"InvitedOpponent":invited,"Heroes":heroes,"Leader":leader,"Season":season(s).0,"Register":out,"Expires":now()+settings(s,"ArenaMatchExpirySeconds",900)});
            if kind==1 { data["Register"]["AccountInfo"] = Value::Null; }
            let run = crate::db::query_scalar::<i64>("INSERT INTO arena_runs(account,kind,started,status,data,last_poll) VALUES($1,$2,$3,'waiting',$4,$5) RETURNING id").bind(a).bind(kind).bind(now()).bind(data.to_string()).bind(now()).fetch_one(&mut *db).await?;
            if kind==1 {
                crate::db::query("INSERT INTO arena_snapshots(run,data) VALUES($1,$2)").bind(run).bind(out["AccountInfo"].to_string()).execute(db).await?;
            }
        }
        "cancel_match" => {
            if online::cancel_account(db, s, a).await? {
                out["SwordResult"] = match_tickets(db, s, a,kind,0).await?;
                return Ok(out);
            }
            crate::db::query("UPDATE arena_runs SET status='canceled' WHERE account=$1 AND status IN ('waiting','battle')").bind(a).execute(&mut *db).await?;
            out["SwordResult"] = match_tickets(db, s, a,kind,0).await?;
        }
        "wait_match" => {
            let run = crate::db::query(
                "SELECT * FROM arena_runs WHERE account=$1 AND status IN ('waiting','battle')",
            )
            .bind(a)
            .fetch_optional(&mut *db)
            .await?;
            let Some(run)=run else {
                let last:Option<(String,String)>=crate::db::query_as("SELECT status,data FROM arena_runs WHERE account=$1 AND kind=$2 ORDER BY id DESC LIMIT 1")
                    .bind(a).bind(kind).fetch_optional(&mut *db).await?;
                if let Some((status,raw))=last {
                    if status=="canceled" && parse::<Value>(&raw)?["QueueCancelReason"].is_string() {
                        out["Result"]=json!("Canceled");
                        out["SwordResult"]=match_tickets(db,s,a,kind,0).await?;
                        return Ok(out);
                    }
                }
                return Err(rule("WaiterNotFound"));
            };
            let id = run.get::<i64, _>("id");
            let mut data: Value = parse(&run.get::<String, _>("data"))?;
            // Pairing wins over a simultaneous bot fallback/cancel poll.
            if data["OnlineMatchUid"].is_i64() {
                return stored_wait(db, &data).await;
            }
            if flag(r, "ReserveCancel")? {
                crate::db::query("UPDATE arena_runs SET status='canceled' WHERE id=$1")
                    .bind(id)
                    .execute(&mut *db)
                    .await?;
                out["Result"] = json!("Canceled");
                out["SwordResult"] = match_tickets(db, s, a,kind,0).await?;
                return Ok(out);
            }
            if run.get::<String, _>("status") == "battle" {
                return stored_wait(db, &data).await;
            }
            crate::db::query("UPDATE arena_runs SET last_poll=$1 WHERE id=$2")
                .bind(now()).bind(id).execute(&mut *db).await?;
            if !s.offline_mode {
                if let Some(matched) = online::pair(db, s, a, id, &data).await? {
                    return Ok(matched);
                }
            }
            // SPRK offline: Honor has no opponents to draft against, so the
            // client asks for a bot like Victory does (see MatchManager).
            if kind==1 && s.offline_mode && n(&data,"DuelType")!=1 && flag(r, "PlayOfflineMatch")? {
                return honor_offline(db, s, a, id, data).await;
            }
            if kind==1 || n(&data,"DuelType")==1 || (!s.offline_mode && !flag(r, "PlayOfflineMatch")?) {
                out["Result"] = json!("WaitMore");
                return Ok(out);
            }
            let selected = match super::bots::opponent(db, s, a, 0).await? {
                Some(bot) => Some(bot),
                None => crate::db::query_scalar("SELECT account_id FROM heroes WHERE account_id!=$1 GROUP BY account_id ORDER BY RANDOM() LIMIT 1").bind(a).fetch_optional(&mut *db).await?,
            };
            let opponent = selected.unwrap_or(a);
            let heroes=defense_heroes(db,opponent).await?;
            out["Result"] = json!("WaitMore");
            out["MatchedNpcInfo"] = account(db, opponent, &heroes, true).await?;
            if opponent == a {
                out["MatchedNpcInfo"]["UserInfo"]["AccountId"] = json!(-a);
            }
            // The native battle-end callback reads this snapshot when saving
            // the opponent's score and tier in the arena replay.
            let opponent_battle = battle_info(db, s, opponent).await?;
            out["MatchedNpcInfo"]["TierIndex"] = opponent_battle["TierIndex"].clone();
            // The VS screen shows the opponent's rank, like the player's own.
            out["MatchedNpcInfo"]["Rank"] = opponent_battle["Rank"].clone();
            out["MatchedNpcInfo"]["BattleInfo"] = opponent_battle;
            out["ChapterIndex"] = json!(1000);
            out["DungeonIndex"] = json!(1);
            out["SwordResult"] = tickets(db, s, a, "Sword", -1).await?;
            out["BattleInfo"] = battle_info(db, s, a).await?;
            data["Wait"] = out.clone();
            data["Opponent"] = json!(opponent);
            data["Started"] = json!(now());
            crate::db::query("UPDATE arena_runs SET status='battle',data=$1 WHERE id=$2")
                .bind(data.to_string())
                .bind(id)
                .execute(db)
                .await?;
        }
        "set_offline_match_result" => {
            out = complete_match(db,s,a,r,trusted).await?;
        }
        "get_match_result" => {
            let id = r.number("MatchUid", 0)?;
            let data: Option<String> = crate::db::query_scalar(
                "SELECT data FROM arena_runs WHERE id IN (SELECT id FROM arena_runs WHERE id=$1 UNION SELECT id FROM arena_runs WHERE json_extract(data,'$.OnlineMatchUid')=$2) AND +account=$3 AND status='complete' ORDER BY id DESC LIMIT 1",
            )
            .bind(id)
            .bind(id)
            .bind(a)
            .fetch_optional(db)
            .await?;
            let data: Value = parse(&data.ok_or_else(|| rule("MatchResultNotFound"))?)?;
            out = data["End"].clone();
            out["CurrencyResults"] = json!([]);
        }
        _ => return Err(rule("ContentsDisabled")),
    }
    Ok(out)
}
pub(super) async fn rank_mail(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    rank: i64,
    kind: &str,
    period: &str,
) -> Result<()> {
    let inserted = crate::db::query(
        "INSERT INTO community_claims(account,kind,target,period) VALUES($1,$2,0,$3) ON CONFLICT DO NOTHING",
    )
    .bind(a)
    .bind(kind)
    .bind(period)
    .execute(&mut *db)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Ok(());
    }
    // Ranks 1-100 are paid by their bracket of a 100-player board.
    let paid_as = rank100::victory(rank);
    let def = s
        .tables
        .arena_guild
        .rows("MatchReward")
        .iter()
        .find(|v| paid_as >= n(v, "MinRank") && paid_as <= n(v, "MaxRank"))
        .ok_or_else(|| rule("ItemDataNotFound"))?;
    let daily = kind == "arena_daily_reward";
    let amount = n(def, if daily { "DailyReward" } else { "SeasonReward" });
    let currency = s.tables.arena_guild.rules[if daily {
        "ArenaDailyRewardCurrency"
    } else {
        "ArenaSeasonRewardCurrency"
    }]
    .as_str()
    .unwrap_or(if daily { "PvpCoin" } else { "Gem" });
    if !matches!(currency, "PvpCoin" | "Gem" | "Gold") {
        return Err(rule("InvalidCost"));
    }
    let mut items = vec![];
    let code = def[if daily {
        "DailyRewardExpItemCode"
    } else {
        "SeasonRewardExpItemCode"
    }]
    .as_str()
    .unwrap_or("");
    let count = n(
        def,
        if daily {
            "DailyRewardExpItemCount"
        } else {
            "SeasonRewardExpItemCount"
        },
    );
    if count > 0 {
        let id = s
            .tables
            .get_item_index(code)
            .ok_or_else(|| rule("ItemDataNotFound"))?;
        if !crate::models::item::disabled_reward(id) {
            items.push(json!({"ItemIndex":id,"ItemCount":count}));
        }
    }
    let currencies = if amount > 0 {
        json!([{"CurrencyType":currency,"Amount":amount}])
    } else {
        json!([])
    };
    crate::db::query("INSERT INTO mails(account_id,sender,title,content,reward_items,reward_currencies,expires_at) VALUES($1,'Arena',$2,$3,$4, $5,$6)").bind(a).bind(match kind {"arena_daily_reward"=>"Arena daily reward",solo::SEASON_REWARD=>"Solo 1v1 season reward",_=>"Arena season reward"}).bind(format!("Rank {rank}, period {period}")).bind(json!(items).to_string()).bind(currencies.to_string()).bind(time(now()+72*3600)).execute(db).await?;
    Ok(())
}
pub(super) async fn pending(db: &mut DbConn, s: &AppState, a: i64) -> Result<bool> {
    if honor_rewards::pending(db, s, a).await? || solo::pending(db, s, a).await? || !daily_rewards::due(db, s, a, now()).await?.is_empty() {
        return Ok(true);
    }
    Ok(crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM arena_scores q WHERE account=$1 AND kind=0 AND season<$2 AND wins+losses>0 AND NOT EXISTS(SELECT 1 FROM community_claims c WHERE c.account=q.account AND c.kind='arena_season_reward' AND c.period=CAST(q.season AS TEXT)))")
        .bind(a).bind(season(s).0).fetch_one(db).await?)
}
pub(super) async fn settle(db: &mut DbConn, s: &AppState, a: i64) -> Result<()> {
    honor_rewards::settle(db, s, a).await?;
    solo::settle(db, s, a).await?;
    for (day, rank) in daily_rewards::due(db, s, a, now()).await? {
        rank_mail(
            db,
            s,
            a,
            rank,
            "arena_daily_reward",
            &day,
        )
        .await?;
    }
    let seasons:Vec<i64>=crate::db::query_scalar("SELECT season FROM arena_scores q WHERE account=$1 AND kind=0 AND season<$2 AND wins+losses>0 AND NOT EXISTS(SELECT 1 FROM community_claims c WHERE c.account=q.account AND c.kind='arena_season_reward' AND c.period=CAST(q.season AS TEXT)) ORDER BY season LIMIT 100").bind(a).bind(season(s).0).fetch_all(&mut *db).await?;
    for old in seasons {
        let rank = ranked(db, s, old, 0, a)
            .await?
            .map(|v| n(&v, "Rank") + 1)
            .ok_or_else(|| rule("MatchResultNotFound"))?;
        rank_mail(db, s, a, rank, "arena_season_reward", &old.to_string()).await?;
    }
    Ok(())
}

/// The four Heroes an offline Honor match fields from a registered collection:
/// highest Star, then Level, then lowest index. SprkOfflineHonor (client)
/// applies the same order to the same registration snapshot.
pub(crate) fn offline_honor_deck(registered: &Value, collection: &[i64]) -> Vec<i64> {
    let mut heroes: Vec<(i64, i64, i64)> = collection.iter().map(|id| {
        let h = &registered["HeroInfos"][id.to_string()];
        (n(h, "Star"), n(h, "Level"), *id)
    }).collect();
    heroes.sort_by(|x, y| y.0.cmp(&x.0).then(y.1.cmp(&x.1)).then(x.2.cmp(&y.2)));
    heroes.into_iter().take(4).map(|h| h.2).collect()
}
/// SPRK offline Honor: match the waiting registration with a bot (its latest
/// Honor formation), like Victory's offline match. The player fights with
/// `offline_honor_deck`; the result is settled by `complete_match`.
async fn honor_offline(db: &mut DbConn, s: &AppState, a: i64, id: i64, mut data: Value) -> Result<Value> {
    let kind = 1;
    if n(&match_tickets(db, s, a, kind, 0).await?, "NewValue") < 1 {
        return Err(rule("NotEnoughSword"));
    }
    let collection: Vec<i64> = serde_json::from_value(data["Heroes"].clone()).map_err(|_| rule("InvalidHero"))?;
    let registered = registered_account(db, id, &data).await?;
    let deck = offline_honor_deck(&registered, &collection);
    if deck.is_empty() { return Err(rule("NoHeroes")); }
    let opponent = match super::bots::opponent(db, s, a, kind).await? {
        Some(bot) => bot,
        None => crate::db::query_scalar::<i64>("SELECT account_id FROM heroes WHERE account_id!=$1 GROUP BY account_id HAVING count(*)>=4 ORDER BY RANDOM() LIMIT 1")
            .bind(a).fetch_optional(&mut *db).await?.unwrap_or(a),
    };
    let formation: Vec<i64> = {
        let deck = ranking_deck(db, s, opponent, season(s).0, kind).await?;
        deck.as_array().into_iter().flatten().filter_map(|h| h["Index"].as_i64()).collect()
    };
    let heroes = if formation.is_empty() { defense_heroes(db, opponent).await? } else { formation };
    let mut out = item::success();
    out["Result"] = json!("WaitMore");
    let mut npc = account(db, opponent, &heroes, true).await?;
    if opponent == a { npc["UserInfo"]["AccountId"] = json!(-a); }
    npc["ArenaType"] = json!("BanPick");
    let opponent_battle = battle_info_kind(db, s, opponent, kind).await?;
    npc["TierIndex"] = opponent_battle["TierIndex"].clone();
    npc["Rank"] = opponent_battle["Rank"].clone();
    npc["BattleInfo"] = opponent_battle;
    out["MatchedNpcInfo"] = npc;
    out["ChapterIndex"] = json!(1000);
    out["DungeonIndex"] = json!(2);
    out["SwordResult"] = match_tickets(db, s, a, kind, -1).await?;
    out["BattleInfo"] = battle_info_kind(db, s, a, kind).await?;
    data["Wait"] = out.clone();
    data["Opponent"] = json!(opponent);
    data["OfflineHonorDeck"] = json!(deck);
    data["Started"] = json!(now());
    crate::db::query("UPDATE arena_runs SET status='battle',data=$1 WHERE id=$2")
        .bind(data.to_string()).bind(id).execute(db).await?;
    Ok(out)
}
/// SPRK bots: register a bot's team for the day through the normal
/// `register_match` (Victory: `deck`; Honor: the whole `heroes` collection),
/// then file the run as complete with `deck` as its formation, which is what
/// rankings and offline opponents read.
pub(super) async fn bot_register(db: &mut DbConn, s: &AppState, a: i64, kind: i64, heroes: &[i64], deck: &[i64]) -> Result<()> {
    if kind == 1 && n(&match_tickets(db, s, a, kind, 0).await?, "NewValue") < 1 {
        match_tickets(db, s, a, kind, 1).await?;
    }
    let registered = if kind == 1 { heroes } else { deck };
    let mut fields = std::collections::HashMap::new();
    fields.insert("ArenaType".to_owned(), kind.to_string());
    fields.insert("DuelType".to_owned(), "0".to_owned());
    fields.insert("HeroIndices".to_owned(), json!(registered).to_string());
    fields.insert("LeaderHeroIndex".to_owned(), deck.first().copied().unwrap_or(0).to_string());
    execute_inner(db, s, a, &Request(fields), "register_match", false, Default::default()).await?;
    let (id, raw): (i64, String) = crate::db::query_as("SELECT id,data FROM arena_runs WHERE account=$1 AND kind=$2 AND status='waiting' ORDER BY id DESC LIMIT 1")
        .bind(a).bind(kind).fetch_one(&mut *db).await?;
    let mut data: Value = parse(&raw)?;
    data["Heroes"] = json!(deck);
    data["BotDeck"] = json!(true);
    data["CompletedAt"] = json!(now());
    crate::db::query("UPDATE arena_runs SET status='complete',data=$1 WHERE id=$2")
        .bind(data.to_string()).bind(id).execute(db).await?;
    Ok(())
}
async fn complete_match(db:&mut DbConn,s:&AppState,a:i64,r:&Request,trusted:bool)->Result<Value> {
    let requested=int(r,"ArenaType")?;
    if !(0..=1).contains(&requested) {return Err(rule("ContentsDisabled"));}
    let mut out=item::success();
    let run = crate::db::query("SELECT * FROM arena_runs WHERE account=$1 AND status='battle'")
        .bind(a)
        .fetch_optional(&mut *db)
        .await?
        .ok_or_else(|| rule("MatchingAborted"))?;
    // The native offline result request carries no ArenaType: take it from
    // the run (Victory runs were already 0; offline Honor runs are 1).
    let kind = if r.text("ArenaType").is_empty() { run.get::<i64,_>("kind") } else { requested };
    let id = run.get::<i64, _>("id");
    if run.get::<i64,_>("kind")!=kind {return Err(rule("MatchingAborted"));}
    let mut data: Value = parse(&run.get::<String, _>("data"))?;
    if data["OnlineMatchUid"].is_null() && run.get::<i64,_>("started") < now()-settings(s,"ArenaMatchExpirySeconds",900) {
        return Err(rule("MatchingAborted"));
    }
    if !trusted && (data["ServiceOwned"]==true || s.tables.services.rules["RequireBattleService"]==true){return Err(rule("MatchingAborted"));}
    if n(&data, "Season") != season(s).0 {
        return Err(rule("MatchingAborted"));
    }
    let win = int(r, "Win")?;
    if win > 1 {
        return Err(rule("InvalidValue"));
    }
    let _ = int(r, "PlayTime")?;
    let alive = ids(r, "AliveHeroIndices", 4)?;
    let heroes: Vec<i64> =
        serde_json::from_value(data["Heroes"].clone()).map_err(|_| rule("InvalidHero"))?;
    if alive.iter().any(|h| !heroes.contains(h)) {
        return Err(rule("InvalidHero"));
    }
    let previous = battle_info_kind(db, s, a,kind).await?;
    // Online results identify the shared match and record a forfeit. Only
    // the battle service settles online runs (they are ServiceOwned), so the
    // final End is written once here rather than patched afterwards.
    let online = data["OnlineMatchUid"].as_i64();
    let give_up = trusted && online.is_some() && r.text("GiveUp") == "1";
    // The shared MatchInfo repeats both players' registrations (~1 MB for
    // Honor) and is only served while the run waits or fights. Completed runs
    // keep their own Register, Heroes and End.
    if online.is_some() {
        if let Some(info) = data.pointer_mut("/Wait/MatchInfo").and_then(Value::as_object_mut) {
            info.insert("AccountInfos".into(), json!([]));
        }
    }
    if n(&data,"DuelType")==1 {
        out["MatchResult"]=json!({"MatchUid":n(&data,"OnlineMatchUid"),"ArenaType":if kind==1{"BanPick"}else{"Normal"},"Win":win==1,"GiveUp":give_up,"Canceled":false,"GainedMatchScore":0,"NewMatchScore":previous["MatchScore"],"NewTierIndex":previous["TierIndex"],"NewTierRank":previous["Rank"],"NewTotalRank":previous["Rank"],"PrevTierIndex":previous["TierIndex"],"PrevTierRank":previous["Rank"],"PrevTotalRank":previous["Rank"],"CurrencyResults":[],"ItemResults":[],"HeroExpResults":[],"SwordResult":match_tickets(db,s,a,kind,0).await?});
        out[if kind==1{"BattleBanPickInfo"}else{"BattleInfo"}]=previous;
        data["End"]=out.clone();data["CompletedAt"]=json!(now());
        crate::db::query("UPDATE arena_runs SET status='complete',data=$1 WHERE id=$2").bind(data.to_string()).bind(id).execute(db).await?;
        return Ok(out);
    }
    let delta = if win == 1 {
        settings(s, "ArenaWinScore", 20)
    } else {
        -settings(s, "ArenaLossScore", 10)
    };
    let score = (n(&previous, "MatchScore") + delta).clamp(0, i32::MAX as i64);
    let delta = score - n(&previous, "MatchScore");
    let details = json!({"SuccessiveWin":if win==1{n(&previous,"SuccessiveWin")+1}else{0},"SuccessiveLose":if win==0{n(&previous,"SuccessiveLose")+1}else{0},"LastMatchTime":time(now())});
    crate::db::query("UPDATE arena_scores SET score=$1,wins=wins+$2,losses=losses+$3,data=$4 WHERE account=$5 AND kind=$6 AND season=$7").bind(score).bind(win).bind(1-win).bind(details.to_string()).bind(a).bind(kind).bind(season(s).0).execute(&mut *db).await?;
    let currency = hero::currency(
        db,
        a,
        if kind==1 { "GloryPoint" } else { "PvpCoin" },
        if kind==1 {
            settings(s,"HonorAttendanceMedals",100) + if win==1 {settings(s,"HonorWinBonusMedals",400)} else {0}
        } else { settings(
            s,
            if win == 1 {
                "ArenaWinCoins"
            } else {
                "ArenaLossCoins"
            },
            10,
        ) },
    )
    .await?;
    let current = battle_info_kind(db, s, a,kind).await?;
    if kind==0 {crate::api::progression::play_record::best(db,a,"arena_tier",n(&current,"TierIndex")).await?;}
    if kind==1 {honor_rewards::record(db,a,&current,now()).await?;}
    out["MatchResult"] = json!({"MatchUid":online.unwrap_or(id),"ArenaType":if kind==1{"BanPick"}else{"Normal"},"Win":win==1,"GiveUp":give_up,"Canceled":false,"GainedMatchScore":delta,"NewMatchScore":score,"NewTierIndex":current["TierIndex"],"NewTierRank":current["Rank"],"NewTotalRank":current["Rank"],"PrevTierIndex":previous["TierIndex"],"PrevTierRank":previous["Rank"],"PrevTotalRank":previous["Rank"],"ItemResults":[],"HeroExpResults":[],"SwordResult":match_tickets(db,s,a,kind,0).await?,"CurrencyResults":[currency]});
    out[if kind==1{"BattleBanPickInfo"}else{"BattleInfo"}] = current;
    if data["OnlineMatchUid"].is_null() {
        // Honor keeps its registration in arena_snapshots (inline is null).
        let mine = if kind==1 { registered_account(db,id,&data).await? } else { data["Register"]["AccountInfo"].clone() };
        crate::api::services::records::arena_history(db,s,a,kind,
            &[mine,data["Wait"]["MatchedNpcInfo"].clone()],
            &[a],win==1,int(r,"PlayTime")?.saturating_mul(1000),r.text("BattleLogs")).await?;
    }
    // A bot remembers the match (and may answer it with a mail and a new team).
    if let Some(bot) = data["Opponent"].as_i64().filter(|b| *b != a) {
        let team: Vec<i64> = if data["OfflineHonorDeck"].is_array() { serde_json::from_value(data["OfflineHonorDeck"].clone()).unwrap_or_default() } else { heroes.clone() };
        super::bot_mind::after_match_quiet(db, s, a, bot, super::bot_mind::Mode::Arena(kind), win == 1, &team).await;
    }
    // Offline Honor fought with four Heroes of the registered collection:
    // keep those four as the run's formation (rankings, defense).
    if data["OfflineHonorDeck"].is_array() {
        data["Heroes"] = data["OfflineHonorDeck"].clone();
    }
    data["End"] = out.clone();
    data["CompletedAt"] = json!(now());
    crate::db::query("UPDATE arena_runs SET status='complete',data=$1 WHERE id=$2")
        .bind(data.to_string())
        .bind(id)
        .execute(&mut *db)
        .await?;
    if kind==0 {put(
        db,
        a,
        "arena_daily",
        now()/86400,
        // Preserve the existing one-based daily reward snapshot format.
        &json!({"Day":day(),"TierIndex":out["BattleInfo"]["TierIndex"],"Rank":n(&out["BattleInfo"], "Rank") + 1}),
    )
    .await?;}
    Ok(out)
}

#[cfg(test)]
mod ranking_tests {
    use super::*;
    use crate::api::community::tests::{login, setup};

    #[tokio::test]
    async fn single_rows_pages_and_counts_match_the_full_leaderboard() {
        let s = setup().await;
        let season = season(&s).0;
        let mut accounts = vec![];
        for i in 0..7 {
            let u = login(&s, &format!("ranked-{i}")).await;
            accounts.push(n(&u["UserInfo"], "AccountId"));
        }
        // Score ties broken by wins, then by account (login enrolls the last
        // account at the initial score).
        let standings = [(1200, 3), (1100, 5), (1100, 5), (1100, 2), (1000, 9), (1000, 9)];
        for kind in [0, 1] {
            for (a, (score, wins)) in accounts.iter().zip(standings) {
                crate::db::query("INSERT INTO arena_scores(account,kind,season,score,wins,losses) VALUES($1,$2,$3,$4,$5,1) ON CONFLICT(account,kind,season) DO UPDATE SET score=excluded.score,wins=excluded.wins,losses=excluded.losses,data='{}'")
                    .bind(a).bind(kind).bind(season).bind(score).bind(wins).execute(&s.db).await.unwrap();
            }
        }
        // Formations: a one-Hero squad, and a squad whose Hero 2 is missing from
        // the registration snapshot (falls back to the owned Hero).
        let snapshot = json!({"1":{"Star":5,"Level":100},"3":{"Star":3,"Level":80}});
        let owned = 50_i64;
        crate::db::query("INSERT INTO heroes(account_id,hero_id,hero_index,star,level) VALUES($1,$2,$3,4,77)")
            .bind(accounts[2]).bind(owned).bind(owned).execute(&s.db).await.unwrap();
        for (a, heroes) in [(accounts[0], json!([3])), (accounts[2], json!([1,owned,1,3]))] {
            let data = json!({"Season":season,"DuelType":0,"Heroes":heroes,"Register":{"AccountInfo":{"HeroInfos":snapshot}}});
            crate::db::query("INSERT INTO arena_runs(account,kind,status,started,data) VALUES($1,1,'complete',$2,$3)")
                .bind(a).bind(now()).bind(data.to_string()).execute(&s.db).await.unwrap();
        }
        let mut db = s.db.acquire().await.unwrap();
        for kind in [0, 1] {
            let full = ranking_kind(&mut db, &s, season, kind).await.unwrap();
            assert!(full.len() >= 6);
            assert_eq!(ranked_count(&mut db, season, kind).await.unwrap(), full.len() as i64);
            for a in &accounts {
                let expected = full.iter().find(|v| n(v, "AccountId") == *a).cloned();
                assert_eq!(ranked(&mut db, &s, season, kind, *a).await.unwrap(), expected, "account {a}");
            }
            for (from, to) in [(0, 99), (1, 3), (5, 5), (6, 9)] {
                let page = ranking_page(&mut db, &s, season, kind, from, to).await.unwrap();
                let expected: Vec<Value> = full.iter().filter(|v| (from..=to).contains(&n(v, "Rank"))).cloned().collect();
                assert_eq!(page, expected, "page {from}..={to}");
            }
        }
        let honor = ranked(&mut db, &s, season, 1, accounts[0]).await.unwrap().unwrap();
        assert_eq!(honor["HeroInfos"], json!([{"Index":3,"Star":3,"Level":80}]));
        let fallback = ranked(&mut db, &s, season, 1, accounts[2]).await.unwrap().unwrap();
        let ids: Vec<Value> = fallback["HeroInfos"].as_array().unwrap().iter().map(|h| h["Index"].clone()).collect();
        assert_eq!(ids, vec![json!(1), json!(owned), json!(3)]);
        assert_eq!(fallback["HeroInfos"][0]["Star"], 5);
        let (star, level): (i64, i64) = crate::db::query_as("SELECT star,level FROM heroes WHERE account_id=$1 AND hero_index=$2")
            .bind(accounts[2]).bind(owned).fetch_one(&mut *db).await.unwrap();
        assert_eq!((fallback["HeroInfos"][1]["Star"].as_i64(), fallback["HeroInfos"][1]["Level"].as_i64()), (Some(star), Some(level)));
    }
}
