# Báo Cáo Quét Server Rust + PostgreSQL Cho Chuyển Đổi SQLite (Prompt F1)

---

## 1. Thông tin phiên quét & xác nhận chỉ đọc

- **Repository root:** `F:/KingsRaidLocal/sprk`
- **HEAD commit:** `774a3601770ee8a83466b44635e45a82074b4f13` (`774a3601 docs: update readme`)
- **3 commit gần nhất:** `774a3601 docs: update readme` · `9c9d1bd8 chore: revert hero balances` · `ac29c008 Merge pull request #65 from faberuser/development`
- **Ngày quét:** `2026-12-10`
- **Chế độ thực hiện:** **CHỈ ĐỌC (READ-ONLY)** — không sửa/xóa bất kỳ file nào có sẵn, không chạy `cargo build`/`cargo run`/`docker compose` thay đổi trạng thái, không chạy migration/DDL/DML. Toàn bộ cấu trúc bảng đọc từ `server/migrations/*.sql` và `server/src/`. Việc lấy mẫu dữ liệu trên container `sprk-postgres-1` (`postgres:18`) được bọc cứng trong `BEGIN TRANSACTION READ ONLY; SELECT ... LIMIT 5; ROLLBACK;` và tuyệt đối không đọc/in mật khẩu, token, hash, `SPRK_GM_KEY` hay connection string (`[ĐÃ ẨN — NHẠY CẢM]`).
- **Trạng thái `git status --short` trước khi quét (working tree đã bẩn sẵn ở phần client/root, giữ nguyên không đụng tới):**
  - ` D client/android/HybridBootstrap/Assets/HybridCLR/Generate/link.xml.meta`
  - ` M client/android/HybridBootstrap/Assets/Scenes/Boot.unity.meta`
  - ` M client/android/HybridBootstrap/Assets/SprkBootstrap/link.xml`
  - ` M client/android/HybridBootstrap/ProjectSettings/HybridCLRSettings.asset`
  - ` M client/android/HybridBootstrap/ProjectSettings/ProjectSettings.asset`
  - ` M client/android/HybridBootstrap/ProjectSettings/TagManager.asset`
  - `?? data/`
  - `?? make_resources_map.py`
- **Thay đổi duy nhất của phiên quét này:** thêm mới đúng 1 file `server/SQLITE_SCAN_F1.md`.

---

## 2. Tổng quan server

| Hạng mục | Giá trị xác nhận từ source |
| --- | --- |
| **Crate & Workspace** | `sprk-server` `v0.1.0`, Rust edition `2021`, `rust-version = "1.94"` (`server/Cargo.toml`, workspace member `["server"]` trong `Cargo.toml`) |
| **`sqlx` version & features** | `sqlx = { version = "0.9", features = ["runtime-tokio", "postgres", "chrono"] }` — **chưa bật feature `"sqlite"`** |
| **Dependency DB / Async / Net** | `tokio 1 (full)`, `axum 0.8 (macros, form, ws)`, `futures-util 0.3`, `tower 0.5`, `tower-http 0.7`, `serde / serde_json 1.0`, `chrono 0.4`, `uuid 1.6`, `dashmap 6.2`, `argon2 0.6`, `sha2 0.11`, `mimalloc 0.1`, `reqwest 0.13` |
| **Tổng số file `.rs` (`server/src/`)** | **186 file** (149 file module/sản xuất + 37 file test chuyên biệt `tests.rs` / `*_tests.rs`; ~57.446 dòng trong 149 file) |
| **Số file migration (`server/migrations/`)** | **18 file SQL** (`0001_helpers.sql` → `0018_name_tags.sql`) |
| **Tổng số bảng** | **92 bảng game** (cộng 1 bảng nội bộ `_sqlx_migrations` do `sqlx` quản lý = 93 bảng trong PostgreSQL) |
| **Đối tượng DB khác** | **19 index** tường minh · **91 trigger đang hoạt động** (20 gameplay trigger trong `0008` + 71 revision trigger trong `0009` & `0016`) · **57 định nghĩa hàm (`CREATE [OR REPLACE] FUNCTION`, 47 tên hàm riêng)** · **0 view** · **0 custom ENUM type** |
| **Phát hiện kiến trúc quan trọng** | Server vốn chạy **SQLite** cho tới commit `806971ef` (2026-11-11) và mới port sang PostgreSQL ở commit `49a1c208`. Do đó schema **không có cột `JSONB`, `ARRAY`, `UUID`, `TIMESTAMPTZ`, `DATE`, `BOOLEAN` hay `ENUM`**: toàn bộ cờ là `bigint` (`0/1`), JSON và timestamp UTC là `text`, còn `server/src/db.rs` là lớp tương thích kiểu SQLite đặt trên PostgreSQL. Toàn bộ dữ liệu tĩnh của game (hero, item, stage, shop, gacha, nhiệm vụ...) nằm trong **37 file JSON ở `server/tables/`**, không nằm trong DB. |

### Cấu trúc `server/src/` theo vai trò

| Tầng | File / thư mục chính |
| --- | --- |
| **DB layer** | `database.rs` (khởi tạo pool, `DbPool`, `begin()`, task-local `ACTING_ACCOUNT`), `postgres.rs` (pool options, `MIGRATOR`, advisory locks `lock_account`/`lock_guild`/`lock_arena_queue`, retry wrapper), `db.rs` (wrapper `query`/`query_as`/`query_scalar`/`RowExt`/`Bind` mô phỏng tính linh hoạt kiểu SQLite), `state.rs` (`AppState.db` writer + `AppState.reads` reader + in-memory `sessions`/`ChatHub`/`BattleHub`), `api/system/revisions.rs`, `api/system/prefetch.rs`, `api/extensions/schema.rs` |
| **API handlers** | `api/account/` (11 file: auth, user, lobby, nickname, stamina, recharge, coupon, profile_image, name_tag, client), `api/battle/` (22 file: campaign, dungeons, dispatch, eclipse, karma, punishment, treasure, seasons, challenge, special, rooms, cooperative*, party_messages, archive, bonuses, entry_costs, loot_booster, restrictions), `api/community/` (13 file: arena*, guild, conquest, warfare, duel, friend, chat, mail, progression), `api/extensions/` (11 file: equipment, soul, valance, runes, buffs, consumables, cosmetics, npc, punishment, storage), `api/heroes/` (5 file: mod, inn, presets, skill_rules), `api/inventory/` (9 file: item, equip, craft, shop, hero_level, honor_buff, inventory_ticket, package_rewards), `api/live/` (5 file: summons, pets, offers, events), `api/progression/` (10 file: state, cache, mission_history*, notifications, play_record, attendance, quest_scopes), `api/services/` (3 file: records, internal), `api/festivals/` (2 file), `api/episodes.rs`, `api/tutorial/mod.rs`, `api/system/` (12 file: middleware, request, query, ping, cheat, storage, performance, cdn, fallback), `updates/` (6 file — dịch vụ tải patch/release, **không dùng DB**) |
| **Workers / Background loops / Listeners** | (1) `api/community/mail.rs:39` `task:mail-notifications` — poll `mail_notifications` mỗi **250 ms**; (2) `api/battle/cooperative_dispatch.rs:30,54` `task:dispatch-scan` & `task:dispatch-preparation` — lập lịch mô phỏng Dispatch; (3) `api/battle/cooperative.rs:322` `task:conquest-liveness` — flush heartbeat phòng mỗi **5 s**; (4) `api/battle/cooperative.rs:329` `task:conquest-cleanup` — tick draft Honor & dọn phòng timeout mỗi **2 s**; (5) `api/battle/cooperative_retry.rs:95` `task:battle-retry-vote` — timer bỏ phiếu retry co-op; (6) `main.rs:132` + `api/community/chat.rs:97` — TCP chat server (`CHAT_BIND`); (7) `main.rs:139` + `api/battle/cooperative.rs:342` — TCP battle/worker server (`BATTLE_BIND`); (8) `main.rs:201-202` + `websocket.rs:40-49` — WebSocket `/ws/chat` & `/ws/battle` (heartbeat ping 25 s); (9) `main.rs:160` — spawn tiến trình Unity worker (`BATTLE_WORKER_EXECUTABLE`); (10) `api/system/cheat.rs:23` — GM admin HTTP listener (`SPRK_GM_BIND`, mặc định `127.0.0.1:8082`, tắt nếu không set `SPRK_GM_KEY`) |

---

## 3. Bảng 1 — Danh sách 92 bảng

> **Chú thích viết tắt cột Trigger/Function:** `Rev(p)` = trigger revision scope `progression` (`0009`), `Rev(e)` = scope `equipment` (`0009`), `Rev(p:ins)` = tách insert `equip_items:+` (`0016`), `GP:<tên>` = gameplay trigger trong `0008_gameplay_triggers.sql`. Toàn bộ DB **không có View**. Các số dòng thực tế (`hiện có N dòng`) đo từ `sprk-postgres-1` local (hiện có **4 tài khoản test**); cột dữ liệu nhạy cảm (`password_hash`, `session_key`, `aes_key`, `token_hash`, `code_hash`) được ghi `[ĐÃ ẨN — NHẠY CẢM]`.

| # | Tên bảng | Số cột & cột chính | Khóa chính | Khóa ngoại | Index | Trigger / Function | Nhóm tính năng | Data mẫu (`LIMIT 5–10`) & quy mô |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `accounts` | 12: `account_id`, `login_id`, `nick`, `created_at`, `last_login`, `is_banned`, `session_key`, `aes_key` | `account_id` (IDENTITY) | — | UNIQUE(`login_id`) | `Rev(p)` · dùng `sprk_display_nick()` | PvE cốt lõi | Hiện 4 dòng (`account_id` 1..4); `[ĐÃ ẨN — NHẠY CẢM]` cho key/login. Tăng 1 dòng/người chơi. |
| 2 | `user_info` | 20: `account_id`, `gold`, `gem`, `pay_gem`, `pvp_coin`, `stamina`, `team_level`, `sword`, `sword2`, `raid_point`, `mileage`, `world_boss_ticket` | `account_id` | `account_id → accounts.account_id` | — | `GP:user_info_metrics`, `Rev(p)`, `Rev(e)` | PvE cốt lõi | Hiện 4 dòng: `(id=4, lv=3, gold=4587, gem=111, stamina=214)`, `(id=1..3, lv=1, gold=0, gem=0, stamina=201)`. 1 dòng/tài khoản, ghi tần suất rất cao. |
| 3 | `heroes` | 26: `unique_hero_id`, `account_id`, `hero_id`, `hero_index`, `star`, `level`, `exp`, `transcend`, `awakened`, `skill_level_1..4`, `equip_item_slot_index_1..10` | `unique_hero_id` (IDENTITY) | `account_id → accounts.account_id` | `heroes_account_index(account_id, hero_index)`; UNIQUE(`account_id, hero_id`) | `Rev(p)`, `Rev(e)` | PvE cốt lõi | Hiện 7 dòng: `(uid=1, acc=1, idx=1, star=1, lv=1)`, `(uid=4, acc=4, idx=1, star=1, lv=4)`, `(uid=7, acc=4, idx=4, star=1, lv=4)`. Tăng ~10–100 dòng/tài khoản. |
| 4 | `equip_items` | 52: `slot_index`, `account_id`, `item_index`, `star`, `level`, `exp`, `option_index_1..5`, `rune_item_index_1..3`, `enchant_option_*`, `extra_option_*`, `locked`, `inventory_type`, `punishment_rune_option` | `slot_index` (IDENTITY) | `account_id → accounts.account_id` | `equip_account_inventory(account_id, inventory_type, slot_index)` | `GP:equip_items_records`, `Rev(p:ins)` (`0016`), `Rev(e)` | PvE cốt lõi | Hiện 8 dòng: `(slot=1..5, acc=4, item=51001/62001/52001/55001, star=0, lv=0)`. **Bảng tăng lớn nhất** (~500–2.000+ dòng/người chơi active). |
| 5 | `items` | 6: `item_id`, `account_id`, `item_index`, `count`, `locked`, `created_time` | `item_id` (IDENTITY) | `account_id → accounts.account_id` | UNIQUE(`account_id, item_index`) | `GP:items_metrics`, `Rev(p)` | PvE cốt lõi | Hiện 2 dòng: `(acc=4, item=2002, cnt=1)`, `(acc=4, item=200003, cnt=5)`. Tăng ~100–600 dòng/tài khoản. |
| 6 | `guilds` | 9: `guild_id`, `name`, `notice`, `level`, `exp`, `master_account_id`, `member_count`, `max_members`, `created_at` | `guild_id` (IDENTITY) | `master_account_id → accounts.account_id` | UNIQUE(`name`) | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Tăng 1 dòng/guild. |
| 7 | `guild_members` | 6: `id`, `account_id`, `guild_id`, `role`, `contribution`, `joined_at` | `id` (IDENTITY) | `account_id → accounts.account_id`; `guild_id → guilds.guild_id` | UNIQUE(`account_id`) | `Rev(p)` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Tối đa 1 dòng/tài khoản. |
| 8 | `mails` | 20: `mail_id`, `account_id`, `sender`, `title`, `content`, `reward_gold`, `reward_gem`, `reward_items`, `reward_equipment`, `reward_currencies`, `is_read`, `is_received`, `expires_at`, `global_id` | `mail_id` (IDENTITY) | `account_id → accounts.account_id` | `mail_inbox(account_id, is_received, mail_id)` | `GP:mail_arrival_notification`, `GP:mails_received_metrics` | PvE cốt lõi | Hiện 4 dòng: `(id=1..4, acc=1..4, sender='System', title='Welcome to King's Raid!', gold=100M, gem=100k, recv=0)`. Tăng liên tục theo thư thưởng. |
| 9 | `friends` | 5: `id`, `account_id`, `friend_account_id`, `status`, `created_at` | `id` (IDENTITY) | `account_id → accounts.account_id`; `friend_account_id → accounts.account_id` | `friends_incoming(friend_account_id, status)`; UNIQUE(`account_id, friend_account_id`) | `GP:friends_request`, `Rev(p)` (2 phía) | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Tăng theo quan hệ bạn bè (tối đa ~50/tài khoản). |
| 10 | `campaign_progress` | 8: `id`, `account_id`, `chapter_id`, `dungeon_id`, `clear_count`, `best_star`, `is_unlocked`, `completed_time` | `id` (IDENTITY) | `account_id → accounts.account_id` | UNIQUE(`account_id, chapter_id, dungeon_id`) | `GP:campaign_progress_metrics`, `Rev(p)` | PvE cốt lõi | Hiện 4 dòng: `(acc=4, ch=1, dg=1..4, clear=1/1/2/0, star=3/3/3/0)`. Tăng ~100–400 dòng/tài khoản. |
| 11 | `tutorial_progress` | 6: `id`, `account_id`, `tutorial_index`, `is_completed`, `completed_time`, `completion_response` | `id` (IDENTITY) | `account_id → accounts.account_id` | UNIQUE(`account_id, tutorial_index`) | `Rev(p)` | PvE cốt lõi | Hiện 9 dòng: `(acc=4, idx=1000,10000,10001,10002,10010, completed=1)`. ~10–50 dòng/tài khoản. |
| 12 | `tutorial_settings` | 2: `account_id`, `is_skipped` | `account_id` | `account_id → accounts.account_id` | — | — | PvE cốt lõi | Hiện 4 dòng (1 dòng/tài khoản, cờ skip tutorial `0/1`). |
| 13 | `attendance` | 4: `account_id`, `current_day`, `total_days`, `last_attendance` | `account_id` | `account_id → accounts.account_id` | — | — | PvE cốt lõi | Hiện 0 dòng (bảng điểm danh cũ, chỉ còn được xóa trong `cheat::gm_reset_account`; hiện dùng `attendance_calendar_state`). |
| 14 | `achievements` | 8: `id`, `account_id`, `achievement_id`, `category`, `current_value`, `target_value`, `is_completed`, `is_rewarded` | `id` (IDENTITY) | `account_id → accounts.account_id` | UNIQUE(`account_id, achievement_id`) | — | PvE cốt lõi | Hiện 0 dòng (bảng cũ, chỉ còn được xóa trong `cheat::gm_reset_account`; hiện dùng `progression_*`). |
| 15 | `sessions` | 5: `session_id`, `account_id`, `aes_key`, `created_at`, `last_activity` | `session_id` | `account_id → accounts.account_id` | — | — | Dữ liệu tạm-session | Hiện 0 dòng (**không có SQL truy vấn trong prod `server/src/`** — session thực tế nằm trong `AppState.sessions` RAM và `accounts.session_key`). |
| 16 | `hero_friendly_state` | 12: `id`, `account_id`, `hero_index`, `friendly_point`, `step`, `action_reset_count`, `last_*_time`, `is_lock`, `visit_period` | `id` (IDENTITY) | `account_id → accounts.account_id` | UNIQUE(`account_id, hero_index`) | `GP:hero_friendly_state_metrics` | PvE cốt lõi | Hiện 0 dòng (bảng Inn cũ, không có SQL trong prod `server/src/`, chỉ còn trigger trong `0008`). |
| 17 | `hero_friendly_info` | 10: `account_id`, `hero_index`, `selected_hero_index`, `friendly_point`, `last_greeting_time`, `last_conversation_time`, `last_gift_time`, `selected_hero_indices`, `last_roulette_time` | `account_id` | `account_id → accounts.account_id` | — | `GP:hero_friendly_info_metrics` | PvE cốt lõi | Hiện 0 dòng. 1 dòng/tài khoản (Hero's Inn — tuyển tướng). |
| 18 | `hero_inn_roulette_spins` | 3: `account_id`, `spin_date`, `spin_count` | `(account_id, spin_date)` | `account_id → accounts.account_id` | — | `GP:hero_inn_roulette_metrics` | PvE cốt lõi | Hiện 0 dòng. Tăng theo ngày quay vòng quay Inn của tài khoản. |
| 19 | `inventory` | 3: `account_id`, `item_code`, `count` | `(account_id, item_code)` | `account_id → accounts.account_id` | — | — | PvE cốt lõi | Hiện 0 dòng (bảng cũ, không còn truy vấn trong prod `server/src/`; đã thay bằng `items` + `equip_items`). |
| 20 | `shop_purchases` | 4: `account_id`, `shop_index`, `item_index`, `purchase_count` | `(account_id, shop_index, item_index)` | `account_id → accounts.account_id` | — | — | PvE cốt lõi | Hiện 0 dòng (bảng cũ, không còn truy vấn trong prod `server/src/`; đã thay bằng `shop_purchase_ledger`). |
| 21 | `friend_points` | 4: `account_id`, `friend_id`, `last_send_time`, `last_recv_time` | `(account_id, friend_id)` | — (logic → `accounts`) | — | `GP:friend_points_send` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Tăng theo cặp bạn bè gửi/nhận tim mỗi ngày. |
| 22 | `friend_daily` | 4: `account_id`, `day`, `points`, `removed` | `account_id` | — (logic → `accounts`) | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. 1 dòng/tài khoản (hạn mức xóa bạn/nhận điểm ngày). |
| 23 | `global_mails` | 12: `global_id`, `sender`, `title`, `content`, `reward_gold`, `reward_gem`, `reward_items`, `reward_stamina`, `reward_equipment`, `created_at`, `expires_at`, `opens_at` | `global_id` (IDENTITY) | — | — | — | Cấu hình tĩnh | Hiện 0 dòng. Vài dòng thông báo/quà toàn server do GM phát. |
| 24 | `global_mail_deliveries` | 3: `account_id`, `global_id`, `mail_id` | `(account_id, global_id)` | — (logic → `accounts`, `global_mails`, `mails`) | — | — | PvE cốt lõi | Hiện 0 dòng. Theo dõi tài khoản nào đã nhận `global_mails` nào. |
| 25 | `chat_messages` | 9: `message_id`, `sender_id`, `group_type`, `channel`, `guild_id`, `receiver_id`, `protocol`, `content`, `created_at` | `message_id` (IDENTITY) | — (logic → `accounts`, `guilds`) | `chat_channel_history(group_type, channel, message_id)`; `chat_whisper_history(receiver_id, sender_id, message_id)` | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Ở server đông người có thể tăng rất lớn (log chat kênh/guild/whisper). |
| 26 | `mail_notifications` | 3: `mail_id`, `account_id`, `is_global` | `mail_id` | — (logic → `mails`) | — | Ghi bởi `GP:mail_arrival_notification` | Dữ liệu tạm-session | Hiện 0 dòng. Hàng đợi tạm: `task:mail-notifications` đọc & xóa mỗi 250 ms. |
| 27 | `inventory_settings` | 3: `account_id`, `inventory_extend`, `chest_extend` | `account_id` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 4 dòng (1 dòng/tài khoản: số lần mở rộng túi/rương). |
| 28 | `inventory_ticket_redemptions` | 4: `account_id`, `token`, `request`, `response` | `(account_id, token)` | — (logic → `accounts`) | — | — | Dữ liệu tạm-session | Hiện 0 dòng. Cache idempotency khi dùng vé chọn item (`inventory_ticket.rs`). |
| 29 | `craft_slots` | 8: `account_id`, `slot_index`, `craft_index`, `item_index`, `item_count`, `complete_time`, `paid_gold`, `materials` (JSON) | `(account_id, slot_index)` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 8 dòng (2 slot craft/tài khoản × 4 tài khoản). |
| 30 | `item_boosters` | 4: `account_id`, `item_index`, `start_time`, `end_time` | `(account_id, item_index)` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 0 dòng. Lưu thời hạn booster EXP/Gold/Loot đang bật. |
| 31 | `hero_presets` | 4: `account_id`, `storage_key`, `name`, `data` (JSON) | `(account_id, storage_key)` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 0 dòng. Bộ trang bị / preset perk lưu của người chơi. |
| 32 | `hero_details` | 3: `account_id`, `hero_index`, `data` (JSON: costume, perk, hide weapon...) | `(account_id, hero_index)` | — (logic → `accounts`) | — | `Rev(p)` | PvE cốt lõi | Hiện 0 dòng. Tăng theo số hero đã tùy biến của tài khoản. |
| 33 | `costumes` | 3: `account_id`, `costume_index`, `created_time` | `(account_id, costume_index)` | — (logic → `accounts`) | — | `Rev(p)` | PvE cốt lõi | Hiện 0 dòng. Danh sách trang phục sở hữu theo tài khoản. |
| 34 | `costume_presets` | 4: `account_id`, `hero_index`, `slot_index`, `data` (JSON) | `(account_id, hero_index, slot_index)` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 0 dòng. Preset phối trang phục theo hero. |
| 35 | `lobby_appearance` | 7: `account_id`, `avatar_hero_index`, `costume_index`, `hair_costume_index`, `weapon_costume_index`, `hide_unique_weapon`, `snapshot` (JSON) | `account_id` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 4 dòng (1 dòng/tài khoản: hiển thị hero ở sảnh). |
| 36 | `shop_stock` | 6: `account_id`, `shop_index`, `revision`, `restock_time`, `restock_count`, `stock` (JSON) | `(account_id, shop_index)` | — (logic → `accounts`) | — | `GP:shop_stock_restock` | PvE cốt lõi | Hiện 0 dòng. Danh mục hàng & thời điểm restock theo cửa hàng/tài khoản. |
| 37 | `shop_purchase_ledger` | 6: `account_id`, `shop_index`, `item_index`, `period`, `purchased`, `purchased_time` | `(account_id, shop_index, item_index, period)` | — (logic → `accounts`) | — | `GP:shop_purchase_metrics` | PvE cốt lõi | Hiện 0 dòng. Lịch sử giới hạn mua shop theo chu kỳ ngày/tuần/tháng. |
| 38 | `credentials` | 4: `username`, `login_id`, `password_hash`, `created_at` | `username` | — (logic `login_id ↔ accounts.login_id`) | UNIQUE(`login_id`) | `Rev(p)` global (`0009`) | PvE cốt lõi | Hiện 6 dòng; `[ĐÃ ẨN — NHẠY CẢM]` (chứa `password_hash` Argon2). |
| 39 | `auth_tickets` | 4: `token_hash`, `login_id`, `kind`, `expires_at` | `token_hash` | — (logic → `credentials`/`accounts`) | `auth_ticket_expiry(expires_at)` | — | Dữ liệu tạm-session | Hiện 14 dòng; `[ĐÃ ẨN — NHẠY CẢM]` (access/refresh/game token ngắn hạn, tự dọn theo `expires_at`). |
| 40 | `account_claims` | 3: `code_hash`, `login_id`, `expires_at` | `code_hash` | — | UNIQUE(`login_id`) | — | Dữ liệu tạm-session | Hiện 0 dòng; `[ĐÃ ẨN — NHẠY CẢM]` (mã liên kết tài khoản guest tạm thời). |
| 41 | `auth_attempts` | 3: `username`, `attempts`, `expires_at` | `username` | — | — | — | Dữ liệu tạm-session | Hiện 1 dòng (rate-limit đăng nhập theo cửa sổ 60s). |
| 42 | `coupon_redemptions` | 4: `account_id`, `code`, `mail_id`, `redeemed_at` | `(account_id, code)` | `account_id → accounts.account_id` | — | — | PvE cốt lõi | Hiện 0 dòng. Chống nhập trùng giftcode cho từng tài khoản. |
| 43 | `client_storage_reports` | 8: `account_id`, `installation`, `schema_version`, `source_present`, `files_copied`, `preferences_copied`, `first_seen`, `last_seen` | `(account_id, installation)` | `account_id → accounts.account_id ON DELETE CASCADE` | — | — | Dữ liệu tạm-session | Hiện 4 dòng (1 dòng/máy cài client báo cáo migration lưu cục bộ). |
| 44 | `mission_category_seen` | 3: `account_id`, `main_category`, `sub_category` | `(account_id, main_category, sub_category)` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 0 dòng. Trạng thái đã xem tab nhiệm vụ/thành tựu. |
| 45 | `progression_claims` | 6: `account_id`, `family`, `idx`, `step`, `period`, `claimed_time` | `(account_id, family, idx, step, period)` | — (logic → `accounts`) | — | `Rev(p)` | PvE cốt lõi | Hiện 0 dòng. Tăng theo số nhiệm vụ/thành tựu/mốc thưởng đã nhận. |
| 46 | `progression_metrics` | 6: `account_id`, `day`, `kind`, `arg`, `arg2`, `value` | `(account_id, day, kind, arg, arg2)` | — (logic → `accounts`) | `progression_metrics_kind(account_id, kind)` | `Rev(p)` (ghi bởi 13 trigger `0008`) | PvE cốt lõi | Hiện 22 dòng (`AddEquip`:7, `LoginDaily`:5, `ClearDungeon`:3, `AddItem`:2, `GetGold`/`ConsumeStamina`/`StaminaUses`/`EnterDungeon`/`BattleRewardEquip`:1). **Bảng churn rất cao** vì mọi hành động đều tăng counter ngày. |
| 47 | `progression_login` | 3: `account_id`, `days`, `last_day` | `account_id` | — (logic → `accounts`) | — | `Rev(p)` | PvE cốt lõi | Hiện 4 dòng (1 dòng/tài khoản: số ngày đăng nhập tích lũy). |
| 48 | `attendance_calendar_state` | 5: `account_id`, `idx`, `claims`, `last_day`, `completed_time` | `(account_id, idx)` | — (logic → `accounts`) | — | `Rev(p)` | PvE cốt lõi | Hiện 0 dòng. Trạng thái lịch điểm danh (tân thủ/tháng/sự kiện). |
| 49 | `progression_entitlements` | 3: `account_id`, `product_index`, `created_time` | `(account_id, product_index)` | — (logic → `accounts`) | — | `Rev(p)` | PvE cốt lõi | Hiện 0 dòng. Quyền lợi gói/pass mở khóa cho tiến trình. |
| 50 | `progression_world_events` | 5: `account_id`, `chapter`, `dungeon`, `event`, `data` (JSON) | `(account_id, chapter, dungeon, event)` | — (logic → `accounts`) | — | `Rev(p)` | PvE cốt lõi | Hiện 0 dòng. Sự kiện bản đồ thế giới theo chương/ải. |
| 51 | `progression_main_quest` | 3: `account_id`, `step`, `progress` | `account_id` | — (logic → `accounts`) | — | `Rev(p)` | PvE cốt lõi | Hiện 0 dòng. 1 dòng/tài khoản (bước nhiệm vụ chính tuyến). |
| 52 | `play_record_values` | 4: `account_id`, `kind`, `idx`, `value` | `(account_id, kind, idx)` | — (logic → `accounts`) | — | `Rev(p)` (ghi bởi trigger `equip`/`soul`/`arena`) | PvE cốt lõi | Hiện 14 dòng: `(acc=4, kind='equip_count', idx=62001, val=1)`, `(kind='equip_star', idx=62001, val=0)`. Bộ đếm thành tích trọn đời. |
| 53 | `arena_history_archive` | 7: `account`, `kind`, `day`, `matches`, `wins`, `best_streak`, `best_tier` | `(account, kind, day)` | — (logic → `accounts`) | — | Ghi bởi `sprk_arena_retention()` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Tổng hợp các trận arena cũ bị cắt tỉa từ `arena_runs`. |
| 54 | `equipment_pending` | 4: `account_id`, `slot_index`, `kind`, `data` (JSON) | `(account_id, slot_index, kind)` | `slot_index → equip_items.slot_index ON DELETE CASCADE` | — | — | Dữ liệu tạm-session | Hiện 0 dòng. Lưu tùy chọn reforge/enchant/skill đang chờ người chơi xác nhận giữ hay bỏ. |
| 55 | `extension_state` | 4: `account_id`, `kind`, `idx`, `data` (JSON) | `(account_id, kind, idx)` | — (logic → `accounts`) | — | `GP:extension_state_soul_records`, `Rev(p)`, `Rev(e)` | PvE cốt lõi | Hiện 60 dòng (`class_earned`:28, `equip_storage`:16, `pet_slot`:4, `festival_expiry`:4, `pet_incubator`:4, `select_shop`:3, `team_buff`:1; gồm cả `soul`, gacha/summon, pet, valance, offers). **Bảng đa năng cốt lõi** (~15–150 dòng/tài khoản). |
| 56 | `challenge_results` | 7: `season`, `challenge`, `account`, `score`, `battle_time`, `current_score`, `"current_time"` | `(season, challenge, account)` | — (logic → `accounts`) | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Điểm xếp hạng cá nhân Challenge Raid theo mùa. |
| 57 | `challenge_teams` | 6: `season`, `challenge`, `team` (JSON array acc IDs), `score`, `battle_time`, `data` (JSON) | `(season, challenge, team)` | — (logic → `accounts`) | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Xếp hạng tổ đội Multiplay Challenge Raid theo mùa. |
| 58 | `battle_state` | 4: `account`, `kind`, `idx`, `data` (JSON) | `(account, kind, idx)` | — (logic → `accounts`) | `battle_state_dispatch_pending` (partial + `sprk_json_*`) | `Rev(p)` | PvE cốt lõi | Hiện **347 dòng** (`key`:168, `tower`:56, `tower_heroes`:56, `tower_creature_stage`:56, `treasure`:4, `shakmeh_passive`:4, `inspection_deck`:1, `world_boss`:1, `dungeon`:1; cũng chứa `dispatch`, `ordeal_arena`, `eclipse`, `punishment_raid`). **Bảng lớn nhất hiện tại (~85 dòng khởi tạo/tài khoản)**. |
| 59 | `battle_runs` | 6: `account`, `run_id`, `started`, `completed`, `entry` (JSON), `begin_response` (JSON) | `account` | — (logic → `accounts`) | — | — | Dữ liệu tạm-session | Hiện 1 dòng. Tối đa 1 dòng/tài khoản (trận đánh đang diễn ra để chống gian lận & phục hồi). |
| 60 | `battle_rooms` | 5: `id`, `family`, `master`, `data` (JSON), `updated` | `id` (IDENTITY) | — (logic → `accounts`) | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Phòng chờ Co-op Raid / Party Dungeon / Guild Conquest đang mở. |
| 61 | `battle_room_members` | 4: `account`, `room`, `joined`, `updated` | `account` | `room → battle_rooms.id ON DELETE CASCADE` | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Thành viên đang ở trong phòng Co-op. |
| 62 | `battle_scores` | 7: `family`, `boss`, `season`, `account`, `day`, `score`, `battle_time` | `(family, boss, season, account, day)` | — (logic → `accounts`) | — | `GP:battle_scores_world_boss`, `Rev(p)` (owner + global `world_boss`) | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Điểm đánh World Boss / Event World Boss / Raid rank theo ngày & mùa. |
| 63 | `battle_reward_claims` | 4: `account`, `kind`, `idx`, `period` | `(account, kind, idx, period)` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 0 dòng. Mốc thưởng đã nhận của dungeon/tower/world boss/challenge raid. |
| 64 | `battle_currencies` | 3: `account`, `kind`, `value` (`CHECK >= 0`) | `(account, kind)` | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 6 dòng. Tiền tệ riêng của chế độ chiến đấu (Eclipse, Shakmeh, Trial, ChallengeRaidPoint...). |
| 65 | `eclipse_run_ids` | 2: `id`, `account` | `id` (IDENTITY) | — (logic → `accounts`) | — | — | PvE cốt lõi | Hiện 0 dòng. Cấp phát ID lượt đánh chế độ Eclipse. |
| 66 | `battle_entry_holds` | 6: `account`, `owner`, `family`, `kind`, `amount` (`CHECK > 0`), `expires` | `(account, owner, family, kind)` | — (logic → `accounts`) | — | — | Dữ liệu tạm-session | Hiện 0 dòng. Tạm giữ stamina/vé vào ải trong khi Dispatch/Loot Booster/Punishment đang chạy. |
| 67 | `world_boss_legacy_scores` | 6: `boss`, `season`, `account`, `day`, `score`, `battle_time` | `(boss, season, account, day)` | — (logic → `accounts`) | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng (bảng lưu điểm World Boss đời cũ, không còn truy vấn trong prod `server/src/`). |
| 68 | `community_state` | 4: `owner`, `kind`, `idx`, `data` (JSON) | `(owner, kind, idx)` | — (logic → `accounts` hoặc `guilds`) | — | `Rev(p)` (`guild_conquest_history`) | PvP-Guild-World Boss-Chat-Ranking | Hiện 16 dòng (`tickets`:8, `guild_ticket`:4, `guild_conquest_keys`:4; cũng lưu `guild_raid`, `guild_arena`, `guild_conquest_*`, `honor_item_buff`). |
| 69 | `community_claims` | 4: `account`, `kind`, `target`, `period` | `(account, kind, target, period)` | — (logic → `accounts`) | — | `Rev(p)` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Nhận thưởng Arena ngày/tuần, Guild Raid, Guild Conquest, Guild War. |
| 70 | `guild_requests` | 3: `account`, `guild_id`, `created` | `(account, guild_id)` | `guild_id → guilds.guild_id ON DELETE CASCADE` | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Đơn xin gia nhập guild đang chờ duyệt. |
| 71 | `arena_runs` | 11: `id`, `account`, `kind`, `started`, `status`, `data` (JSON), `mission_summary`, `season`, `nonduel`, `squad`, `last_poll` | `id` (IDENTITY) | — (logic → `accounts`) | 6 index: `arena_active_account` (UNIQUE partial), `arena_completed_squad`, `arena_mission_history` (`INCLUDE`), `arena_online_match_status` (`sprk_json_int`), `arena_retention`, `arena_waiting_queue` | `GP:arena_runs_derive` (BEFORE), `GP:arena_retention_insert/finish`, `GP:arena_snapshots_cleanup`, `Rev(p)` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Hàng đợi & lịch sử trận PvP (giữ ~20 trận gần nhất/kind/tài khoản, payload lớn ~100 KB–1 MB khi có online match). |
| 72 | `arena_snapshots` | 2: `run`, `data` (JSON) | `run` | — (logic → `arena_runs.id`, xóa bằng trigger) | — | Xóa bởi `GP:arena_snapshots_cleanup` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Snapshot đội hình lớn (~600 KB–1 MB) tách riêng khỏi `arena_runs`. |
| 73 | `arena_scores` | 7: `account`, `kind`, `season`, `score`, `wins`, `losses`, `data` (JSON) | `(account, kind, season)` | — (logic → `accounts`) | — | `GP:arena_scores_records` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Bảng xếp hạng & điểm PvP (Victory `kind=0`, Honor `kind=1`) theo mùa. |
| 74 | `guild_battle_scores` | 6: `guild_id`, `account`, `kind`, `season`, `stage`, `score` | `(guild_id, account, kind, season, stage)` | — (logic → `guilds`, `accounts`) | `guild_battle_scores_account_kind(account, kind)` | `Rev(p)` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Điểm đóng góp Guild Raid & Guild Conquest (`suppress`). |
| 75 | `guild_arena_decks` | 5: `guild_id`, `account`, `season`, `deck`, `data` (JSON) | `(account, season, deck)` | — (logic → `guilds`, `accounts`) | — | `Rev(p)` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Đội hình phòng thủ/tấn công Guild War theo mùa. |
| 76 | `friendly_duels` | 5: `group_id`, `requester`, `opponent`, `status`, `expires` | `group_id` | — (logic → `accounts`) | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Lời mời thách đấu PvP trực tiếp giữa 2 người chơi. |
| 77 | `guild_arena_records` | 8: `id`, `guild_id`, `enemy_guild`, `account`, `enemy`, `season`, `win`, `data` (JSON) | `id` (IDENTITY) | — (logic → `guilds`, `accounts`) | — | `Rev(p)` | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Lịch sử từng trận đánh Guild War. |
| 78 | `service_replays` | 6: `id`, `owner`, `kind`, `info` (JSON), `data` (base64 replay), `created` | `id` (IDENTITY) | — (logic → `accounts`) | — | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Dữ liệu replay trận Arena (tối đa 1 MB/trận, dễ phình dung lượng). |
| 79 | `service_replay_accounts` | 2: `replay`, `account` | `(replay, account)` | `replay → service_replays.id ON DELETE CASCADE` | `service_replay_account(account, replay)` | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 0 dòng. Liên kết người chơi tham gia replay. |
| 80 | `service_decks` | 7: `account`, `chapter`, `dungeon`, `difficulty`, `kind`, `metric`, `data` (JSON) | `(account, chapter, dungeon, difficulty, kind)` | — (logic → `accounts`) | `service_deck_rank(chapter, dungeon, difficulty, kind, metric, account)` | — | PvP-Guild-World Boss-Chat-Ranking | Hiện 2 dòng. Đội hình gợi ý qua ải (theo Level thấp nhất / Time nhanh nhất). |
| 81 | `service_results` | 5: `run`, `account`, `request` (JSON), `response` (JSON), `created` | `run` | — (logic → `battle_runs.run_id`) | — | — | Dữ liệu tạm-session | Hiện 0 dòng. Lưu kết quả callback từ Battle Service cho cơ chế recover trận. |
| 82 | `service_servers` | 3: `name`, `data` (JSON), `seen` | `name` | — | — | — | Cấu hình tĩnh | Hiện 0 dòng. Danh sách battle server nội bộ đăng ký qua `internal/b2m_ping`. |
| 83 | `service_reports` | 4: `id`, `kind`, `data` (JSON), `created` | `id` (IDENTITY) | — | — | — | Dữ liệu tạm-session | Hiện 0 dòng. Báo cáo sự cố / log từ Battle Service nội bộ. |
| 84 | `sprk_compensation_campaigns` | 6: `campaign`, `applied_at`, `recipient_count`, `plan_sha256`, `backup_path`, `report_json` | `campaign` | — | — | — | Cấu hình tĩnh | Hiện 0 dòng. Nhật ký kiểm toán các đợt đền bù ngoài luồng (`0007`, server không tự ghi). |
| 85 | `sprk_compensation_grants` | 4: `campaign`, `account_id`, `mail_id`, `attachments` | `(campaign, account_id)` | `campaign → sprk_compensation_campaigns.campaign` | — | — | Cấu hình tĩnh | Hiện 0 dòng. Chi tiết từng tài khoản nhận đền bù (`0007`, server không tự ghi). |
| 86 | `response_revisions` | 3: `scope`, `account`, `revision` | `(scope, account)` | — (logic → `accounts`; `account=0` là global) | — | Ghi bởi `sprk_revision_bump*` (71 trigger) | Dữ liệu tạm-session | Hiện 9 dòng: `(progression, 0, rev=8)`, `(progression, 1..4, rev=128..176)`, `(equipment, 1..4, rev=16..48)`. Seed sẵn 1 dòng `('progression', 0)` ở `0009`. |
| 87 | `sprk_target_pity` | 5: `account_id`, `slot_index`, `kind`, `target`, `misses` | `(account_id, slot_index, kind)` | `slot_index → equip_items.slot_index ON DELETE CASCADE` | — | — | PvE cốt lõi | Hiện 0 dòng. Bộ đếm bảo hiểm (pity) cho tính năng SPRK reforge-until / enchant-until. |
| 88 | `response_revision_parts` | 4: `scope`, `account`, `part`, `revision` | `(scope, account, part)` | — (logic → `response_revisions`) | — | Ghi bởi `sprk_revision_bump_part` | Dữ liệu tạm-session | Hiện **91 dòng** (~22 phần/tài khoản: đánh dấu từng bảng/kind đã đổi để cache progression reload từng phần). |
| 89 | `monster_archive` | 4: `account_id`, `archive_type` (`smallint`), `monster`, `recorded_time` | `(account_id, archive_type, monster)` | `account_id → accounts.account_id` | — | — | PvE cốt lõi | Hiện 2 dòng: `(acc=4, type=7, monster=3001/3002, time='2026-12-09 09:55:27')`. Sổ tay quái vật đã hạ. |
| 90 | `profile_images` | 3: `account_id`, `image` (`bytea`), `updated_at` | `account_id` | `account_id → accounts.account_id ON DELETE CASCADE` | — | — | PvE cốt lõi | Hiện 0 dòng. Ảnh đại diện PNG tùy chỉnh do người chơi upload (tối đa 1 ảnh/tài khoản). |
| 91 | `name_tags` | 7: `tag_id`, `name`, `label`, `text_color`, `background_color`, `icon` (`bytea`), `updated_at` | `tag_id` (IDENTITY) | — | UNIQUE(`name`) | — | Cấu hình tĩnh | Hiện 0 dòng. Định nghĩa danh hiệu/pill kiểu Discord do GM tạo (`gm.py name-tag`). |
| 92 | `account_name_tags` | 3: `account_id`, `tag_id`, `assigned_at` | `account_id` | `account_id → accounts.account_id ON DELETE CASCADE`; `tag_id → name_tags.tag_id ON DELETE CASCADE` | `account_name_tags_tag(tag_id)` | Đọc bởi `sprk_display_nick()` | PvE cốt lõi | Hiện 0 dòng. Gán tối đa 1 `name_tag` cho mỗi tài khoản. |

**Tổng hợp nhanh theo 4 nhóm tính năng (92 bảng — khớp từng dòng Bảng 1):**
- **PvE cốt lõi:** **47 bảng** (tài khoản, hero, trang bị, túi đồ, đi ải, dungeon, shop, craft, inn, costume, gacha/pet/offer, nhiệm vụ, thành tựu, thư, tutorial, monster archive, profile).
- **PvP-Guild-World Boss-Chat-Ranking:** **26 bảng** (arena, guild, guild war/raid/conquest, world boss, challenge raid, co-op rooms, friends, chat, replays, recommend decks).
- **Dữ liệu tạm-session:** **14 bảng** (`sessions`, `auth_tickets`, `account_claims`, `auth_attempts`, `mail_notifications`, `inventory_ticket_redemptions`, `client_storage_reports`, `equipment_pending`, `battle_runs`, `battle_entry_holds`, `service_results`, `service_reports`, `response_revisions`, `response_revision_parts`).
- **Cấu hình tĩnh / quản trị (trong DB):** **5 bảng** (`global_mails`, `name_tags`, `service_servers`, `sprk_compensation_campaigns`, `sprk_compensation_grants`). Toàn bộ cấu hình gameplay tĩnh (37 file JSON) nằm ở `server/tables/`. *(Kiểm đếm: 47 + 26 + 14 + 5 = 92 bảng).*

---

## 4. Sơ đồ mối liên hệ giữa các bảng & 9 bảng lõi nhất

### 4.1. Quan hệ Foreign Key tường minh (30 bảng, 33 ràng buộc FK)

```text
accounts (account_id)
 ├── 1:1 ── user_info (account_id)
 ├── 1:1 ── tutorial_settings (account_id)
 ├── 1:1 ── attendance (account_id)
 ├── 1:1 ── hero_friendly_info (account_id)
 ├── 1:1 ── guild_members (account_id, UNIQUE)
 ├── 1:1 ── profile_images (account_id) [ON DELETE CASCADE]
 ├── 1:1 ── account_name_tags (account_id) [ON DELETE CASCADE]
 ├── 1:N ── heroes (account_id)
 ├── 1:N ── equip_items (account_id)
 │            ├── 1:N ── equipment_pending (slot_index) [ON DELETE CASCADE]
 │            └── 1:N ── sprk_target_pity (slot_index) [ON DELETE CASCADE]
 ├── 1:N ── items (account_id)
 ├── 1:N ── guilds (master_account_id)
 │            ├── 1:N ── guild_members (guild_id)
 │            └── 1:N ── guild_requests (guild_id) [ON DELETE CASCADE]
 ├── 1:N ── mails (account_id)
 ├── 1:N ── friends (account_id) & friends (friend_account_id)
 ├── 1:N ── campaign_progress (account_id)
 ├── 1:N ── tutorial_progress (account_id)
 ├── 1:N ── achievements (account_id)
 ├── 1:N ── sessions (account_id)
 ├── 1:N ── hero_friendly_state (account_id)
 ├── 1:N ── hero_inn_roulette_spins (account_id)
 ├── 1:N ── inventory (account_id)
 ├── 1:N ── shop_purchases (account_id)
 ├── 1:N ── coupon_redemptions (account_id)
 ├── 1:N ── client_storage_reports (account_id) [ON DELETE CASCADE]
 └── 1:N ── monster_archive (account_id)

battle_rooms (id) ── 1:N ── battle_room_members (room) [ON DELETE CASCADE]
service_replays (id) ── 1:N ── service_replay_accounts (replay) [ON DELETE CASCADE]
name_tags (tag_id) ── 1:N ── account_name_tags (tag_id) [ON DELETE CASCADE]
sprk_compensation_campaigns (campaign) ── 1:N ── sprk_compensation_grants (campaign)
```

### 4.2. Liên kết logic ngầm (không khai báo FK trong SQL, nối bằng code/trigger)

- `accounts.login_id` ↔ `credentials.login_id`, `auth_tickets.login_id`, `account_claims.login_id`
- `accounts.account_id` —< hầu hết bảng không có FK qua cột `account_id` / `account` / `owner` (`inventory_settings`, `craft_slots`, `item_boosters`, `hero_presets`, `hero_details`, `costumes`, `costume_presets`, `lobby_appearance`, `shop_stock`, `shop_purchase_ledger`, `progression_*`, `play_record_values`, `extension_state`, `battle_state`, `battle_runs`, `battle_scores`, `battle_reward_claims`, `battle_currencies`, `battle_entry_holds`, `eclipse_run_ids`, `community_state`, `community_claims`, `arena_runs`, `arena_scores`, `arena_history_archive`, `guild_battle_scores`, `guild_arena_decks`, `guild_arena_records`, `friendly_duels`, `service_decks`, `service_results`, `response_revisions`, `response_revision_parts`, `chat_messages`). Ghi chú: `account/auth.rs:113-125` (`delete_account`) tự quét `information_schema` để xóa sạch toàn bộ các bảng này theo tên cột khóa!
- `heroes.equip_item_slot_index_1..10` → `equip_items.slot_index` (nối qua truy vấn trong `inventory/hero_level.rs:73`, `inventory/equip.rs`)
- `arena_runs.id` ── 1:1 ── `arena_snapshots.run` (xóa đồng bộ qua trigger `arena_snapshots_cleanup`)
- `mails.mail_id` ── 1:1 ── `mail_notifications.mail_id` (tạo bởi trigger `mail_arrival_notification`) · `mails.global_id` → `global_mails.global_id` qua `global_mail_deliveries`
- `guilds.guild_id` —< `community_state.owner` (với `kind` = `guild_*`), `guild_battle_scores.guild_id`, `guild_arena_decks.guild_id`, `guild_arena_records.guild_id`

### 4.3. 9 bảng lõi nhất (thiếu 1 bảng là game không chạy / không đăng nhập được)

1. **`accounts`** — định danh tài khoản, `login_id`, `nick`, `session_key`, gốc FK của 25 bảng.
2. **`user_info`** — tiền tệ (`gold`, `gem`, `pay_gem`), `stamina`, `team_level`, vé chiến đấu, được đọc/ghi ở gần như mọi API (`31` file prod).
3. **`heroes`** — danh sách tướng sở hữu, level/star/transcend/skill và 10 slot trang bị đang mặc (`24` file prod).
4. **`equip_items`** — toàn bộ trang bị (52 cột chỉ số, rune, enchant, technomagic) (`20` file prod).
5. **`items`** — toàn bộ vật phẩm tiêu hao, nguyên liệu, mảnh hồn, vé (`14` file prod).
6. **`campaign_progress`** — tiến độ mở khóa & vượt ải cốt truyện (`10` file prod).
7. **`battle_state`** — trạng thái các chế độ PvE (chìa khóa hầm ngục, Tower, Shakmeh, Treasure, Dispatch, Eclipse, Dungeon...) (`13` file prod; bảng nhiều dòng nhất ở DB local).
8. **`extension_state`** — trạng thái Soul Weapon, Pet, Gacha/Summon, Offers/Shop chọn, Class Buff, Team Buff, Storage, Festival (`9` file prod).
9. **`response_revisions`** (kèm `response_revision_parts`) + **`tutorial_progress`** — đồng bộ cache tiến trình/nhiệm vụ ở login & bước hướng dẫn tân thủ (thiếu `response_revisions` mọi trigger cập nhật sẽ lỗi; thiếu `tutorial_progress` tài khoản mới không qua nổi mở màn).

---

## 5. Bảng 2 — Kiểu dữ liệu & cú pháp Postgres-only cần chuyển sang SQLite

### Thống kê tổng hợp (`server/src/` — quét có nhận diện khối `#[cfg(test)]`)

- **Macro biên dịch `sqlx::query!` / `query_as!` / `query_scalar!`:** **0 chỗ** (0 prod, 0 test). Toàn bộ query dùng runtime: `crate::db::query*` (**1.187 dòng** trong 90 file prod + 1.222 test) và `sqlx::query`/`raw_sql` (**19 dòng** trong `database.rs`, `db.rs`, `postgres.rs`).
- **Tổng số điểm Postgres-only cần chuyển đổi trong `server/src/` (prod):** **292 dòng SQL Postgres-only** (không tính `ON CONFLICT`/`RETURNING`/`$n` vốn SQLite hỗ trợ sẵn) + **602 dòng định kiểu Rust `Pg*`** trên 83 file + **18 file migration** (DDL + 57 hàm PL/pgSQL + 91 trigger).

| # | Kiểu / Cú pháp Postgres | Số lượng (Prod / Test / Migrations) | File — Dòng & Câu SQL tiêu biểu (ngắn gọn) | Gợi ý viết lại cho SQLite (F2) |
| --- | --- | --- | --- | --- |
| 1 | `GENERATED BY DEFAULT AS IDENTITY` | 0 / 0 / **21 bảng** | `0002_core.sql:5` `account_id bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY` | Đổi thành `INTEGER PRIMARY KEY AUTOINCREMENT` |
| 2 | `WITH (fillfactor = 85)` | 0 / 0 / **10 bảng** | `0002_core.sql:48`, `0003_progression.sql:29`, `0004_battle.sql:31`, `0009:14`, `0011:17` | Bỏ hẳn mệnh đề `WITH (fillfactor = 85)` |
| 3 | Kiểu `bytea` & `smallint` | 0 / 0 / **2 bảng `bytea`**, **1 cột `smallint`** | `0017_profile_images.sql:5` `image bytea`, `0018_name_tags.sql:20` `icon bytea`, `0013_monster_archive.sql:7` `archive_type smallint` | `bytea` → `BLOB`; `bigint`/`smallint` → `INTEGER` |
| 4 | `CREATE INDEX ... INCLUDE (...)` | 0 / 0 / **1 index** | `0005_community.sql:46` `CREATE INDEX arena_mission_history ON arena_runs (...) INCLUDE (mission_summary) WHERE status = 'complete'` | Bỏ `INCLUDE (mission_summary)` hoặc đưa `mission_summary` vào cuối danh sách cột index |
| 5 | `CREATE FUNCTION` PL/pgSQL & `DO $install$` & `RETURNING xmax = 0` & `to_jsonb(NEW)` | 0 / 0 / **57 hàm, 91 trigger** | `0001_helpers.sql` (19 hàm `sprk_*`), `0008_gameplay_triggers.sql` (20 trigger), `0009_response_revisions.sql` (`DO $install$`), `0011_revision_parts.sql:214` (`RETURNING xmax = 0`), `0016` | SQLite không có stored function/PL/pgSQL. Thay `sprk_*` bằng hàm built-in SQLite; viết lại 20 gameplay trigger + revision trigger bằng `CREATE TRIGGER ... BEGIN ... END;` (tham khảo lại chính commit `806971ef` trước khi port Postgres!) |
| 6 | `sprk_json*` (`sprk_json_int`, `sprk_json_text`, `sprk_json_set`, `sprk_json_remove`, `sprk_json_ints`, `sprk_json_each`, `sprk_json_array_length`, `sprk_json_type`, `sprk_json`) | **92 dòng (33 file)** / 41 test / dùng trong 2 index + triggers | `battle/mod.rs:58` `sprk_json_int(data,'$.SimulationVersion')`, `cooperative.rs:362` `sprk_json_set(entry,'$.CoopCancelled',('true')::jsonb)`, `extensions/schema.rs:7` `IN (SELECT sprk_json_ints($1))` | Dùng hàm JSON1 tích hợp của SQLite: `json_extract(doc, path)`, `json_set(doc, path, json('true'))`, `json_remove(...)`, `json_type(...)`, `json_array_length(...)`, `IN (SELECT value FROM json_each($1))` |
| 7 | `sprk_now()`, `sprk_utc_day()`, `sprk_datetime()`, `sprk_date()`, `sprk_epoch()` | **28 dòng (14 file)** / 33 test / **17 `DEFAULT`** | `0002_core.sql:10` `DEFAULT sprk_now()`, `mail.rs:53` `sprk_datetime(m.expires_at)>sprk_datetime('now')`, `tutorial/mod.rs:694` `sprk_datetime('now')` | Thay về hàm gốc SQLite: `datetime('now')`, `date('now')`, `datetime(x, mod)`, `date(x, mod)`, `CAST(strftime('%s', x) AS INTEGER)` / `unixepoch(x)`; `DEFAULT (datetime('now'))` |
| 8 | `sprk_display_nick(account_id, nick)` | **26 dòng (15 file)** / 1 test | `account/user.rs:304`, `account/lobby.rs:191`, `battle/seasons.rs:540,542`, `community/chat.rs:294,344,355`, `community/friend.rs:22,151,212,267`, `community/guild.rs:41`, `services/records.rs:292`... | Thay bằng `LEFT JOIN account_name_tags` + `CASE WHEN ... THEN char(57504) \|\| tag_id \|\| char(57505) \|\| nick`, hoặc tính ở Rust helper `display_nick(nick, tag_id)` (hoặc đăng ký UDF khi mở kết nối SQLite) |
| 9 | `::jsonb`, `jsonb_build_object`, `jsonb_build_array`, `jsonb_array_elements[_text]`, `jsonb_each_text`, `@>`, `->>` | **25 dòng (18 file)** + **3 dòng `->>`** / 10 test | `account/auth.rs:110` `team::jsonb @> jsonb_build_array($1::bigint)`; `account/name_tag.rs:68` `jsonb_array_elements_text($1::jsonb)::bigint`; `battle/archive.rs:61` `(e->>0)::smallint FROM jsonb_array_elements($2::jsonb)`; `heroes/mod.rs:96`; `inventory/hero_level.rs:71` `jsonb_each_text($2::jsonb)`; `inventory/honor_buff.rs:21` `jsonb_build_object(...)`; `progression/mission_history.rs:33` | Dùng `json_each($n)` (`json_extract(value, '$[0]')`, `key`, `value`), `json_object(...)`, `json_array(...)`, và `EXISTS (SELECT 1 FROM json_each(team) WHERE value = $1)` thay `@>` |
| 10 | `json_agg(...)` | **3 dòng (3 file)** / 1 test | `account/stamina.rs:99` `COALESCE((SELECT json_agg(hero_index) ...),'[]')::text`; `extensions/buffs.rs:12` `json_agg(idx)`; `progression/cache.rs:46` `json_agg(...)` | Đổi thành `json_group_array(...)` (built-in SQLite) |
| 11 | Type cast `::bigint`, `::text`, `::smallint`, `::numeric` | **40 dòng (23 file)** / 52 test | `battle/seasons.rs:542` `SUM(b.score)::bigint`; `community/conquest.rs:148` `SUM(b.score)::bigint`; `account/auth.rs:113` `table_name::text` | Đổi thành `CAST(x AS INTEGER)` / `CAST(x AS TEXT)` hoặc bỏ nếu SQLite đã trả đúng kiểu |
| 12 | `GREATEST(...)` / `LEAST(...)` | **17 dòng (8 file)** / 0 test | `battle/campaign.rs:840` `GREATEST(campaign_progress.best_star, excluded.best_star)`; `battle/challenge.rs:128`; `system/cheat.rs:96,380`; `0008` `LEAST(...)` | Đổi thành `MAX(a, b)` / `MIN(a, b)` (hàm vô hướng ≥2 tham số của SQLite; bọc `COALESCE` nếu có thể `NULL` vì `MAX(1, NULL)` trong SQLite trả `NULL` khác `GREATEST`) |
| 13 | `ILIKE` | **2 dòng (1 file)** / 0 test | `community/friend.rs:292,294` `a.nick ILIKE $n ESCAPE '!' OR c.username ILIKE $m` | Đổi thành `LOWER(a.nick) LIKE LOWER($n) ESCAPE '!'` |
| 14 | `SELECT ... FOR UPDATE` | **8 dòng (6 file)** / 0 test | `battle/cooperative.rs:176`, `cooperative_party.rs:23`, `cooperative_retry.rs:159,189`, `party_messages.rs:150,674`, `rooms.rs:17`, `community/mod.rs:99` | Bỏ `FOR UPDATE`; dùng `BEGIN IMMEDIATE` ở transaction ghi để khóa ghi toàn DB trong SQLite |
| 15 | `pg_advisory_xact_lock` / `pg_try_advisory_xact_lock` / `pg_advisory_lock` | **5 dòng (1 file)** / 3 test (`database.rs`) | `postgres.rs:89,97,142,152,164` (`begin_locked`, `lock_account`, `lock_arena_queue`, `lock_guild`, `try_lock_guild`) | Bỏ advisory lock Postgres: khi chuyển sang 1 tiến trình SQLite + writer pool `max_connections=1` + `BEGIN IMMEDIATE`, mọi transaction ghi tự tuần tự; giữ API no-op hoặc dùng `tokio::sync::Mutex` nhẹ trong RAM nếu cần lock mềm |
| 16 | `= ANY(ARRAY(SELECT jsonb_array_elements_text($n::jsonb)))` | **6 dòng (3 file)** / 0 test | `progression/mission_history.rs:121`, `progression/state.rs:560,570`, `system/prefetch.rs:34,35,36` | Đổi thành `kind IN (SELECT value FROM json_each($n))` |
| 17 | `CROSS JOIN LATERAL` & `unnest(ARRAY[...])` | **3 dòng (3 file)** / 0 test | `community/arena.rs:403` `LATERAL (SELECT COALESCE(...)::jsonb AS doc)`; `community/friend.rs:86` `CROSS JOIN LATERAL (SELECT b.data::jsonb AS j)`; `inventory/hero_level.rs:73` `CROSS JOIN LATERAL unnest(ARRAY[h.equip_item_slot_index_1..10])` | Viết lại bằng subquery/CTE thường; với `unnest(ARRAY[10 cột])` dùng `UNION ALL` 10 nhánh hoặc `json_each(json_array(h.equip_item_slot_index_1, ..., h.equip_item_slot_index_10))` |
| 18 | `DELETE FROM ... USING ...` | **1 dòng (1 file)** / 0 test | `account/name_tag.rs:194` `DELETE FROM account_name_tags a USING name_tags t WHERE a.account_id=$1 AND t.tag_id=a.tag_id RETURNING t.name` | Truy vấn `t.name` trước (hoặc `DELETE ... WHERE account_id=$1 RETURNING tag_id` rồi lấy `name` trong cùng tx) |
| 19 | `nextval(pg_get_serial_sequence(...)) FROM generate_series(1,$1)` | **1 dòng (1 file)** / 4 test | `tutorial/mod.rs:208` `SELECT nextval(pg_get_serial_sequence('equip_items','slot_index')) FROM generate_series(1,$1)` | Trong SQLite không có `nextval`/`generate_series`: chèn trực tiếp từng item nhận `RETURNING slot_index` hoặc đọc/tăng `sqlite_sequence` trong cùng write tx |
| 20 | `information_schema` / `pg_database` / `pg_class` | **2 dòng (1 file)** / 4 test (`database.rs`) | `account/auth.rs:113,117` `SELECT table_name::text FROM information_schema.tables ...` & `information_schema.columns` | Đổi sang `SELECT name FROM sqlite_master WHERE type='table' ...` và `SELECT name FROM pragma_table_info($1)` |
| 21 | `strpos(...)` & `left(...)` | **1 dòng prod** / 1 test (`cache.rs:287`) | `system/cheat.rs:96` `strpos(lower(COALESCE(a.nick,'')),lower($4))>0`; `progression/cache.rs:287` `left(part,20)` | Đổi `strpos(a, b)` → `instr(a, b)`; `left(s, n)` → `substr(s, 1, n)` |
| 22 | `IS DISTINCT FROM` | **1 dòng (1 file)** / 0 test (+ trong triggers) | `community/arena.rs:9` `sprk_json_int(data,'$.DuelType') IS DISTINCT FROM 1` | Đổi thành `IS NOT` (`json_extract(data,'$.DuelType') IS NOT 1` — SQLite hỗ trợ `IS NOT` NULL-safe) |
| 23 | `SET TRANSACTION ISOLATION LEVEL SERIALIZABLE` / `SET LOCAL enable_seqscan` | **1 dòng (1 file)** / 1 test (`database.rs:108`) | `postgres.rs:235` `SET TRANSACTION ISOLATION LEVEL SERIALIZABLE` | Bỏ (SQLite WAL + `BEGIN IMMEDIATE` đảm bảo serializable cho mọi write tx); test `explain()` dùng `EXPLAIN QUERY PLAN` |
| 24 | **Đã tương thích SQLite ≥ 3.35** (kiểm tra biên) | `ON CONFLICT DO UPDATE` (57), `DO NOTHING` (28), `RETURNING` (37), `FILTER (WHERE)` (1: `mission_history.rs:135`), `UPDATE ... FROM` (1: `hero_level.rs:83`), `$1..$n` (872) | `sqlx 0.9` bundle SQLite ≥ 3.45 hỗ trợ sẵn `ON CONFLICT`, `RETURNING`, `FILTER (WHERE)`, `UPDATE ... FROM`, và placeholder `$1, $2` | Giữ nguyên hầu hết; chỉ kiểm tra cú pháp alias bảng đích ở `hero_level.rs:83` (`UPDATE equip_items SET level = t.level FROM target AS t WHERE equip_items.slot_index = t.slot_index`) và bỏ `RETURNING xmax = 0` trong `0011` |
| 25 | Kiểu Rust `PgPool`, `PgConnection`, `PgRow`, `PgArguments`, `PgQueryResult`, `sqlx::Postgres` + `QueryBuilder` | **602 dòng (83 file)** / 20 test (+ `extensions/mod.rs:221`) | Rải khắp 83 file prod (chủ yếu chữ ký hàm `db: &mut PgConnection`) | Tạo type alias trung tâm trong `database.rs` (`pub type DbPool = SqlitePool; pub type DbConn = SqliteConnection; pub type DbRow = SqliteRow;`) và viết lại `db.rs` bọc `SqliteRow`/`SqliteArguments` |

> **Lưu ý về `UUID` / `TIMESTAMPTZ` / `DATE` / `SERIAL` / `ENUM` / `gen_random_uuid()` / `now()`:** Không có câu SQL nào dùng `gen_random_uuid()`, `TIMESTAMPTZ`, `DATE`, `UUID`, `SERIAL`, `CREATE TYPE ... AS ENUM` hay hàm SQL `now()` (mọi `now()` trong `server/src/` đều là hàm Rust trả `i64` Unix epoch, không phải SQL `now()`).

---

## 6. Bảng 2b — Connection Pool & Transaction (Trọng tâm cho SQLite Single-Writer ở F2)

### 6.1. Hiện trạng Pool & Khóa trên PostgreSQL

- **2 Pool tách biệt (`server/src/postgres.rs:16,45-60`, `state.rs:33-39`):**
  - `AppState.db` (read-write): `max_connections = 16` (biến `SPRK_DB_MAX_CONNECTIONS`), `acquire_timeout = 30s`, `statement_timeout = 30s`, `lock_timeout = 10s`.
  - `AppState.reads` (read-only): `max_connections = 16`, `default_transaction_read_only = on`.
- **Cơ chế serialize hiện tại:** `middleware::acting_account` (`api/system/middleware.rs:24`) gắn `ACTING_ACCOUNT` task-local cho mọi `POST` đã xác thực → `database::begin()` (`database.rs:18-23`) gọi `postgres::begin_locked()` chạy `BEGIN; SELECT pg_advisory_xact_lock(account_id)`. Khi không có `ACTING_ACCOUNT` (background worker/WS), gọi `pool.begin()` rồi tự gọi `lock_account`/`lock_guild`/`lock_arena_queue` hoặc `SELECT ... FOR UPDATE`.

### 6.2. Thống kê toàn bộ điểm mở Transaction & ghi DB (Production code — loại trừ `#[cfg(test)]`)

- **Tổng điểm gọi `begin` trong prod:** **91 dòng**, gồm:
  - **78 điểm `database::begin(&db)`** (write transaction từ HTTP handler, WS/TCP handler, background worker, GM admin)
  - **4 điểm `pool.begin()` trực tiếp** (`account/auth.rs:57`, `extensions/schema.rs:6`, `database.rs:21` fallback, `postgres.rs:233` retry helper)
  - **6 điểm `reads.begin()`** (read-only snapshot tx trên `AppState.reads`: `friend.rs:150`, `live/mod.rs:315,323`, `progression/cache.rs:64`, `progression/mission_history_sync.rs:23`, `progression/mod.rs:91`)
  - **3 dòng helper** (`database.rs:20`, `postgres.rs:86,89`)
- **Cộng thêm 22 lệnh ghi trực tiếp (auto-commit, không mở `begin()`)** chạy thẳng trên `&state.db` / `&s.db` (đáng chú ý nhất là `community/mail.rs:69` chạy định kỳ **250 ms/lần**!).

### 6.3. Danh sách toàn bộ điểm mở Transaction Ghi đồng thời (80 call-sites thực thi + 22 auto-commit)

| Nhóm / Luồng đồng thời | File — Dòng — Hàm | Loại lock hiện tại | Bảng ghi chính | Nguy cơ đụng độ ghi trên SQLite |
| --- | --- | --- | --- | --- |
| **Background workers (chạy song song với HTTP!)** | `community/mail.rs:69` `deliver_notifications` *(auto-commit, mỗi 250 ms)* | Không tx | `mail_notifications` (`DELETE`) | **CAO** — tick 4 lần/giây nếu có thư mới |
| | `battle/cooperative_dispatch.rs:95` `prepare`, `:194` `save` | `lock_account` | `battle_state` (`dispatch`) | **CAO** — chạy nền khi player vẫn gửi HTTP |
| | `battle/cooperative.rs:350` `recover_orphaned` (startup), `:685` `start_wave`, `:819` `settle`, `:843` `cancel` | `lock_account` | `battle_runs`, `battle_rooms`, `battle_room_members`, `community_state` | Trung bình–Cao khi bật Co-op/Worker |
| | `battle/cooperative_arena.rs:25` `charge`, `:51` `finish`, `:150` `cancel`, `:185` `sync_finished` | `lock_account`, `lock_arena_queue` | `arena_runs`, `arena_scores`, `friendly_duels`, `user_info`, `service_replays*` | Tắt khi tắt Online Arena |
| | `battle/cooperative_honor.rs:84` `complete` | Không lock riêng | `arena_runs` | Tắt khi tắt Online Arena |
| | `battle/cooperative_party.rs:346` `settle_party` | `lock_account` | `battle_runs`, `battle_rooms`, `battle_room_members` | Tắt khi tắt Co-op |
| | `battle/cooperative_retry.rs:158` `restart` | `FOR UPDATE` | `battle_rooms`, `battle_runs` | Tắt khi tắt Co-op |
| | `battle/party_messages.rs:48` `invite`, `:142` `send`, `:592` `reconnect`, `:645` `new_login`, `:673` `after_room_request`, `:727` `disconnected` | `lock_account`, `FOR UPDATE` | `battle_state`, `battle_rooms`, `battle_room_members` | Tắt khi tắt Co-op |
| **Startup migration** | `extensions/schema.rs:6` `migrate_technomagic` (`pool.begin`) | Không | `equip_items`, `equipment_pending` | Thấp (chỉ chạy 1 lần lúc boot trước khi nhận traffic) |
| **Account & Auth (HTTP)** | `account/auth.rs:57` `issue` (`pool.begin`), `:98` `delete_account`, `:170` `change_password`, `:192` `register` (+ auto-commit `:242,:246`) | `ACTING_ACCOUNT` | `auth_tickets`, `credentials`, `account_claims`, `auth_attempts`, `accounts` (+ toàn bộ bảng player khi xóa) | Thấp–Trung bình |
| | `account/user.rs:317,:460,:606,:607` `login` (+ auto-commit `:829` logout) | `ACTING_ACCOUNT` | `accounts`, `user_info`, `heroes`, `mails`, `tutorial_settings`, `campaign_progress`, `extension_state` | Trung bình (4 tx nối tiếp khi đăng nhập) |
| | `account/stamina.rs:165` `login`, `:195` `locked_logins`, `:382` `use_stamina` | `lock_account` | `user_info`, `community_state`, `battle_state` | Trung bình |
| | `account/coupon.rs:73` `use_coupon` | `lock_account` | `coupon_redemptions`, `mails` | Thấp |
| | Auto-commit khác: `lobby.rs:55`, `nickname.rs:32`, `profile_image.rs:79,87`, `name_tag.rs:152,167,175,188,194`, `system/storage.rs:16` | Không tx | `accounts`, `profile_images`, `name_tags`, `account_name_tags`, `client_storage_reports` | Thấp |
| **Battle PvE (HTTP)** | `battle/mod.rs:139` `execute_request` (cổng chính của mọi trận đánh PvE!), `:432` `abandon_local_run_on_lobby` | `ACTING_ACCOUNT` / `lock_account` | `battle_runs`, `battle_state`, `campaign_progress`, `user_info`, `heroes`, `equip_items`, `items`, `battle_scores`, `battle_currencies`, `battle_reward_claims`, `battle_entry_holds`, `monster_archive`, `eclipse_run_ids`, `challenge_*`, `service_decks` | **CAO** — tx dài & chạm nhiều bảng + kích hoạt nhiều trigger |
| | `battle/dungeons.rs:1887` `event_ticket` | `ACTING_ACCOUNT` | `battle_state`, `user_info` | Thấp |
| **Community / PvP / Guild / Chat / Mail (HTTP & WS)** | `community/mod.rs:215` `execute_request` (cổng chính của Guild, Arena, Warfare, Conquest) | `ACTING_ACCOUNT`, `lock_guild`, `lock_arena_queue`, `FOR UPDATE` | `guilds`, `guild_members`, `guild_requests`, `community_state`, `community_claims`, `arena_runs`, `arena_snapshots`, `arena_scores`, `guild_battle_scores`, `guild_arena_decks`, `guild_arena_records`, `mails`, `user_info` | **CAO** khi chơi Arena/Guild |
| | `community/chat.rs:381` `send_chat` (+ auto-commit `:216,:247`) | `lock_account` | `chat_messages`, `accounts` | Tắt khi tắt Chat |
| | `community/duel.rs:20` `send`, `:95` `registration_failed` | `ACTING_ACCOUNT` | `arena_runs`, `friendly_duels` | Tắt khi tắt Duel |
| | `community/friend.rs:339` `invite`, `:429` `remove`, `:511` `points` | `ACTING_ACCOUNT` / `lock_account` | `friends`, `friend_points`, `friend_daily`, `user_info` | Thấp |
| | `community/mail.rs:81,:88` `deliver_globals`, `:343` `receive` | `lock_account` | `mails`, `global_mail_deliveries`, `user_info`, `items`, `equip_items` | Trung bình |
| **Heroes / Inventory / Extensions / Live / Progression / Tutorial (HTTP)** | `extensions/mod.rs:81` `handle`, `:432` `storage_login`, `:442` `first_lobby` | `ACTING_ACCOUNT` | `equip_items`, `equipment_pending`, `sprk_target_pity`, `extension_state`, `items`, `user_info`, `costumes` | **CAO** (nâng đồ/reforge/soul weapon gọi liên tiếp) |
| | `heroes/mod.rs:264` `handle`, `:1260` `trial`; `heroes/inn.rs:106,:360,:606,:870` (+ auto-commit `:499`) | `ACTING_ACCOUNT` / `lock_account` | `heroes`, `hero_details`, `hero_presets`, `costumes`, `costume_presets`, `lobby_appearance`, `hero_friendly_info`, `hero_inn_roulette_spins`, `user_info` | Trung bình |
| | `inventory/item.rs:566,:600,:1482`; `inventory/equip.rs:95,:266`; `inventory/craft.rs:27,:58`; `inventory/shop.rs:72`; `inventory/hero_level.rs:232` | `ACTING_ACCOUNT` / `lock_account` | `items`, `equip_items`, `heroes`, `craft_slots`, `item_boosters`, `shop_stock`, `shop_purchase_ledger`, `inventory_settings`, `inventory_ticket_redemptions`, `user_info` | **CAO** (thao tác túi đồ/mặc đồ/shop/sync level) |
| | `live/mod.rs:85` `execute_request`, `:295` `snapshot` | `ACTING_ACCOUNT` | `extension_state`, `item_boosters`, `items`, `equip_items`, `user_info`, `mails` | Trung bình (gacha/pet/offers) |
| | `progression/mod.rs:87` `login`, `:270` `handle`; `progression/cache.rs:128` `get`; `progression/mission_history_sync.rs:45` `sync` | `ACTING_ACCOUNT` | `progression_login`, `progression_metrics`, `progression_claims`, `progression_main_quest`, `progression_world_events`, `attendance_calendar_state`, `mission_category_seen` | Trung bình (thường chạy song song với request khác khi về sảnh) |
| | `services/mod.rs:85` `execute_request` | `lock_account` | `service_replays*`, `service_decks`, `service_results`, `service_servers`, `service_reports`, `battle_runs`, `arena_runs` | Trung bình |
| | `tutorial/mod.rs:608,:677,:723,:797` (+ auto-commit `:76,:694`) | `lock_account` | `tutorial_progress`, `tutorial_settings`, `campaign_progress`, `heroes`, `equip_items`, `items` | Thấp |
| **GM Admin (Port 8082)** | `system/cheat.rs:119,:136,:192,:241,:419,:552` (+ auto-commit `:285,:324,:380`) | `lock_account` | `user_info`, `heroes`, `equip_items`, `items`, `campaign_progress`, `tutorial_*`, `monster_archive`, `achievements`, `attendance` | Thấp (chỉ chạy khi GM gọi lệnh) |

### 6.4. Gợi ý cấu hình SQLite Pool & Lock cho Prompt F2 (chỉ gợi ý, chưa sửa)

1. **Giữ kiến trúc 2 pool có sẵn (`AppState.db` + `AppState.reads`):**
   - **Writer pool (`AppState.db`):** đặt **`max_connections(1)`** + **`acquire_timeout(Duration::from_secs(30))`**. Trong SQLite chỉ có 1 luồng ghi tại 1 thời điểm; ép `max_connections(1)` ở tầng Rust pool giúp mọi request ghi xếp hàng gọn bằng `tokio` async semaphore, **triệt tiêu hoàn toàn lỗi `SQLITE_BUSY` do 2 connection cùng upgrade từ `DEFERRED` read sang write**!
   - **Reader pool (`AppState.reads`):** mở với `read_only(true)`, **`max_connections(4)`** (hoặc `8`), `busy_timeout(Duration::from_secs(5))`. Trong WAL mode, đọc song song hoàn toàn không bị chặn bởi writer.
2. **PRAGMA & Transaction options cho mọi connection:**
   - `journal_mode = WAL`
   - `synchronous = NORMAL` (tương đương `synchronous_commit = off` trong `docker-compose.yml:161`)
   - `busy_timeout = 10000` (10 giây — phòng khi có công cụ ngoài/GM script truy cập cùng file `kingsraid.db`)
   - `foreign_keys = ON` (bắt buộc để `ON DELETE CASCADE` ở 7 bảng hoạt động!)
   - `cache_size = -32000` (~32 MB), `temp_store = MEMORY`
   - Dùng `BEGIN IMMEDIATE` (qua `pool.begin_with("BEGIN IMMEDIATE")`) cho `database::begin()` để đảm bảo lock ghi ngay đầu giao dịch.
3. **Tối ưu điểm nóng ghi nền:** `task:mail-notifications` (`community/mail.rs:41`) đang poll `SELECT` + `DELETE` mỗi **250 ms** — ở F2 nên tăng lên `1000–2000 ms` hoặc kích bằng `tokio::sync::Notify` khi ghi `mails` để giảm wake-up đĩa.

---

## 7. Bảng 3 — Phân loại tính năng nhiều người chơi & Background Workers

> Nguyên tắc: **KHÔNG BỎ** bất kỳ tính năng nào. Chỉ phân loại vào đúng 1 trong 3 nhóm: **GIỮ DẠNG BOT**, **TẮT TẠM** (giữ nguyên code gốc), hoặc **GIỮ NGUYÊN**.

| Bảng / Cột / Worker | Tính năng | Phân loại | Nguồn đối thủ / thành viên / hạng (File + Hàm) | Ghi chú cách xử lý ở F2 (chỉ đề xuất) |
| --- | --- | --- | --- | --- |
| `arena_runs`, `arena_snapshots`, `arena_scores`, `arena_history_archive`, `service_replays`, `service_replay_accounts`, `community_state(kind='tickets')`, `community_claims(kind='arena_*')` | **PvP Arena** (League of Victory `kind=0`, League of Honor `kind=1`) | **GIỮ DẠNG BOT** | Đối thủ online: `community/arena_online.rs:10` `pair()` đọc `arena_runs WHERE status='waiting'`. **Đã có sẵn bot fallback** ở `community/arena.rs:650-664` (`SELECT account_id FROM heroes ... ORDER BY RANDOM() LIMIT 1`, tạo `MatchedNpcInfo` với `IsNpc: true`, fallback sang `-a` nếu chỉ có 1 tài khoản!). Hạng: `community/arena.rs:305-344` `ranking_kind()`/`ranked()` trên `arena_scores`. | Tắt nhánh `online::pair()` ở `arena.rs:643` (hoặc cấu hình cờ offline) để luôn rơi về nhánh bot; sau này bổ sung bảng/hàm sinh bot phong phú hơn cho cả Victory & Honor. |
| `battle_state(kind='ordeal_arena')` | **Ordeal Arena** (Đấu trường thử thách) | **GIỮ DẠNG BOT** | Đối thủ: `battle/special.rs:150-165` `opponent()` chọn ngẫu nhiên `heroes` khác tài khoản (fallback tự lấy đội hình chính mình). | Giữ nguyên cấu trúc; sau này bơm bot đối thủ theo tier. |
| `guilds`, `guild_members`, `guild_requests`, `guild_battle_scores`, `guild_arena_decks`, `guild_arena_records`, `community_state(kind='guild_*')`, `community_claims(kind='guild_*')` | **Guild, Guild Raid, Guild Conquest, Guild War (Guild Arena)** | **GIỮ DẠNG BOT** | Thành viên: `community/guild.rs` (`guild_members`). Đối thủ Guild War: `community/warfare.rs:97-143` `pair()` tìm guild khác trong `community_state WHERE kind='guild_arena'`. Hạng Conquest: `community/conquest.rs:147-166` `rankers()` tổng hợp `guild_battle_scores`. | Giữ nguyên bảng & API tạo guild/Guild Raid solo; riêng ghép đối thủ Guild War & thành viên/hạng Guild Conquest sẽ thêm guild/thành viên bot ở bước sau. |
| `battle_scores`, `world_boss_legacy_scores`, `challenge_results`, `challenge_teams`, `service_decks`, `battle_reward_claims` | **World Boss, Event World Boss, Challenge Raid, Bảng xếp hạng & Recommend Decks** | **GIỮ DẠNG BOT** | Hạng World Boss: `battle/seasons.rs:531-550` `rankers()` truy vấn `battle_scores`. Hạng Challenge Raid: `battle/challenge.rs:156` (`challenge_results`, `challenge_teams`). Đội hình gợi ý: `services/records.rs:62` (`service_decks`). | Giữ nguyên gameplay đánh boss & nhận thưởng; có thể seed điểm bot vào `battle_scores`/`challenge_results` sau để bảng xếp hạng sống động. |
| `friends`, `friend_points`, `friend_daily` | **Friends** (bạn bè, gửi/nhận điểm tình bạn, inspect) | **GIỮ DẠNG BOT** | Danh sách/tìm kiếm/gửi điểm: `community/friend.rs:212` `get_friend_list`, `:267` `search_friend`, `:490` `points`. | Giữ bảng & API; sau này thêm 1 số tài khoản NPC/bot bạn bè để người chơi offline vẫn hoàn thành nhiệm vụ `SendFriendshipPoint` / `FriendRequest`. |
| `chat_messages` · Worker: `main.rs:128-134` (`chat::serve`), `websocket.rs:40` (`/ws/chat`), `community/chat.rs:305` (`send_chat`) | **Chat thế giới, Chat Guild, Whisper & WebSocket/TCP Chat** | **TẮT TẠM** | `community/chat.rs:97` `serve()`, `:305` `send_chat()`, `websocket.rs:40` `chat()`. | Giữ nguyên toàn bộ code & bảng `chat_messages`. Tắt bằng config/cờ tại `main.rs:128-134` (không mở TCP chat nếu tắt) và trong `community/chat.rs::send_chat` (chặn broadcast world/whisper/guild chat). *Lưu ý:* giữ lại `ChatHub::notify` nội bộ hoặc đảm bảo thông báo thư không phụ thuộc chat online. |
| `friendly_duels` | **Friendly Duel** (Thách đấu trực tiếp real-time) | **TẮT TẠM** | `community/duel.rs:15` `supported()`, `:18` `send()`, `community/arena_online.rs:10` `pair()`. | Giữ nguyên code & bảng; tắt gọn bằng cách cho `duel::supported()` trả `false` hoặc trả mã lỗi nhẹ ở `duel::send()`. |
| `battle_rooms`, `battle_room_members`, `service_servers`, `service_reports`, `service_results` · Workers: `main.rs:135-141` (`cooperative::serve`), `websocket.rs:46` (`/ws/battle`), `cooperative.rs:322` (`task:conquest-liveness`), `:329` (`task:conquest-cleanup`), `cooperative_retry.rs:95` (`task:battle-retry-vote`) | **Co-op Party Raid, Multiplay Room & Real-time Battle Server** | **TẮT TẠM** | `battle/rooms.rs:execute`, `battle/party_messages.rs:supported()`, `battle/cooperative.rs:serve()`, `websocket.rs:46` `battle()`. | Giữ nguyên code & bảng; tắt luồng ghép phòng nhiều người ở `rooms.rs` / `party_messages.rs`. **Cảnh báo:** `cooperative::serve` đang dùng chung cho **PvE Dispatch simulation** (`cooperative_dispatch.rs` + `BATTLE_WORKER_EXECUTABLE`) — khi tắt Co-op online phải giữ luồng worker nội bộ nếu vẫn chạy Dispatch! |
| `accounts`, `credentials`, `auth_tickets`, `account_claims`, `auth_attempts`, `user_info`, `heroes`, `hero_details`, `hero_presets`, `costumes`, `costume_presets`, `lobby_appearance`, `hero_friendly_info`, `hero_inn_roulette_spins`, `equip_items`, `items`, `equipment_pending`, `sprk_target_pity`, `extension_state`, `inventory_settings`, `inventory_ticket_redemptions`, `craft_slots`, `item_boosters`, `shop_stock`, `shop_purchase_ledger`, `campaign_progress`, `battle_state`, `battle_runs`, `battle_currencies`, `battle_reward_claims`, `battle_entry_holds`, `eclipse_run_ids`, `monster_archive`, `tutorial_progress`, `tutorial_settings`, `progression_*` (7 bảng), `attendance_calendar_state`, `mission_category_seen`, `play_record_values`, `mails`, `global_mails`, `global_mail_deliveries`, `mail_notifications`, `coupon_redemptions`, `profile_images`, `name_tags`, `account_name_tags`, `client_storage_reports`, `response_revisions`, `response_revision_parts` · Workers: `task:mail-notifications`, `task:dispatch-scan`/`preparation`, `system/cheat.rs` (GM) | **Toàn bộ PvE cốt lõi** (Tài khoản, Đi ải, Boss/Tower/Shakmeh/Eclipse/Dispatch, Nâng đồ/Reforge/Technomagic/Soul Weapon, Nâng Hero/Inn/Costume, Gacha/Pet/Shop/Craft, Nhiệm vụ/Thành tựu/Điểm danh/Thư/Tutorial) | **GIỮ NGUYÊN** | Các module tương ứng trong `api/account/`, `api/battle/`, `api/heroes/`, `api/inventory/`, `api/extensions/`, `api/live/`, `api/progression/`, `api/tutorial/`, `api/episodes.rs`, `api/festivals/`, `api/community/mail.rs`, `api/system/`. | Giữ nguyên 100% tính năng, chỉ chuyển lớp DB sang SQLite và giảm tần suất poll của `task:mail-notifications`. |

### Tóm tắt phân loại dữ liệu cho `kingsraid.db` (SQLite)

- **Cần giữ schema + dữ liệu mẫu khởi tạo / người chơi:** **47 bảng PvE cốt lõi** + 1 dòng seed `response_revisions('progression', 0, 0)` + **5 bảng cấu hình/quản trị tĩnh** (tạo schema rỗng sẵn, không cần seed mẫu vì 37 file JSON ở `server/tables/` đã cung cấp toàn bộ config tĩnh).
- **Giữ schema rỗng phục vụ Bot sau này:** **26 bảng nhóm PvP-Guild-World Boss-Chat-Ranking** (không xóa bảng nào; sau này bước Bot chỉ việc nạp dữ liệu bot vào `accounts`/`heroes`/`arena_scores`/`guilds`/`battle_scores`...).
- **Có thể bỏ qua dữ liệu cũ khi copy sang `kingsraid.db` (nhưng vẫn giữ schema tạo bảng rỗng):** **14 bảng Dữ liệu tạm-session** (`sessions`, `auth_tickets`, `account_claims`, `auth_attempts`, `mail_notifications`, `inventory_ticket_redemptions`, `client_storage_reports`, `equipment_pending`, `battle_runs`, `battle_entry_holds`, `service_results`, `service_reports`, `response_revisions` chỉ cần seed dòng `('progression', 0)`, `response_revision_parts`) + các bảng legacy/audit rỗng (`sessions`, `hero_friendly_state`, `inventory`, `shop_purchases`, `world_boss_legacy_scores`, `sprk_compensation_*`).

---

## 8. Rủi ro & chỗ chưa xác nhận

1. **Quy mô dữ liệu production thực tế — CHƯA XÁC NHẬN:** Container `sprk-postgres-1` local chỉ có **4 tài khoản test** (tổng < 2 MB), nên chưa đo được dung lượng thực tế của `equip_items`, `arena_runs`, `arena_snapshots`, `service_replays`, `chat_messages` trên DB production nhiều người chơi (ước lượng dựa trên comment trong `0015_dispatch_dead_weight.sql`, `0016_equipment_progression_parts.sql`, `arena.rs:836`). Tuy nhiên cho mục tiêu **offline / 1 người chơi cục bộ** với `kingsraid.db`, dung lượng dự kiến chỉ vài MB đến vài chục MB.
2. **Script Python & công cụ ngoài `server/src/` — CHƯA QUÉT SÂU:** Các file `server/gm.py`, `server/scripts/*`, `start_server.bat`, `docker-compose.yml` chưa được quét chi tiết từng dòng SQL Postgres (nằm ngoài phạm vi `server/src/` của F1). Nếu F2 muốn chạy GM local trên SQLite, cần đọc thêm `server/gm.py` và `server/scripts/`.
3. **Liên đới giữa Co-op Battle Server và PvE Dispatch:** `main.rs:135-186` dùng chung `cooperative::serve` + `BATTLE_WORKER_EXECUTABLE` cho cả Co-op nhiều người lẫn Dispatch offline. Nếu Sư Huynh muốn giữ Dispatch chạy bằng native worker ở chế độ offline, cần giữ listener nội bộ `127.0.0.1` và chỉ tắt phần ghép phòng multiplay.
4. **Hiệu năng & độ phức tạp của 71 trigger `response_revisions` / `response_revision_parts` trên SQLite:** Migration `0011_revision_parts.sql` dùng PL/pgSQL + `RETURNING xmax = 0` + `WITH folded AS (DELETE ... RETURNING)` (SQLite **không hỗ trợ** `DELETE ... RETURNING` trong CTE `WITH` hoặc `xmax` trong trigger). Cần quyết định ở F2: (a) viết trigger SQLite gọn hơn (giống bản trước commit `49a1c208` ở `806971ef`), hoặc (b) đơn giản hóa `response_revision_parts` (bỏ logic gộp ngày `folded` trong trigger, dọn theo kỳ hoặc bump mức bảng) để tránh tăng độ phức tạp không cần thiết cho 1 người chơi.
5. **Điểm lợi lớn từ lịch sử Git (cần Sư Huynh xác nhận hướng dùng):** Commit `806971ef` (ngay trước `49a1c208` ngày 2026-11-11) vẫn còn nguyên bản SQLite của server (`sqlx` feature `"sqlite"`, 165 file `.rs`), cách `HEAD` 257 commit (có thêm các tính năng mới từ `0010` → `0018` như `sprk_target_pity`, `response_revision_parts`, `monster_archive`, `profile_images`, `name_tags`). Có thể **tham khảo** `806971ef` cho DDL/trigger SQLite gốc, nhưng **không revert** để giữ toàn bộ tính năng mới tới `774a3601`.
6. **Hệ thống test (`server/src/*_tests.rs` & `database.rs::test_support`):** Hiện `test_pool()` bắt buộc `SPRK_TEST_POSTGRES_URL` và dùng `CREATE DATABASE ... TEMPLATE` + `pg_advisory_lock`. Ở F2 cần chuyển `test_support` sang SQLite file tạm / in-memory (`sqlite::memory:` hoặc temp file WAL) và cập nhật các dòng SQL Postgres-only trong 37 file test (41 `sprk_json`, 33 `sprk_time`, 52 `::cast`, 10 `jsonb`, 4 `generate_series`).

---

## 9. Đề xuất thứ tự làm ở Prompt F2 (chỉ đề xuất, không sửa code)

1. **Bước 1 — Đổi Dependency & Lớp DB trung tâm (`Cargo.toml`, `database.rs`, `db.rs`, `postgres.rs` → `sqlite.rs`):**
   - Đổi `sqlx` feature từ `"postgres"` sang `"sqlite"` (giữ `"runtime-tokio"`, `"chrono"`).
   - Tạo type alias thống nhất (`DbPool`, `DbConn`, `DbRow`, `DbQueryResult`) trong `database.rs` và đổi 602 chỗ `Pg*` trên 83 file sang type alias mới.
   - Cấu hình 2 pool SQLite (`AppState.db` writer `max_connections(1)` + `BEGIN IMMEDIATE` + WAL/FK/busy_timeout 10s; `AppState.reads` reader `max_connections(4)` read-only). Biến `lock_account`/`lock_guild`/`lock_arena_queue` thành no-op an toàn (hoặc mutex nhẹ).
2. **Bước 2 — Viết bộ Migration SQLite mới (gộp sạch `0001`–`0018` cho `kingsraid.db`):**
   - Chuyển 92 bảng sang SQLite DDL (`INTEGER PRIMARY KEY AUTOINCREMENT`, `BLOB`, bỏ `fillfactor`, bỏ `INCLUDE`, `DEFAULT (datetime('now'))`).
   - Chuyển 19 index (dùng `json_extract` thay `sprk_json_*`), 20 gameplay trigger (`0008`), và trigger `response_revisions` / `response_revision_parts` (bỏ `xmax` và CTE `DELETE RETURNING`).
3. **Bước 3 — Chuyển 292 dòng SQL Postgres-only trong `server/src/` (theo từng nhóm):**
   - Nhóm máy móc dễ thay trước: `sprk_json*` (92), `sprk_time` (28), `::cast` (40), `GREATEST`/`LEAST` (17), `FOR UPDATE` (8), `= ANY(ARRAY(...))` (6), `json_agg` (3), `ILIKE` (2), `strpos` (1), `IS DISTINCT FROM` (1).
   - Nhóm đặc thù cần viết tay cẩn thận: `sprk_display_nick` (26 dòng — tạo helper hoặc `LEFT JOIN`), `::jsonb`/`jsonb_*` (25 dòng), `LATERAL`/`unnest` (3 dòng: `arena.rs:403`, `friend.rs:86`, `hero_level.rs:73`), `DELETE ... USING` (`name_tag.rs:194`), `nextval/generate_series` (`tutorial/mod.rs:208`), `information_schema` (`auth.rs:113,117`), `UPDATE ... FROM` (`hero_level.rs:83`).
4. **Bước 4 — Thêm cờ cấu hình chế độ Offline (tắt tạm online, giữ nguyên code):**
   - Tắt tạm theo Bảng 3: Online Chat/WS chat, Friendly Duel, Co-op multiplay rooms, nhánh `online::pair()` trong Arena (đi thẳng vào nhánh bot offline có sẵn).
   - Giảm nhịp `task:mail-notifications` từ 250 ms lên 1–2 s.
5. **Bước 5 — Cập nhật `test_support` & chạy toàn bộ kiểm thử:**
   - Chuyển `database.rs::test_support` sang SQLite temp file (WAL + `foreign_keys = ON`), chuyển các query test còn lại, chạy `cargo test` và kiểm tra khởi tạo sạch file `kingsraid.db` từ đầu + đăng nhập + đi ải + nâng đồ + arena bot trên client local.
