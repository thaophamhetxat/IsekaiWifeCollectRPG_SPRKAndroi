-- F4.2: SPRK offline bots. The plan for eighty bots, ids 900001-900080. The
-- offline server (`api::community::bots`, run only in offline mode) creates
-- their accounts from these rows and fills them in: Heroes, costumes, guilds,
-- Arena registrations and daily growth. Online servers and tests keep the rows
-- but never get bot accounts. Adds rows only; player data is untouched.
--
-- Tiers by slot: 1-25 weak, 26-55 medium, 56-75 strong, 76-80 elite.
-- Guild slot 0-7 spreads every tier over eight guilds (slot 0 is guild A).

CREATE TABLE bot_accounts (
    account_id INTEGER PRIMARY KEY,
    slot INTEGER NOT NULL UNIQUE,
    tier TEXT NOT NULL CHECK (tier IN ('weak', 'medium', 'strong', 'elite')),
    guild_slot INTEGER NOT NULL,
    -- Heroes the bot rotates through (JSON array of Hero indices).
    pool TEXT NOT NULL DEFAULT '[]',
    -- UTC day number (unix seconds / 86400) the bot was created / last updated.
    born_day INTEGER NOT NULL DEFAULT 0,
    last_day INTEGER NOT NULL DEFAULT 0
);

WITH RECURSIVE n(slot) AS (SELECT 1 UNION ALL SELECT slot + 1 FROM n WHERE slot < 80)
INSERT OR IGNORE INTO bot_accounts(account_id, slot, tier, guild_slot)
SELECT 900000 + slot, slot,
       CASE WHEN slot <= 25 THEN 'weak' WHEN slot <= 55 THEN 'medium' WHEN slot <= 75 THEN 'strong' ELSE 'elite' END,
       (slot - 1) % 8
FROM n;
