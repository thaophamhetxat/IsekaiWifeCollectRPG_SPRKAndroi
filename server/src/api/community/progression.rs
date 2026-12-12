use super::*;
use chrono::Datelike;
fn week() -> String {
    let d = crate::clock::now().date_naive();
    (d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64)).to_string()
}
pub(super) async fn mail_reward(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    index: i64,
    title: &str,
) -> Result<()> {
    mail_reward_scaled(db, s, a, index, title, 1).await
}
/// Like mail_reward, with the reward's GuildPoint scaled by `guild_point_multiplier`.
pub(super) async fn mail_reward_scaled(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    index: i64,
    title: &str,
    guild_point_multiplier: i64,
) -> Result<()> {
    if index <= 0 {
        return Ok(());
    }
    let def = s
        .tables
        .get_reward(index as i32)
        .ok_or_else(|| rule("ItemDataNotFound"))?;
    let mut items = vec![];
    let mut currencies = vec![];
    for drop in def.roll_items(&s.tables.reward_string_pool) {
        let (code, filter) = crate::tables::parse_item_code(&drop.item_code);
        if matches!(
            code.as_str(),
            "Gold"
                | "Gem"
                | "GuildPoint"
                | "GuildArenaPoint"
                | "PvpCoin"
                | "WorldBossPoint"
                | "RaidPoint"
        ) {
            let amount = if code == "GuildPoint" { drop.count as i64 * guild_point_multiplier.max(1) } else { drop.count as i64 };
            currencies.push(json!({"CurrencyType":code,"Amount":amount}));
            continue;
        }
        let (id, count, star) = if let Some(id) = s.tables.get_item_index(&code) {
            (id, drop.count, drop.star_min)
        } else {
            s.tables
                .roll_item_from_group_code(&code, &filter)
                .map(|(id, count, star, _)| (id, count * drop.count, star))
                .ok_or_else(|| rule("ItemDataNotFound"))?
        };
        if star != 0 || drop.custom_option_index != 0 {
            return Err(rule("ItemDataNotFound"));
        }
        items.push(json!({"ItemIndex":id,"ItemCount":count}));
    }
    crate::db::query("INSERT INTO mails(account_id,sender,title,content,reward_gold,reward_gem,reward_items,reward_currencies,expires_at) VALUES($1,'Guild',$2,'Guild reward',$3,$4,$5,$6,$7)").bind(a).bind(title).bind(def.roll_gold()).bind(def.roll_gem()).bind(json!(items).to_string()).bind(json!(currencies).to_string()).bind(time(now()+7*86400)).execute(db).await?;
    Ok(())
}
async fn attendance(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    g: i64,
    action: &str,
    info: &mut Value,
) -> Result<Value> {
    let mut member = get(db, a, "attendance", g).await?;
    if member.is_null() {
        member = json!({"GuildId":g,"AccountId":a,"LastAttendanceTime":null,"Successive":0,"SuccessiveCount":0,"MaxSuccessiveCount":0,"Daily":0,"Weekly":0});
    }
    if n(&member, "AttendanceVersion") < 2 {
        // Successive is the last claimed perfect-attendance reward step, not the
        // day count. Recover it from receipts written by the previous server.
        let targets: Vec<i64> = crate::db::query_scalar("SELECT target FROM community_claims WHERE account=$1 AND kind='guild_attendance_reward' AND period='all'")
            .bind(a).fetch_all(&mut *db).await?;
        let step = s.tables.arena_guild.rows("GuildAttendanceReward").iter()
            .filter(|def| n(def, "Index") == 4 && targets.contains(&(4000000 + n(def, "Day"))))
            .map(|def| n(def, "Step")).max().unwrap_or(0);
        member["Successive"] = json!(step);
        member["AttendanceVersion"] = json!(2);
    }
    let today = crate::clock::now().date_naive();
    let date = |v: &Value| v.as_str().and_then(|text| text.get(..10))
        .and_then(|text| chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").ok());
    let mut start = date(&member["AttendanceCycleStart"]);
    if start.is_none() && date(&member["LastDay"]).is_some() {
        // Preserve previously recorded weekday stamps when adopting the native
        // personal card. Empty legacy records start on day one instead.
        start = date(&member["Week"]);
    }
    let elapsed = start.map(|start| (today - start).num_days());
    if elapsed.is_none_or(|days| !(0..7).contains(&days)) {
        start = Some(today);
        for d in 1..=7 { member[format!("Day{d}")] = json!(0); }
        member["Weekly"] = json!(0);
        member["LastWeekFirstAttendanceTime"] = Value::Null;
        member["UpdatedTime"] = json!(time(now()));
    }
    let start = start.unwrap();
    member["AttendanceCycleStart"] = json!(start.to_string());
    if member["UpdatedTime"].as_str().is_none_or(str::is_empty) {
        member["UpdatedTime"] = json!(format!("{start} 00:00:00"));
    }
    let yesterday = (today - chrono::Duration::days(1)).to_string();
    if member["LastDay"] != day() && member["LastDay"] != yesterday {
        member["SuccessiveCount"] = json!(0);
    }
    if member["Day"] != day() {
        member["Day"] = json!(day());
        member["Daily"] = json!(0);
    }
    if action == "set_guild_attendance" {
        claim(db, a, "guild_attend", 0, &day()).await?;
        let successive = if member["LastDay"] == yesterday {
            n(&member, "SuccessiveCount") + 1
        } else {
            1
        };
        member["LastDay"] = json!(day());
        member["LastAttendanceTime"] = json!(time(now()));
        member["UpdatedTime"] = json!(time(now()));
        member["LastWeekFirstAttendanceTime"] = json!(format!("{start} 00:00:00"));
        member["Daily"] = json!(1);
        member["Weekly"] = json!(n(&member, "Weekly") + 1);
        member["SuccessiveCount"] = json!(successive);
        member["MaxSuccessiveCount"] = json!(n(&member, "MaxSuccessiveCount").max(successive));
        let card_day = (today - start).num_days() + 1;
        member[format!("Day{card_day}")] = json!(1);
        // A separate immutable record keeps totals correct when members leave.
        claim(db, a, "guild_attend_total", g, &day()).await?;
        hero::currency(
            db,
            a,
            "GuildPoint",
            settings(s, "GuildAttendancePoint", 100),
        )
        .await?;
        info["ActivityPoint"] =
            json!(n(info, "ActivityPoint") + settings(s, "GuildAttendanceActivity", 100));
        guild::save(db, g, info).await?;
        // The native daily button calls only set_guild_attendance. Send its
        // reward now; the separate send endpoint handles milestone rewards.
        if let Some(def) = s.tables.arena_guild.find("GuildAttendanceReward", &[("Index", 3), ("Day", card_day)]) {
            claim(db, a, "guild_attendance_reward", 3000000 + card_day, &day()).await?;
            mail_reward(db, s, a, n(def, "RewardIndex"), "Guild attendance reward").await?;
        }
    }
    put(db, a, "attendance", g, &member).await?;
    let daily:i64=crate::db::query_scalar("SELECT count(*) FROM community_claims WHERE kind='guild_attend_total' AND target=$1 AND period=$2").bind(g).bind(day()).fetch_one(&mut *db).await?;
    let weekly:i64=crate::db::query_scalar("SELECT count(*) FROM community_claims WHERE kind='guild_attend_total' AND target=$1 AND period>=$2 AND period<=$3").bind(g).bind(week()).bind(day()).fetch_one(&mut *db).await?;
    let total = json!({"GuildId":g,"Daily":daily,"Weekly":weekly,"UpdatedTime":time(now()),"LastDaily":daily,"LastDailyUpdatedTime":time(now()),"LastWeekly":weekly,"LastWeeklyUpdatedTime":time(now())});
    if action == "send_guild_attendance_reward" {
        if member["LastDay"] != day() {
            return Err(rule("ActionNotReady"));
        }
        for def in s.tables.arena_guild.rows("GuildAttendanceReward") {
            let kind = n(def, "Index");
            let amount = match kind {
                1 => daily,
                2 => weekly,
                3 => (today - start).num_days() + 1,
                4 => n(&member, "SuccessiveCount"),
                _ => continue,
            };
            if amount < n(def, "Day") {
                continue;
            }
            if kind == 3 && amount != n(def, "Day") {
                continue;
            }
            let period = match kind {
                1 | 3 => day(),
                2 => week(),
                _ => "all".into(),
            };
            let target = kind * 1000000 + n(def, "Day");
            let inserted=crate::db::query("INSERT INTO community_claims(account,kind,target,period) VALUES($1,'guild_attendance_reward',$2,$3) ON CONFLICT DO NOTHING").bind(a).bind(target).bind(period).execute(&mut *db).await?.rows_affected();
            if inserted == 1 {
                mail_reward(db, s, a, n(def, "RewardIndex"), "Guild attendance reward").await?;
                if kind == 4 {
                    member["Successive"] = json!(n(&member, "Successive").max(n(def, "Step")));
                }
            }
        }
        put(db, a, "attendance", g, &member).await?;
    }
    Ok(json!({"GuildAttendanceInfo":total,"GuildMemberAttendanceInfo":member}))
}
pub(super) async fn execute(
    db: &mut DbConn,
    s: &AppState,
    a: i64,
    membership: (i64, i64),
    r: &Request,
    action: &str,
    mut info: Value,
) -> Result<Value> {
    let (g, role) = membership;
    let mut out = item::success();
    match action {
        "get_guild_attendance" | "set_guild_attendance" | "send_guild_attendance_reward" => {
            return attendance(db, s, a, g, action, &mut info).await
        }
        "contribute_guild" => {
            let mut m = guild::member(db, s, a).await?;
            if n(&m, "ContributeCount") <= 0 {
                return Err(rule("NoContributeCount"));
            }
            let cost = constant(s, "ReqGemContributeGuild", 100);
            let before = n(&info, "ContributedGem");
            let after = before + cost;
            let max = s
                .tables
                .arena_guild
                .rows("GuildContributeReward")
                .iter()
                .map(|v| n(v, "ContributedGem"))
                .max()
                .unwrap_or(50000);
            if after > max {
                return Err(rule("MaxContributedGem"));
            }
            out["CurrencyResult"] = hero::currency(db, a, "Gem", -cost).await?;
            let mut activity = settings(s, "GuildContributionActivity", 1000);
            for threshold in s.tables.arena_guild.rows("GuildContributeReward") {
                if n(threshold, "ContributedGem") > before
                    && n(threshold, "ContributedGem") <= after
                {
                    activity += n(threshold, "RewardGuildActivityPoint");
                }
            }
            let points = hero::currency(
                db,
                a,
                "GuildPoint",
                settings(s, "GuildContributionPoint", 100),
            )
            .await?;
            out["GuildPointResult"] = super::guild_point_result(db, a, points).await?;
            info["ActivityPoint"] = json!(n(&info, "ActivityPoint") + activity);
            info["ContributedGem"] = json!(after);
            m["AccActivityPoint"] = json!(n(&m, "AccActivityPoint") + activity);
            m["ContributeCount"] = json!(n(&m, "ContributeCount") - 1);
            put(db, a, "guild_contribution", 0, &json!({"Day":guild::contribution_day(s),"Count":settings(s,"GuildContributionsPerDay",5)-n(&m,"ContributeCount")})).await?;
            for kind in ["Wood", "Stone", "Metal"] {
                let amount = n(
                    &s.tables.arena_guild.rules["GuildContributionMaterials"],
                    kind,
                )
                .max(0);
                info[kind] = json!(n(&info, kind) + amount);
            }
            guild::save_member(db, a, g, &m).await?;
            crate::db::query("UPDATE guild_members SET contribution=contribution+$1 WHERE account_id=$2 AND guild_id=$3").bind(activity).bind(a).bind(g).execute(&mut *db).await?;
            out["ContributedGem"] = json!(after);
            out["GuildActivityPointResult"] = json!({"NewValue":n(&info,"ActivityPoint")});
            out["GuildMemberAccActivityPointResult"] =
                json!({"AddValue":activity,"NewValue":n(&m,"AccActivityPoint")});
        }
        "sprk_donate_construction" => {
            // Any member may donate; investing the stockpile stays admin-only.
            let rule_v = &s.tables.arena_guild.rules["GuildDonateConstruction"];
            let kind = match r.text("Resource") {
                k @ ("Wood" | "Stone" | "Metal") => k,
                _ => return Err(rule("Fail")),
            };
            let cost = n(rule_v, "Gem");
            let amount = n(rule_v, "Amount");
            // The client sends the price it showed; never charge a different one.
            if cost <= 0 || amount <= 0 || int(r, "Gem")? != cost {
                return Err(rule("Fail"));
            }
            out["CurrencyResult"] = hero::currency(db, a, "Gem", -cost).await?;
            info[kind] = json!(n(&info, kind) + amount);
            // Credit the donor in the Weekly Status tab (AccWood/AccStone/AccMetal).
            let mut m = guild::member_state(db, s, a, g).await?;
            let acc = format!("Acc{kind}");
            m[&acc] = json!(n(&m, &acc) + amount);
            guild::save_member(db, a, g, &m).await?;
            for k in ["Wood", "Stone", "Metal"] {
                out[k] = info[k].clone();
            }
        }
        "open_guild_building" => {
            let v = get(db, a, "guild_visit", g).await?;
            let mut visit = v.clone();
            if visit.is_null() {
                visit = json!({"GuildMemberRewardedTime":null});
            }
            visit["OpenGuildTime"] = json!(time(now()));
            put(db, a, "guild_visit", g, &visit).await?;
            out["OpenGuildTime"] = visit["OpenGuildTime"].clone();
            out["GuildMemberRewardedTime"] = visit["GuildMemberRewardedTime"].clone();
            out["GuildBuildingInfos"] = info["GuildBuildingInfos"].clone();
        }
        "level_up_guild" => {
            guild::admin(role)?;
            let current = n(&info, "Level");
            if int(r, "Level")? != current + 1 {
                return Err(rule("InvalidGuildLevel"));
            }
            let next = row(s, "GuildLevel", &[("Level", current + 1)])
                .map_err(|_| rule("MaxGuildLevel"))?;
            let cost = n(
                row(s, "GuildLevel", &[("Level", current)])?,
                "ActivityPoint",
            );
            if n(&info, "ActivityPoint") < cost {
                return Err(rule("NotEnoughActivityPoint"));
            }
            info["ActivityPoint"] = json!(n(&info, "ActivityPoint") - cost);
            info["Level"] = json!(current + 1);
            crate::db::query("UPDATE guilds SET max_members=$1 WHERE guild_id=$2")
                .bind(n(next, "MaxMember"))
                .bind(g)
                .execute(&mut *db)
                .await?;
            if let Some(building) = info["GuildBuildingInfos"]
                .as_array_mut()
                .and_then(|v| v.iter_mut().find(|v| n(v, "BuildingIndex") == 1))
            {
                building["BuildingLevel"] = json!(current + 1);
                out["GuildBuildingInfo"] = building.clone();
            }
            out["GuildActivityPointResult"] = json!({"NewValue":n(&info,"ActivityPoint")});
        }
        "invest_guild_building" | "level_up_guild_building" => {
            guild::admin(role)?;
            let id = int(r, "BuildingIndex")?;
            if id == 1 {
                return Err(rule("InvalidBuildingIndex"));
            }
            let buildings = info["GuildBuildingInfos"]
                .as_array()
                .ok_or_else(|| rule("GuildBuildingDataNotFound"))?;
            let pos = buildings
                .iter()
                .position(|v| n(v, "BuildingIndex") == id)
                .ok_or_else(|| rule("InvalidBuildingIndex"))?;
            let mut building = buildings[pos].clone();
            let level = n(&building, "BuildingLevel");
            let next = row(s, "GuildBuilding", &[("Index", id), ("Level", level)])
                .map_err(|_| rule("MaxGuildBuildingLevel"))?;
            if next["CanUpgrade"] != true || s.tables.arena_guild.find("GuildBuilding", &[("Index", id), ("Level", level + 1)]).is_none() {
                return Err(rule("MaxGuildBuildingLevel"));
            }
            // The client lets guilds stockpile materials into a building before
            // reaching ReqGuildLevel and only gates the level-up itself (the
            // invest contract has no InvalidGuildLevel result).
            if action == "level_up_guild_building" && n(next, "ReqGuildLevel") > n(&info, "Level") {
                return Err(rule("InvalidGuildLevel"));
            }
            if action == "invest_guild_building" {
                let mut any = false;
                for kind in ["Wood", "Stone", "Metal"] {
                    let amount = int(r, kind)?;
                    any |= amount > 0;
                    let need = n(next, &format!("Req{kind}"));
                    if n(&building, kind) + amount > need {
                        return Err(rule(&format!("Exceed{kind}")));
                    }
                    if n(&info, kind) < amount {
                        return Err(rule(&format!("NotEnough{kind}")));
                    }
                    building[kind] = json!(n(&building, kind) + amount);
                    info[kind] = json!(n(&info, kind) - amount);
                }
                if !any {
                    return Err(rule("InvalidValue"));
                }
            } else {
                if int(r, "BuildingLevel")? != level + 1 {
                    return Err(rule("InvalidBuildingLevel"));
                }
                for kind in ["Wood", "Stone", "Metal"] {
                    let remaining = (n(next, &format!("Req{kind}")) - n(&building, kind)).max(0);
                    if n(&info, kind) < remaining {
                        return Err(rule(&format!("NotEnough{kind}")));
                    }
                    info[kind] = json!(n(&info, kind) - remaining);
                    building[kind] = json!(0);
                }
                building["BuildingLevel"] = json!(level + 1);
            }
            building["UpdatedTime"] = json!(time(now()));
            info["GuildBuildingInfos"][pos] = building.clone();
            out["GuildBuildingInfo"] = building;
            for kind in ["Wood", "Stone", "Metal"] {
                out[kind] = info[kind].clone();
            }
        }
        "request_level_up_guild_skill" => {
            let id = int(r, "GuildSkillIndex")?;
            row(s, "GuildSkill", &[("GuildSkillIndex", id)])?;
            let mut m = guild::member(db, s, a).await?;
            if n(&m, "ReqGuildSkill") == id {
                return Err(rule("AlreadyGuildSkillLevelUpRequested"));
            }
            m["ReqGuildSkill"] = json!(id);
            guild::save_member(db, a, g, &m).await?;
        }
        "level_up_guild_skill" => {
            guild::admin(role)?;
            let id = int(r, "SkillIndex")?;
            let skills = info["SkillInfos"].as_array().cloned().unwrap_or_default();
            let level = skills
                .iter()
                .find(|v| n(v, "GuildSkillIndex") == id)
                .map(|v| n(v, "GuildSkillLevel"))
                .unwrap_or(0);
            if int(r, "SkillLevel")? != level + 1 {
                return Err(rule("InvalidSkillLevel"));
            }
            let next = row(
                s,
                "GuildSkillLevel",
                &[("GuildSkillIndex", id), ("GuildSkillLevel", level)],
            )
            .map_err(|_| rule("MaxSkillLevel"))?;
            let target = row(s, "GuildSkillLevel", &[("GuildSkillIndex", id), ("GuildSkillLevel", level + 1)])
                .map_err(|_| rule("MaxSkillLevel"))?;
            let training = info["GuildBuildingInfos"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| {
                    n(v, "BuildingIndex") == constant(s, "GuildTrainingCenterBuildingIndex", 2)
                })
                .map(|v| n(v, "BuildingLevel"))
                .unwrap_or(0);
            if training < n(next, "TrainingCenterLevel") {
                return Err(rule("NotEnoughTrainingCenterLevel"));
            }
            for (kind, error) in [
                ("ActivityPoint", "NotEnoughActivityPoint"),
                ("SuppressPoint", "NotEnoughSuppressPoint"),
            ] {
                let cost = n(next, kind);
                if n(&info, kind) < cost {
                    return Err(rule(error));
                }
                info[kind] = json!(n(&info, kind) - cost);
                out[format!("Guild{kind}Result")] = json!({"NewValue":n(&info,kind)});
            }
            let mut skills = skills;
            skills.retain(|v| n(v, "GuildSkillIndex") != id);
            let previous = info["SkillInfos"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| n(v, "GuildSkillIndex") == id);
            let ap =
                previous.map(|v| n(v, "ActivitySpent")).unwrap_or(0) + n(next, "ActivityPoint");
            let sp =
                previous.map(|v| n(v, "SuppressSpent")).unwrap_or(0) + n(next, "SuppressPoint");
            skills.push(json!({"GuildSkillIndex":id,"SkillIndex":id,"EffectSkillIndex":n(target,"SkillIndex"),"SkillLevel":level+1,"GuildSkillLevel":level+1,"ReqCount":0,"UpdatedTime":time(now()),"ActivitySpent":ap,"SuppressSpent":sp}));
            info["SkillInfos"] = json!(skills);
            crate::db::query("UPDATE community_state SET data=json_set(data,'$.ReqGuildSkill',0) WHERE kind='guild_member' AND idx=$1 AND json_extract(data,'$.ReqGuildSkill')=$2").bind(g).bind(id).execute(&mut *db).await?;
            if id <= 6 {
                info[format!("Skill{id}Level")] = json!(level + 1);
            }
        }
        "init_guild_skill" => {
            guild::admin(role)?;
            if info["SkillInfos"]
                .as_array()
                .is_none_or(|v| v.iter().all(|s| n(s, "GuildSkillLevel") <= 1))
            {
                return Err(rule("AlreadyGuildSkillInit"));
            }
            if now() < n(&info, "SkillResetAt") + constant(s, "InitGuildSkillCoolTime", 10080) * 60
            {
                return Err(rule("InitCoolTimeNotElapsed"));
            }
            let skills = info["SkillInfos"].as_array().unwrap();
            let ap: i64 = skills.iter().map(|v| n(v, "ActivitySpent")).sum();
            let sp: i64 = skills.iter().map(|v| n(v, "SuppressSpent")).sum();
            info["ActivityPoint"] = json!(n(&info, "ActivityPoint") + ap);
            info["SuppressPoint"] = json!(n(&info, "SuppressPoint") + sp);
            info["SkillInfos"] = json!([]);
            for id in 1..=6 {
                info[format!("Skill{id}Level")] = json!(1);
            }
            info["SkillResetAt"] = json!(now());
            info["SkillInitTime"] = json!(time(now()));
            out["GuildActivityPointResult"] = json!({"NewValue":n(&info,"ActivityPoint")});
            out["GuildSuppressPointResult"] = json!({"NewValue":n(&info,"SuppressPoint")});
        }
        "give_reward_guild_member" => {
            let visit = get(db, a, "guild_visit", g).await?;
            if now() - n(&visit, "RewardAt") < settings(s, "GuildMemberRewardSeconds", 86400) {
                return Err(rule("NotElapsedGuildMemberRewardedTime"));
            }
            let building = info["GuildBuildingInfos"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| n(v, "BuildingIndex") == 4)
                .ok_or_else(|| rule("ContentsDisabled"))?;
            let def = row(
                s,
                "GuildBuilding",
                &[("Index", 4), ("Level", n(building, "BuildingLevel"))],
            )?;
            let index = n(def, "GuildRaidRewardIndex");
            if index <= 0 {
                return Err(rule("ContentsDisabled"));
            }
            let mut rw = Rewards::default();
            reward(db, s, a, index, &mut rw).await?;
            merge(&mut out, rewards(db, s, a, rw).await?);
            let mut visit = visit;
            if visit.is_null() {
                visit = json!({});
            }
            visit["RewardAt"] = json!(now());
            visit["GuildMemberRewardedTime"] = json!(time(now()));
            put(db, a, "guild_visit", g, &visit).await?;
            out["GuildMemberRewardedTime"] = visit["GuildMemberRewardedTime"].clone();
        }
        _ => return Err(rule("ContentsDisabled")),
    }
    guild::save(db, g, &info).await?;
    Ok(out)
}
