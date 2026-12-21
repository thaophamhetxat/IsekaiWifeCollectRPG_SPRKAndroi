#!/usr/bin/env python3
"""Build server/tables/BotProfiles.json: the personality and play schedule of
the 99 SPRK bots (slots 1-99), used by server/src/api/community/bot_life.rs.

Each profile: trait (one of 13), play_hours (2-3 Vietnam-time windows
[from, to), whole hours, no wrap), goal (a sentence), preferred_archetype
(Hero class tag 1-7, as TagType) and voice_style (picks the phrase ending).

Rules (checked by --check and by the server tests)
  * all 13 traits are used, none by more than 12 bots;
  * no two profiles are identical;
  * the guild that has the player's seat (guild slot 0, 24 bots) has all 13;
  * `enhancer` needs room to grow, so no elite bot has it, and no elite is lazy.
Tiers and guild slots follow migrations 0003 and 0004.

Usage (repository root):
  python -I server/scripts/bots/build_bot_profiles.py
  python -I server/scripts/bots/build_bot_profiles.py --check
"""
import argparse
import json
import random
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "server/tables/BotProfiles.json"

TRAITS = ["diligent", "lazy", "pvp_lover", "guild_lover", "collector", "hothead", "friendly", "gear_lover",
          "enhancer", "trash_talker", "world_boss_lover", "tower_climber", "map_farmer"]
VOICES = ["vui_ve", "dieu_dam", "soi_noi", "lem_linh", "ngan_gon"]
GOALS = {
    "diligent": ["làm đủ việc mỗi ngày không sót", "đều đặn từng ngày để mạnh dần", "xong hết nhiệm vụ rồi mới nghỉ"],
    "lazy": ["chơi nhẹ nhàng, thong thả", "mỗi ngày làm một chút thôi", "không vội, cứ từ từ mà mạnh"],
    "pvp_lover": ["leo hạng Đấu trường", "đánh bại mọi đối thủ cùng hạng", "giữ vững top Đấu trường"],
    "guild_lover": ["đưa guild lên cấp cao", "góp quỹ và đánh Raid mỗi ngày", "giúp guild thắng Chiến tranh guild"],
    "collector": ["sưu tầm đủ trang phục đẹp", "mỗi anh hùng một bộ trang phục riêng", "mặc đồ đẹp nhất server"],
    "hothead": ["không chịu thua ai", "thua là đòi đấu lại ngay", "phải thắng bằng được"],
    "friendly": ["làm quen với cả guild", "chào hỏi và cổ vũ mọi người", "giúp đồng đội khi cần"],
    "gear_lover": ["gom trang bị xịn nhất", "lên đồ đẹp cho cả đội hình", "săn trang bị bậc cao"],
    "enhancer": ["cường hoá hết trang bị lên cao", "nâng sao cho cả bộ đồ", "thử vận may cường hoá mỗi ngày"],
    "trash_talker": ["gáy to rồi chứng minh bằng chiến thắng", "thách đấu cả guild", "làm Đấu trường thêm rộn ràng"],
    "world_boss_lover": ["đứng top Boss Thế giới", "đánh Boss Thế giới mỗi khi mở", "phá kỷ lục sát thương"],
    "tower_climber": ["leo hết các tầng tháp", "không dừng cho tới tầng cuối", "mỗi ngày một tầng mới"],
    "map_farmer": ["cày đủ các ải kiếm vàng", "đi hết bản đồ các chương", "farm ải đều tay mỗi ngày"],
}
# Plays more often at these windows. Never more than 3 windows.
WINDOWS = [(6, 8), (8, 10), (11, 13), (12, 14), (14, 16), (16, 18), (18, 20), (19, 21), (20, 22), (21, 23), (22, 24), (0, 2)]
# Hero classes (CreatureTagType): 1 Warrior, 2 Archer, 3 Knight, 4 Wizard, 5 Priest, 6 Assassin, 7 Mechanic.
CLASSES = [1, 2, 3, 4, 5, 6, 7]


def tier_and_guild(slot: int):
    if slot <= 80:
        tier = "weak" if slot <= 25 else "medium" if slot <= 55 else "strong" if slot <= 75 else "elite"
        return tier, (slot - 1) % 4
    extra = {81: ("weak", 0), 82: ("weak", 1), 83: ("weak", 2), 84: ("weak", 3),
             85: ("medium", 0), 86: ("medium", 1), 87: ("medium", 2), 88: ("medium", 3), 89: ("medium", 1),
             90: ("strong", 0), 91: ("strong", 1), 92: ("strong", 2), 93: ("strong", 3), 94: ("strong", 2), 95: ("strong", 3),
             96: ("elite", 0), 97: ("elite", 1), 98: ("elite", 2), 99: ("elite", 3)}
    return extra[slot]


def allowed(tier: str, trait: str) -> bool:
    if trait == "enhancer" and tier == "elite":
        return False
    return not (trait == "lazy" and tier == "elite")


def assign_traits(rng: random.Random):
    """Round-robin over a shuffled trait cycle per guild, so every guild (and
    every tier within reason) gets a mix, then fix the tier rules."""
    slots = {s: tier_and_guild(s) for s in range(1, 100)}
    out = {}
    for guild in range(4):
        members = [s for s in slots if slots[s][1] == guild]
        rng.shuffle(members)
        cycle = []
        for i, slot in enumerate(members):
            if i % len(TRAITS) == 0:
                cycle = TRAITS[:]
                rng.shuffle(cycle)
            pick = next((t for t in cycle if allowed(slots[slot][0], t)), None)
            if pick is None:
                cycle = [t for t in TRAITS if allowed(slots[slot][0], t)]
                rng.shuffle(cycle)
                pick = cycle[0]
            cycle.remove(pick)
            out[slot] = pick
    return out, slots


def profiles():
    rng = random.Random(20261214)
    traits, slots = assign_traits(rng)
    seen = set()
    rows = []
    for slot in range(1, 100):
        trait = traits[slot]
        while True:
            picks = sorted(rng.sample(WINDOWS, rng.choice([2, 2, 3])))
            hours = []
            for a, b in picks:
                if hours and a < hours[-1][1]:
                    a = hours[-1][1]
                if b - a >= 1:
                    hours.append([a, b])
            if len(hours) < 2:
                continue
            row = {"slot": slot, "trait": trait, "play_hours": hours, "goal": rng.choice(GOALS[trait]),
                   "preferred_archetype": rng.choice(CLASSES), "voice_style": rng.choice(VOICES)}
            sig = json.dumps({k: v for k, v in row.items() if k != "slot"}, sort_keys=True)
            if sig not in seen:
                seen.add(sig)
                rows.append(row)
                break
    return rows, slots


def validate(rows, slots):
    assert [r["slot"] for r in rows] == list(range(1, 100))
    counts = {t: sum(1 for r in rows if r["trait"] == t) for t in TRAITS}
    assert all(0 < c <= 12 for c in counts.values()), counts
    for r in rows:
        assert allowed(slots[r["slot"]][0], r["trait"]), r
        assert 2 <= len(r["play_hours"]) <= 3
        assert all(0 <= a < b <= 24 for a, b in r["play_hours"])
    mine = {r["trait"] for r in rows if slots[r["slot"]][1] == 0}
    assert mine == set(TRAITS), set(TRAITS) - mine
    return counts


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    rows, slots = profiles()
    counts = validate(rows, slots)
    body = json.dumps({"Profiles": rows}, ensure_ascii=False, indent=1) + "\n"
    if args.check:
        same = OUT.exists() and OUT.read_text(encoding="utf8") == body
        print("BotProfiles.json is up to date" if same else "BotProfiles.json is stale")
        return 0 if same else 1
    OUT.write_text(body, encoding="utf8")
    print(counts, "->", OUT.relative_to(ROOT))
    return 0


if __name__ == "__main__":
    sys.exit(main())
