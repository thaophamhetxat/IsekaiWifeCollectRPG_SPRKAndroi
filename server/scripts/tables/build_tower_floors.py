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
# Challenge Tower keys and the sweep count cover a whole climb.
CLIMB_LIMIT = 100
GUILD_RAID_BUFFS = {342896, 342897, 342899, 59}
CLASSES = ("KNIGHT", "WARRIOR", "ASSASSIN", "ARCHER", "MECHANIC", "WIZARD", "PRIEST")
# Raid bosses whose own kit locks their HP between raid phases would be unkillable in a
# one-wave tower battle. The tower fights a copy without that one skill; the raid keeps
# the original. new index: (source creature, removed skills)
CLONES = {910002: (35950, {3595031})}

# Difficulty: multiples of floor 80 that only ever rise. Milestones (85, 90, 95, 100) add a
# step that stays. HP_SCALE stretches fights toward the five-minute limit without touching
# attack, which is what decides one-hit kills.
FLOOR80 = dict(hp=1_984_633_943, atk=7_915_200, df=197_880)
HP_SCALE = 3.0
MILESTONE_HP = {85: 0.08, 90: 0.10, 95: 0.12, 100: 0.30}
MILESTONE_ATK = {85: 0.02, 90: 0.02, 95: 0.02, 100: 0.04}


def difficulty(floor):
    step = floor - 80
    hp = 1 + 0.04 * step + sum(v for f, v in MILESTONE_HP.items() if f <= floor)
    atk = 1 + 0.012 * step + sum(v for f, v in MILESTONE_ATK.items() if f <= floor)
    return dict(hp=round(FLOOR80["hp"] * hp * HP_SCALE), atk=round(FLOOR80["atk"] * atk),
                df=round(FLOOR80["df"] * (1 + 0.005 * step)))


# (chapter, dungeon, creature) of the source wave row whose boss each floor borrows.
BOSSES = {
    81: (6002, 1, 3404), 82: (8218, 1, 70300), 83: (955, 31, 7705), 84: (6004, 1, 3406),
    85: (9, 115, 33035), 86: (8218, 1, 70010), 87: (8218, 1, 70200), 88: (953, 31, 7703),
    89: (8218, 1, 70400), 90: (100002, 10, 71003), 91: (6008, 1, 3410), 92: (6006, 1, 3407),
    93: (6007, 1, 3409), 94: (8218, 1, 70100), 95: (10, 2109, 35910), 96: (100000, 10, 71001),
    97: (6005, 1, 3405), 98: (6003, 1, 3403), 99: (10, 4003, 910002), 100: (949, 1, 7798),
}

# Big reward of a floor: the first clear of each monthly period, paid once per floor and
# period (server claim kind "tower_month", so a paid tower reset cannot pay it again).
# Gold starts at GOLD_BASE and grows 4% per floor; the milestones pay more Rubies and the
# three star selector instead of the one star selector.
MILESTONES = {85, 90, 95, 100}
GOLD_BASE, GOLD_GROWTH = 1_000_000, 1.04
GEM_FLOOR, GEM_MILESTONE = 500, 1000
TICKET_1_STAR = "ALL_UNIQUE_SELECT_ITEM_STAR_1_0"  # 700134, every unique weapon and treasure
TICKET_3_STAR = "ALL_UNIQUE_SELECT_ITEM_STAR_3_15"  # 700099, the same list at three stars
BRILLIANT_ETHER, ETHER_FLOORS, ETHER_COUNT = "SOULWEAPON_ETHER_4", {90, 100}, 50
# Tower-only stones: every floor's big reward rolls each of them independently. They are
# registered as items by client/tables/tower/20-tower-stones.json and server/tables.
STONES = ("SPRK_TOWER_BREAKTHROUGH_STONE", "SPRK_TOWER_POTENTIAL_STONE")
STONE_COUNT = (1, 5)
# Every floor's big reward also gives the 200M EXP potion (client/tables/ascend).
EXP_POTION, EXP_POTION_COUNT = "SPRK_EXPPOTION_BLUE", 3
# Repeats and sweeps in the same period: gold and Artifact Pieces that rise with the floor.
REPEAT_GOLD, REPEAT_PIECES = (1800, 3000), (10, 12)
ARTIFACT_PIECE = "MATERIAL_56"
# Extra creatures of a source wave that fight beside a boss: (creature, z offset).
ADDS = {85: [(33036, -1300), (33036, 1300)]}
ADD_HP = 0.12


# Raid copies used as tower bosses that ship without a name in any language.
NAMES = {"CREATURE_NAME_7703": "Kerberen", "CREATURE_NAME_7705": "Sithrael", "CREATURE_NAME_7707": "Thorpe"}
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
    return 500100 + floor


def repeat_index(floor):
    return 500200 + floor


def tier_index(floor, add=False):
    return 50_010_000 + floor * 100 + (11 if add else 14)


def repeat_gold(floor):
    low, high = REPEAT_GOLD
    return low + round((floor - 81) * (high - low) / (max(BOSSES) - 81))


def repeat_pieces(floor):
    low, high = REPEAT_PIECES
    return low + (floor - 81) * (high - low + 1) // (max(BOSSES) - 80)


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
        self.factor = {(r["FactorIndex"], r["Level"]): r for r in tables["CreatureLevelFactorTable"]}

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


def tower_unit(source, tier):
    unit = {"_Index": source["_Index"], "_Star": source.get("_Star", 1), "_Level": 100, "_Tier": tier,
            "_VisualInfo": "", "_SkillOpen": source.get("_SkillOpen", 5)}
    if source.get("_ScaleR"):
        unit["_ScaleR"] = source["_ScaleR"]
    return unit


def client_reward(index, gold, gem, items):
    row = {"Index": index, "GoldRate": 1000, "GoldMin": gold[0], "GoldMax": gold[1]}
    if gem:
        row.update(GemRate=1000, GemMin=gem, GemMax=gem)
    for number, (code, low, high) in enumerate(items, 1):
        row.update({f"Item{number}Code": code, f"Item{number}Rate": 1000,
                    f"Item{number}CountMin": low, f"Item{number}CountMax": high})
    return row


def server_reward(index, gold, gem, items, pool):
    drops = []
    for number, (code, low, high) in enumerate(items, 1):
        if code not in pool:
            pool.append(code)
        drops.append([number, [pool.index(code), len(code)], 1000, low, None, high, 0, 0, 0])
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
        result["CreatureTable"].append(dict(
            row, Index=index, ExtraSkill=[s for s in row["ExtraSkill"] if s not in removed],
            ReplaceNameKey=row.get("ReplaceNameKey") or f"CREATURE_NAME_{source}"))
        for table in ("CreatureLevelStatTable2", "CreatureStarGradeStatTable"):
            result[table] += [dict(r, CreatureIndex=index) for r in tables[table] if r["CreatureIndex"] == source]
    return result


def require_unlocked(waves, tables):
    """Fail if any tower enemy would still have a raid phase HP lock."""
    creatures = {r["Index"]: r for r in tables["CreatureTable"]}
    skills = {r["Index"]: r for r in tables["SkillTable"]}
    for wave in waves:
        for unit in (wave.get("BossList") or []) + (wave.get("CreatureList") or []):
            row = creatures[unit["_Index"]]
            own = [row.get(k) for k in ("BaseSkillIndex", "SkillIndex1", "SkillIndex2", "SkillIndex3", "SkillIndex4")]
            for skill in own + (row.get("ExtraSkill") or []) + (unit.get("_AddExtraSkill") or []):
                if "IgnoreDamageUnderHpR" in skills.get(skill, {}).values():
                    raise SystemExit(f"Floor {wave['DungeonIndex']}: creature {unit['_Index']} keeps HP lock {skill}")


def write_patch(name, table, rows):
    path = REPO / "client/tables/tower" / f"{name}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"table": table, "upsert": rows}, ensure_ascii=False, indent=1) + "\n",
                    encoding="utf-8")


def main():
    # Past floor 100 the reward index ranges below run into each other (floor 101's first
    # clear is floor 1's repeat), and the server rejects more than 100 sweeps at once.
    if max(FLOORS) > CLIMB_LIMIT:
        raise SystemExit("Floors above 100 need new reward ranges and a higher sweep limit first")
    native = build_tables.baseline_input()
    names = ["CampaignWaveTable", "CampaignDungeonTable", "CreatureLevelStatTable2",
             "CreatureStarGradeStatTable", "CreatureLevelFactorTable", "StaminaTable", "BattleDefineTable",
             "CreatureTable", "SkillTable"]
    with tempfile.TemporaryDirectory() as folder:
        tables = {name: dump(native, name, Path(folder)) for name in names}
    clones = clone_rows(tables)
    for name, rows in clones.items():
        tables[name] = tables[name] + rows
    stats, waves = Stats(tables), tables["CampaignWaveTable"]
    dungeons = sorted((r for r in tables["CampaignDungeonTable"] if r.get("ChapterIndex") == CHAPTER),
                      key=lambda r: r["DungeonIndex"])
    last, top = dungeons[-1]["DungeonIndex"], max(FLOORS)
    template = dungeons[-1]

    floors, tiers, wave_rows, rewards, server_rewards = [], [], [], [], []
    pool_path = REPO / "server/tables/RewardStringPool.json"
    pool = json.loads(pool_path.read_bytes().decode("utf-8"))
    known = len(pool)
    for floor, spec in sorted(FLOORS.items()):
        chapter, dungeon, creature = spec["boss"]
        original = CLONES.get(creature, (creature,))[0]
        source = dict(source_unit(waves, chapter, dungeon, original), _Index=creature)
        base = stats.base(source["_Index"], source.get("_Star", 1), 100)
        boss = tower_unit(source, tier_index(floor))
        boss.update(_Grade="Raid", _VisualInfo="NormalBoss", _IsBoss=True)
        extra = [skill for skill in source.get("_AddExtraSkill") or [] if skill not in GUILD_RAID_BUFFS]
        if extra:
            boss["_AddExtraSkill"] = extra
        wave = {"ChapterIndex": CHAPTER, "DungeonIndex": floor, "WaveIndex": 1, "Star": 1, "Level": 100,
                "Tier": tier_index(floor), "SkillOpen": 5, "AreaSizeMx": 24000, "BossList": [boss]}
        tiers.append(tier_row(tier_index(floor), base, spec["hp"], spec["atk"], spec["df"]))
        for slot, (creature, offset) in enumerate(spec["adds"], 1):
            add_source = source_unit(waves, chapter, dungeon, creature)
            add = tower_unit(add_source, tier_index(floor, True))
            add.update(_OffsetMz=offset, _WaveSlotIndex=slot)
            wave.setdefault("CreatureList", []).append(add)
            if slot == 1:
                add_base = stats.base(creature, add_source.get("_Star", 1), 100)
                tiers.append(tier_row(tier_index(floor, True), add_base, spec["hp"] * ADD_HP,
                                      spec["atk"] * 0.5, spec["df"]))
        wave_rows.append(wave)
        floors.append({"TowerIndex": TOWER, "Floor": floor, "OpenTime": "", "ChapterIndex": CHAPTER,
                       "DungeonIndex": floor, "RewardIndex": [first_index(floor)],
                       "RepeatRewardIndex": [repeat_index(floor)],
                       "BattleCostType": "Gem", "BattleStartCost": ENTRY_RUBY})
        first = ((spec["gold"], spec["gold"]), spec["gem"], spec["items"])
        pieces = repeat_pieces(floor)
        repeat = ((repeat_gold(floor),) * 2, 0, [(ARTIFACT_PIECE, pieces, pieces)])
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
                   MaxCountValue=str(CLIMB_LIMIT))

    require_unlocked(wave_rows, tables)
    for number, (name, rows_) in enumerate(clones.items(), 17):
        write_patch(f"{number}-tower-clones", name, rows_)
    names = {"localization": {language: NAMES for language in LANGUAGES}}
    (REPO / "client/tables/tower/90-names.json").write_text(
        json.dumps(names, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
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
    services.upsert("Stamina", [dict(current, MaxCountValue=str(CLIMB_LIMIT))], lambda r: r["StaminaType"])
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
    rules.write_bytes(text.encode("utf-8"))
    print(f"Tower floors {min(FLOORS)}-{top}: {len(tiers)} monster tiers, {len(server_rewards)} rewards")


if __name__ == "__main__":
    main()
