-- SQLite schema converted from server/migrations/0001..0018 (92 tables + 19 indexes).
-- Generated for SPRK SQLite backend (Prompt F2).

CREATE TABLE accounts (
    account_id INTEGER PRIMARY KEY AUTOINCREMENT,
    login_id TEXT NOT NULL UNIQUE,
    login_method INTEGER NOT NULL DEFAULT 0,
    device_id TEXT,
    nick TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    last_login TEXT,
    session_key TEXT,
    aes_key TEXT,
    country_code TEXT DEFAULT 'US',
    is_banned INTEGER NOT NULL DEFAULT 0,
    last_logout TEXT
);

CREATE TABLE user_info (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(account_id),
    gold INTEGER NOT NULL DEFAULT 0,
    gem INTEGER NOT NULL DEFAULT 0,
    pay_gem INTEGER NOT NULL DEFAULT 0,
    pvp_coin INTEGER NOT NULL DEFAULT 0,
    stamina INTEGER NOT NULL DEFAULT 200,
    stamina_recharge_time INTEGER NOT NULL DEFAULT 0,
    team_level INTEGER NOT NULL DEFAULT 1,
    team_exp INTEGER NOT NULL DEFAULT 0,
    sword INTEGER NOT NULL DEFAULT 5,
    sword_recharge_time INTEGER NOT NULL DEFAULT 0,
    sword2 INTEGER NOT NULL DEFAULT 0,
    avatar_hero_index INTEGER NOT NULL DEFAULT 0,
    royal_point INTEGER NOT NULL DEFAULT 0,
    raid_point INTEGER NOT NULL DEFAULT 0,
    mileage INTEGER NOT NULL DEFAULT 0,
    friendship_point INTEGER NOT NULL DEFAULT 0,
    guild_raid_ticket INTEGER NOT NULL DEFAULT 0,
    world_boss_ticket INTEGER NOT NULL DEFAULT 0,
    event_dungeon_point INTEGER NOT NULL DEFAULT 0,
    CONSTRAINT user_info_currency_nonnegative CHECK (
        gold >= 0 AND gem >= 0 AND pay_gem >= 0 AND pvp_coin >= 0 AND stamina >= 0
        AND sword >= 0 AND sword2 >= 0 AND royal_point >= 0 AND raid_point >= 0
        AND event_dungeon_point >= 0 AND mileage >= 0 AND friendship_point >= 0
        AND guild_raid_ticket >= 0 AND world_boss_ticket >= 0),
    CONSTRAINT user_info_gem_total_fits CHECK (gem <= 9223372036854775807 - pay_gem)
);

CREATE TABLE heroes (
    unique_hero_id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    hero_id INTEGER NOT NULL,
    hero_index INTEGER NOT NULL,
    star INTEGER NOT NULL DEFAULT 2,
    level INTEGER NOT NULL DEFAULT 1,
    exp INTEGER NOT NULL DEFAULT 0,
    transcend INTEGER NOT NULL DEFAULT 0,
    awakened INTEGER NOT NULL DEFAULT 0,
    skill_level_1 INTEGER NOT NULL DEFAULT 1,
    skill_level_2 INTEGER NOT NULL DEFAULT 1,
    skill_level_3 INTEGER NOT NULL DEFAULT 1,
    skill_level_4 INTEGER NOT NULL DEFAULT 1,
    unique_weapon_id INTEGER NOT NULL DEFAULT 0,
    closeness INTEGER NOT NULL DEFAULT 0,
    is_bookmarked INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_1 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_2 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_3 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_4 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_5 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_6 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_7 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_8 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_9 INTEGER NOT NULL DEFAULT 0,
    equip_item_slot_index_10 INTEGER NOT NULL DEFAULT 0,
    UNIQUE (account_id, hero_id)
);

CREATE INDEX heroes_account_index ON heroes (account_id, hero_index);

CREATE TABLE equip_items (
    slot_index INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    item_index INTEGER NOT NULL,
    star INTEGER NOT NULL DEFAULT 0,
    level INTEGER NOT NULL DEFAULT 0,
    exp INTEGER NOT NULL DEFAULT 0,
    option_index_1 INTEGER NOT NULL DEFAULT 0,
    option_step_1 INTEGER NOT NULL DEFAULT 0,
    option_index_2 INTEGER NOT NULL DEFAULT 0,
    option_step_2 INTEGER NOT NULL DEFAULT 0,
    option_index_3 INTEGER NOT NULL DEFAULT 0,
    option_step_3 INTEGER NOT NULL DEFAULT 0,
    option_index_4 INTEGER NOT NULL DEFAULT 0,
    option_step_4 INTEGER NOT NULL DEFAULT 0,
    rune_slot_count INTEGER NOT NULL DEFAULT 0,
    rune_item_index_1 INTEGER NOT NULL DEFAULT 0,
    rune_item_index_2 INTEGER NOT NULL DEFAULT 0,
    rune_item_index_3 INTEGER NOT NULL DEFAULT 0,
    created_time TEXT NOT NULL DEFAULT (datetime('now')),
    upgrade_star_fail_bonus INTEGER NOT NULL DEFAULT 0,
    locked INTEGER NOT NULL DEFAULT 0,
    inventory_type INTEGER NOT NULL DEFAULT 0,
    identified INTEGER NOT NULL DEFAULT 1,
    option_renew_count_1 INTEGER NOT NULL DEFAULT 0,
    is_renewed_option_1 INTEGER NOT NULL DEFAULT 0,
    option_renew_count_2 INTEGER NOT NULL DEFAULT 0,
    is_renewed_option_2 INTEGER NOT NULL DEFAULT 0,
    option_renew_count_3 INTEGER NOT NULL DEFAULT 0,
    is_renewed_option_3 INTEGER NOT NULL DEFAULT 0,
    option_renew_count_4 INTEGER NOT NULL DEFAULT 0,
    is_renewed_option_4 INTEGER NOT NULL DEFAULT 0,
    apply_rune_page INTEGER NOT NULL DEFAULT 0,
    enchant_option_index_1 INTEGER NOT NULL DEFAULT 0,
    enchant_option_index_2 INTEGER NOT NULL DEFAULT 0,
    enchant_option_index_3 INTEGER NOT NULL DEFAULT 0,
    enchant_option_step_1 INTEGER NOT NULL DEFAULT 0,
    enchant_option_step_2 INTEGER NOT NULL DEFAULT 0,
    enchant_option_step_3 INTEGER NOT NULL DEFAULT 0,
    extra_option_index_1 INTEGER NOT NULL DEFAULT 0,
    extra_option_index_2 INTEGER NOT NULL DEFAULT 0,
    extra_option_renew_count_1 INTEGER NOT NULL DEFAULT 0,
    extra_option_renew_count_2 INTEGER NOT NULL DEFAULT 0,
    extra_option_step_1 INTEGER NOT NULL DEFAULT 0,
    extra_option_step_2 INTEGER NOT NULL DEFAULT 0,
    is_renewed_extra_option_1 INTEGER NOT NULL DEFAULT 0,
    is_renewed_extra_option_2 INTEGER NOT NULL DEFAULT 0,
    is_renewed_option_5 INTEGER NOT NULL DEFAULT 0,
    option_index_5 INTEGER NOT NULL DEFAULT 0,
    option_renew_count_5 INTEGER NOT NULL DEFAULT 0,
    option_step_5 INTEGER NOT NULL DEFAULT 0,
    renew_enchant_option_slot_index INTEGER NOT NULL DEFAULT 0,
    punishment_rune_option TEXT
);

CREATE INDEX equip_account_inventory ON equip_items (account_id, inventory_type, slot_index);

CREATE TABLE items (
    item_id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    item_index INTEGER NOT NULL,
    count INTEGER NOT NULL DEFAULT 1,
    locked INTEGER NOT NULL DEFAULT 0,
    created_time TEXT,
    UNIQUE (account_id, item_index)
);

CREATE TABLE guilds (
    guild_id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    notice TEXT,
    level INTEGER NOT NULL DEFAULT 1,
    exp INTEGER NOT NULL DEFAULT 0,
    master_account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    member_count INTEGER NOT NULL DEFAULT 1,
    max_members INTEGER NOT NULL DEFAULT 30,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE guild_members (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL UNIQUE REFERENCES accounts(account_id),
    guild_id INTEGER NOT NULL REFERENCES guilds(guild_id),
    role INTEGER NOT NULL DEFAULT 0,
    contribution INTEGER NOT NULL DEFAULT 0,
    joined_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE mails (
    mail_id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    sender TEXT NOT NULL DEFAULT 'System',
    title TEXT NOT NULL,
    content TEXT,
    reward_gold INTEGER DEFAULT 0,
    reward_gem INTEGER DEFAULT 0,
    reward_items TEXT,
    is_read INTEGER NOT NULL DEFAULT 0,
    is_received INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    expires_at TEXT,
    read_time TEXT,
    received_time TEXT,
    opens_at TEXT,
    reward_stamina INTEGER NOT NULL DEFAULT 0,
    reward_equipment TEXT,
    global_id INTEGER,
    receipt TEXT,
    reward_currencies TEXT
);

CREATE INDEX mail_inbox ON mails (account_id, is_received, mail_id);

CREATE TABLE friends (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    friend_account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    status TEXT NOT NULL DEFAULT 'pending',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (account_id, friend_account_id)
);

CREATE INDEX friends_incoming ON friends (friend_account_id, status);

CREATE TABLE campaign_progress (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    chapter_id INTEGER NOT NULL,
    dungeon_id INTEGER NOT NULL,
    clear_count INTEGER NOT NULL DEFAULT 0,
    best_star INTEGER NOT NULL DEFAULT 0,
    is_unlocked INTEGER NOT NULL DEFAULT 0,
    completed_time TEXT,
    UNIQUE (account_id, chapter_id, dungeon_id)
);

CREATE TABLE tutorial_progress (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    tutorial_index INTEGER NOT NULL,
    is_completed INTEGER NOT NULL DEFAULT 0,
    completed_time TEXT,
    completion_response TEXT,
    UNIQUE (account_id, tutorial_index)
);

CREATE TABLE tutorial_settings (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(account_id),
    is_skipped INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE attendance (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(account_id),
    current_day INTEGER NOT NULL DEFAULT 0,
    total_days INTEGER NOT NULL DEFAULT 0,
    last_attendance TEXT NOT NULL DEFAULT ''
);

CREATE TABLE achievements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    achievement_id INTEGER NOT NULL,
    category INTEGER NOT NULL DEFAULT 0,
    current_value INTEGER NOT NULL DEFAULT 0,
    target_value INTEGER NOT NULL DEFAULT 0,
    is_completed INTEGER NOT NULL DEFAULT 0,
    is_rewarded INTEGER NOT NULL DEFAULT 0,
    UNIQUE (account_id, achievement_id)
);

CREATE TABLE sessions (
    session_id TEXT PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    aes_key TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    last_activity TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE hero_friendly_state (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    hero_index INTEGER NOT NULL,
    friendly_point INTEGER NOT NULL DEFAULT 0,
    step INTEGER NOT NULL DEFAULT 0,
    action_reset_count INTEGER NOT NULL DEFAULT 0,
    last_greeting_time TEXT,
    last_conversation_time TEXT,
    last_gift_time TEXT,
    is_lock INTEGER NOT NULL DEFAULT 0,
    selected_time TEXT,
    visit_period INTEGER NOT NULL DEFAULT 0,
    UNIQUE (account_id, hero_index)
);

CREATE TABLE hero_friendly_info (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(account_id),
    hero_index INTEGER NOT NULL DEFAULT 0,
    selected_hero_index INTEGER NOT NULL DEFAULT 0,
    friendly_point INTEGER NOT NULL DEFAULT 0,
    last_greeting_time TEXT,
    last_conversation_time TEXT,
    last_gift_time TEXT,
    selected_time TEXT,
    -- Comma-separated hero indices ("19,28,31"), not JSON.
    selected_hero_indices TEXT,
    last_roulette_time TEXT
);

CREATE TABLE hero_inn_roulette_spins (
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    spin_date TEXT NOT NULL,
    spin_count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, spin_date)
);

CREATE TABLE inventory (
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    item_code INTEGER NOT NULL,
    count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, item_code)
);

CREATE TABLE shop_purchases (
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    shop_index INTEGER NOT NULL,
    item_index INTEGER NOT NULL,
    purchase_count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, shop_index, item_index)
);

CREATE TABLE friend_points (
    account_id INTEGER NOT NULL,
    friend_id INTEGER NOT NULL,
    last_send_time TEXT,
    last_recv_time TEXT,
    PRIMARY KEY (account_id, friend_id)
);

CREATE TABLE friend_daily (
    account_id INTEGER PRIMARY KEY,
    day TEXT NOT NULL,
    points INTEGER NOT NULL DEFAULT 0,
    removed INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE global_mails (
    global_id INTEGER PRIMARY KEY AUTOINCREMENT,
    sender TEXT NOT NULL DEFAULT 'System',
    title TEXT NOT NULL,
    content TEXT NOT NULL DEFAULT '',
    reward_gold INTEGER NOT NULL DEFAULT 0,
    reward_gem INTEGER NOT NULL DEFAULT 0,
    reward_items TEXT,
    reward_stamina INTEGER NOT NULL DEFAULT 0,
    reward_equipment TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    expires_at TEXT,
    opens_at TEXT
);

CREATE TABLE global_mail_deliveries (
    account_id INTEGER NOT NULL,
    global_id INTEGER NOT NULL,
    mail_id INTEGER NOT NULL,
    PRIMARY KEY (account_id, global_id)
);

CREATE TABLE chat_messages (
    message_id INTEGER PRIMARY KEY AUTOINCREMENT,
    sender_id INTEGER NOT NULL,
    group_type TEXT NOT NULL,
    channel INTEGER NOT NULL DEFAULT 1,
    guild_id INTEGER NOT NULL DEFAULT 0,
    receiver_id INTEGER NOT NULL DEFAULT 0,
    protocol TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX chat_channel_history ON chat_messages (group_type, channel, message_id);

CREATE INDEX chat_whisper_history ON chat_messages (receiver_id, sender_id, message_id);

CREATE TABLE mail_notifications (
    mail_id INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL,
    is_global INTEGER NOT NULL
);

CREATE TABLE inventory_settings (
    account_id INTEGER PRIMARY KEY,
    inventory_extend INTEGER NOT NULL DEFAULT 0,
    chest_extend INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE inventory_ticket_redemptions (
    account_id INTEGER NOT NULL,
    token TEXT NOT NULL,
    request TEXT NOT NULL,
    response TEXT NOT NULL,
    PRIMARY KEY (account_id, token)
);

CREATE TABLE craft_slots (
    account_id INTEGER NOT NULL,
    slot_index INTEGER NOT NULL,
    craft_index INTEGER NOT NULL DEFAULT 0,
    item_index INTEGER NOT NULL DEFAULT 0,
    item_count INTEGER NOT NULL DEFAULT 0,
    complete_time INTEGER NOT NULL DEFAULT 0,
    paid_gold INTEGER NOT NULL DEFAULT 0,
    materials TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (account_id, slot_index)
);

CREATE TABLE item_boosters (
    account_id INTEGER NOT NULL,
    item_index INTEGER NOT NULL,
    start_time TEXT NOT NULL,
    end_time TEXT NOT NULL,
    PRIMARY KEY (account_id, item_index)
);

CREATE TABLE hero_presets (
    account_id INTEGER NOT NULL,
    storage_key TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    data TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (account_id, storage_key)
);

CREATE TABLE hero_details (
    account_id INTEGER NOT NULL,
    hero_index INTEGER NOT NULL,
    data TEXT NOT NULL DEFAULT '{}',
    PRIMARY KEY (account_id, hero_index)
);

CREATE TABLE costumes (
    account_id INTEGER NOT NULL,
    costume_index INTEGER NOT NULL,
    created_time TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (account_id, costume_index)
);

CREATE TABLE costume_presets (
    account_id INTEGER NOT NULL,
    hero_index INTEGER NOT NULL,
    slot_index INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (account_id, hero_index, slot_index)
);

CREATE TABLE lobby_appearance (
    account_id INTEGER PRIMARY KEY,
    avatar_hero_index INTEGER NOT NULL,
    costume_index INTEGER NOT NULL,
    hair_costume_index INTEGER NOT NULL,
    weapon_costume_index INTEGER NOT NULL,
    hide_unique_weapon INTEGER NOT NULL,
    snapshot TEXT
);

CREATE TABLE shop_stock (
    account_id INTEGER NOT NULL,
    shop_index INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    restock_time INTEGER NOT NULL DEFAULT 0,
    restock_count INTEGER NOT NULL DEFAULT 0,
    stock TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (account_id, shop_index)
);

CREATE TABLE shop_purchase_ledger (
    account_id INTEGER NOT NULL,
    shop_index INTEGER NOT NULL,
    item_index INTEGER NOT NULL,
    period TEXT NOT NULL,
    purchased INTEGER NOT NULL DEFAULT 0,
    purchased_time INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, shop_index, item_index, period)
);

CREATE TABLE credentials (
    username TEXT PRIMARY KEY,
    login_id TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE auth_tickets (
    token_hash TEXT PRIMARY KEY,
    login_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX auth_ticket_expiry ON auth_tickets (expires_at);

CREATE TABLE account_claims (
    code_hash TEXT PRIMARY KEY,
    login_id TEXT NOT NULL UNIQUE,
    expires_at INTEGER NOT NULL
);

CREATE TABLE auth_attempts (
    username TEXT PRIMARY KEY,
    attempts INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE TABLE coupon_redemptions (
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    code TEXT NOT NULL,
    mail_id INTEGER NOT NULL,
    redeemed_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (account_id, code)
);

CREATE TABLE client_storage_reports (
    account_id INTEGER NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    installation TEXT NOT NULL,
    schema_version INTEGER NOT NULL,
    source_present INTEGER NOT NULL,
    files_copied INTEGER NOT NULL,
    preferences_copied INTEGER NOT NULL,
    first_seen TEXT NOT NULL DEFAULT (datetime('now')),
    last_seen TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (account_id, installation)
);

CREATE TABLE mission_category_seen (
    account_id INTEGER NOT NULL,
    main_category INTEGER NOT NULL,
    sub_category INTEGER NOT NULL,
    PRIMARY KEY (account_id, main_category, sub_category)
);

CREATE TABLE progression_claims (
    account_id INTEGER NOT NULL,
    family TEXT NOT NULL,
    idx INTEGER NOT NULL,
    step INTEGER NOT NULL DEFAULT 1,
    period TEXT NOT NULL DEFAULT 'all',
    claimed_time TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (account_id, family, idx, step, period)
);

CREATE TABLE progression_metrics (
    account_id INTEGER NOT NULL,
    day TEXT NOT NULL,
    kind TEXT NOT NULL,
    arg INTEGER NOT NULL DEFAULT 0,
    arg2 INTEGER NOT NULL DEFAULT 0,
    value INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, day, kind, arg, arg2)
);

CREATE TABLE progression_login (
    account_id INTEGER PRIMARY KEY,
    days INTEGER NOT NULL DEFAULT 0,
    last_day TEXT NOT NULL DEFAULT ''
);

CREATE TABLE attendance_calendar_state (
    account_id INTEGER NOT NULL,
    idx INTEGER NOT NULL,
    claims INTEGER NOT NULL DEFAULT 0,
    last_day TEXT NOT NULL DEFAULT '',
    completed_time TEXT,
    PRIMARY KEY (account_id, idx)
);

CREATE TABLE progression_entitlements (
    account_id INTEGER NOT NULL,
    product_index INTEGER NOT NULL,
    created_time TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (account_id, product_index)
);

CREATE TABLE progression_world_events (
    account_id INTEGER NOT NULL,
    chapter INTEGER NOT NULL,
    dungeon INTEGER NOT NULL,
    event INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (account_id, chapter, dungeon, event)
);

CREATE TABLE progression_main_quest (
    account_id INTEGER PRIMARY KEY,
    step INTEGER NOT NULL DEFAULT 0,
    progress INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE play_record_values (
    account_id INTEGER NOT NULL,
    kind TEXT NOT NULL,
    idx INTEGER NOT NULL DEFAULT 0,
    value INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, kind, idx)
);

CREATE TABLE arena_history_archive (
    account INTEGER NOT NULL,
    kind INTEGER NOT NULL,
    day TEXT NOT NULL,
    matches INTEGER NOT NULL,
    wins INTEGER NOT NULL,
    best_streak INTEGER NOT NULL,
    best_tier INTEGER NOT NULL,
    PRIMARY KEY (account, kind, day)
);

CREATE TABLE equipment_pending (
    account_id INTEGER NOT NULL,
    slot_index INTEGER NOT NULL REFERENCES equip_items(slot_index) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (account_id, slot_index, kind)
);

CREATE TABLE extension_state (
    account_id INTEGER NOT NULL,
    kind TEXT NOT NULL,
    idx INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (account_id, kind, idx)
);

CREATE TABLE challenge_results (
    season INTEGER NOT NULL,
    challenge INTEGER NOT NULL,
    account INTEGER NOT NULL,
    score INTEGER NOT NULL,
    battle_time INTEGER NOT NULL,
    current_score INTEGER NOT NULL,
    "current_time" INTEGER NOT NULL,
    PRIMARY KEY (season, challenge, account)
);

CREATE TABLE challenge_teams (
    season INTEGER NOT NULL,
    challenge INTEGER NOT NULL,
    -- JSON array of account IDs; part of the key.
    team TEXT NOT NULL,
    score INTEGER NOT NULL,
    battle_time INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (season, challenge, team)
);

CREATE TABLE battle_state (
    account INTEGER NOT NULL,
    kind TEXT NOT NULL,
    idx INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (account, kind, idx)
);

CREATE INDEX battle_state_dispatch_pending ON battle_state (account, idx)
    WHERE kind = 'dispatch'
      AND json_extract(data, '$.SimulationVersion') IN (1, 2)
      AND json_extract(data, '$.State') NOT IN ('Complete', 'Cancel')
      AND COALESCE(json_array_length(data, '$.SimulationResults'), 0) < json_extract(data, '$.RepeatCount');

CREATE TABLE battle_runs (
    account INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL,
    started INTEGER NOT NULL,
    completed INTEGER NOT NULL DEFAULT 0,
    entry TEXT NOT NULL,
    begin_response TEXT NOT NULL
);

CREATE TABLE battle_rooms (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    family TEXT NOT NULL,
    master INTEGER NOT NULL,
    data TEXT NOT NULL,
    updated INTEGER NOT NULL
);

CREATE TABLE battle_room_members (
    account INTEGER PRIMARY KEY,
    room INTEGER NOT NULL REFERENCES battle_rooms(id) ON DELETE CASCADE,
    joined INTEGER NOT NULL,
    updated INTEGER NOT NULL
);

CREATE TABLE battle_scores (
    family TEXT NOT NULL,
    boss INTEGER NOT NULL,
    season INTEGER NOT NULL,
    account INTEGER NOT NULL,
    day TEXT NOT NULL,
    score INTEGER NOT NULL,
    battle_time INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (family, boss, season, account, day)
);

CREATE TABLE battle_reward_claims (
    account INTEGER NOT NULL,
    kind TEXT NOT NULL,
    idx INTEGER NOT NULL,
    period TEXT NOT NULL,
    PRIMARY KEY (account, kind, idx, period)
);

CREATE TABLE battle_currencies (
    account INTEGER NOT NULL,
    kind TEXT NOT NULL,
    value INTEGER NOT NULL DEFAULT 0 CONSTRAINT battle_currencies_nonnegative CHECK (value >= 0),
    PRIMARY KEY (account, kind)
);

CREATE TABLE eclipse_run_ids (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account INTEGER NOT NULL
);

CREATE TABLE battle_entry_holds (
    account INTEGER NOT NULL,
    owner TEXT NOT NULL,
    family TEXT NOT NULL,
    kind INTEGER NOT NULL,
    amount INTEGER NOT NULL CHECK (amount > 0),
    expires INTEGER NOT NULL,
    PRIMARY KEY (account, owner, family, kind)
);

CREATE TABLE world_boss_legacy_scores (
    boss INTEGER NOT NULL,
    season INTEGER NOT NULL,
    account INTEGER NOT NULL,
    day TEXT NOT NULL,
    score INTEGER NOT NULL,
    battle_time INTEGER NOT NULL,
    PRIMARY KEY (boss, season, account, day)
);

CREATE TABLE community_state (
    owner INTEGER NOT NULL,
    kind TEXT NOT NULL,
    idx INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (owner, kind, idx)
);

CREATE TABLE community_claims (
    account INTEGER NOT NULL,
    kind TEXT NOT NULL,
    target INTEGER NOT NULL,
    period TEXT NOT NULL,
    PRIMARY KEY (account, kind, target, period)
);

CREATE TABLE guild_requests (
    account INTEGER NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds(guild_id) ON DELETE CASCADE,
    created INTEGER NOT NULL,
    PRIMARY KEY (account, guild_id)
);

CREATE TABLE arena_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account INTEGER NOT NULL,
    kind INTEGER NOT NULL,
    started INTEGER NOT NULL,
    status TEXT NOT NULL,
    data TEXT NOT NULL,
    mission_summary TEXT,
    season INTEGER,
    nonduel INTEGER,
    squad INTEGER,
    last_poll INTEGER
);

CREATE UNIQUE INDEX arena_active_account ON arena_runs (account) WHERE status IN ('waiting', 'battle');

CREATE INDEX arena_completed_squad ON arena_runs (account, kind, season, id DESC) WHERE status = 'complete';

CREATE INDEX arena_mission_history ON arena_runs (account, status, id, kind, started, mission_summary) WHERE status = 'complete';

CREATE INDEX arena_online_match_status ON arena_runs (json_extract(data, '$.OnlineMatchUid'), status)
    WHERE json_extract(data, '$.OnlineMatchUid') IS NOT NULL;

CREATE INDEX arena_retention ON arena_runs (account, kind, id, status, season, nonduel, squad);

CREATE INDEX arena_waiting_queue ON arena_runs (kind, started) WHERE status = 'waiting';

CREATE TABLE arena_snapshots (
    run INTEGER PRIMARY KEY,
    data TEXT NOT NULL
);

CREATE TABLE arena_scores (
    account INTEGER NOT NULL,
    kind INTEGER NOT NULL,
    season INTEGER NOT NULL,
    score INTEGER NOT NULL,
    wins INTEGER NOT NULL DEFAULT 0,
    losses INTEGER NOT NULL DEFAULT 0,
    data TEXT NOT NULL DEFAULT '{}',
    PRIMARY KEY (account, kind, season)
);

CREATE TABLE guild_battle_scores (
    guild_id INTEGER NOT NULL,
    account INTEGER NOT NULL,
    kind TEXT NOT NULL,
    season INTEGER NOT NULL,
    stage INTEGER NOT NULL,
    score INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (guild_id, account, kind, season, stage)
);

CREATE INDEX guild_battle_scores_account_kind ON guild_battle_scores (account, kind);

CREATE TABLE guild_arena_decks (
    guild_id INTEGER NOT NULL,
    account INTEGER NOT NULL,
    season INTEGER NOT NULL,
    deck INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (account, season, deck)
);

CREATE TABLE friendly_duels (
    group_id INTEGER PRIMARY KEY,
    requester INTEGER NOT NULL,
    opponent INTEGER NOT NULL,
    status TEXT NOT NULL,
    expires INTEGER NOT NULL
);

CREATE TABLE guild_arena_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    guild_id INTEGER NOT NULL,
    enemy_guild INTEGER NOT NULL,
    account INTEGER NOT NULL,
    enemy INTEGER NOT NULL,
    season INTEGER NOT NULL,
    win INTEGER NOT NULL,
    data TEXT NOT NULL
);

CREATE TABLE service_replays (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner INTEGER NOT NULL,
    kind INTEGER NOT NULL,
    info TEXT NOT NULL,
    -- base64 replay payload, not JSON.
    data TEXT NOT NULL,
    created INTEGER NOT NULL
);

CREATE TABLE service_replay_accounts (
    replay INTEGER NOT NULL REFERENCES service_replays(id) ON DELETE CASCADE,
    account INTEGER NOT NULL,
    PRIMARY KEY (replay, account)
);

CREATE INDEX service_replay_account ON service_replay_accounts (account, replay);

CREATE TABLE service_decks (
    account INTEGER NOT NULL,
    chapter INTEGER NOT NULL,
    dungeon INTEGER NOT NULL,
    difficulty INTEGER NOT NULL,
    kind INTEGER NOT NULL,
    metric INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (account, chapter, dungeon, difficulty, kind)
);

CREATE INDEX service_deck_rank ON service_decks (chapter, dungeon, difficulty, kind, metric, account);

CREATE TABLE service_results (
    run TEXT PRIMARY KEY,
    account INTEGER NOT NULL,
    request TEXT NOT NULL,
    response TEXT NOT NULL,
    created INTEGER NOT NULL
);

CREATE TABLE service_servers (
    name TEXT PRIMARY KEY,
    data TEXT NOT NULL,
    seen INTEGER NOT NULL
);

CREATE TABLE service_reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    data TEXT NOT NULL,
    created INTEGER NOT NULL
);

CREATE TABLE sprk_compensation_campaigns (
    campaign TEXT PRIMARY KEY,
    applied_at TEXT NOT NULL,
    recipient_count INTEGER NOT NULL,
    plan_sha256 TEXT NOT NULL,
    backup_path TEXT NOT NULL,
    report_json TEXT NOT NULL
);

CREATE TABLE sprk_compensation_grants (
    campaign TEXT NOT NULL REFERENCES sprk_compensation_campaigns(campaign),
    account_id INTEGER NOT NULL,
    mail_id INTEGER NOT NULL,
    attachments TEXT NOT NULL,
    PRIMARY KEY (campaign, account_id)
);

CREATE TABLE response_revisions (
    scope TEXT NOT NULL,
    account INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (scope, account)
);

CREATE TABLE sprk_target_pity (
    account_id INTEGER NOT NULL,
    slot_index INTEGER NOT NULL REFERENCES equip_items(slot_index) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    target TEXT NOT NULL,
    misses INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, slot_index, kind)
);

CREATE TABLE response_revision_parts (
    scope TEXT NOT NULL,
    account INTEGER NOT NULL,
    part TEXT NOT NULL,
    revision INTEGER NOT NULL,
    PRIMARY KEY (scope, account, part)
);

CREATE INDEX progression_metrics_kind ON progression_metrics (account_id, kind);

CREATE TABLE monster_archive (
    account_id INTEGER NOT NULL REFERENCES accounts(account_id),
    archive_type INTEGER NOT NULL,
    monster INTEGER NOT NULL,
    recorded_time TEXT NOT NULL,
    PRIMARY KEY (account_id, archive_type, monster)
);

CREATE TABLE profile_images (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(account_id) ON DELETE CASCADE,
    image BLOB NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE name_tags (
    tag_id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- GM handle used by gm.py, e.g. "wao" (lowercase letters, digits, - and _).
    name TEXT NOT NULL UNIQUE,
    -- TEXT shown in the pill, e.g. "WAO".
    label TEXT NOT NULL,
    -- RRGGBB hex colours.
    text_color TEXT NOT NULL DEFAULT 'FFFFFF',
    background_color TEXT NOT NULL DEFAULT '2B2D31',
    -- Optional small PNG icon shown before the TEXT.
    icon BLOB,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE account_name_tags (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(account_id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES name_tags(tag_id) ON DELETE CASCADE,
    assigned_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX account_name_tags_tag ON account_name_tags(tag_id);

-- Seed global progression revision row (from 0009_response_revisions.sql).
INSERT OR IGNORE INTO response_revisions (scope, account, revision) VALUES ('progression', 0, 0);
