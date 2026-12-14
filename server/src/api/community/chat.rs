//! Shared chat protocol over WebSocket and private legacy TCP streams.
use crate::api::system::request::Request;
use crate::{
    error::{Result, ServerError},
    state::AppState,
};
use axum::{body::Bytes, extract::State, Json};
use base64::{engine::general_purpose::STANDARD, Engine};
use dashmap::DashMap;
use serde_json::{json, Value};
use crate::db::RowExt;
use std::sync::{
    atomic::{AtomicI32, Ordering},
    Arc,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};

// Native party join replies carry complete equipped hero snapshots, wrapped
// in JSON text and base64. Three heroes can already exceed 64 KiB on the wire.
pub(crate) const MAX_FRAME: usize = 2 * 1024 * 1024;
const MAX_LOGIN_FRAME: usize = 64 * 1024;
const MAX_TEXT: usize = 500;
const MAX_CHANNEL: i64 = 99;
fn integer(v: &Value) -> Option<i64> {v.as_i64().or_else(||v.as_str().and_then(|s|s.parse().ok()))}

pub struct Peer {
    account: i64,
    channel: AtomicI32,
    sender: mpsc::Sender<Value>,
}

pub struct ChatHub {
    peers: DashMap<String, Arc<Peer>>,
    pub address: String,
    pub port: u16,
}
impl Default for ChatHub {
    fn default() -> Self {
        Self {
            peers: DashMap::new(),
            address: crate::websocket::public_url("chat"),
            port: std::env::var("CHAT_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(9001),
        }
    }
}
impl ChatHub {
    pub fn online(&self, account: i64) -> bool {
        self.peers.iter().any(|p| p.account == account)
    }
    pub fn notify(&self, receiver: i64, sender: i64, protocol: &str, content: Value) {
        let message = notification(sender, "None", &[receiver], protocol, content);
        for peer in &self.peers {
            if peer.account == receiver {
                let _ = peer.sender.try_send(message.clone());
            }
        }
    }
}

fn notification(
    sender: i64,
    group: &str,
    receivers: &[i64],
    protocol: &str,
    content: Value,
) -> Value {
    json!({"SenderId": sender, "GroupType": group, "ReceiverIds": receivers, "Type": protocol, "Content": content.to_string()})
}

pub fn encode_packet(name: &str, body: &Value) -> Vec<u8> {
    format!(
        "{name} {}\r\n",
        STANDARD.encode(body.to_string().as_bytes())
    )
    .into_bytes()
}
pub(crate) fn decode_packet(frame: &[u8]) -> Result<(String, Value)> {
    let text = std::str::from_utf8(frame)
        .map_err(|_| ServerError::InvalidRequest("Invalid socket text".into()))?;
    let (name, encoded) = text
        .trim_end_matches(['\r', '\n'])
        .split_once(' ')
        .ok_or_else(|| ServerError::InvalidRequest("Invalid socket frame".into()))?;
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| ServerError::InvalidRequest("Invalid socket encoding".into()))?;
    let value =
        serde_json::from_slice(&bytes).map_err(|e| ServerError::InvalidRequest(e.to_string()))?;
    Ok((name.into(), value))
}

pub async fn serve(listener: TcpListener, state: AppState) -> std::io::Result<()> {
    loop {
        let (socket, _) = listener.accept().await?;
        let state = state.clone();
        crate::database::spawn_labelled("task:chat-connection", async move {
            if let Err(error) = connection(socket, state).await {
                tracing::debug!(%error, "Chat connection ended");
            }
        });
    }
}

async fn connection(socket: TcpStream, state: AppState) -> anyhow::Result<()> {
    socket.set_nodelay(true)?;
    connection_stream(socket, state).await
}

pub(crate) async fn connection_stream<S>(mut socket: S, state: AppState) -> anyhow::Result<()>
where S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static {
    let id = uuid::Uuid::new_v4().to_string();
    let (sender, mut receiver) = mpsc::channel::<Value>(128);
    let mut incoming = Vec::new();
    let mut chunk = [0_u8; 4096];
    let mut account_id = 0;
    let mut session_key = String::new();
    let result: anyhow::Result<()> = async {
        loop {
            tokio::select! {
                received = tokio::time::timeout(std::time::Duration::from_secs(90), socket.read(&mut chunk)) => {
                    let count = received??;
                    if count == 0 { break; }
                    incoming.extend_from_slice(&chunk[..count]);
                    while let Some(end) = incoming.iter().position(|v| *v == b'\n') {
                        let limit = if account_id == 0 { MAX_LOGIN_FRAME } else { MAX_FRAME };
                        if end + 1 > limit { anyhow::bail!("Chat frame too large"); }
                        let frame: Vec<_> = incoming.drain(..=end).collect();
                        let (name, request) = decode_packet(&frame)?;
                        let request_id = integer(&request["RequestId"]).unwrap_or(0);
                        let response_name = name.strip_suffix("Req").map(|v| format!("{v}Res")).unwrap_or_else(|| "MessageRes".into());
                        let mut response = json!({"RequestId": request_id, "Result": "Success"});
                        if name == "LoginReq" && account_id == 0 {
                            let requested = integer(&request["AccountId"]).unwrap_or(0);
                            // Socket identity must prove possession of the game session.
                            let key = request["SessionKey"].as_str().map(str::to_owned);
                            let valid = key.as_ref().and_then(|key| state.get_session(key)).is_some_and(|s| s.account_id == requested && requested > 0);
                            let allowed: bool = crate::db::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE account_id = $1 AND is_banned = 0)").bind(requested).fetch_one(&state.db).await?;
                            if !valid || !allowed {
                                response["Result"] = json!("Fail");
                                socket.write_all(&encode_packet("LoginRes", &response)).await?;
                                return Ok(());
                            }
                            account_id = requested;
                            session_key = key.unwrap();
                            let channel = integer(&request["ChannelNo"]).unwrap_or(1).clamp(1, MAX_CHANNEL) as i32;
                            state.chat.peers.insert(id.clone(), Arc::new(Peer { account: account_id, channel: AtomicI32::new(channel), sender: sender.clone() }));
                            response["ChannelNo"] = json!(channel);
                            let history = history(&state, account_id, channel, 30).await?;
                            response["WhisperChats"] = history["WhisperChats"].clone();
                            response["GuildChats"] = history["GuildChats"].clone();
                            socket.write_all(&encode_packet("LoginRes", &response)).await?;
                            presence(&state, account_id, "Login").await?;
                            sync_presence(&state, account_id).await?;
                            for item in history["WorldChats"].as_array().unwrap() { socket.write_all(&encode_packet("MessageNot", item)).await?; }
                            crate::api::battle::party_messages::reconnect(&state,account_id).await?;
                            continue;
                        }
                        if account_id == 0 || state.get_session(&session_key).is_none() {
                            response["Result"] = json!("NotLogined");
                        } else {
                            state.touch_session(&session_key);
                            match name.as_str() {
                                "PingReq" => {},
                                "ChangeFriendReq" | "ChangeGuildReq" => {
                                    sync_presence(&state, account_id).await?;
                                },
                                "ChangeChannelReq" => {
                                    let channel = integer(&request["ChannelNo"]).unwrap_or(0);
                                    response["Changed"] = json!((1..=MAX_CHANNEL).contains(&channel));
                                    if (1..=MAX_CHANNEL).contains(&channel) { if let Some(peer) = state.chat.peers.get(&id) { peer.channel.store(channel as i32, Ordering::Relaxed); } }
                                }
                                "MessageReq" => {
                                    let channel = state.chat.peers.get(&id).map(|p| p.channel.load(Ordering::Relaxed)).unwrap_or(1);
                                    let text = request["Message"].as_str().unwrap_or("");
                                    let (protocol, body) = text.split_once(' ').unwrap_or((text, "{}"));
                                    let content: Value = serde_json::from_str(body).unwrap_or(Value::Null);
                                    let target = request["ReceiverIds"].as_array().and_then(|v| v.first()).and_then(integer).unwrap_or(0);
                                    if matches!(protocol, "Login" | "Logout") {
                                        // Presence targets come from the persisted friend graph.
                                        presence(&state, account_id, protocol).await?;
                                    } else if protocol == "InvitePartyReq" {
                                        if let Err(error) = crate::api::battle::party_messages::invite(&state, account_id, &request["GroupType"], &request["ReceiverIds"]).await {
                                            tracing::debug!(%error, account_id, "Party invitation rejected");
                                            response["Result"] = json!("Fail");
                                        }
                                    } else if super::duel::supported(protocol) {
                                        if let Err(error)=super::duel::send(&state,account_id,target,protocol,content).await {
                                            tracing::debug!(%error,protocol,account_id,"Duel message rejected");
                                            response["Result"]=json!("Fail");
                                        }
                                    } else if protocol == "GuildRaidOpen" {
                                        if announce_guild_raid(&state, account_id, &content).await.is_err() {
                                            response["Result"] = json!("Fail");
                                        }
                                    } else if crate::api::battle::party_messages::supported(protocol) {
                                        if let Err(error)=crate::api::battle::party_messages::send(&state,account_id,target,protocol,content).await {
                                            tracing::debug!(%error,protocol,account_id,"Party message rejected");
                                            response["Result"]=json!("Fail");
                                            if protocol=="PartyDeckHeroInfo" {
                                                let rejected:Value=serde_json::from_str(body).unwrap_or(Value::Null);
                                                state.chat.notify(account_id,account_id,"PartyDeckHeroCancel",json!({"MemberId":account_id,"HeroIndex":integer(&rejected["HeroIndex"]).unwrap_or(0),"DeckIndex":integer(&rejected["DeckIndex"]).unwrap_or(0),"Result":"DECK_CANCEL_FULL"}));
                                            }
                                        }
                                    } else if send_chat(&state, account_id, channel, target, protocol, content).await.is_err() {
                                        response["Result"] = json!("Fail");
                                    }
                                }
                                "ClearMessageReq" => {
                                    crate::db::query("DELETE FROM chat_messages WHERE protocol = 'WhisperChat' AND receiver_id = $1 AND sender_id = $2")
                                        .bind(account_id).bind(integer(&request["RemoveAccountId"]).unwrap_or(0)).execute(&state.db).await?;
                                }
                                _ => { response["Result"] = json!("Fail"); }
                            }
                        }
                        socket.write_all(&encode_packet(&response_name, &response)).await?;
                    }
                    // Bound the unfinished frame too. Check each logical frame,
                    // rather than rejecting valid frames coalesced in one read.
                    let limit = if account_id == 0 { MAX_LOGIN_FRAME } else { MAX_FRAME };
                    if incoming.len() > limit { anyhow::bail!("Chat frame too large"); }
                }
                Some(message) = receiver.recv() => {
                    if state.get_session(&session_key).is_none() { break; }
                    socket.write_all(&encode_packet("MessageNot", &message)).await?;
                }
            }
        }
        Ok(())
    }.await;
    state.chat.peers.remove(&id);
    if account_id > 0 && !state.chat.online(account_id) {
        let _ = crate::api::battle::party_messages::disconnected(&state,account_id).await;
        let _ = presence(&state, account_id, "Logout").await;
    }
    result
}

async fn presence(state: &AppState, account: i64, protocol: &str) -> Result<()> {
    if protocol == "Logout" && !state.chat.online(account) {
        crate::db::query("UPDATE accounts SET last_logout=$1 WHERE account_id=$2")
            .bind(state.server_time_str()).bind(account).execute(&state.db).await?;
    }
    let ids: Vec<i64> = crate::db::query_scalar("SELECT CASE WHEN account_id = $1 THEN friend_account_id ELSE account_id END FROM friends WHERE status = 'accepted' AND (account_id = $2 OR friend_account_id = $3)")
        .bind(account).bind(account).bind(account).fetch_all(&state.db).await?;
    for id in ids {
        state.chat.notify(id, account, protocol, json!({}));
    }
    let ids: Vec<i64> = crate::db::query_scalar("SELECT account_id FROM guild_members WHERE guild_id=(SELECT guild_id FROM guild_members WHERE account_id=$1) AND account_id!=$2")
        .bind(account).bind(account).fetch_all(&state.db).await?;
    for id in ids {
        state.chat.notify(id, account, if protocol == "Login" { "GuildLogin" } else { "GuildLogout" }, json!({}));
    }
    Ok(())
}

async fn sync_presence(state: &AppState, account: i64) -> Result<()> {
    let friends: Vec<i64> = crate::db::query_scalar("SELECT CASE WHEN account_id=$1 THEN friend_account_id ELSE account_id END FROM friends WHERE status='accepted' AND (account_id=$2 OR friend_account_id=$3)")
        .bind(account).bind(account).bind(account).fetch_all(&state.db).await?;
    for id in friends {
        state.chat.notify(account, id, if state.chat.online(id) { "Login" } else { "Logout" }, json!({}));
    }
    let members: Vec<i64> = crate::db::query_scalar("SELECT account_id FROM guild_members WHERE guild_id=(SELECT guild_id FROM guild_members WHERE account_id=$1) AND account_id!=$2")
        .bind(account).bind(account).fetch_all(&state.db).await?;
    for id in members {
        state.chat.notify(account, id, if state.chat.online(id) { "GuildLogin" } else { "GuildLogout" }, json!({}));
    }
    Ok(())
}

async fn guild(state: &AppState, account: i64) -> Result<i64> {
    Ok(
        crate::db::query_scalar("SELECT guild_id FROM guild_members WHERE account_id = $1")
            .bind(account)
            .fetch_optional(&state.reads)
            .await?
            .unwrap_or(0),
    )
}

async fn announce_guild_raid(state: &AppState, account: i64, content: &Value) -> Result<()> {
    let mut db = state.db.acquire().await?;
    let (guild_id, _) = super::guild::membership(&mut db, account).await?;
    let chapter = integer(&content["OpenedGuildRaidInfo"]["ChapterIndex"]).unwrap_or(0);
    let raid = super::warfare::raid_list(&mut db, state, guild_id).await?.into_iter()
        .find(|r| integer(&r["ChapterIndex"]) == Some(chapter) && integer(&r["IsOngoing"]) == Some(1))
        .ok_or_else(|| ServerError::InvalidRequest("No active guild raid".into()))?;
    let nick: String = crate::db::query_scalar("SELECT (CASE WHEN nick IS NULL OR nick = '' THEN nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = accounts.account_id), '') || nick END) FROM accounts WHERE account_id=$1")
        .bind(account).fetch_one(&mut *db).await?;
    drop(db);
    let message = notification(account, "Guild", &[], "GuildRaidOpen", json!({"Nick":nick,"OpenedGuildRaidInfo":raid}));
    let peers: Vec<_> = state.chat.peers.iter().map(|p| p.value().clone()).collect();
    for peer in peers {
        if guild(state, peer.account).await? == guild_id { let _ = peer.sender.try_send(message.clone()); }
    }
    Ok(())
}

pub(crate) async fn send_chat(
    state: &AppState,
    account: i64,
    channel: i32,
    target: i64,
    protocol: &str,
    mut content: Value,
) -> Result<Value> {
    if state.offline_mode {
        return Err(ServerError::InvalidRequest("Chat disabled in offline mode".into()));
    }
    let group = match protocol {
        "WorldChat" => "World",
        "ChannelChat" => "Channel",
        "GuildChat" => "Guild",
        "WhisperChat" => "None",
        "PartyChat" | "PartyMemberEmoti" => "Party",
        _ => return Err(ServerError::InvalidRequest("Unsupported chat type".into())),
    };
    let text = content["Chat"].as_str().unwrap_or("").trim();
    let emoticon = integer(&content["EmoticonIndex"]).unwrap_or(0);
    let callout = if protocol == "PartyMemberEmoti" {
        Some(match content["Emoti"].as_str() {
            Some("Attack") => "Attack",
            Some("Heal") => "Heal",
            Some("Cc") => "Cc",
            Some("Defense") => "Defense",
            _ => match integer(&content["Emoti"]) {
                Some(1) => "Attack", Some(2) => "Heal", Some(3) => "Cc", Some(4) => "Defense",
                _ => return Err(ServerError::InvalidRequest("Invalid battle callout".into())),
            },
        })
    } else { None };
    if !content.is_object()
        || (callout.is_none() && (text.chars().count() > MAX_TEXT
            || (text.is_empty() && emoticon <= 0)
            || text.chars().any(|c| c.is_control())))
    {
        return Err(ServerError::InvalidRequest("Invalid chat message".into()));
    }
    // Name-tag markers are server-owned: a pasted one must not fake a badge.
    let clean = crate::api::account::name_tag::strip_markers(text.to_string());
    let user = crate::db::query("SELECT (CASE WHEN a.nick IS NULL OR a.nick = '' THEN a.nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = a.account_id), '') || a.nick END) AS nick, u.avatar_hero_index, u.team_level FROM accounts a JOIN user_info u USING(account_id) WHERE a.account_id = $1 AND a.is_banned = 0")
        .bind(account).fetch_one(&state.db).await?;
    let guild_id = if group == "Guild" {
        guild(state, account).await?
    } else {
        0
    };
    if group == "Guild" && guild_id == 0 {
        return Err(ServerError::InvalidRequest("No guild".into()));
    }
    let target_name: Option<String> = if group == "None" {
        crate::db::query_scalar("SELECT (CASE WHEN nick IS NULL OR nick = '' THEN nick ELSE COALESCE((SELECT char(57504) || CAST(t.tag_id AS TEXT) || char(57505) FROM account_name_tags t WHERE t.account_id = accounts.account_id), '') || nick END) FROM accounts WHERE account_id = $1 AND is_banned = 0")
            .bind(target)
            .fetch_optional(&state.db)
            .await?
    } else {
        None
    };
    if group == "None" && (target_name.is_none() || target == account) {
        return Err(ServerError::InvalidRequest("Invalid recipient".into()));
    }
    // Identity, timing and privileges are always server-owned.
    if let Some(callout) = callout {
        // Native battle buttons emit a distinct protocol, rather than text or
        // sticker chat. Keep its identity and destination server-owned too.
        content = json!({"ChatType":"Party","Emoti":callout,"ReceiverId":0,"ReceiverName":""});
    } else {
        content["Chat"] = json!(clean);
        content["AdminLevel"] = json!(0);
        content["ChatIconList"] = json!([]);
        content["SendTime"] = json!(state.server_time_str());
    }
    content["SenderName"] = json!(user.get::<String, _>("nick"));
    content["SenderAvatarIndex"] = json!(user.get::<i32, _>("avatar_hero_index"));
    content["SenderTeamLevel"] = json!(user.get::<i32, _>("team_level"));
    content["ReceiverId"] = json!(if group == "None" { target } else { 0 });
    content["ReceiverName"] = json!(target_name.unwrap_or_default());
    let mut tx = crate::database::begin(&state.db).await?;
    crate::postgres::lock_account(&mut *tx, account).await?;
    // Native SendToParty uses GroupType=None and a client-supplied receiver
    // list. Resolve the actual party here, including the sender's local echo.
    let party = if group == "Party" {
        let room: i64 = crate::db::query_scalar("SELECT r.id FROM battle_rooms r JOIN battle_room_members m ON m.room=r.id WHERE m.account=$1")
            .bind(account).fetch_optional(&mut *tx).await?
            .ok_or_else(||ServerError::InvalidRequest("No party".into()))?;
        let members: Vec<i64> = crate::db::query_scalar("SELECT account FROM battle_room_members WHERE room=$1 ORDER BY joined,account")
            .bind(room).fetch_all(&mut *tx).await?;
        Some((room,members))
    } else { None };
    let links = match content.get("LinkedItem") {
        None | Some(Value::Null) => vec![],
        Some(Value::Array(v)) if v.len() <= 5 => v.clone(),
        _ => return Err(ServerError::InvalidRequest("Invalid equipment links".into())),
    };
    let mut verified = Vec::new();
    for link in links {
        let slot = integer(&link["EquipItemInfo"]["SlotIndex"]).unwrap_or(0);
        let eq = crate::api::extensions::equip(&mut tx, account, slot).await?;
        // Client-supplied stats and item identity are replaced by owned equipment.
        // Chat recipients cannot resolve the sender's account-wide soul list.
        // Embed the attached soul in the snapshot so the native inspector keeps
        // the liberated name, advancement frame and reinforcement badge.
        let mut soul = crate::api::extensions::get(&mut tx, account, "soul", slot).await?;
        if !soul.is_null() {
            crate::api::extensions::refresh_soul_weapon_stats(state, std::slice::from_mut(&mut soul))?;
        }
        let mut eq = json!(eq);
        eq["SoulWeaponInfo"] = soul;
        verified.push(json!({"MaxEquipLevel":0,"EquipItemInfo":eq}));
    }
    if callout.is_none() {content["LinkedItem"] = json!(verified);}
    let recent: i64 = crate::db::query_scalar("SELECT COUNT(*) FROM chat_messages WHERE sender_id = $1 AND created_at > datetime('now', '-2 seconds')")
        .bind(account).fetch_one(&mut *tx).await?;
    if recent >= 3 {
        return Err(ServerError::InvalidRequest("Chat rate limit".into()));
    }
    crate::db::query("INSERT INTO chat_messages (sender_id, group_type, channel, guild_id, receiver_id, protocol, content) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(account).bind(group).bind(channel).bind(guild_id).bind(party.as_ref().map(|(room,_)|*room).unwrap_or(if group == "None" { target } else { 0 })).bind(protocol).bind(content.to_string()).execute(&mut *tx).await?;
    crate::db::query("DELETE FROM chat_messages WHERE message_id IN (SELECT message_id FROM chat_messages ORDER BY message_id DESC LIMIT -1 OFFSET 10000)").execute(&mut *tx).await?;
    tx.commit().await?;
    let targets = [target];
    let message = notification(
        account,
        if group == "Party" { "None" } else { group },
        if let Some((_,members))=&party { members } else if group == "None" { &targets } else { &[] },
        protocol,
        content,
    );
    let peers: Vec<_> = state.chat.peers.iter().map(|p| p.value().clone()).collect();
    for peer in peers {
        let deliver = match group {
            "World" => true,
            "Channel" => peer.channel.load(Ordering::Relaxed) == channel,
            "Guild" => guild(state, peer.account).await? == guild_id,
            "Party" => party.as_ref().is_some_and(|(_,members)|members.contains(&peer.account)),
            _ => peer.account == target || peer.account == account,
        };
        if deliver {
            let _ = peer.sender.try_send(message.clone());
        }
    }
    Ok(message)
}

/// SPRK smart bots: store a Guild chat line from a bot like a member's own, with
/// the send time `at` (`YYYY-MM-DD HH:MM:SS`). Returns the packet to hand to
/// `push_guild` once the transaction is committed.
pub(crate) async fn bot_guild_line(db: &mut crate::database::DbConn, sender: i64, guild_id: i64, text: &str, at: &str) -> Result<Value> {
    let user = crate::db::query("SELECT a.nick, u.avatar_hero_index, u.team_level FROM accounts a JOIN user_info u USING(account_id) WHERE a.account_id = $1")
        .bind(sender).fetch_one(&mut *db).await?;
    let content = json!({"Chat": text, "AdminLevel": 0, "ChatIconList": [], "SendTime": at, "LinkedItem": [],
        "SenderName": user.get::<String, _>("nick"), "SenderAvatarIndex": user.get::<i32, _>("avatar_hero_index"),
        "SenderTeamLevel": user.get::<i32, _>("team_level"), "ReceiverId": 0, "ReceiverName": ""});
    crate::db::query("INSERT INTO chat_messages (sender_id, group_type, channel, guild_id, receiver_id, protocol, content, created_at) VALUES ($1, 'Guild', 1, $2, 0, 'GuildChat', $3, $4)")
        .bind(sender).bind(guild_id).bind(content.to_string()).bind(at).execute(&mut *db).await?;
    Ok(notification(sender, "Guild", &[], "GuildChat", content))
}

/// Hand a bot's Guild chat packet to the guild members that are connected now.
pub(crate) async fn push_guild(state: &AppState, guild_id: i64, message: &Value) {
    let peers: Vec<_> = state.chat.peers.iter().map(|p| p.value().clone()).collect();
    for peer in peers {
        if guild(state, peer.account).await.is_ok_and(|g| g == guild_id) {
            let _ = peer.sender.try_send(message.clone());
        }
    }
}

async fn history(state: &AppState, account: i64, channel: i32, limit: i64) -> Result<Value> {
    let guild_id = guild(state, account).await?;
    let rows = crate::db::query("SELECT * FROM (SELECT * FROM chat_messages WHERE group_type = 'World' OR (group_type = 'Channel' AND channel = $1) OR (group_type = 'Guild' AND guild_id = $2 AND guild_id > 0) OR (protocol = 'WhisperChat' AND (sender_id = $3 OR receiver_id = $4)) ORDER BY message_id DESC LIMIT $5) ORDER BY message_id")
        .bind(channel).bind(guild_id).bind(account).bind(account).bind(limit.clamp(1,100)).fetch_all(&state.reads).await?;
    let mut result = json!({"BaseResult": "Success", "Result": "Success", "WorldChats": [], "GuildChats": [], "WhisperChats": []});
    for row in rows {
        let group: String = row.get("group_type");
        let key = match group.as_str() {
            "Guild" => "GuildChats",
            "None" => "WhisperChats",
            _ => "WorldChats",
        };
        let target: i64 = row.get("receiver_id");
        let content: Value = serde_json::from_str(row.get::<String, _>("content").as_str())
            .map_err(|e| ServerError::Internal(e.to_string()))?;
        let targets = [target];
        let message = notification(
            row.get("sender_id"),
            &group,
            if target > 0 { &targets } else { &[] },
            &row.get::<String, _>("protocol"),
            content,
        );
        result[key].as_array_mut().unwrap().push(message);
    }
    Ok(result)
}

pub async fn get_chat_info(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    Request::parse(&body)?.account(&state)?;
    Ok(Json(
        json!({"BaseResult":"Success", "Result":"Success", "ChatServerAddress":state.chat.address, "ChatServerPort":state.chat.port, "ChannelId":1}),
    ))
}
async fn http_send(state: AppState, body: Bytes, protocol: &str) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let account = req.account(&state)?;
    let links: Value = if req.text("LinkedItem").is_empty() {json!([])} else {serde_json::from_str(req.text("LinkedItem")).map_err(|_|ServerError::InvalidRequest("Invalid equipment links".into()))?};
    let content = json!({"Chat": req.text("Chat"), "EmoticonIndex": req.number("EmoticonIndex",0)?,"LinkedItem":links});
    let message = send_chat(
        &state,
        account,
        req.number("ChannelId", 1)?.clamp(1, MAX_CHANNEL) as i32,
        req.number("ReceiverId", 0)?,
        protocol,
        content,
    )
    .await?;
    Ok(Json(
        json!({"BaseResult":"Success", "Result":"Success", "Message":message}),
    ))
}
pub async fn send_world_chat(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    http_send(state, body, "WorldChat").await
}
pub async fn send_whisper(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    http_send(state, body, "WhisperChat").await
}
pub async fn send_guild_chat(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    http_send(state, body, "GuildChat").await
}
pub async fn get_recent_chats(State(state): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let req = Request::parse(&body)?;
    let account = req.account(&state)?;
    Ok(Json(
        history(
            &state,
            account,
            req.number("ChannelId", 1)?.clamp(1, MAX_CHANNEL) as i32,
            req.number("MaxCount", 50)?,
        )
        .await?,
    ))
}
