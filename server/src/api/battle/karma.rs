use super::*;
use crate::models::item::ItemGrant;
use std::collections::BTreeMap;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RewardPolicy {
    version: i64,
    fragments_per_sqrt_wave: i64,
    // Runs already in progress retain their original payout when their saved
    // policy predates the material boost.
    #[serde(default = "default_fragment_multiplier")]
    fragment_reward_multiplier: i64,
    max_fragments_per_run: i64,
    bonus_every_cleared_waves: i64,
    max_bonus_bundles_per_run: i64,
}

fn default_fragment_multiplier() -> i64 {
    1
}

impl RewardPolicy {
    fn parse(value: &Value) -> Result<Self> {
        let policy: Self =
            serde_json::from_value(value.clone()).map_err(|_| rule("InvalidValue"))?;
        if policy.version != 1
            || !(1..=1000).contains(&policy.fragments_per_sqrt_wave)
            || !(1..=100).contains(&policy.fragment_reward_multiplier)
            || !(1..=1000).contains(&policy.max_fragments_per_run)
            || !(1..=1000).contains(&policy.bonus_every_cleared_waves)
            || !(0..=100).contains(&policy.max_bonus_bundles_per_run)
        {
            return Err(rule("InvalidValue"));
        }
        Ok(policy)
    }

    fn amounts(&self, cleared: i64) -> Result<(i64, i64)> {
        if cleared < 0 {
            return Err(rule("InvalidValue"));
        }
        // Integer square root avoids rounding at the perfect-square milestones.
        let scaled = (cleared as u64)
            .checked_mul(self.fragments_per_sqrt_wave as u64)
            .and_then(|v| v.checked_mul(self.fragments_per_sqrt_wave as u64))
            .ok_or_else(|| rule("InvalidValue"))?;
        Ok((
            (scaled.isqrt() as i64).min(self.max_fragments_per_run)
                * self.fragment_reward_multiplier,
            (cleared / self.bonus_every_cleared_waves).min(self.max_bonus_bundles_per_run),
        ))
    }
}

async fn grant_scaled_bundle(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    index: i64,
    copies: i64,
    grant: &mut Rewards,
) -> Result<()> {
    if copies == 0 {
        return Ok(());
    }
    let data = s
        .tables
        .get_reward(i32::try_from(index).map_err(|_| rule("RewardDataNotFound"))?)
        .ok_or_else(|| rule("RewardDataNotFound"))?;
    let mut items = BTreeMap::<(i32, i32, i32), i32>::new();
    // Keep individual source rolls independent, but return one inventory update
    // per stack instead of dozens of duplicate reward icons.
    for _ in 0..copies {
        for drop in data.roll_items(&s.tables.reward_string_pool) {
            let id = s
                .tables
                .get_item_index(&drop.item_code)
                .ok_or_else(|| rule("ItemDataNotFound"))?;
            if !s
                .tables
                .items
                .reward_item(id)
                .is_some_and(|r| r.kind == "Item")
            {
                return Err(rule("InvalidItemType"));
            }
            use rand::RngExt;
            let star =
                rand::rng().random_range(drop.star_min..=drop.star_max.max(drop.star_min));
            let count = items
                .entry((id, star, drop.custom_option_index))
                .or_default();
            *count = count
                .checked_add(drop.count)
                .ok_or_else(|| rule("InvalidItemCount"))?;
        }
    }
    for ((index, star, custom), count) in items {
        item::give(
            db,
            s,
            a,
            ItemGrant {
                index,
                count,
                star,
                custom,
            },
            grant,
        )
        .await?;
    }
    Ok(())
}

fn state_key(group: i64) -> i64 {
    group * 10 + 1
}
// Karma is a score mode and intentionally has no victory-cost receipt. Its
// local battle still needs to release the party after withdrawal/relogin.
pub(super) fn is_entry(s: &AppState, entry: &Value) -> bool {
    s.tables
        .battle
        .find(
            "CampaignDungeon",
            &[
                ("ChapterIndex", n(entry, "ChapterIndex")),
                ("DungeonIndex", n(entry, "DungeonIndex")),
            ],
        )
        .is_some_and(|dungeon| n(dungeon, "BattleType") == 48)
}
fn group_data<'a>(s: &'a AppState, r: &Request) -> Result<&'a Value> {
    row(
        s,
        "PunishmentGroup",
        &[
            ("GroupIndex", int(r, "GroupIndex")?),
            ("PunishmentDungeonType", 1),
        ],
    )
}
pub(super) async fn opening(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    action: &str,
) -> Result<Value> {
    let group = group_data(s, r)?;
    let key = state_key(n(group, "GroupIndex"));
    let mut p = get(db, a, "punishment_open", key).await?;
    let mut out = item::success();
    if action != "get_punishment_raid_info" {
        let active:bool=crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM battle_runs WHERE account=$1 AND completed=0 AND started>=$2)")
            .bind(a).bind(now()-settings(s,"BattleExpirySeconds",14400)).fetch_one(&mut *db).await?;
        if active {
            return Err(rule("AlreadyOnBattleHero"));
        }
    }
    if action == "open_punishment_raid" {
        let raid = row(
            s,
            "Raid",
            &[("Index", n(group, "KarmaRaidIndex")), ("Level", 1)],
        )?;
        if raid["IsOpen"] != true || n(raid, "ChapterIndex") != n(group, "ChapterIndex") {
            return Err(rule("ContentsDisabled"));
        }
        if p["Day"] == day() && n(&p, "IsOpen") == 1 {
            return Err(rule("AlreadyOpened"));
        }
        out["StaminaResult"] = dungeons::charge_reserved(db, s, a, 1, n(group, "OpenStaminaCount")).await?;
        p = json!({"GroupIndex":n(group,"GroupIndex"),"DungeonType":1,"IsOpen":1,"OpenedTime":time(now()),"ExpireTime":time((now()/86400+1)*86400),"OpenLevel":1,"ClearLevel":0,"ClearCount":0,"Day":day()});
        p["PendingClearTeamExp"] = json!(punishment::opening_team_exp(s, n(group,"OpenStaminaCount"))?);
        p["PendingClearStamina"] = json!(n(group,"OpenStaminaCount"));
        put(db, a, "punishment_open", key, &p).await?;
    } else if action == "reset_punishment_raid" {
        if p.is_null() {
            return Err(rule("DungeonNotFound"));
        }
        p["IsOpen"] = json!(0);
        put(db, a, "punishment_open", key, &p).await?;
    }
    if out["StaminaResult"].is_null() {
        out["StaminaResult"] = dungeons::charge(db, s, a, 1, 0).await?;
    }
    out["OpenPunishmentRaidInfo"] = p;
    out["PunishmentRaidInfos"] = json!(list(db, a, "punishment_raid").await?);
    Ok(out)
}

#[cfg(test)]
mod reward_tests {
    use super::*;
    use crate::api::battle::tests::{account, call, setup};
    use std::sync::Arc;

    #[test]
    fn karma_policy_milestones_and_validation() {
        let value = json!({"Version":1,"FragmentsPerSqrtWave":10,"MaxFragmentsPerRun":100,
            "BonusEveryClearedWaves":10,"MaxBonusBundlesPerRun":5});
        let policy = RewardPolicy::parse(&value).unwrap();
        for (wave, fragments, bundles) in [
            (0, 0, 0),
            (1, 10, 0),
            (5, 22, 0),
            (10, 31, 1),
            (25, 50, 2),
            (50, 70, 5),
            (100, 100, 5),
            (1000, 100, 5),
        ] {
            assert_eq!(policy.amounts(wave).unwrap(), (fragments, bundles));
        }
        let mut boosted = value.clone();
        boosted["FragmentRewardMultiplier"] = json!(4);
        let boosted = RewardPolicy::parse(&boosted).unwrap();
        for wave in 0..=1000 {
            let (fragments, bundles) = policy.amounts(wave).unwrap();
            assert_eq!(boosted.amounts(wave).unwrap(), (fragments * 4, bundles));
        }
        assert!(policy.amounts(-1).is_err());
        for (field, invalid) in [
            ("Version", 2),
            ("BonusEveryClearedWaves", 0),
            ("FragmentsPerSqrtWave", -1),
            ("FragmentRewardMultiplier", 0),
            ("FragmentRewardMultiplier", 101),
        ] {
            let mut bad = value.clone();
            bad[field] = json!(invalid);
            assert!(RewardPolicy::parse(&bad).is_err());
        }
    }

    async fn begin(s: &AppState, u: &Value, group: i64, chapter: i64, flask: i64) {
        crate::db::query("UPDATE heroes SET level=100")
            .execute(&s.db)
            .await
            .unwrap();
        crate::db::query("UPDATE user_info SET stamina=500000")
            .execute(&s.db)
            .await
            .unwrap();
        let opened = call(
            s,
            u,
            "punishment_raid/open_punishment_raid",
            &format!("GroupIndex={group}&DungeonType=1"),
        )
        .await;
        assert!(matches!(opened["Result"].as_str(), Some("Success" | "AlreadyOpened")), "{opened}");
        let begun = call(s,u,"contents/begin_content",&format!("GroupIndex={group}&DungeonType=Karma&ChapterIndex={chapter}&DungeonIndex=1&DungeonDifficulty=0&HeroIndices=1&FlaskItemIndex={flask}")).await;
        assert_eq!(begun["Result"], "Success", "{begun}");
        crate::db::query("UPDATE battle_runs SET started=started-200")
            .execute(&s.db)
            .await
            .unwrap();
    }

    fn ending(s: &AppState, group: i64, chapter: i64, waves: i64) -> String {
        let (_, kills) = gauge(s, group, waves, 0).unwrap();
        format!("GroupIndex={group}&DungeonType=Karma&ChapterIndex={chapter}&DungeonIndex=1&DungeonDifficulty=0&Completed=false&ClearWave={waves}&EndWave={}&EndKillCount=0&TotalKillCount={kills}", waves+1)
    }

    fn added(out: &Value, id: i64) -> i64 {
        out["ItemResults"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| n(v, "ItemIndex") == id)
            .map(|v| n(v, "AddCount"))
            .sum()
    }

    #[tokio::test]
    async fn karma_progress_rewards_both_groups_and_no_repeat() {
        let (s, u) = setup().await;
        for (group, chapter, flask, fragment) in
            [(101001, 70101, 40236, 45121), (101002, 70201, 40246, 45130)]
        {
            for (waves, fragments, bundles) in [
                (0, 0, 0),
                (5, 88, 0),
                (10, 124, 1),
                (25, 200, 2),
                (50, 280, 5),
                (100, 400, 5),
            ] {
                begin(&s, &u, group, chapter, flask).await;
                let args = ending(&s, group, chapter, waves);
                let out = call(&s, &u, "contents/end_content", &args).await;
                assert_eq!(out["Result"], "Success", "{out}");
                assert_eq!(added(&out, fragment), fragments, "{out}");
                for (offset, count) in [(1, 10), (2, 4), (3, 2), (4, 1)] {
                    assert_eq!(added(&out, flask + offset), bundles * count, "{out}");
                }
                let inventory: Vec<(i64, i64)> = crate::db::query_as(
                    "SELECT item_index,count FROM items WHERE account_id=$1 ORDER BY item_index",
                )
                .bind(account(&u))
                .fetch_all(&s.db)
                .await
                .unwrap();
                assert_ne!(
                    call(&s, &u, "contents/end_content", &args).await["Result"],
                    "Success"
                );
                assert_eq!(
                    crate::db::query_as::<(i64, i64)>(
                        "SELECT item_index,count FROM items WHERE account_id=$1 ORDER BY item_index"
                    )
                    .bind(account(&u))
                    .fetch_all(&s.db)
                    .await
                    .unwrap(),
                    inventory
                );
            }
        }
    }

    #[tokio::test]
    async fn karma_team_exp_requires_completed_clear_and_is_awarded_once() {
        let (s,u)=setup().await;let a=account(&u);
        let team=||async {crate::db::query_as::<(i64,i64)>("SELECT team_level,team_exp FROM user_info WHERE account_id=$1")
            .bind(a).fetch_one(&s.db).await.unwrap()};
        for (group,chapter,flask) in [(101001,70101,40236),(101002,70201,40246)] {
            let before=team().await;
            begin(&s,&u,group,chapter,flask).await;
            assert_eq!(team().await,before);
            let args=ending(&s,group,chapter,5);
            let partial=ending(&s,group,chapter,0).replace("Completed=false","Completed=true");
            assert_ne!(call(&s,&u,"contents/end_content",&partial).await["Result"],"Success");
            assert_eq!(team().await,before);
            let loss=call(&s,&u,"contents/end_content",&args).await;
            assert_eq!(loss["Result"],"Success","{loss}");
            assert_eq!(team().await,before);
            begin(&s,&u,group,chapter,flask).await;
            let args=args.replace("Completed=false","Completed=true");
            let won=call(&s,&u,"contents/end_content",&args).await;
            assert_eq!(won["Result"],"Success","{won}");
            assert_eq!(won["ExpResultsByGetHero"][0]["AddValue"],3000*settings(&s,"RaiderExpPerStamina",100),"{won}");
            let after=team().await;assert_ne!(after,before);
            let _=call(&s,&u,"contents/end_content",&args).await;
            assert_eq!(team().await,after);
        }
    }

    #[tokio::test]
    async fn karma_policy_snapshot_and_atomic_retry() {
        let (mut s, u) = setup().await;
        begin(&s, &u, 101001, 70101, 40236).await;
        let args = ending(&s, 101001, 70101, 10);
        let rules = &mut Arc::make_mut(&mut Arc::make_mut(&mut s.tables).battle).rules;
        rules["KarmaRewardPolicy"]["FragmentsPerSqrtWave"] = json!(1);
        rules["KarmaRewardPolicy"]["FragmentRewardMultiplier"] = json!(1);
        rules["KarmaRewardPolicy"]["MaxFragmentsPerRun"] = json!(1);
        rules["KarmaRewardPolicy"]["MaxBonusBundlesPerRun"] = json!(0);
        Arc::make_mut(&mut Arc::make_mut(&mut s.tables).inventory)
            .items
            .get_mut(&45121)
            .unwrap()["ItemMaxCap"] = json!(1);
        assert_ne!(
            call(&s, &u, "contents/end_content", &args).await["Result"],
            "Success"
        );
        assert_eq!(
            crate::db::query_scalar::<i64>("SELECT completed FROM battle_runs WHERE account=$1")
                .bind(account(&u))
                .fetch_one(&s.db)
                .await
                .unwrap(),
            0
        );
        assert_eq!(crate::db::query_scalar::<i64>("SELECT COUNT(*) FROM items WHERE account_id=$1 AND item_index IN (40241,45121,40237)").bind(account(&u)).fetch_one(&s.db).await.unwrap(),0);
        Arc::make_mut(&mut Arc::make_mut(&mut s.tables).inventory)
            .items
            .get_mut(&45121)
            .unwrap()["ItemMaxCap"] = json!(0);
        let out = call(&s, &u, "contents/end_content", &args).await;
        assert_eq!(out["Result"], "Success", "{out}");
        assert_eq!(added(&out, 45121), 124);
        assert_eq!(added(&out, 40237), 10);
        begin(&s, &u, 101001, 70101, 40236).await;
        let out = call(&s, &u, "contents/end_content", &args).await;
        assert_eq!(out["Result"], "Success", "{out}");
        assert_eq!(added(&out, 45121), 1);
        assert_eq!(added(&out, 40237), 0);
    }

    #[tokio::test]
    async fn karma_dispatch_charges_extra_openings_and_returns_unfilled_ones() {
        let (s, u) = setup().await;
        let a = account(&u);
        crate::db::query("UPDATE heroes SET level=100").execute(&s.db).await.unwrap();
        crate::db::query("UPDATE user_info SET stamina=500000").execute(&s.db).await.unwrap();
        let stamina = || async {
            crate::db::query_scalar::<i64>("SELECT stamina FROM user_info WHERE account_id=$1")
                .bind(a).fetch_one(&s.db).await.unwrap()
        };
        let opened = || async {
            n(&get(&mut s.db.acquire().await.unwrap(), a, "punishment_open", state_key(101001)).await.unwrap(), "IsOpen")
        };
        let start = "ChapterIndex=70101&DungeonIndex=1&Difficulty=0&DeckIndex=1&HeroIndices=[1]&FlaskItemIndex=0";
        // (open the raid first, runs, cleared waves per run, refunded stamina, open afterwards)
        for (open_first, runs, waves, refund, open) in [
            // Without an opening every run pays; unfilled runs are refunded in stamina.
            (false, 2, vec![100, 0], 3000, 0),
            (false, 1, vec![0], 3000, 0),
            // Today's opening covers the first run and is the first one given back.
            (true, 3, vec![100, 0, 100], 0, 1),
            (true, 2, vec![0, 0], 3000, 1),
            (true, 2, vec![100, 100], 0, 0),
        ] {
            if open_first && opened().await == 0 {
                let out = call(&s, &u, "punishment_raid/open_punishment_raid", "GroupIndex=101001&DungeonType=1").await;
                assert_eq!(out["Result"], "Success", "{out}");
            }
            let before = stamina().await;
            assert_ne!(call(&s, &u, "dispatch/start_dispatch", &format!("{start}&RepeatCount=11")).await["Result"], "Success");
            let out = call(&s, &u, "dispatch/start_dispatch", &format!("{start}&RepeatCount={runs}")).await;
            assert_eq!(out["Result"], "Success", "{out}");
            let paid = if open_first { runs - 1 } else { runs };
            assert_eq!(before - stamina().await, 3000 * paid, "paid runs");
            assert_eq!(opened().await, 0, "a used opening is held by the dispatch");
            let slot = n(&out["DispatchBattleInfo"], "SlotIndex");
            let mut db = s.db.acquire().await.unwrap();
            let mut job = get(&mut db, a, "dispatch", slot).await.unwrap();
            let results: Vec<Value> = waves.iter().map(|w| {
                dispatch_result(&s, &job, &json!({"ClearWave":w,"EndKillCount":0,"TimeMs":5000})).unwrap()
            }).collect();
            assert_eq!(results.iter().map(|v| n(v, "Outcome")).collect::<Vec<_>>(),
                waves.iter().map(|w| if *w > 0 { 1 } else { 0 }).collect::<Vec<_>>());
            job["SimulationResults"] = json!(results);
            job["State"] = json!("Battle");
            job["StartTimestamp"] = json!(now() - 1000);
            job["FinishTimestamp"] = json!(now() - 1);
            put(&mut db, a, "dispatch", slot, &job).await.unwrap();
            drop(db);
            let before = stamina().await;
            let done = call(&s, &u, "dispatch/request_complete_dispatch", &format!("SlotIndex={slot}")).await;
            assert_eq!(done["Result"], "Success", "{done}");
            let filled = waves.iter().filter(|w| **w > 0).count() as i64;
            assert_eq!(done["DispatchBattleInfo"]["WinCount"], filled);
            assert_eq!(stamina().await - before, refund);
            assert_eq!(opened().await, open);
            assert_eq!(added(&done, 45121), waves.iter().map(|w| if *w > 0 { 400 } else { 0 }).sum::<i64>(), "{done}");
            assert_ne!(call(&s, &u, "dispatch/request_complete_dispatch", &format!("SlotIndex={slot}")).await["Result"], "Success");
        }
    }

    #[tokio::test]
    async fn karma_fills_every_selected_flask_and_retains_rewards() {
        let (s,u)=setup().await;let a=account(&u);
        for (group,chapter) in [(101001,70101),(101002,70201)] {
            let flasks:Vec<_>=s.tables.battle.rows("ShardFlaskItem").iter().filter(|v|n(v,"GroupIndex")==group).cloned().collect();
            for flask in flasks {
                let id=n(&flask,"Index");
                crate::db::query("INSERT INTO items(account_id,item_index,count) VALUES($1,$2,3) ON CONFLICT(account_id,item_index) DO UPDATE SET count=3").bind(a).bind(id).execute(&s.db).await.unwrap();
                begin(&s,&u,group,chapter,id).await;
                let out=call(&s,&u,"contents/end_content",&ending(&s,group,chapter,100)).await;
                assert_eq!(out["Result"],"Success","flask {id}: {out}");
                assert!(added(&out,n(&flask,"ShardItemIndex"))>0,"flask {id} failed to fill: {out}");
            }
        }
    }
}
pub(super) async fn validate(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    dispatch: bool,
) -> Result<()> {
    let group = group_data(s, r)?;
    let p = get(db, a, "punishment_open", state_key(n(group, "GroupIndex"))).await?;
    // Dispatch pays its own openings (karma::start_dispatch); play needs today's.
    if int(r, "DungeonType")? != 1 || (!dispatch && (n(&p, "IsOpen") != 1 || p["Day"] != day())) {
        return Err(rule("RaidNotStarted"));
    }
    if int(r, "ChapterIndex")? != n(group, "ChapterIndex")
        || int(r, "DungeonIndex")? != 1
        || campaign::difficulty(r)? != 0
        || int(r, "RaidIndex")? != n(group, "KarmaRaidIndex")
        || int(r, "RaidLevel")? != 1
        || !ids(r, "AffixIndices", 32)?.is_empty()
        || !ids(r, "AiHeroIndices", 32)?.is_empty()
        || !ids(r, "GroupHeroIndices", 32)?.is_empty()
    {
        return Err(rule("DungeonNotFound"));
    }
    let flask = row(s, "ShardFlaskItem", &[("Index", int(r, "FlaskItemIndex")?)])?;
    if n(flask, "GroupIndex") != n(group, "GroupIndex") || n(flask, "FlaskGauge") <= 0 {
        return Err(rule("InvalidItem"));
    }
    if flask["IsDefault"] != true {
        let count:i64=crate::db::query_scalar("SELECT COALESCE((SELECT count FROM items WHERE account_id=$1 AND item_index=$2 AND locked=0),0)")
            .bind(a).bind(n(flask,"Index")).fetch_one(&mut *db).await?;
        if count <= 0 {
            return Err(rule("ItemNotOwned"));
        }
    }
    Ok(())
}
pub(super) async fn execute(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    action: &str,
) -> Result<Value> {
    if action == "end_content" {
        return end(db, s, a, r).await;
    }
    if action != "begin_content" {
        return Err(rule("ContentsDisabled"));
    }
    let group = group_data(s, r)?;
    let mut request = Request(r.0.clone());
    request
        .0
        .insert("RaidIndex".into(), n(group, "KarmaRaidIndex").to_string());
    request.0.insert("RaidLevel".into(), "1".into());
    if int(r, "FlaskItemIndex")? == 0 {
        let default = s
            .tables
            .battle
            .rows("ShardFlaskItem")
            .iter()
            .find(|v| n(v, "GroupIndex") == n(group, "GroupIndex") && v["IsDefault"] == true)
            .ok_or_else(|| rule("ContentsDisabled"))?;
        // The native selector normally sends this index; retain zero-input compatibility.
        request
            .0
            .insert("FlaskItemIndex".into(), n(default, "Index").to_string());
    }
    validate(db, s, a, &request, false).await?;
    // Retries cannot swap the selected flask while retaining the old entry snapshot.
    if let Some((entry,)) = crate::db::query_as::<(String,)>(
        "SELECT entry FROM battle_runs WHERE account=$1 AND completed=0 AND started>=$2",
    )
    .bind(a)
    .bind(now() - settings(s, "BattleExpirySeconds", 14400))
    .fetch_optional(&mut *db)
    .await?
    {
        let saved: Value = read_json(&entry)?;
        if saved["Request"]["FlaskItemIndex"] != json!(request.text("FlaskItemIndex")) {
            return Err(rule("AlreadyOnBattleHero"));
        }
    }
    let out = campaign::begin(db, s, a, &request).await?;
    let raw: String = crate::db::query_scalar("SELECT entry FROM battle_runs WHERE account=$1")
        .bind(a)
        .fetch_one(&mut *db)
        .await?;
    let mut entry: Value = read_json(&raw)?;
    if entry["KarmaFlaskCount"].is_null() {
        let count:i64=crate::db::query_scalar("SELECT COALESCE((SELECT count FROM items WHERE account_id=$1 AND item_index=$2 AND locked=0),0)")
            .bind(a).bind(int(&request,"FlaskItemIndex")?).fetch_one(&mut *db).await?;
        entry["KarmaFlaskCount"] = json!(count);
        entry["KarmaRewardPolicy"] = json!(RewardPolicy::parse(
            &s.tables.battle.rules["KarmaRewardPolicy"]
        )?);
        crate::db::query("UPDATE battle_runs SET entry=$1 WHERE account=$2")
            .bind(entry.to_string())
            .bind(a)
            .execute(&mut *db)
            .await?;
    }
    Ok(out)
}

// Mirror PunishmentShardGaugeWindow.ExpCalculator: loop the extracted stages,
// multiply each next wave's gauge, then credit its fractional final kill count.
fn gauge(s: &AppState, group: i64, clear: i64, end_kills: i64) -> Result<(f32, i64)> {
    let def = row(
        s,
        "PunishmentGroup",
        &[("GroupIndex", group), ("PunishmentDungeonType", 1)],
    )?;
    let mut points = n(def, "InitialShardPoint").max(1) as f32;
    let mut total = 0f32;
    let mut kills = 0;
    let mut level = 1;
    let mut wave = 1;
    for index in 0..=clear {
        let stage = row(
            s,
            "KarmaDungeon",
            &[("PunishmentGroupIndex", group), ("StageLevel", level)],
        )?;
        let meta = row(
            s,
            "KarmaWave",
            &[
                ("ChapterIndex", n(stage, "ChapterIndex")),
                ("DungeonIndex", n(stage, "DungeonIndex")),
                ("Difficulty", 0),
                ("WaveIndex", wave),
            ],
        )?;
        let monsters = n(meta, "MonsterCount");
        if monsters <= 0 {
            return Err(rule("ContentsDisabled"));
        }
        if index == clear {
            if end_kills < 0 || end_kills > monsters {
                return Err(rule("ModulatedData"));
            }
            total += end_kills as f32 / monsters as f32 * points;
            kills += end_kills;
            break;
        }
        total += points;
        kills += monsters;
        let multiplier = s
            .tables
            .battle
            .rows("KarmaGaugeExponential")
            .iter()
            .filter(|v| n(v, "PunishmentGroupIndex") == group && n(v, "Wave") <= index + 2)
            .max_by_key(|v| n(v, "Wave"))
            .and_then(|v| v["ExponentialValue"].as_f64())
            .unwrap_or(0.) as f32;
        points *= multiplier;
        wave += 1;
        if s.tables
            .battle
            .find(
                "KarmaWave",
                &[
                    ("ChapterIndex", n(stage, "ChapterIndex")),
                    ("DungeonIndex", n(stage, "DungeonIndex")),
                    ("Difficulty", 0),
                    ("WaveIndex", wave),
                ],
            )
            .is_none()
        {
            level = n(stage, "NextLevel");
            wave = 1;
        }
    }
    if !total.is_finite() || total < 0. {
        return Err(rule("ModulatedData"));
    }
    Ok((total, kills))
}
fn default_flask<'a>(s: &'a AppState, group: &Value) -> Result<&'a Value> {
    s.tables
        .battle
        .rows("ShardFlaskItem")
        .iter()
        .find(|v| n(v, "GroupIndex") == n(group, "GroupIndex") && v["IsDefault"] == true)
        .ok_or_else(|| rule("ContentsDisabled"))
}

struct Settled {
    filled: bool,
    kills: i64,
}

/// Grants one finished run: the selected flasks it fills (up to `stock`), the
/// default shards from the remaining gauge, and the wave-scaled bundles.
#[allow(clippy::too_many_arguments)]
async fn settle_run(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    group: &Value,
    flask: &Value,
    stock: &mut i64,
    clear: i64,
    end_kills: i64,
    policy: &RewardPolicy,
    grant: &mut Rewards,
) -> Result<Settled> {
    let (mut points, kills) = gauge(s, n(group, "GroupIndex"), clear, end_kills)?;
    let mut filled = false;
    if flask["IsDefault"] != true {
        let count = ((points / n(flask, "FlaskGauge") as f32).floor() as i64).min(*stock);
        if count > 0 {
            filled = true;
            *stock -= count;
            grant
                .items
                .push(item::consume(db, a, n(flask, "Index") as i32, count as i32).await?);
            tutorial::grant_item(
                db,
                s,
                a,
                ItemGrant {
                    index: n(flask, "ShardItemIndex") as i32,
                    count: count as i32,
                    star: 0,
                    custom: 0,
                },
                grant,
            )
            .await?;
            points -= count as f32 * n(flask, "FlaskGauge") as f32;
        }
    }
    let default = default_flask(s, group)?;
    let count = (points / n(default, "FlaskGauge") as f32).floor() as i64;
    if count > settings(s, "KarmaMaxShardsPerRun", 100000) {
        return Err(rule("ModulatedData"));
    }
    if count > 0 {
        filled = true;
        tutorial::grant_item(
            db,
            s,
            a,
            ItemGrant {
                index: n(default, "ShardItemIndex") as i32,
                count: count as i32,
                star: 0,
                custom: 0,
            },
            grant,
        )
        .await?;
    }
    let (fragments, bonus_bundles) = policy.amounts(clear)?;
    grant_scaled_bundle(db, s, a, n(group, "KarmaFixRewardIndex"), fragments, grant).await?;
    grant_scaled_bundle(db, s, a, n(group, "KarmaBonusRewardIndex"), bonus_bundles, grant).await?;
    Ok(Settled { filled, kills })
}

/// The karma group a dispatch request targets, when the dungeon is a karma raid.
pub(super) fn dispatch_group<'a>(s: &'a AppState, d: &Value) -> Option<&'a Value> {
    if n(d, "BattleType") != 48 || n(d, "DungeonIndex") != 1 {
        return None;
    }
    s.tables.battle.rows("PunishmentGroup").iter().find(|g| {
        n(g, "PunishmentDungeonType") == 1 && n(g, "ChapterIndex") == n(d, "ChapterIndex")
    })
}

pub(super) fn is_dispatch(info: &Value) -> bool {
    info["Karma"].is_object()
}

/// Normalizes a native worker answer for a karma run into a stored result.
/// The outcome predicts whether the run fills a shard; settlement recomputes
/// it against the flasks actually owned at collection.
pub(super) fn dispatch_result(s: &AppState, job: &Value, answer: &Value) -> Result<Value> {
    let k = &job["Karma"];
    let group = n(k, "GroupIndex");
    let mut clear = n(answer, "ClearWave").clamp(0, n(k, "MaxClearWaves").max(0));
    let mut end_kills = n(answer, "EndKillCount").max(0);
    if clear < n(answer, "ClearWave") || gauge(s, group, clear, end_kills).is_err() {
        end_kills = 0;
    }
    let (points, _) = gauge(s, group, clear, end_kills).or_else(|_| {
        clear = 0;
        end_kills = 0;
        gauge(s, group, 0, 0)
    })?;
    let def = row(s, "PunishmentGroup", &[("GroupIndex", group), ("PunishmentDungeonType", 1)])?;
    let mut need = n(default_flask(s, def)?, "FlaskGauge");
    let flask = row(s, "ShardFlaskItem", &[("Index", n(k, "FlaskItemIndex"))])?;
    if flask["IsDefault"] != true {
        need = need.min(n(flask, "FlaskGauge"));
    }
    let filled = need > 0 && points >= need as f32;
    Ok(json!({"Outcome":if filled {1} else {0},"TimeMs":n(answer,"TimeMs").clamp(1000,3600000),
        "ClearWave":clear,"EndKillCount":end_kills}))
}

/// Starts a karma dispatch, which needs no opening of its own: every run pays the
/// opening cost up front, except that today's paid, unused opening covers the
/// first run. Runs that fill no shard return their opening at collection.
pub(super) async fn start_dispatch(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
    group: &Value,
) -> Result<Value> {
    let index = n(group, "GroupIndex");
    let party = ids(r, "HeroIndices", 32)?;
    let count = int(r, "RepeatCount")?;
    if count < 1 || count > settings(s, "KarmaDispatchMaxRepeat", 10) {
        return Err(rule("InvalidCount"));
    }
    let raid = row(s, "Raid", &[("Index", n(group, "KarmaRaidIndex")), ("Level", 1)])?;
    if raid["IsOpen"] != true || n(raid, "ChapterIndex") != n(group, "ChapterIndex") {
        return Err(rule("ContentsDisabled"));
    }
    let mut unique = party.clone();
    unique.sort_unstable();
    unique.dedup();
    if party.is_empty()
        || unique.len() != party.len()
        || party.len() as i64 > n(raid, "MainPartyCount").max(1)
    {
        return Err(rule("NotMatchHeroIndices"));
    }
    let active: bool = crate::db::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM battle_runs WHERE account=$1 AND completed=0 AND started>=$2)",
    )
    .bind(a)
    .bind(now() - settings(s, "BattleExpirySeconds", 14400))
    .fetch_one(&mut *db)
    .await?;
    if active {
        return Err(rule("AlreadyOnBattleHero"));
    }
    let flask_index = match r.number("FlaskItemIndex", 0)? {
        0 => n(default_flask(s, group)?, "Index"),
        v => v,
    };
    let mut request = Request(r.0.clone());
    for (key, value) in [
        ("GroupIndex", index.to_string()),
        ("DungeonType", "1".into()),
        ("ChapterIndex", n(group, "ChapterIndex").to_string()),
        ("DungeonIndex", "1".into()),
        ("DungeonDifficulty", "0".into()),
        ("RaidIndex", n(group, "KarmaRaidIndex").to_string()),
        ("RaidLevel", "1".into()),
        ("FlaskItemIndex", flask_index.to_string()),
        ("AffixIndices", String::new()),
        ("AiHeroIndices", String::new()),
        ("GroupHeroIndices", String::new()),
    ] {
        request.0.insert(key.into(), value);
    }
    request.0.remove("SessionKey");
    // Ownership, hero availability, the open state and the flask choice.
    campaign::validate_dispatch(db, s, a, &request, &party).await?;
    let key = state_key(index);
    let mut p = get(db, a, "punishment_open", key).await?;
    let cost = n(group, "OpenStaminaCount");
    let used_opening = n(&p, "IsOpen") == 1 && p["Day"] == day();
    let paid = count - if used_opening { 1 } else { 0 };
    let stamina = if paid > 0 {
        dungeons::charge_reserved(db, s, a, 1, cost * paid).await?
    } else {
        dungeons::charge(db, s, a, 1, 0).await?
    };
    let opening = if used_opening { p.clone() } else { Value::Null };
    if used_opening {
        p["IsOpen"] = json!(0);
        put(db, a, "punishment_open", key, &p).await?;
    }
    let slot = super::dispatch::free_slot(db, s, a).await?;
    let policy = RewardPolicy::parse(&s.tables.battle.rules["KarmaRewardPolicy"])?;
    let finish = now() + settings(s, "DispatchSecondsPerBattle", 60).max(1) * count;
    let mut info = json!({"SlotIndex":slot,"ChapterIndex":n(group,"ChapterIndex"),"DungeonIndex":1,"Difficulty":0,
        "DeckIndex":r.number("DeckIndex",1)?,"RepeatCount":count,"HeroIndices":json!(party).to_string(),
        "BeginTime":time(now()),"CompleteTime":time(finish),"ClientResult":null,"ClientResultTimeMs":0,
        "ServerResult":null,"State":"Simulation","WinCount":0,"LoseCount":0,"StaminaDiscountRate":0,
        "FinishTimestamp":finish,"StartTimestamp":now(),"Cost":cost*paid,"CostType":1,"Request":request.0,
        "Karma":{"GroupIndex":index,"FlaskItemIndex":flask_index,"OpenCost":cost,"Opening":opening,
            "RewardPolicy":policy,"MaxClearWaves":settings(s,"KarmaMaxClearWaves",100)}});
    info["SimulationVersion"] = json!(2);
    let skill_rules = super::dispatch::skill_rules(r.text("SkillRules"), &party);
    if !skill_rules.is_empty() {
        info["SkillRules"] = Value::Object(skill_rules);
    }
    info["SimulationJobId"] = json!(uuid::Uuid::new_v4().to_string());
    let snapshot = super::dispatch::simulation_snapshot(db, s, a, &info).await?;
    super::dispatch::save_snapshot(db, a, slot, &info, &snapshot).await?;
    put(db, a, "dispatch", slot, &info).await?;
    let openings = if p.is_null() { json!([]) } else { json!([p]) };
    Ok(json!({"DispatchBattleInfo":info,"StaminaResult":stamina,"OpenPunishmentRaidInfos":openings,
        "PunishmentRaidInfos":list(db, a, "punishment_raid").await?}))
}

/// Collects (or cancels) a karma dispatch: settles the `count` runs that
/// finished in order, then returns one opening per run that filled no shard
/// or never ran: today's opening first, when the dispatch used it, and
/// stamina for the rest.
pub(super) async fn settle_dispatch(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    info: &mut Value,
    count: usize,
) -> Result<Value> {
    let k = info["Karma"].clone();
    let index = n(&k, "GroupIndex");
    let group = row(s, "PunishmentGroup", &[("GroupIndex", index), ("PunishmentDungeonType", 1)])?;
    let flask = row(s, "ShardFlaskItem", &[("Index", n(&k, "FlaskItemIndex"))])?;
    let policy = RewardPolicy::parse(&k["RewardPolicy"])?;
    let cost = n(&k, "OpenCost");
    let mut stock: i64 = crate::db::query_scalar("SELECT COALESCE((SELECT count FROM items WHERE account_id=$1 AND item_index=$2 AND locked=0),0)")
        .bind(a).bind(n(flask, "Index")).fetch_one(&mut *db).await?;
    let results = info["SimulationResults"].as_array().cloned().unwrap_or_default();
    let mut grant = Rewards::default();
    let (mut filled, mut kills, mut last) = (0, 0, None);
    let mut awards = Vec::new();
    for run in results.iter().take(count) {
        let clear = n(run, "ClearWave");
        let settled = settle_run(db, s, a, group, flask, &mut stock, clear, n(run, "EndKillCount"), &policy, &mut grant).await?;
        kills += settled.kills;
        last = Some(clear);
        if settled.filled {
            filled += 1;
            let mut gate = json!({"PendingClearStamina":cost,"PendingClearTeamExp":punishment::opening_team_exp(s,cost)?});
            awards.push(punishment::grant_clear_team_exp(db, s, a, &mut gate, &mut grant).await?);
        }
    }
    let ran = results.len().min(count) as i64;
    let mut returned = n(info, "RepeatCount") - filled;
    let key = state_key(index);
    let mut p = get(db, a, "punishment_open", key).await?;
    let opening = &k["Opening"];
    if returned > 0 && n(opening, "IsOpen") == 1 && opening["Day"] == day() && p["Day"] == day() && n(&p, "IsOpen") == 0 {
        for field in ["IsOpen", "OpenedTime", "ExpireTime", "PendingClearTeamExp", "PendingClearStamina"] {
            p[field] = opening[field].clone();
        }
        returned -= 1;
    }
    if !p.is_null() {
        if let Some(clear) = last {
            p["ClearLevel"] = json!(clear);
        }
        p["ClearCount"] = json!(n(&p, "ClearCount") + ran);
        put(db, a, "punishment_open", key, &p).await?;
    }
    crate::api::progression::record(db, a, "KillMonster", 0, 0, kills).await?;
    let mut out = rewards(db, s, a, grant).await?;
    for award in &awards {
        dungeons::attach_eclipse_points(&mut out, award);
    }
    let refund = returned.max(0) * cost;
    if refund > 0 {
        let value: i64 = crate::db::query_scalar(
            "UPDATE user_info SET stamina=stamina+$1 WHERE account_id=$2 RETURNING stamina",
        )
        .bind(refund)
        .bind(a)
        .fetch_one(&mut *db)
        .await?;
        out["StaminaResult"] = json!({"Type":"Chicken","AddValue":refund,"NewValue":value});
    }
    info["WinCount"] = json!(filled);
    info["LoseCount"] = json!(ran - filled);
    out["OpenPunishmentRaidInfos"] = if p.is_null() { json!([]) } else { json!([p]) };
    out["PunishmentRaidInfos"] = json!(list(db, a, "punishment_raid").await?);
    Ok(out)
}

pub(super) async fn end(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    r: &Request,
) -> Result<Value> {
    let saved = crate::db::query("SELECT * FROM battle_runs WHERE account=$1")
        .bind(a)
        .fetch_optional(&mut *db)
        .await?
        .ok_or_else(|| rule("UserCampaignInfoNotFound"))?;
    if saved.get::<i64, _>("completed") != 0 {
        return Err(rule("AlreadyCompleted"));
    }
    let elapsed = now() - saved.get::<i64, _>("started");
    if elapsed > settings(s, "BattleExpirySeconds", 14400) {
        return Err(rule("UserCampaignInfoNotFound"));
    }
    let entry: Value = read_json(&saved.get::<String, _>("entry"))?;
    let request = Request(read_value(entry["Request"].clone())?);
    if entry["KarmaFlaskCount"].is_null()
        || entry["ServiceRequired"] == true
        || entry["ServiceOwned"] == true
    {
        return Err(rule("NotCompletedBattle"));
    }
    for field in [
        "ChapterIndex",
        "DungeonIndex",
        "DungeonDifficulty",
        "GroupIndex",
        "DungeonType",
    ] {
        if int(r, field)? != int(&request, field)? {
            return Err(rule("DungeonNotFound"));
        }
    }
    let clear = int(r, "ClearWave")?;
    let completed = boolean(r, "Completed", false)?;
    if clear < 0
        || clear > settings(s, "KarmaMaxClearWaves", 100)
        || int(r, "EndWave")? != clear + 1
        || clear > elapsed / settings(s, "KarmaMinSecondsPerWave", 1).max(1)
    {
        return Err(rule("ModulatedData"));
    }
    let group = group_data(s, &request)?;
    let (_, kills) = gauge(s, n(group, "GroupIndex"), clear, int(r, "EndKillCount")?)?;
    if int(r, "TotalKillCount")? != kills {
        return Err(rule("ModulatedData"));
    }
    let alive = ids(r, "AliveHeroIndices", 32)?;
    let party: Vec<i64> = read_value(entry["Heroes"].clone())?;
    if alive.iter().any(|v| !party.contains(v)) {
        return Err(rule("HeroNotFound"));
    }
    let flask = row(
        s,
        "ShardFlaskItem",
        &[("Index", int(&request, "FlaskItemIndex")?)],
    )?;
    // Explicit local balance policy. An old active run without a snapshot uses
    // the configured policy; new runs retain the version selected at entry.
    let policy = RewardPolicy::parse(
        entry
            .get("KarmaRewardPolicy")
            .unwrap_or(&s.tables.battle.rules["KarmaRewardPolicy"]),
    )?;
    let mut grant = Rewards::default();
    let mut stock = n(&entry, "KarmaFlaskCount");
    let settled = settle_run(
        db,
        s,
        a,
        group,
        flask,
        &mut stock,
        clear,
        int(r, "EndKillCount")?,
        &policy,
        &mut grant,
    )
    .await?;
    // Native PunishmentRaidContext.EndKarma treats a finished run as successful
    // when AnyFlaskCollected finds a selected or default filled flask.
    if completed && !settled.filled {
        return Err(rule("NotCompletedBattle"));
    }
    let mut p = get(db, a, "punishment_open", state_key(n(group, "GroupIndex"))).await?;
    // A defeat settles this attempt and its earned rewards, but keeps the paid
    // opening available for another attempt until reset or a completed clear.
    let mut award = Value::Null;
    if completed {
        award = punishment::grant_clear_team_exp(db, s, a, &mut p, &mut grant).await?;
        p["IsOpen"] = json!(0);
    }
    p["ClearLevel"] = json!(clear);
    p["ClearCount"] = json!(n(&p, "ClearCount") + 1);
    put(
        db,
        a,
        "punishment_open",
        state_key(n(group, "GroupIndex")),
        &p,
    )
    .await?;
    crate::db::query("UPDATE battle_runs SET completed=1 WHERE account=$1 AND completed=0")
        .bind(a)
        .execute(&mut *db)
        .await?;
    crate::api::progression::record(db,a,"KillMonster",0,0,kills).await?;
    let mut out = rewards(db, s, a, grant).await?;
    dungeons::attach_eclipse_points(&mut out, &award);
    super::treasure::record_time(db, s, a, r, saved.get("started"), 48, &mut out).await?;
    out["OpenPunishmentRaidInfos"] = json!([p]);
    out["PunishmentRaidInfos"] = json!(list(db, a, "punishment_raid").await?);
    Ok(out)
}
