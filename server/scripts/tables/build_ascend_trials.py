#!/usr/bin/env python3
"""Trial battles of transcendence 6-9: client/tables/ascend/2*.json.

Each hero's trial chapter gets dungeons 15-18, copies of its T5 trial (dungeon 14)
fought against the dark copy of the hero (the boss of its darkness awakening,
dungeon 5) at Lv100/120/140/160. Boss numbers continue the step from the T4 to the
T5 trial (Lv75 to Lv80). Rerun after a hero or its trial is added, then build_tables.py.
"""
import json
from pathlib import Path
import sys
import tempfile

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO))
from client.scripts.build import build_tables  # noqa: E402
from server.scripts.tables.build_tower_floors import dump  # noqa: E402

LEVELS = (100, 120, 140, 160)
FIRST_DUNGEON, T4_DUNGEON, T5_DUNGEON, DARK_DUNGEON = 15, 13, 14, 5
TIER_BASE = 110011514  # +100 per step; dungeon 14 uses 110011414
STATS = ("PhysicalAttack", "MagicalAttack", "PhysicalDefense", "MagicalDefense", "MaxHp")


def main():
    native = build_tables.baseline_input()
    names = ["HeroAwakeTable", "CampaignDungeonTable", "CampaignWaveTable", "MonsterTierTable"]
    with tempfile.TemporaryDirectory() as folder:
        tables = {name: dump(native, name, Path(folder)) for name in names}
    # The pinned baseline lacks rows SPRK adds (Siegfried): apply the other patches too.
    for path in sorted((REPO / "client/tables").rglob("*.json")):
        patch = json.loads(path.read_text(encoding="utf-8"))
        if patch.get("table") in tables and path.parent.name != "ascend":
            tables[patch["table"]] += patch.get("upsert", []) + patch.get("append", [])
    awake = {r["HeroIndex"]: r for r in tables["HeroAwakeTable"]}
    dungeons = {(r["ChapterIndex"], r["DungeonIndex"]): r for r in tables["CampaignDungeonTable"]}
    waves = {(r["ChapterIndex"], r["DungeonIndex"]): r for r in tables["CampaignWaveTable"]}
    tiers = {r["Index"]: r for r in tables["MonsterTierTable"]}

    t4 = tiers[waves[(10001, T4_DUNGEON)]["BossList"][0]["_Tier"]]
    t5 = tiers[waves[(10001, T5_DUNGEON)]["BossList"][0]["_Tier"]]
    boss_tiers = []
    for step, level in enumerate(LEVELS):
        row = dict(t5, Index=TIER_BASE + 100 * step)
        for stat in STATS:
            row[stat] = t5[stat] + (t5[stat] - t4[stat]) * (level - 80) // 5
        boss_tiers.append(row)

    new_dungeons, new_waves, skipped = [], [], []
    for hero, row in sorted(awake.items()):
        chapter = row["AwakeChapter"]
        if (chapter, T5_DUNGEON) not in waves:
            skipped.append(hero)
            continue
        light = waves[(chapter, T5_DUNGEON)]
        if (chapter, DARK_DUNGEON) in waves:
            dark = waves[(chapter, DARK_DUNGEON)]["BossList"][0]["_Index"]
        else:
            # A hero that starts at 5 stars (Kirze) has no darkness awakening; its
            # dark copy is numbered 100 below the light boss like every other one.
            dark = light["BossList"][0]["_Index"] - 100
        for step, level in enumerate(LEVELS):
            number, tier = FIRST_DUNGEON + step, boss_tiers[step]["Index"]
            boss = dict(light["BossList"][0], _Index=dark, _Level=level, _Tier=tier)
            new_waves.append(dict(light, DungeonIndex=number, Level=level, Tier=tier, BossList=[boss]))
            new_dungeons.append(dict(dungeons[(chapter, T5_DUNGEON)], DungeonIndex=number))

    out = REPO / "client/tables/ascend"
    for name, table, rows in (("20-trial-dungeons", "CampaignDungeonTable", new_dungeons),
                              ("21-trial-waves", "CampaignWaveTable", new_waves),
                              ("22-boss-tiers", "MonsterTierTable", boss_tiers)):
        (out / f"{name}.json").write_text(
            json.dumps({"table": table, "upsert": rows}, ensure_ascii=False, indent=1) + "\n",
            encoding="utf-8", newline="\n")
    print(f"{len(new_dungeons) // len(LEVELS)} heroes; without a trial: {skipped}")
    for row in boss_tiers:
        print(row["Index"], {stat: row[stat] for stat in STATS})


if __name__ == "__main__":
    main()
