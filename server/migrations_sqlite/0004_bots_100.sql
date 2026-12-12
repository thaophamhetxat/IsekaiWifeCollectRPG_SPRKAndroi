-- F6: nineteen more SPRK offline bots, ids 900081-900099, so the player and
-- 99 bots fill a top-100 board; and four guilds instead of eight. Changes the
-- bot plan only: accounts, Heroes and guild moves are done by the offline
-- server (`api::community::bots`, `bot_guilds`). Player data is untouched.
--
-- New tiers: 4 weak, 5 medium, 6 strong, 4 elite (99 bots: 29/35/26/9).
-- Guild slot 0 is the open guild A: 24 bots and a seat for the player. Slots
-- 1-3 get 25 bots each. Old slots 4-7 merge into 0-3 (slot modulo 4), so a
-- bot of guilds A-D stays where it is.

UPDATE bot_accounts SET guild_slot = guild_slot % 4;

INSERT OR IGNORE INTO bot_accounts(account_id, slot, tier, guild_slot) VALUES
    (900081, 81, 'weak', 0), (900082, 82, 'weak', 1), (900083, 83, 'weak', 2), (900084, 84, 'weak', 3),
    (900085, 85, 'medium', 0), (900086, 86, 'medium', 1), (900087, 87, 'medium', 2), (900088, 88, 'medium', 3), (900089, 89, 'medium', 1),
    (900090, 90, 'strong', 0), (900091, 91, 'strong', 1), (900092, 92, 'strong', 2), (900093, 93, 'strong', 3), (900094, 94, 'strong', 2), (900095, 95, 'strong', 3),
    (900096, 96, 'elite', 0), (900097, 97, 'elite', 1), (900098, 98, 'elite', 2), (900099, 99, 'elite', 3);
