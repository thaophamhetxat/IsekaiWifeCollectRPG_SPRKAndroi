use super::*;
pub(super) async fn execute(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    path: &str,
) -> Result<Value> {
    if path.starts_with("eclipse/") {
        eclipse(db, s, a, r, path.rsplit('/').next().unwrap()).await
    } else {
        ordeal(db, s, a, r, path.rsplit('/').next().unwrap()).await
    }
}
async fn eclipse(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    action: &str,
) -> Result<Value> {
    let mut decks = list(db, a, "eclipse_deck").await?;
    // Older emulator versions persisted JSON arrays inside this string. The
    // native client splits it on commas, so normalize saved decks on reads too.
    for deck in &mut decks {
        deck["HeroIndices"] = json!(eclipse_hero_string(&eclipse_heroes(&deck["HeroIndices"])?));
    }
    let run = get(db, a, "eclipse", 0).await?;
    if action == "get_eclipse_deck" {
        return Ok(json!({"DeckResults":decks}));
    }
    if action == "set_eclipse_deck" {
        if run["IsPlayEclipse"] == true {
            return Err(rule("Fail"));
        }
        // Unencrypted native requests EscapeURL before WWWForm encodes again.
        // Decode only that extra layer; ordinary JSON API requests stay intact.
        let raw = r.text("HeroInfos").trim();
        let decoded;
        let raw = if raw.starts_with('%') {
            decoded = urlencoding::decode(raw).map_err(|_| rule("Fail"))?;
            decoded.as_ref()
        } else { raw };
        let values: Vec<Value> = read_json(raw).map_err(|error| {
            tracing::warn!(account=a, bytes=r.text("HeroInfos").len(), %error, "Invalid Eclipse deck JSON");
            rule("Fail")
        })?;
        if values.len() > s.tables.hero_shop.constant("EclipseMaxTeam", 10) as usize {
            return Err(rule("Fail"));
        }
        let mut used = BTreeSet::new();
        let mut deck_ids = BTreeSet::new();
        let mut new = vec![];
        for v in values {
            // JM_NShared_EclipseDeckResult encodes integer fields as strings.
            let index = v["DeckIndex"].as_i64()
                .or_else(|| v["DeckIndex"].as_str().and_then(|v| v.parse().ok()))
                  .ok_or_else(|| {
                      tracing::warn!(account=a, deck_index=?v["DeckIndex"], "Invalid Eclipse deck index");
                      rule("Fail")
                  })?;
            if !(1..=10).contains(&index) || !deck_ids.insert(index) {
                return Err(rule("Fail"));
            }
            let hero_ids = eclipse_heroes(&v["HeroIndices"])?;
            let mut heroes = vec![];
            for id in &hero_ids {
                if *id <= 0 || *id > i32::MAX as i64 || !used.insert(*id) {
                    return Err(rule("HeroNotFound"));
                }
                heroes.push(cached_hero(db, a, *id as i32).await?);
            }
            new.push(json!({"DeckIndex":index,"HeroIndices":eclipse_hero_string(&hero_ids),"CachedHeroInfos":heroes,"UpdatedTime":time(now()),"ClearMaxWaveIndex":0}));
        }
        new.sort_by_key(|v| n(v, "DeckIndex"));
        // Both battle initialization and the deck UI address decks by index - 1.
        if new.iter().enumerate().any(|(i, v)| n(v, "DeckIndex") != i as i64 + 1) {
            return Err(rule("Fail"));
        }
        crate::db::query("DELETE FROM battle_state WHERE account=$1 AND kind='eclipse_deck'")
            .bind(a)
            .execute(&mut *db)
            .await?;
        for v in &new {
            put(db, a, "eclipse_deck", n(v, "DeckIndex"), v).await?;
        }
        decks = new;
        return Ok(json!({"DeckResults":decks}));
    }
    if action == "get_eclipse_info" {
        return super::eclipse::info(db, s, a, decks).await;
    }
    if action == "begin_eclipse" {
        if decks.is_empty() || decks.iter().all(|d| d["HeroIndices"] == "") {
            return Err(rule("HeroNotFound"));
        }
        // A real-time battle service is required by this request's response contract.
        // Decks and collection records remain available while that service is absent.
        return Err(rule("BattleServerNotFound"));
    }
    super::eclipse::execute(db, s, a, r, action).await
}
pub(super) fn eclipse_heroes(value: &Value) -> Result<Vec<i64>> {
    let text = value.as_str().ok_or_else(|| rule("Fail"))?.trim();
    let heroes = if text.starts_with('[') {
        // Retain compatibility with existing API clients and saved decks.
        let values: Vec<Value> = read_json(text).map_err(|_| rule("Fail"))?;
        values.iter().map(|v| v.as_i64()
            .or_else(|| v.as_str().and_then(|v| v.parse().ok()))
            .ok_or_else(|| rule("HeroNotFound"))).collect::<Result<Vec<_>>>()?
    } else if text.is_empty() {
        vec![]
    } else {
        text.split(',').map(|v| v.trim().parse::<i64>()
            .map_err(|_| rule("HeroNotFound"))).collect::<Result<Vec<_>>>()?
    };
    if heroes.len() > 4 || heroes.iter().any(|id| *id <= 0 || *id > i32::MAX as i64)
        || heroes.iter().collect::<BTreeSet<_>>().len() != heroes.len() {
        return Err(rule("HeroNotFound"));
    }
    Ok(heroes)
}
fn eclipse_hero_string(heroes: &[i64]) -> String {
    heroes.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}
pub(super) async fn cached_hero(db: &mut DbConn, a: i64, id: i32) -> Result<Value> {
    let mut hero = hero::info(db, a, id).await?;
    for part in 1..=crate::models::hero::EQUIP_PARTS as i64 {
        let slot = n(&hero, &format!("EquipItemSlotIndex{part}"));
        let item = crate::db::query("SELECT * FROM equip_items WHERE account_id=$1 AND slot_index=$2")
            .bind(a)
            .bind(slot)
            .fetch_optional(&mut *db)
            .await?;
        hero[format!("EquipItemInfo{part}")] = item
            .as_ref()
            .map(|r| json!(crate::models::equip::EquipItemInfo::from_row(r)))
            .unwrap_or(Value::Null);
        if item.is_some() {
            // CachedHeroInfo reads Soul Weapons from the equipped item, unlike
            // login which also sends a separate account-wide SoulWeaponInfos list.
            hero[format!("EquipItemInfo{part}")]["SoulWeaponInfo"] =
                crate::api::extensions::get(db, a, "soul", slot).await?;
        }
    }
    hero["PunishmentRuneOptionInfos"] = crate::api::extensions::punishment::options(db, a, &hero).await?;
    crate::api::extensions::cosmetics::complete_snapshot_appearance(db, a, &mut hero).await?;
    Ok(hero)
}
pub(super) async fn opponent(db: &mut DbConn, a: i64, exclude: i64) -> Result<Value> {
    let selected:Option<i64>=crate::db::query_scalar("SELECT account_id FROM heroes WHERE account_id!=$1 AND account_id!=$2 GROUP BY account_id ORDER BY RANDOM() LIMIT 1").bind(a).bind(exclude).fetch_optional(&mut *db).await?;
    let account = selected.unwrap_or(a);
    let ids = crate::api::community::arena::defense_heroes(db, account).await?;
    let mut heroes = serde_json::Map::new();
    for id in ids {
        heroes.insert(id.to_string(), cached_hero(db, account, id as i32).await?);
    }
    let user=crate::db::query("SELECT (CASE WHEN a.nick IS NULL OR a.nick = '' THEN a.nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = a.account_id), '') || a.nick END) AS nick,u.team_level,u.avatar_hero_index FROM accounts a JOIN user_info u ON a.account_id=u.account_id WHERE a.account_id=$1").bind(account).fetch_one(db).await?;
    Ok(
        json!({"UserInfo":{"AccountId":if account == a {-a} else {account},"Nick":user.get::<String,_>("nick"),"TeamLevel":user.get::<i64,_>("team_level"),"AvatarHeroIndex":user.get::<i64,_>("avatar_hero_index"),"MatchScore":0,"SeasonWin":0,"SeasonLose":0},"HeroInfos":heroes,"AiHeroInfos":{},"GroupHeroInfos":{},"DeckInfos":{}}),
    )
}
async fn nodes(db: &mut DbConn, s: &AppState, a: i64) -> Result<Vec<Value>> {
    let mut result = vec![];
    for v in s.tables.battle.rows("OrdealArenaNode") {
        let account = if n(v, "NodeType") == 2 {
            opponent(db, a, 0).await?
        } else {
            Value::Null
        };
        result.push(json!({"Index":n(v,"Index"),"Floor":n(v,"Floor"),"NodeType":(["Start","Event","Battle","End"].get(n(v,"NodeType") as usize).unwrap_or(&"Start")),"EventIndex":if n(v,"NodeType")==1{1}else{0},"Rank":0,"AccountInfo":account,"CountryCode":""}));
    }
    Ok(result)
}
fn buffs(s: &AppState) -> Vec<i64> {
    let mut pool = s
        .tables
        .battle
        .rows("OrdealArenaBuff")
        .iter()
        .map(|v| n(v, "Index"))
        .collect::<Vec<_>>();
    use rand::seq::SliceRandom;
    pool.shuffle(&mut rand::rng());
    pool.truncate(3);
    pool
}
async fn ordeal(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    action: &str,
) -> Result<Value> {
    let mut info = get(db, a, "ordeal", 0).await?;
    // The node map (opponents' whole account snapshots, ~750 KB) lives in its
    // own row, written only when it changes: every ordeal action rewrote it
    // with the progress, and missions re-read the progress row. Older rows
    // hold it inline and move on their next action.
    let mut map = info.as_object_mut().and_then(|o| o.remove("OrdealNodeInfos")).filter(|v| !v.is_null());
    let mut map_changed = map.is_some();
    if map.is_none() {
        map = Some(get(db, a, "ordeal_nodes", 0).await?);
    }
    let mut map = map.unwrap_or(Value::Null);
    let period = seasons::season(s).0;
    if info.is_null() || n(&info, "Period") != period {
        info = json!({"SelectedTier":0,"MatchScore":0,"ClearNodeIndices":[1],"DeadHeroIndices":[],"RemainRefreshCount":s.tables.hero_shop.constant("OrdealArenaChangeOpponent",5),"SelectableBuffIndices":[],"SelectedBuffIndices":[],"Period":period,"Selected":false,"ActiveNode":0});
        map = Value::Array(nodes(db, s, a).await?);
        map_changed = true;
    }
    // The client keys BattlePlayerContainer by account ID; a mirror opponent
    // must not reuse the local player's ID or its creatures never spawn.
    // Repair saved maps too, without resetting their progress or hero snapshots.
    if let Some(nodes) = map.as_array_mut() {
        for node in nodes {
            if n(&node["AccountInfo"]["UserInfo"], "AccountId") == a {
                node["AccountInfo"]["UserInfo"]["AccountId"] = json!(-a);
                map_changed = true;
            }
        }
    }
    let mut out = item::success();
    match action {
        "ordeal_info" => {}
        "select_tier" => {
            let tier = int(r, "Tier")?;
            let row = row(s, "OrdealArenaTier", &[("MatchTierType", tier)])?;
            if info["Selected"] == true {
                return Err(rule("NotAvailableNodeIndex"));
            }
            info["SelectedTier"] = json!(tier);
            info["MatchScore"] = json!(n(row, "StartRating"));
            info["Selected"] = json!(true);
        }
        "select_buff" => {
            let id = int(r, "BuffIndex")?;
            if !info["SelectableBuffIndices"]
                .as_array()
                .is_some_and(|v| v.contains(&json!(id)))
            {
                return Err(rule("NotFoundSelectBuff"));
            }
            info["SelectedBuffIndices"]
                .as_array_mut()
                .unwrap()
                .push(json!(id));
            info["SelectableBuffIndices"] = json!([]);
        }
        "resurrection_hero" => {
            let id = int(r, "HeroIndex")?;
            let dead = info["DeadHeroIndices"].as_array_mut().unwrap();
            if !dead.contains(&json!(id)) {
                return Err(rule("CannotResurrectionHero"));
            }
            let c = hero::currency(
                db,
                a,
                "Gem",
                -s.tables
                    .hero_shop
                    .constant("OrdealArenaRetireCharacterResetGem", 30),
            )
            .await?;
            dead.retain(|v| *v != id);
            out["CurrencyResults"] = json!([c]);
        }
        "refresh_node" => {
            if info["Selected"] != true || n(&info, "ActiveNode") != 0 {
                return Err(rule("NotAvailableNodeIndex"));
            }
            let id = int(r, "NodeIndex")?;
            let node = row(s, "OrdealArenaNode", &[("Index", id)])?;
            if n(node, "NodeType") != 2
                || info["ClearNodeIndices"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(id))
            {
                return Err(rule("NotAvailableNodeIndex"));
            }
            let old = map
                .as_array()
                .and_then(|nodes| nodes.iter().find(|v| n(v, "Index") == id))
                .ok_or_else(|| rule("NotAvailableNodeIndex"))?;
            let replacement =
                opponent(db, a, n(&old["AccountInfo"]["UserInfo"], "AccountId")).await?;
            if replacement == old["AccountInfo"] {
                return Err(rule("NotAvailableNodeIndex"));
            }
            if boolean(r, "UseGem", false)? {
                out["CurrencyResults"] = json!([hero::currency(
                    db,
                    a,
                    "Gem",
                    -s.tables
                        .hero_shop
                        .constant("OrdealArenaChangeOpponentGem", 100)
                )
                .await?]);
            } else {
                if n(&info, "RemainRefreshCount") <= 0 {
                    return Err(rule("NotAvailableNodeIndex"));
                }
                info["RemainRefreshCount"] = json!(n(&info, "RemainRefreshCount") - 1);
            }
            let node = map
                .as_array_mut()
                .and_then(|nodes| nodes.iter_mut().find(|v| n(v, "Index") == id))
                .ok_or_else(|| rule("NotAvailableNodeIndex"))?;
            node["EventIndex"] = json!(0);
            node["AccountInfo"] = replacement;
            out["OrdealNodeInfos"] = node.clone();
            map_changed = true;
        }
        "begin_ordeal_arena" => {
            let id = int(r, "NodeIndex")?;
            let node = row(s, "OrdealArenaNode", &[("Index", id)])?;
            if n(node, "NodeType") != 2 {
                return Err(rule("NotAvailableNodeIndex"));
            }
            if info["Selected"] != true
                || ![0,id].contains(&n(&info, "ActiveNode"))
                || !info["SelectableBuffIndices"].as_array().unwrap().is_empty()
            {
                return Err(rule("NotAvailableNodeIndex"));
            }
            let cleared = info["ClearNodeIndices"].as_array().unwrap();
            let max = s
                .tables
                .battle
                .rows("OrdealArenaNode")
                .iter()
                .filter(|v| cleared.contains(&v["Index"]))
                .map(|v| n(v, "Floor"))
                .max()
                .unwrap_or(0);
            if n(node, "Floor") != max + 1 || cleared.contains(&json!(id)) {
                return Err(rule("NotAvailableNodeIndex"));
            }
            let heroes = ids(r, "HeroIndices", 4)?;
            if heroes.is_empty() {
                return Err(rule("InvalidHero"));
            }
            owned(db, a, &heroes).await?;
            dispatch::ensure_available(db, a, &heroes, None).await?;
            if heroes.iter().any(|id| {
                info["DeadHeroIndices"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(id))
            }) {
                return Err(rule("NotAvailableHero"));
            }
            info["ActiveNode"] = json!(id);
            info["ActiveHeroes"] = json!(heroes);
            info["Started"] = json!(now());
        }
        "end_ordeal_arena" => {
            let id = int(r, "NodeIndex")?;
            let node = row(s, "OrdealArenaNode", &[("Index", id)])?;
            let battle = n(node, "NodeType") == 2;
            if info["Selected"] != true
                || (battle && n(&info, "ActiveNode") != id)
                || int(r, "ChapterIndex")? != n(node, "ChapterIndex")
                || int(r, "DungeonIndex")? != n(node, "DungeonIndex")
            {
                return Err(rule("NotAvailableNodeIndex"));
            }
            if !battle {
                let cleared = info["ClearNodeIndices"].as_array().unwrap();
                let max = s
                    .tables
                    .battle
                    .rows("OrdealArenaNode")
                    .iter()
                    .filter(|v| cleared.contains(&v["Index"]))
                    .map(|v| n(v, "Floor"))
                    .max()
                    .unwrap_or(0);
                if n(&info, "ActiveNode") != 0
                    || n(node, "Floor") != max + 1
                    || !info["SelectableBuffIndices"].as_array().unwrap().is_empty()
                {
                    return Err(rule("NotAvailableNodeIndex"));
                }
            }
            let heroes = ids(r, "HeroIndices", 4)?;
            if battle
                && (info["ActiveHeroes"] != json!(heroes)
                    || now() - n(&info, "Started") > settings(s, "BattleExpirySeconds", 14400))
            {
                return Err(rule("InvalidHero"));
            }
            let won = boolean(r, "Completed", false)?;
            if battle {
                let fallen = if r.text("CreatureInfoString").is_empty() {
                    if won {vec![]} else {heroes.clone()}
                } else {
                    // Unity EscapeURL-encodes this JSON before the form encoder
                    // adds its own layer, as in native raid result requests.
                    let raw=r.text("CreatureInfoString");
                    let creatures:Vec<Value>=serde_json::from_str(raw).or_else(|_| {
                        let decoded=urlencoding::decode(raw)
                            .map_err(<serde_json::Error as serde::de::Error>::custom)?;
                        serde_json::from_str(&decoded)
                    }).map_err(|_|rule("NotAvailableHero"))?;
                    if creatures.len()>512 {return Err(rule("NotAvailableHero"));}
                    let mut seen=BTreeSet::new();let mut fallen=vec![];
                    let number=|v:&Value,key:&str|v[key].as_i64().or_else(||v[key].as_str().and_then(|v|v.parse().ok()));
                    for creature in &creatures {
                        if number(creature,"TeamId")!=Some(0) {continue;}
                        let id=number(creature,"Index").ok_or_else(||rule("NotAvailableHero"))?;
                        let hp=number(creature,"Hp").ok_or_else(||rule("NotAvailableHero"))?;
                        let max=number(creature,"MaxHp").ok_or_else(||rule("NotAvailableHero"))?;
                        if !heroes.contains(&id) || !seen.insert(id) || hp<0 || max<=0 || hp>max {return Err(rule("NotAvailableHero"));}
                        if hp==0 {fallen.push(id);}
                    }
                    if seen.len()!=heroes.len() {return Err(rule("NotAvailableHero"));}
                    fallen
                };
                let dead=info["DeadHeroIndices"].as_array_mut().unwrap();
                for id in fallen {if !dead.contains(&json!(id)) {dead.push(json!(id));}}
            }
            if won {
                if battle {crate::api::progression::record(db,a,"WinOrdealArena",0,0,1).await?;}
                if n(node,"NodeType")==3 {
                    crate::api::progression::record(db,a,"ClearOrdealArenaTier",n(&info,"SelectedTier"),0,1).await?;
                }
                info["ClearNodeIndices"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(id));
                let points = if battle {
                    settings(s, "OrdealArenaWinPoint", 100)
                } else {
                    0
                };
                info["MatchScore"] = json!(n(&info, "MatchScore") + points);
                out["AddMatchScore"] = json!(points);
                out["ResultMatchScore"] = info["MatchScore"].clone();
                out["PointResult"] = json!(points);
                if battle {
                    // Native results apply this currency separately from arena
                    // rating. The base win award uses the existing local rule;
                    // HP/time/survival bonuses still need recovered formulas.
                    out["CurrencyResult"] =
                        hero::currency(db, a, "OrdealArenaPoint", points).await?;
                }
                info["SelectableBuffIndices"] = if n(node, "NodeType") == 3 {
                    json!([])
                } else {
                    json!(buffs(s))
                };
                let area = n(node, "RewardIndex");
                if area > 0 {
                    if let Some(reward) = s.tables.battle.find(
                        "OrdealArenaRewardArea",
                        &[("Index", area), ("TierType", n(&info, "SelectedTier"))],
                    ) {
                        let mut rewards = Rewards::default();
                        reward_index(db, s, a, n(reward, "RewardIndex"), &mut rewards).await?;
                        out["AreaRewardInfo"] = super::rewards(db, s, a, rewards).await?;
                    }
                }
                if n(node, "NodeType") == 3 {
                    if let Some(reward) = s
                        .tables
                        .battle
                        .rows("OrdealArenaRewardRating")
                        .iter()
                        .find(|v| {
                            n(v, "TierType") == n(&info, "SelectedTier")
                                && n(&info, "MatchScore")
                                    >= v["RatingArrange"][0].as_i64().unwrap_or(i64::MAX)
                                && n(&info, "MatchScore")
                                    <= v["RatingArrange"][1].as_i64().unwrap_or(-1)
                        })
                    {
                        let mut earned = Rewards::default();
                        reward_index(db, s, a, n(reward, "RewardIndex"), &mut earned).await?;
                        let result = super::rewards(db, s, a, earned).await?;
                        if out["AreaRewardInfo"].is_null() {
                            out["AreaRewardInfo"] = result;
                        } else {
                            dungeons::append_rewards(&mut out["AreaRewardInfo"], &result);
                        }
                    }
                }
            }
            info["ActiveNode"] = json!(0);
        }
        _ => return Err(rule("ContentsDisabled")),
    }
    put(db, a, "ordeal", 0, &info).await?;
    if map_changed {
        put(db, a, "ordeal_nodes", 0, &map).await?;
    }
    for key in [
        "SelectedTier",
        "MatchScore",
        "ClearNodeIndices",
        "DeadHeroIndices",
        "RemainRefreshCount",
        "SelectableBuffIndices",
        "SelectedBuffIndices",
    ] {
        out[key] = info[key].clone();
    }
    // Native enum marshalers consume names; numeric JSON silently becomes Bronze.
    out["SelectedTier"] = json!(["Bronze","Silver","Gold","Platinum","Diamond","Master","RoyalMaster","Challenger"]
        .get(n(&info,"SelectedTier") as usize).copied().unwrap_or("Bronze"));
    if action != "refresh_node" {
        // The native client treats a nonempty node list as a selected tier.
        // Publishing the generated map early skips select_tier entirely.
        out["OrdealNodeInfos"] = if info["Selected"] == true {
            map
        } else {
            json!([])
        };
    }
    Ok(out)
}
