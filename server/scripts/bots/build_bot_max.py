#!/usr/bin/env python3
"""Build server/tables/BotMaxBuild.json: what a maxed bot Hero carries.

For every Hero of BotCatalog.json (server/src/api/community/bot_max.rs):
  Ut        the skill (1-4) whose Unique Treasure goes in the main position
            (equipment position 7, the only one with stats and effect)
  Artifact  the artifact, by the Hero's role
  Perks     transcendence perk codes (tier * 10 + position), 95 points:
            two T1, one T2, three T3 and one T5

The UT choice is the hand table below (approved 2026-12-22, from the effect
texts; one table for PvP and PvE). T3 takes the variant of the UT's skill and
of the two other best-scoring skills, scored from the client's Vietnamese perk
texts.

Usage (repository root, needs the .NET SDK like client/dev.py):
  python -B server/scripts/bots/build_bot_max.py [--report <file.md>] [--check]
"""
import argparse
import json
import re
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_bot_names as names  # noqa: E402

ROOT = names.ROOT
TABLES = names.TABLES
OUT = TABLES / "BotMaxBuild.json"

# UT of skill n is item (104000 if n == 4 else (4 - n) * 1000 + 100000) + hero.
UT = {
    1: [1, 4, 24, 28, 32, 33, 37, 40, 51, 55, 59, 64, 67, 73, 79, 91, 101],
    2: [2, 3, 5, 7, 8, 9, 13, 14, 18, 19, 26, 29, 36, 38, 44, 45, 47, 49, 50, 54, 57, 60, 61, 62, 65, 68,
        70, 75, 76, 77, 87, 92, 93, 97],
    3: [10, 11, 12, 15, 17, 20, 21, 30, 35, 41, 42, 43, 46, 48, 52, 56, 58, 66, 69, 71, 74, 86, 94, 99],
    4: [6, 16, 22, 23, 25, 27, 31, 34, 39, 53, 63, 72, 78, 80, 81, 82, 84, 85, 90, 95, 96, 98, 100],
}
ARTIFACT_PHYSICAL = 150509   # ancient god-king coin: ATK and Crit DMG
ARTIFACT_MAGIC = 150005      # ancient civilisation clock: cooldowns
ARTIFACT_SUB_DPS = 150052    # grumpy pumpkin head: less taken, more dealt
ARTIFACT_TANK = 150024       # earth's protection: no control, DEF
ARTIFACT_HEALER = 150005
# CreatureTagType: 1 Warrior, 2 Archer, 3 Knight, 4 Wizard, 5 Priest, 6 Assassin, 7 Mechanic.
T1 = {1: (0, 1), 2: (0, 1), 3: (1, 2), 4: (0, 1), 5: (1, 3), 6: (0, 1), 7: (0, 1)}
T2 = {1: 0, 2: 3, 3: 2, 4: 2, 5: 3, 6: 0, 7: 0}
BONUS_POINTS = 15            # MaxExtraTranscendPoint


def score(text: str, role: str) -> int:
    """How much a T3 variant is worth: cheaper or more frequent skills first."""
    t = text.lower()
    value = 1
    if re.search(r"giảm \S+ (tiêu hao|tiêu thụ) mana|tiêu hao mana giảm|lượng tiêu (hao|thụ) mana giảm", t):
        value += 6
    if re.search(r"giảm [^.]*thời gian hồi chiêu", t):
        value += 5
    if re.search(r"tăng [^.]*sát thương", t) and "sát thương phải nhận khi" not in t:
        value += 4
    if "gỡ bỏ" in t or "miễn nhiễm" in t:
        value += 3
    if role == "Healer" and re.search(r"hồi (máu|mana|hp|\S+ mana)|lá chắn", t):
        value += 4
    if role == "Tank" and re.search(r"giảm [^.]*sát thương|phòng thủ|def|lá chắn", t):
        value += 3
    if re.search(r"mana tăng|tăng \S+ (điểm )?(lượng )?tiêu (hao|thụ) mana", t):
        value -= 2
    return value


def build():
    catalog = json.loads((TABLES / "BotCatalog.json").read_text(encoding="utf8"))["Heroes"]
    heroes = json.loads((TABLES / "HeroShopSupport.json").read_text(encoding="utf-8-sig"))["Heroes"]
    meta = json.loads((TABLES / "HeroMeta.json").read_text(encoding="utf8"))["Heroes"]
    skill_of = {hero: skill for skill, list_ in UT.items() for hero in list_}
    assert len(skill_of) == sum(len(v) for v in UT.values()), "a Hero is in two UT lists"
    with tempfile.TemporaryDirectory() as tmp:
        vi = names.dump(names.VI, Path(tmp) / "vi.json")
        en = names.dump(names.EN, Path(tmp) / "en.json") if names.EN.exists() else {}

    def text(key: str) -> str:
        h = str(names.key_hash(key))
        return (vi.get(h) or en.get(h) or "").replace("\n", " ").strip()

    out, report = {}, []
    for hero in sorted(catalog):
        data, info = heroes[str(hero)], meta[str(hero)]
        role, tag = info["Role"], data["TagType"]
        skill = skill_of[hero]
        third = data["TranscendSkill3"]
        assert len(third) == 8, (hero, third)
        texts = [text(f"SKILL_DESC_{s}") for s in third]
        variants = {}
        for n in range(1, 5):
            pair = [(score(texts[p], role), -p, p) for p in (2 * n - 2, 2 * n - 1)]
            best = max(pair)
            variants[n] = (best[0], best[2])
        others = sorted((n for n in variants if n != skill), key=lambda n: (-variants[n][0], n))[:2]
        t3 = [variants[n][1] for n in [skill] + others]
        perks = [10 + p for p in T1[tag]] + [20 + T2[tag]] + [30 + p for p in t3] + [50]
        cost = sum(data[f"ReqSkillPoint{c // 10}"][c % 10] for c in perks)
        assert cost <= sum(data["GetTranscendSkillPoint"]) + BONUS_POINTS, (hero, cost)
        if role == "Tank":
            artifact = ARTIFACT_TANK
        elif role == "Healer":
            artifact = ARTIFACT_HEALER
        elif role == "SubDps":
            artifact = ARTIFACT_SUB_DPS
        else:
            artifact = ARTIFACT_MAGIC if info["Damage"] == "Magic" else ARTIFACT_PHYSICAL
        out[hero] = {"Ut": skill, "Artifact": artifact, "Perks": perks}
        report.append((hero, text(f"CREATURE_NAME_{hero}"), role, skill, [(c % 10 // 2 + 1, texts[c % 10]) for c in perks if c // 10 == 3]))
    return out, report


def render(out) -> str:
    rows = ",\n".join(f'"{h}":{json.dumps(v, separators=(",", ":"))}' for h, v in out.items())
    return ('{"Version":1,\n"Note":"Generated by server/scripts/bots/build_bot_max.py. NoSoulWeapon lists Heroes '
            'whose Soul Weapon fails in battle.",\n"NoSoulWeapon":[],\n"Heroes":{\n' + rows + "\n}}\n")


def markdown(report) -> str:
    lines = ["# Bot max: UT và perk T3 từng hero", "",
             "UT chính theo kỹ năng; 3 perk T3 (kỹ năng của UT đứng đầu). Số {1}, {2} là giá trị của game.", "",
             "| Hero | Vai trò | UT | Perk T3 |", "|---|---|---|---|"]
    for hero, name, role, skill, t3 in report:
        cells = "<br>".join(f"S{n}: {t.replace('|', '/')}" for n, t in t3)
        lines.append(f"| {hero} {name} | {role} | S{skill} | {cells} |")
    return "\n".join(lines) + "\n"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="fail when the file is stale")
    ap.add_argument("--report", type=Path, help="write the per-Hero table as Markdown")
    args = ap.parse_args()
    out, report = build()
    body = render(out)
    json.loads(body)
    if args.check:
        same = OUT.exists() and OUT.read_text(encoding="utf8") == body
        print("BotMaxBuild.json is up to date" if same else "BotMaxBuild.json is stale")
        return 0 if same else 1
    OUT.write_text(body, encoding="utf8", newline="\n")
    if args.report:
        args.report.write_text(markdown(report), encoding="utf8", newline="\n")
    print(len(out), "heroes ->", OUT.relative_to(ROOT))
    return 0


if __name__ == "__main__":
    sys.exit(main())
