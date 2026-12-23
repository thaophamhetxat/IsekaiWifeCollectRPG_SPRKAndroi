#!/usr/bin/env python3
"""Tower of Challenge floors above 80 (TowerIndex 21, ChapterIndex 5001).

This file is the only place those floors are defined. It writes the client patches
client/tables/tower/*.json and the matching server rows, so both always agree:

    python server/scripts/tables/build_tower_floors.py
    python client/scripts/build/build_tables.py

Boss stats are given as final values; the script turns them into MonsterTierTable
multipliers from the creature's own stat rows. The source raid, Guild and Eclipse
waves are only read: their raid-only wave skills are simply not copied.
"""
import json
import re
from pathlib import Path
import subprocess
import sys
import tempfile

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO))
from client.scripts.build import build_tables  # noqa: E402

TOWER, CHAPTER = 21, 5001
# Floors 81+ fight for five minutes; 1-80 keep the native 90 s + 30 s.
BATTLE_DEFINE = "ChallengeTowerLong"
BATTLE_SECONDS = 300
# Floors 81+ are fought by a main team the player controls and two automatic supports,
# cost one Ruby per entry instead of a Tower key, and remember their own teams.
MAIN_HEROES, SUB_HEROES, ENTRY_RUBY = 4, 2, 1
LONG_STORAGE = "ChallengeTowerSix"
# The sweep count covers a whole climb. Tower keys (floors 1-80; 81+ cost Rubies) keep
# their cap of 100.
CLIMB_LIMIT = 150
KEY_LIMIT = 100
# Wave-only skills that are not copied: guild raid buffs, and ARCDIM's ForceAutoMode, which
# would take the main team out of the player's hands.
SKIPPED_EXTRAS = {342896, 342897, 342899, 59, 7208070}
# Chapters whose wave-only skills belong to the boss's own fight (guild raid, challenge raid,
# Techno-Magic, Eclipse, punishment raid). Story, prison and event waves only add scripts,
# shields and event triggers of their mode.
KIT_CHAPTERS = {10, 8218, 70000, 70001, *range(921, 929), *range(6001, 6011)}
CLASSES = ("KNIGHT", "WARRIOR", "ASSASSIN", "ARCHER", "MECHANIC", "WIZARD", "PRIEST")
# Bosses whose own kit makes them unkillable in a one-wave tower battle, or ends it by itself:
# HP locks between raid phases, Siegfried's two revivals (four HP bars), Luciteron's death after
# 119 s (a survival raid). The tower fights a copy without those skills; the original stays as
# it is. new index: (source creature, removed skills)
CLONES = {
    910002: (35950, {3595031}),  # ARCDIM Delta
    910003: (60004, {441279, 441280}),  # Scalaxia; the second is the raid's rest at 70% HP, which ends a tower battle
    910004: (60005, {441379, 441380}),  # Zyrrkinoth
    910005: (60003, {441144, 441180}),  # Temeraire
    910006: (60006, {441444}),  # Armarta
    910007: (6601, {660150, 660153}),  # Urkak
    910008: (33027, {3300003, 3300004}),  # Kibeord; the first is a 15% shield below 20% HP, back every 20 s
    910009: (6602, {660262, 660264, 660267}),  # Satria
    910010: (6605, {660551}),  # Sithrael
    910011: (35940, {3594031}),  # ARCDIM Cross Zeta
    910012: (35910, {3591030, 3591031, 3591032}),  # Siegfried
    910013: (6608, {660851}),  # Kallax
    910014: (60002, {6000244}),  # Apocalypsion
    910015: (35930, {3593031}),  # ARCDIM Cross Delta
    910016: (60007, {6000761}),  # Luciteron
    910017: (33017, {3300003, 3300004}),  # Guardian Golem Omega
    910018: (35001, {3300003, 3300004}),  # Guardian Golem Upsilon
    910019: (33020, {3300003, 3300004}),  # Guardian Meginer
    910020: (33023, {3300003, 3300004}),  # Guardian Eraser
    910021: (40179, {3300003, 3300004}),  # Guardian Remore
    910022: (1009, {100940}),  # Billionaire goblin: every hit took 1 HP
}
# Raid numbers made for a party that breaks the boss's gauge, dodges by hand or brings healing
# cuts. The tower's boss carries one more hidden OnStart skill that changes them, so skill
# indexes, names and icons stay the originals. creature: [(skill, operation, field, value,
# value index)]; field "Disabled" switches the operation off,
# "End" ends a running one. (operation type, value) adds a standing operation: the raid's armour
# expects a party that breaks the gauge, which a tower team of six cannot do in five minutes.
TUNES = {
    # Urkak, Obrigard: their summons take the floor's tier, not a raid level's.
    910007: [(660120, 2, "Value", "0", 3), (660151, 2, "Value", "0", 3),
             (660154, 3, "Value", "0", 3), (660160, 1, "Value", "0", 3)],
    # Bleeding 1% -> 0.5% of maximum HP per second; 20% -> 4% per active skill used while bleeding.
    6604: [(660420, 3, "Value", "0", 3), (660430, 2, "Value", "5", 0), (660431, 1, "Value", "40", 0),
           (660431, 2, "Value", "5", 0)],
    # Wind beam 11.8% -> 1% of maximum HP per hit (over twenty hits); hits its veil swallows 400 -> 20.
    910009: [(660230, 1, "Type", "GetMagicalDamageByMaxHpR", 0), (660230, 1, "Value", "10", 0),
             (660230, 1, "Value", "0", 1), (660230, 2, "Type", "GetMagicalDamageByMaxHpR", 0),
             (660230, 2, "Value", "10", 0), (660230, 2, "Value", "0", 1), (660250, 1, "Value", "20", 0)],
    # No party kill at the third mark; burning 6% -> 2%, endless disaster 10% -> 0.4% per second.
    # The breath healed 3000% -> 20% of the damage it dealt.
    910013: [(660835, 3, "Disabled", "True", 0), (660822, 1, "Value", "200", 0), (660812, 2, "Value", "2", 0),
             (660850, 2, "Value", "10", 0), (660853, 2, "Value", "10", 0)],
    # Garrow heals 10% -> 1% every 19 s, and 100% -> 20% of the damage its bleeding blow deals;
    # its guard (10 of every 15 s) adds 100% -> 40% defence.
    6606: [(660640, 3, "Value", "10", 0), (660642, 1, "Value", "200", 0),
           (660610, 1, "Value", "400", 0), ("ModToughness", "-300")],
    6603: [("ModToughness", "-250")],  # Kerberen
    # Thorpe: no 8.5% shield and no 30% physical cover after every skill.
    6607: [(660742, 1, "Disabled", "True", 0), (660770, 4, "Disabled", "True", 0),
           ("ModToughness", "-400"), ("ModDefensePower", "-650")],
    35920: [(3592020, 1, "Value", "600", 0)],  # Ascalon's shield (20 of every 33 s) stops 90% -> 60%
    910015: [(3593020, 5, "Value", "250", 0)],  # ARCDIM Cross Delta's stealth dodge 50% -> 25%
    910003: [("ModMagicalBlockChance", "-600"), ("ModToughness", "-250")],  # Scalaxia blocks 100% -> 40% of magic hits
    70200: [(7020020, 2, "Value", "3", 0), (7020020, 3, "Value", "3", 0)],  # Scavir heals 6% -> 0.6% every 10 s
    # Galgoria regenerated 0.7% per second from the start: ended (it may start before this skill).
    35900: [(3590041, 3, "Disabled", "True", 0), (3590041, 3, "End", "", 0)],
    40098: [(4009530, 2, "Disabled", "True", 0)],  # two slimes with most of its HP every 18 s
    # Apocalypsion regenerates 2.5% -> 0.1% per second after 50 s, 1.5% -> 0.1% per hit; no last party kill.
    # Its basic attack no longer adds 6.7% of maximum HP; the third blow 20% -> 8%.
    910014: [(6000200, 2, "Disabled", "True", 0), (6000201, 6, "Type", "GetMagicalDamageByMaxHpR", 0),
             (6000201, 6, "Value", "80", 0), (6000201, 6, "Value", "0", 1),
             (6000250, 2, "Value", "1", 0), (6000211, 1, "Value", "1", 0), (6000242, 1, "Disabled", "True", 0)],
    # Altigma heals 100% -> 3% per cast (24 s); no party kill at the fifth petrification.
    60008: [(6000810, 1, "Value", "3", 0), (6000832, 8, "Disabled", "True", 0)],
}

# Difficulty: multiples of floor 80 that only ever rise. Milestones (every fifth floor) add a
# step that stays. HP_SCALE stretches fights toward the five-minute limit without touching
# attack, which is what decides one-hit kills.
FLOOR80 = dict(hp=1_984_633_943, atk=7_915_200, df=197_880)
HP_SCALE = 3.0
MILESTONE_HP = {85: 0.08, 90: 0.10, 95: 0.12, 100: 0.30}
MILESTONE_HP.update({f: 0.40 if f == 150 else 0.15 if f % 10 == 0 else 0.12 for f in range(105, 151, 5)})
MILESTONE_ATK = {f: 0.04 if f in (100, 150) else 0.02 for f in MILESTONE_HP}
# A boss without a skill that hits for a share of its target's maximum HP has this many
# times its floor's HP (temporary value; 1 for bosses that have one).
NO_MAX_HP_SKILL_HP = 10
# Boss level: floor 81 is Lv101, one more per floor.
LEVEL_OFFSET = 20


def difficulty(floor):
    step = floor - 80
    hp = 1 + 0.04 * step + sum(v for f, v in MILESTONE_HP.items() if f <= floor)
    atk = 1 + 0.012 * step + sum(v for f, v in MILESTONE_ATK.items() if f <= floor)
    return dict(hp=round(FLOOR80["hp"] * hp * HP_SCALE), atk=round(FLOOR80["atk"] * atk),
                df=round(FLOOR80["df"] * (1 + 0.005 * step)))


# (chapter, dungeon, creature) of the source wave row whose boss each floor borrows, by tab of
# the game's monster book: floors 90-150 by ten are the seven hardest challenge raid bosses
# (Urkak, the eighth, waits below floor 90) and 95-145 by ten the Techno-Magic bosses, both
# rising by their HP at the hardest difficulty. The other floors take Eclipse, chapter and
# guild raid bosses, then the punishment raid (141+; Tersio and Solenis are 21 and 19 m wide,
# too large for the tower's arena), and last prison and event bosses (102-127). No boss twice.
BOSSES = {
    81: (6002, 1, 3404), 82: (8218, 1, 70300), 83: (2, 26, 4201), 84: (6004, 1, 3406),
    85: (4, 26, 18101), 86: (1, 20, 1301), 87: (8218, 1, 70200), 88: (921, 1, 910007),
    89: (8218, 1, 70400), 90: (928, 1, 910013), 91: (6008, 1, 3410), 92: (6006, 1, 3407),
    93: (6007, 1, 3409), 94: (8218, 1, 70100), 95: (10, 4003, 910002), 96: (2, 21, 2301),
    97: (6005, 1, 3405), 98: (6003, 1, 3403), 99: (3, 26, 8301), 100: (926, 1, 6606),
    101: (6010, 1, 910022), 102: (20001, 1, 19002), 103: (20001, 3, 19003), 104: (20001, 5, 32016),
    105: (10, 1209, 35920), 106: (20004, 1, 20003), 107: (20002, 1, 34002), 108: (30039, 1, 21201),
    109: (30051, 2, 17202), 110: (922, 1, 910009), 111: (30037, 1, 40170), 112: (30030, 3, 40121),
    113: (30030, 5, 40122), 114: (30045, 10, 40242), 115: (10, 3103, 910011), 116: (30046, 3, 35012),
    117: (30050, 2, 37009), 118: (30035, 1, 910017), 119: (30037, 4, 910018), 120: (923, 1, 6603),
    121: (30031, 5, 910019), 122: (30031, 6, 910020), 123: (30037, 8, 910021), 124: (30028, 3, 40098),
    125: (10, 3103, 910015), 126: (30040, 7, 40215), 127: (30040, 14, 40221), 128: (30028, 5, 40103),
    129: (9, 50, 33002), 130: (927, 1, 6607), 131: (8, 35, 32206), 132: (5, 21, 5301),
    133: (7, 26, 10401), 134: (6, 21, 9301), 135: (10, 2109, 910012), 136: (7, 12, 10301),
    137: (11, 10, 10501), 138: (8, 110, 32320), 139: (9, 111, 910008), 140: (925, 1, 910010),
    141: (6001, 7, 3421), 142: (70001, 2, 60008), 143: (70001, 1, 910016), 144: (70000, 1, 910005),
    145: (10, 1009, 35900), 146: (70000, 2, 910003), 147: (70000, 4, 910006), 148: (70000, 3, 910004),
    149: (70000, 5, 910014), 150: (924, 1, 6604),
}

# Big reward of a floor: the first clear of each monthly period, paid once per floor and
# period (server claim kind "tower_month", so a paid tower reset cannot pay it again).
# Gold starts at GOLD_BASE and grows 4% per floor; the milestones pay more Rubies and the
# three star selector instead of the one star selector.
MILESTONES = set(range(85, 151, 5))
GOLD_BASE, GOLD_GROWTH = 1_000_000, 1.04
GEM_FLOOR, GEM_MILESTONE = 500, 1000
TICKET_1_STAR = "ALL_UNIQUE_SELECT_ITEM_STAR_1_0"  # 700134, every unique weapon and treasure
TICKET_3_STAR = "ALL_UNIQUE_SELECT_ITEM_STAR_3_15"  # 700099, the same list at three stars
BRILLIANT_ETHER, ETHER_FLOORS, ETHER_COUNT = "SOULWEAPON_ETHER_4", set(range(90, 151, 10)), 50
# Tower-only stones: every floor's big reward rolls each of them independently. They are
# registered as items by client/tables/tower/20-tower-stones.json and server/tables.
STONES = ("SPRK_TOWER_BREAKTHROUGH_STONE", "SPRK_TOWER_POTENTIAL_STONE")
STONE_COUNT = (1, 5)
# Every floor's big reward also gives the 200M EXP potion (client/tables/ascend).
EXP_POTION, EXP_POTION_COUNT = "SPRK_EXPPOTION_BLUE", 3
# Replays of a floor already passed this period (and sweeps over it): a sure gold reward
# that grows 4% per floor, and two independent 5% rolls (rates are per mille). A replay
# costs REPLAY_RUBY Rubies instead of ENTRY_RUBY (server BattleRules TowerReplayCost).
REPLAY_GOLD_BASE, REPLAY_GOLD_GROWTH = 100_000, 1.04
REPLAY_ITEMS = ((EXP_POTION, 50), ("SPRK_TOWER_BREAKTHROUGH_STONE", 50))
REPLAY_RUBY = 100
# Extra creatures of a source wave that fight beside a boss: {floor: [(creature, z offset)]}.
ADDS = {}
ADD_HP = 0.12
# HP of the creatures a boss spawns, as a share of its floor's row, where the boss itself has no
# HP multiplier: Obrigard is immune to one damage type while its head lives.
SUMMON_HP = {150: 0.1}


# Raid copies used as tower bosses that ship without a name in any language.
NAMES = {"CREATURE_NAME_7703": "Kerberen", "CREATURE_NAME_7705": "Sithrael", "CREATURE_NAME_7707": "Thorpe",
         "CREATURE_NAME_7706": "Garrow"}
LANGUAGES = ("English", "Vietnamese", "Korean", "Japanese", "ChineseSimplified", "ChineseTraditional",
             "French", "German", "Russian", "Thai")


def first_gold(floor):
    return round(GOLD_BASE * GOLD_GROWTH ** (floor - 81))


def first_items(floor):
    """(code, lowest count, highest count) of the floor's big reward."""
    items = [(TICKET_3_STAR if floor in MILESTONES else TICKET_1_STAR, 1, 1)]
    if floor in ETHER_FLOORS:
        items.append((BRILLIANT_ETHER, ETHER_COUNT, ETHER_COUNT))
    items += [(code, *STONE_COUNT) for code in STONES]
    return items + [(EXP_POTION, EXP_POTION_COUNT, EXP_POTION_COUNT)]


FLOORS = {floor: dict(boss=BOSSES[floor], gold=first_gold(floor),
                      gem=GEM_MILESTONE if floor in MILESTONES else GEM_FLOOR, items=first_items(floor),
                      adds=ADDS.get(floor, []), **difficulty(floor)) for floor in BOSSES}


def first_index(floor):
    # 500201-500250 belong to other rewards, so floors past 100 start a range of their own.
    return 500100 + floor if floor <= 100 else 500400 + floor


def repeat_index(floor):
    # 500301-500400 are the retired once-per-account rows of the first release.
    return 500200 + floor if floor <= 100 else 500500 + floor


def tier_index(floor, add=False, summon=False):
    """Boss tier ...14; wave adds ...11; creatures the boss spawns mid-fight ...13."""
    return 50_010_000 + floor * 100 + (11 if add else 13 if summon else 14)


def tune_index(floor):
    return 50_010_000 + floor


def replay_gold(floor):
    return round(REPLAY_GOLD_BASE * REPLAY_GOLD_GROWTH ** (floor - 81))


def dump(native: Path, table: str, work: Path) -> list[dict]:
    out = work / f"{table}.json"
    project = REPO / "client/tools/JitTables"
    subprocess.run(["dotnet", "run", "--project", str(project), "-c", "Release", "--",
                    "dump", str(native / "TableJit"), table, str(out)],
                   check=True, cwd=REPO / "client", stdout=subprocess.DEVNULL)
    return json.loads(out.read_text(encoding="utf-8"))["upsert"]


class Stats:
    def __init__(self, tables):
        self.level = {r["CreatureIndex"]: r for r in tables["CreatureLevelStatTable2"]}
        self.star = {(r["CreatureIndex"], r.get("Star", 0), r.get("Transcended", 0)): r
                     for r in tables["CreatureStarGradeStatTable"]}
        # Levels above 100 of the first curve belong to the ascend patch, which monsters share.
        patch = json.loads((REPO / "client/tables/ascend/11-hero-level-factors.json").read_text(encoding="utf-8"))
        self.factor = {(r["FactorIndex"], r["Level"]): r
                       for r in tables["CreatureLevelFactorTable"] + patch["upsert"]}

    def base(self, creature, star, level):
        """The five scaled stats before the monster tier (CreatureStatDataContainer)."""
        rows, stars = self.level[creature], self.star[(creature, star, 0)]
        result = {}
        for name in ("PhysicalAttack", "MagicalAttack", "MaxHp", "PhysicalDefense", "MagicalDefense"):
            index, column = rows[name + "Factor"]
            value = (rows[name + "Base"] * self.factor[(index, level)][f"Value{column}"]
                     // self.factor[(index, 1)][f"Value{column}"])
            if "Defense" not in name:
                value = value * stars.get("LevelStatFactor", 1000) // 1000
            result[name] = value + stars.get(name, 0)
        return result


def tier_row(index, base, hp, atk, df):
    def ratio(name, target):
        return max(1, round(target * 1000 / base[name]))
    return {"Index": index, "PhysicalAttack": ratio("PhysicalAttack", atk),
            "MagicalAttack": ratio("MagicalAttack", atk),
            "PhysicalDefense": ratio("PhysicalDefense", df), "MagicalDefense": ratio("MagicalDefense", df),
            "MaxHp": ratio("MaxHp", hp), "MaxMp": 1000}


def source_unit(waves, chapter, dungeon, creature):
    for wave in waves:
        if (wave.get("ChapterIndex"), wave.get("DungeonIndex")) != (chapter, dungeon):
            continue
        for unit in (wave.get("BossList") or []) + (wave.get("CreatureList") or []):
            if unit["_Index"] == creature:
                return unit
    raise SystemExit(f"Source wave {chapter}-{dungeon} has no creature {creature}")


def tower_unit(source, tier, level):
    unit = {"_Index": source["_Index"], "_Star": source.get("_Star", 1), "_Level": level, "_Tier": tier,
            "_VisualInfo": "", "_SkillOpen": source.get("_SkillOpen", 5)}
    if source.get("_ScaleR"):
        unit["_ScaleR"] = source["_ScaleR"]
    return unit


def client_reward(index, gold, gem, items):
    row = {"Index": index, "GoldRate": 1000, "GoldMin": gold[0], "GoldMax": gold[1]}
    if gem:
        row.update(GemRate=1000, GemMin=gem, GemMax=gem)
    for number, (code, low, high, *rate) in enumerate(items, 1):
        row.update({f"Item{number}Code": code, f"Item{number}Rate": rate[0] if rate else 1000,
                    f"Item{number}CountMin": low, f"Item{number}CountMax": high})
    return row


def server_reward(index, gold, gem, items, pool):
    drops = []
    for number, (code, low, high, *rate) in enumerate(items, 1):
        if code not in pool:
            pool.append(code)
        drops.append([number, [pool.index(code), len(code)], rate[0] if rate else 1000, low, None, high, 0, 0, 0])
    return {"Index": index, "GoldRate": 1000, "GoldMin": gold[0], "GoldMax": gold[1],
            "GemRate": 1000 if gem else 0, "GemMin": gem, "GemMax": gem, "LuaPointRate": 0,
            "LuaPointMin": 0, "LuaPointMax": 0, "ShopEventPointRate": 0, "ShopEventPointMin": 0,
            "ShopEventPointMax": 0, "LimitedShopEventPointRate": 0, "LimitedShopEventPointValue": 0,
            "field_15": drops}


class JsonRows:
    """Edit one row array of a pretty-printed JSON file, leaving every other byte alone."""

    def __init__(self, path: Path):
        self.path = path
        self.text = path.read_bytes().decode("utf-8")
        self.newline = "\r\n" if "\r\n" in self.text else "\n"

    def upsert(self, table, rows, key):
        """table is the array's object key, or None for a file that is one array."""
        start = self.text.index("[") if table is None else self.text.index("[", self.text.index(f'"{table}":'))
        decoder, position, spans = json.JSONDecoder(), start + 1, []
        while True:
            while self.text[position] in " \r\n\t,":
                position += 1
            if self.text[position] == "]":
                break
            value, end = decoder.raw_decode(self.text, position)
            spans.append((value, position, end))
            position = end
        line = self.text.rfind("\n", 0, spans[-1][1]) + 1
        indent = self.text[line:spans[-1][1]]
        step = len(indent) // (1 if table is None else 3)

        def render(row):
            return json.dumps(row, ensure_ascii=False, indent=step).replace("\n", self.newline + indent)

        pending = {key(row): row for row in rows}
        edits = []
        for value, begin, end in spans:
            row = pending.pop(key(value), None) if isinstance(value, dict) else None
            if row is not None and row != value:
                edits.append((begin, end, render(row)))
        if pending:
            tail = "".join("," + self.newline + indent + render(row) for row in pending.values())
            edits.append((spans[-1][2], spans[-1][2], tail))
        for begin, end, replacement in sorted(edits, reverse=True):
            self.text = self.text[:begin] + replacement + self.text[end:]

    def remove(self, indexes):
        """Drop the rows of a one-array file whose Index is in indexes."""
        decoder, position, spans = json.JSONDecoder(), self.text.index("[") + 1, []
        while True:
            while self.text[position] in " \r\n\t,":
                position += 1
            if self.text[position] == "]":
                break
            value, end = decoder.raw_decode(self.text, position)
            spans.append((value, position, end))
            position = end
        for number in range(len(spans) - 1, 0, -1):
            if spans[number][0]["Index"] in indexes:
                self.text = self.text[:spans[number - 1][2]] + self.text[spans[number][2]:]

    def save(self):
        self.path.write_bytes(self.text.encode("utf-8"))


def clone_rows(tables):
    """The creature and stat rows of the unlocked tower copies (CLONES)."""
    creatures = {r["Index"]: r for r in tables["CreatureTable"]}
    result = {"CreatureTable": [], "CreatureLevelStatTable2": [], "CreatureStarGradeStatTable": []}
    for index, (source, removed) in CLONES.items():
        row = creatures[source]
        clone = dict(row, Index=index, ExtraSkill=[s for s in row["ExtraSkill"] if s not in removed],
                     ReplaceNameKey=row.get("ReplaceNameKey") or f"CREATURE_NAME_{source}")
        # The monster book counts every creature with an ArchiveType; a copy is not a new entry.
        clone.pop("ArchiveType", None)
        for slot in range(1, 6):
            if clone.get(f"SkillIndex{slot}") in removed:
                del clone[f"SkillIndex{slot}"]
        result["CreatureTable"].append(clone)
        for table in ("CreatureLevelStatTable2", "CreatureStarGradeStatTable"):
            result[table] += [dict(r, CreatureIndex=index) for r in tables[table] if r["CreatureIndex"] == source]
    return result


def tune_rows(tables):
    """The hidden OnStart skill of every floor whose boss has TUNES."""
    taken = {r["Index"] for r in tables["SkillTable"]}
    skills = {r["Index"]: r for r in tables["SkillTable"]}
    rows = []
    for floor, spec in sorted(FLOORS.items()):
        changes = TUNES.get(spec["boss"][2])
        if not changes:
            continue
        index = tune_index(floor)
        if index in taken or len(changes) > 8:
            raise SystemExit(f"Floor {floor}: tune skill {index} is taken or has over 8 operations")
        row = {"Index": index, "TriggerType": "OnStart", "TriggerRatio": 1000,
               "IgnoreStateType": ["CC", "RaidDown"], "TargetCount": 1, "IgnoreBlock": True}
        for number, change in enumerate(changes, 1):
            if len(change) == 2:
                row[f"OperationType{number}"], row[f"OperationValue{number}"] = change[0], [change[1]]
                row[f"OperationDurationMs{number}"] = 9999999
                continue
            skill, operation, field, value, position = change
            if not skills[skill].get(f"OperationType{operation}"):
                raise SystemExit(f"Floor {floor}: skill {skill} has no operation {operation}")
            if field == "End":
                row[f"OperationType{number}"] = "ClearSkillOperation"
                row[f"OperationValue{number}"] = [str(skill), str(operation)]
                continue
            row[f"OperationType{number}"] = "SetSkill"
            row[f"OperationValue{number}"] = [str(skill), str(operation), field, value, str(position)]
            row[f"OperationDurationMs{number}"] = 9999999
        rows.append(row)
    return rows


def require_unlocked(waves, tables):
    """Fail if any tower enemy would still have a raid phase HP lock."""
    creatures = {r["Index"]: r for r in tables["CreatureTable"]}
    skills = {r["Index"]: r for r in tables["SkillTable"]}
    for wave in waves:
        for unit in (wave.get("BossList") or []) + (wave.get("CreatureList") or []):
            row = creatures[unit["_Index"]]
            own = [row.get(k) for k in ("BaseSkillIndex", "SkillIndex1", "SkillIndex2", "SkillIndex3", "SkillIndex4")]
            for skill in own + (row.get("ExtraSkill") or []) + (unit.get("_AddExtraSkill") or []):
                values = skills.get(skill, {}).values()
                if "IgnoreDamageUnderHpR" in values or "EscapeDeath" in values:
                    raise SystemExit(f"Floor {wave['DungeonIndex']}: creature {unit['_Index']} keeps HP lock {skill}")


class MaxHpHits:
    """Whether a creature has a skill that hits for a share of its target's maximum HP.

    That is an operation Get*DamageByMaxHpR / Get*DotByMaxHpR, or a damage operation whose
    value is an ExpressionTable formula of $ME.MaxHp or $Tc.MaxHp ($ME is the creature
    taking the operation, $Tc the skill's target). Current-HP formulas ($ME.Hp) do not count.
    Skills reached through NextIndex and skill operations count; spawned creatures do not.
    """
    DIRECT = {"GetPhysicalDamageByMaxHpR", "GetMagicalDamageByMaxHpR",
              "GetPhysicalDotByMaxHpR", "GetMagicalDotByMaxHpR"}

    def __init__(self, tables):
        self.creatures = {r["Index"]: r for r in tables["CreatureTable"]}
        self.skills = {r["Index"]: r for r in tables["SkillTable"]}
        self.max_hp = {r["Name"].lower() for r in tables["ExpressionTable"]
                       if re.search(r"\$(me|tc)\.maxhp\b", r.get("Expression", "").lower())}

    @staticmethod
    def operations(skill):
        number = 1
        while f"OperationType{number}" in skill or number <= 12:
            kind = skill.get(f"OperationType{number}")
            if kind:
                yield kind, skill.get(f"OperationValue{number}") or [], skill.get(f"OperationTargetType{number}", "")
            number += 1

    def hit(self, kind, values):
        if kind in self.DIRECT:
            return True
        if not (kind.startswith("Get") and ("Damage" in kind or "Dot" in kind)):
            return False
        for value in values:
            match = re.match(r"\$([A-Za-z0-9]+)\(", str(value))
            if match and match.group(1).lower() in self.max_hp:
                return True
        return False

    def hits(self, creature, extra=None):
        row = self.creatures[creature]
        todo = [row.get(k) for k in ("BaseSkillIndex", "SkillIndex1", "SkillIndex2", "SkillIndex3",
                                      "SkillIndex4", "SkillIndex5")]
        todo += list(row.get("ExtraSkill") or []) + list(extra or [])
        seen = set()
        while todo:
            index = todo.pop()
            skill = self.skills.get(index)
            if not skill or index in seen:
                continue
            seen.add(index)
            if skill.get("NextIndex"):
                todo.append(skill["NextIndex"])
            for kind, values, target in self.operations(skill):
                if target != "Myself" and self.hit(kind, values):
                    return True
                if "Skill" in kind:
                    todo += [int(n) for value in values for n in re.findall(r"\d{3,}", str(value))
                             if int(n) in self.skills]
        return False


def write_patch(name, table, rows):
    path = REPO / "client/tables/tower" / f"{name}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"table": table, "upsert": rows}, ensure_ascii=False, indent=1) + "\n",
                    encoding="utf-8")


def main():
    # The reward ranges of first_index/repeat_index, the client's tower tier range
    # (BossMonsterInfoBook) and the server's sweep limit all stop at CLIMB_LIMIT.
    if max(FLOORS) > CLIMB_LIMIT:
        raise SystemExit(f"Floors above {CLIMB_LIMIT} need new reward ranges and a higher sweep limit first")
    native = build_tables.baseline_input()
    names = ["CampaignWaveTable", "CampaignDungeonTable", "CreatureLevelStatTable2",
             "CreatureStarGradeStatTable", "CreatureLevelFactorTable", "StaminaTable", "BattleDefineTable",
             "CreatureTable", "SkillTable", "ExpressionTable"]
    with tempfile.TemporaryDirectory() as folder:
        tables = {name: dump(native, name, Path(folder)) for name in names}
    clones = clone_rows(tables)
    for name, rows in clones.items():
        tables[name] = tables[name] + rows
    if len({CLONES.get(spec["boss"][2], (spec["boss"][2],))[0] for spec in FLOORS.values()}) != len(FLOORS):
        raise SystemExit("A boss stands on two floors")
    tunes = tune_rows(tables)
    stats, waves = Stats(tables), tables["CampaignWaveTable"]
    dungeons = sorted((r for r in tables["CampaignDungeonTable"] if r.get("ChapterIndex") == CHAPTER),
                      key=lambda r: r["DungeonIndex"])
    last, top = dungeons[-1]["DungeonIndex"], max(FLOORS)
    template = dungeons[-1]

    floors, tiers, wave_rows, rewards, server_rewards = [], [], [], [], []
    max_hp_hits, hp_multipliers = MaxHpHits(tables), {}
    skill_rows = {r["Index"]: r for r in tables["SkillTable"]}
    pool_path = REPO / "server/tables/RewardStringPool.json"
    pool = json.loads(pool_path.read_bytes().decode("utf-8"))
    known = len(pool)
    for floor, spec in sorted(FLOORS.items()):
        chapter, dungeon, creature = spec["boss"]
        original = CLONES.get(creature, (creature,))[0]
        source = dict(source_unit(waves, chapter, dungeon, original), _Index=creature)
        level = floor + LEVEL_OFFSET
        base = stats.base(source["_Index"], source.get("_Star", 1), level)
        boss = tower_unit(source, tier_index(floor), level)
        boss.update(_Grade="Raid", _VisualInfo="NormalBoss", _IsBoss=True)
        extra = [skill for skill in source.get("_AddExtraSkill") or [] if chapter in KIT_CHAPTERS
                 and skill not in SKIPPED_EXTRAS
                 and "IgnoreDamageUnderHpR" not in skill_rows.get(skill, {}).values()]
        if creature in TUNES:
            extra.append(tune_index(floor))
        if extra:
            boss["_AddExtraSkill"] = extra
        wave = {"ChapterIndex": CHAPTER, "DungeonIndex": floor, "WaveIndex": 1, "Star": 1, "Level": level,
                "Tier": tier_index(floor), "SkillOpen": 5, "AreaSizeMx": 24000, "BossList": [boss]}
        multiplier = 1 if max_hp_hits.hits(creature, boss.get("_AddExtraSkill")) else NO_MAX_HP_SKILL_HP
        hp_multipliers[floor] = multiplier
        boss_tier = tier_row(tier_index(floor), base, spec["hp"] * multiplier, spec["atk"], spec["df"])
        tiers.append(boss_tier)
        # Creatures the boss spawns take its tier (SpawnCreature tier 0 or the wave's). The client
        # gives them this row instead (SprkTowerSummonTier): the boss's, without the HP multiplier.
        tiers.append(dict(boss_tier, Index=tier_index(floor, summon=True),
                          MaxHp=max(1, round(boss_tier["MaxHp"] / multiplier * SUMMON_HP.get(floor, 1)))))
        for slot, (creature, offset) in enumerate(spec["adds"], 1):
            add_source = source_unit(waves, chapter, dungeon, creature)
            add = tower_unit(add_source, tier_index(floor, True), level)
            add.update(_OffsetMz=offset, _WaveSlotIndex=slot)
            wave.setdefault("CreatureList", []).append(add)
            if slot == 1:
                add_base = stats.base(creature, add_source.get("_Star", 1), level)
                tiers.append(tier_row(tier_index(floor, True), add_base, spec["hp"] * ADD_HP,
                                      spec["atk"] * 0.5, spec["df"]))
        wave_rows.append(wave)
        floors.append({"TowerIndex": TOWER, "Floor": floor, "OpenTime": "", "ChapterIndex": CHAPTER,
                       "DungeonIndex": floor, "RewardIndex": [first_index(floor)],
                       "RepeatRewardIndex": [repeat_index(floor)],
                       "BattleCostType": "Gem", "BattleStartCost": ENTRY_RUBY})
        first = ((spec["gold"], spec["gold"]), spec["gem"], spec["items"])
        repeat = ((replay_gold(floor),) * 2, 0, [(code, 1, 1, rate) for code, rate in REPLAY_ITEMS])
        for index, (gold, gem, items) in ((first_index(floor), first), (repeat_index(floor), repeat)):
            rewards.append(client_reward(index, gold, gem, items))
            server_rewards.append(server_reward(index, gold, gem, items, pool))

    rows = []
    for row in dungeons:
        row = dict(row, SweepTicketMaxCount=CLIMB_LIMIT)
        if row["DungeonIndex"] == last:
            row["NextDungeonIndex"] = last + 1
        rows.append(row)
    for floor in sorted(FLOORS):
        row = dict(template, DungeonIndex=floor, BattleDefineCode=BATTLE_DEFINE, SweepTicketMaxCount=CLIMB_LIMIT)
        row.pop("NextDungeonIndex", None)
        # The client reads the entry cost from the dungeon row, to show it and to
        # refuse a start without the Ruby. The server charges it from TowerFloor.
        row.update(MainSquardCount=MAIN_HEROES, SubSquardCount=SUB_HEROES, ReqStaminaType="Gem",
                   ReqStamina=ENTRY_RUBY, LocalStorageKey=LONG_STORAGE)
        if floor < top:
            row["NextDungeonIndex"] = floor + 1
        rows.append(row)

    define = dict(next(r for r in tables["BattleDefineTable"] if r["Code"] == "ChallengeTower"),
                  Code=BATTLE_DEFINE, MaxTime=BATTLE_SECONDS, ExtraTime=0)
    stamina = dict(next(r for r in tables["StaminaTable"] if r.get("StaminaType") == "ChallengeTowerKey"),
                   MaxCountValue=str(KEY_LIMIT))

    require_unlocked(wave_rows, tables)
    for number, (name, rows_) in enumerate(clones.items(), 17):
        write_patch(f"{number}-tower-clones", name, rows_)
    names = {"localization": {language: NAMES for language in LANGUAGES}}
    (REPO / "client/tables/tower/90-names.json").write_text(
        json.dumps(names, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    write_patch("21-tower-tunes", "SkillTable", tunes)
    write_patch("10-tower-floors", "TowerFloorTable", floors)
    write_patch("11-dungeons", "CampaignDungeonTable", rows)
    write_patch("12-waves", "CampaignWaveTable", wave_rows)
    write_patch("13-monster-tiers", "MonsterTierTable", tiers)
    write_patch("14-rewards", "RewardTable", rewards)
    write_patch("15-battle-define", "BattleDefineTable", [define])
    write_patch("16-tower-key", "StaminaTable", [stamina])

    tables_dir = REPO / "server/tables"
    support = JsonRows(tables_dir / "BattleSupport.json")
    support.upsert("TowerFloor", [dict(row, DungeonSelectType=0, DungeonIndices=None, ReqTeamLevel=0,
                                       ReqChapterIndex=0, ReqDungeonIndex=0, ReqClearedChapterIndex=None,
                                       ReqClearedChapterDifficulty=0, ReqClass=0, BattleCostType=3,
                                       BattleStartCost=ENTRY_RUBY, BattleEndCost=0) for row in floors],
                   lambda r: (r.get("TowerIndex"), r.get("Floor")))
    existing = {(r["ChapterIndex"], r["DungeonIndex"]): r for r in
                json.loads(support.text)["Tables"]["CampaignDungeon"] if r["ChapterIndex"] == CHAPTER}
    server_dungeons = []
    for floor in sorted({key[1] for key in existing} | set(FLOORS)):
        row = dict(existing.get((CHAPTER, floor), existing[(CHAPTER, last)]), DungeonIndex=floor,
                   SweepTicketMaxCount=CLIMB_LIMIT)
        if floor > last:
            row.update(BattleDefineCode=BATTLE_DEFINE, MainSquardCount=MAIN_HEROES,
                       SubSquardCount=SUB_HEROES, ReqStaminaType=0, ReqStamina=0,
                       LocalStorageKey=LONG_STORAGE)
        if "NextDungeonIndex" in row and floor >= last:
            row["NextDungeonIndex"] = floor + 1 if floor < top else 0
        server_dungeons.append(row)
    support.upsert("CampaignDungeon", server_dungeons, lambda r: (r.get("ChapterIndex"), r.get("DungeonIndex")))
    support.save()

    table = JsonRows(tables_dir / "RewardTable.json")
    table.upsert(None, server_rewards, lambda r: r["Index"])
    # The rare once-per-account rows of the first release (500301-500400) are retired.
    table.remove(set(range(500301, 500401)))
    table.save()
    if len(pool) > known:
        text = pool_path.read_bytes().decode("utf-8")
        newline = "\r\n" if "\r\n" in text else "\n"
        end = text.rindex("]")
        head = text[:end].rstrip()
        added = "".join("," + newline + "  " + json.dumps(code) for code in pool[known:])
        pool_path.write_bytes((head + added + newline + text[end:]).encode("utf-8"))

    services = JsonRows(tables_dir / "ServicesSupport.json")
    current = next(r for r in json.loads(services.text)["Tables"]["Stamina"] if r["StaminaType"] == 9)
    services.upsert("Stamina", [dict(current, MaxCountValue=str(KEY_LIMIT))], lambda r: r["StaminaType"])
    services.save()

    rules = tables_dir / "BattleRules.json"
    text = rules.read_bytes().decode("utf-8")
    newline = "\r\n" if "\r\n" in text else "\n"
    block = f'"TowerMonthlyFloors": {json.dumps({str(TOWER): sorted(FLOORS)})}'
    # "TowerOnceRewards" is the block of the first release, replaced in place.
    for name, end in (('"TowerOnceRewards"', "}}"), ('"TowerMonthlyFloors"', "]}")):
        if name in text:
            text = text[:text.index(name)] + block + text[text.index(end, text.index(name)) + len(end):]
            break
    else:
        text = text.replace('"TowerCarryCreatureTypes"', block + "," + newline + '  "TowerCarryCreatureTypes"', 1)
    # Rubies a battle on a floor already passed this period costs (server dungeons::enter).
    replay = f'"TowerReplayCost": {json.dumps({str(TOWER): REPLAY_RUBY})}'
    if '"TowerReplayCost"' in text:
        start = text.index('"TowerReplayCost"')
        text = text[:start] + replay + text[text.index("}", start) + 1:]
    else:
        start = text.index('"TowerMonthlyFloors"')
        end = text.index("]}", start) + 2
        text = text[:end] + "," + newline + "  " + replay + text[end:]
    rules.write_bytes(text.encode("utf-8"))
    plain = sorted(floor for floor, value in hp_multipliers.items() if value == 1)
    print(f"Floors keeping their HP (a max-HP skill): {plain}")
    print(f"Tower floors {min(FLOORS)}-{top}: {len(tiers)} monster tiers, {len(server_rewards)} rewards")


if __name__ == "__main__":
    main()
