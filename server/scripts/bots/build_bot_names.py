#!/usr/bin/env python3
"""Build server/tables/BotNames.json: Vietnamese names the smart bots speak.

Smart bots (server/src/api/community/bot_life.rs) mention the Heroes, gear,
World Bosses and maps they really used. The server has no text of its own, so
the names come from the client's localization (`LocalizationAll_Vietnamese.jit`,
English fills a key the Vietnamese file lacks, as the game itself does).

Only what bots can use is written:
  heroes    every Hero of BotCatalog.json              CREATURE_NAME_<index>
  items     gear a bot may wear (see bot_gear.rs)      ITEM_NAME_<index>
  bosses    World Boss rows                            WORLDBOSS_NAME_<index>
  chapters  story chapters 1-11 (the map_farmer maps)  CampaignChapter.Name key
A stage without a name is written by the server as "Chuong 3-5" style text.

Usage (repository root, needs the .NET SDK like client/dev.py):
  python -I server/scripts/bots/build_bot_names.py
  python -I server/scripts/bots/build_bot_names.py --check
"""
import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
TABLES = ROOT / "server/tables"
OUT = TABLES / "BotNames.json"
VI = ROOT / "client/overrides/files/King's Raid_Data/Documents/Patch/StandaloneWindows/LocalizationJit/LocalizationAll_Vietnamese.jit"
EN = ROOT.parent / "sprk-client/King's Raid_Data/Documents/Patch/StandaloneWindows/LocalizationJit/LocalizationAll_English.jit"
MAX_TIER = 8
PARTS = (1, 2, 3, 4)
STORY_CHAPTERS = range(1, 12)
M = 0xFFFFFFFF


def s32(x: int) -> int:
    x &= M
    return x - (1 << 32) if x >= 1 << 31 else x


def key_hash(text: str) -> int:
    """JitOption.StringToHashCode of the game."""
    a = b = 5381
    i = 0
    while i < len(text):
        a = (((a << 5) + a) ^ ord(text[i])) & M
        i += 1
        if i >= len(text):
            break
        b = (((b << 5) + b) ^ ord(text[i])) & M
        i += 1
    return s32(s32(a) + s32(s32(b) * 1566083941))


def dump(jit: Path, out: Path) -> dict:
    client = ROOT / "client"
    subprocess.run(["dotnet", "run", "--project", "tools/JitTables", "-c", "Release", "--", "loc-dump", str(jit), str(out)],
                   cwd=client, check=True, stdout=subprocess.DEVNULL)
    return json.loads(out.read_text(encoding="utf8"))


def tables():
    battle = json.loads((TABLES / "BattleSupport.json").read_text(encoding="utf8"))["Tables"]
    ext = json.loads((TABLES / "ExtensionSupport.json").read_text(encoding="utf8"))
    inv = json.loads((TABLES / "InventorySupport.json").read_text(encoding="utf8"))
    catalog = json.loads((TABLES / "BotCatalog.json").read_text(encoding="utf8"))
    return battle, ext, inv, catalog


def wanted():
    battle, ext, inv, catalog = tables()
    heroes = set(catalog["Heroes"])
    equipment = {int(k) for k in inv["Equipment"]}
    items = set()
    for r in ext["EquipItem"]:
        item, part, tier = r["ItemIndex"], r["PartType"], r["Tier"]
        if item not in equipment or part not in PARTS:
            continue
        creatures = r.get("CreatureIndex") or []
        if creatures:
            if part == 1 and r.get("IsOpenSoulWeapon") and heroes.intersection(creatures):
                items.add(item)
        elif r.get("EquipType") == 0 and 1 <= tier <= MAX_TIER:
            items.add(item)
    bosses = {r["Index"] for r in battle["WorldBoss"]}
    chapters = {r["Index"]: r["Name"] for r in battle["CampaignChapter"] if r["Index"] in STORY_CHAPTERS}
    return sorted(heroes), sorted(items), sorted(bosses), chapters


def build() -> dict:
    heroes, items, bosses, chapters = wanted()
    with tempfile.TemporaryDirectory() as tmp:
        vi = dump(VI, Path(tmp) / "vi.json")
        en = dump(EN, Path(tmp) / "en.json") if EN.exists() else {}

    def text(key: str):
        h = str(key_hash(key))
        return (vi.get(h) or en.get(h) or "").strip() or None

    def collect(prefix, ids):
        out = {}
        for i in ids:
            t = text(f"{prefix}{i}")
            if t:
                out[str(i)] = t
        return out

    names = {"chapters": {}}
    names["heroes"] = collect("CREATURE_NAME_", heroes)
    names["items"] = collect("ITEM_NAME_", items)
    names["bosses"] = collect("WORLDBOSS_NAME_", bosses)
    for chapter, key in chapters.items():
        t = text(key)
        if t:
            names["chapters"][str(chapter)] = t
    return names


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="fail when the file is stale")
    args = ap.parse_args()
    names = build()
    body = json.dumps(names, ensure_ascii=False, indent=1, sort_keys=True) + "\n"
    if args.check:
        same = OUT.exists() and OUT.read_text(encoding="utf8") == body
        print("BotNames.json is up to date" if same else "BotNames.json is stale")
        return 0 if same else 1
    OUT.write_text(body, encoding="utf8")
    print({k: len(v) for k, v in names.items()}, "->", OUT.relative_to(ROOT))
    return 0


if __name__ == "__main__":
    sys.exit(main())
