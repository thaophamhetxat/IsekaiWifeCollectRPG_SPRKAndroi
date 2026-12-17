#!/usr/bin/env python3
"""Regenerate table and localization overrides from client/tables patches.

Tables (.jit) and localization have no source form. Their edits are kept as
readable JSON patches under client/tables/ and applied to the pinned baseline
release with client/tools/JitTables, which uses the game's own table code. The
results are written, in final form, to client/overrides/files with updated
SPRK-Native*.json metadata. See docs/jit-tables.md.

    python client/scripts/build/build_tables.py            # regenerate overrides
    python client/scripts/build/build_tables.py --check    # fail if overrides are stale

Needs the .NET SDK, `gh` (first run only, to download the baseline) and staged
managed references (run `python client/dev.py build` once).
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from client.scripts.release.client_baseline import BASELINE

REPO = Path(__file__).resolve().parents[3]
PATCHES = REPO / "client/tables"
TOOL = REPO / "client/tools/JitTables"
# Languages the baseline does not ship (Thai, Vietnamese) start from these pinned files.
SEEDS = REPO / "client/localization/seed"
NATIVE = "King's Raid_Data/Documents/Patch/StandaloneWindows"
OVERRIDES = REPO / "client/overrides/files" / NATIVE
# Records the overrides this script owns, so a removed patch removes its table.
GENERATED = REPO / "client/overrides/generated-tables.json"
CACHE = REPO / "artifacts/table-baseline"
WANTED = ("TableJit/", "LocalizationJit/", "SPRK-NativeData.json", "SPRK-NativeLocalization.json")


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def baseline_input() -> Path:
    """Pristine TableJit/LocalizationJit of the pinned baseline, extracted once."""
    folder = CACHE / BASELINE["tag"]
    extracted = folder / "native"
    marker = folder / "extracted.json"
    if marker.exists() and json.loads(marker.read_text(encoding="utf-8")).get("sha256") == BASELINE["sha256"]:
        return extracted
    archive = folder / BASELINE["asset"]
    if not archive.exists() or digest(archive) != BASELINE["sha256"]:
        folder.mkdir(parents=True, exist_ok=True)
        archive.unlink(missing_ok=True)
        subprocess.run(["gh", "release", "download", BASELINE["tag"], "--repo", BASELINE["repository"],
                        "--pattern", BASELINE["asset"], "--dir", str(folder)], check=True)
    if digest(archive) != BASELINE["sha256"]:
        raise ValueError("Baseline archive does not match its pinned SHA-256")
    if extracted.exists():
        shutil.rmtree(extracted)
    prefix = "files/" + NATIVE + "/"
    with tarfile.open(archive) as bundle:
        for member in bundle:
            if not member.isfile() or not member.name.startswith(prefix):
                continue
            relative = member.name[len(prefix):]
            if not relative.startswith(WANTED) or ".." in relative.split("/"):
                continue
            target = extracted / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            with bundle.extractfile(member) as source, target.open("wb") as output:
                shutil.copyfileobj(source, output)
    marker.write_text(json.dumps({"sha256": BASELINE["sha256"]}) + "\n", encoding="utf-8")
    return extracted


# Heroes made from a raid boss keep the boss's look, never its mechanics. Their own
# skill rows (in the patches) must not contain the boss operations that make a raid
# boss: revives, stat locks, skill seals, stage growth, CC immunity, or effects lasting
# "forever" on others. OnStart passives on the hero itself (like every hero's S4) may
# last forever. The scan covers the hero's kit and its unique weapon, unique treasures and
# perks (Prompt 3B2). See docs/heroes/siegfried.md.
BOSS_HERO_KITS = {
    "Siegfried (103)": (range(10300, 10400), range(90001030, 90001036), range(91010310, 91010346),
                        range(60010310, 60010352), range(93010300, 93010320)),
}
BOSS_OPERATIONS = ("EscapeDeath", "OverrideStat", "DisableSkillSlotToTarget", "SetSkill", "IgnoreStateType")
FOREVER_MS = 999999
# Narrow exceptions, each a normal hero mechanic copied from Priscilla:
# - perk S1 Dark (60010311) removes S1's forced crit with SetSkill, only on Siegfried's own skills;
# - perk T5 Dark (60010351) buffs every ally's ATK and P.DEF for the whole battle.
SET_SKILL_ALLOWED = {60010311: range(10300, 10400)}
FOREVER_ON_OTHERS_ALLOWED = {60010351: ("ModPower", "ModPhysicalDefence")}
# - the soul weapon charge condition (93010310) is every soul weapon's native counter: one stack
#   of its CheckState per second (OnTimer 1000/1000) that keeps ticking under CC (IgnoreStateType
#   CC on the condition only, not on the hero), with a permanent ModToughness of value 0 on self.
SOUL_WEAPON_CHARGE_ALLOWED = {93010310: "SoulWeapon103"}


def is_soul_weapon_charge(row: dict) -> bool:
    """True only for the exact native soul weapon charge pattern listed in SOUL_WEAPON_CHARGE_ALLOWED."""
    state = SOUL_WEAPON_CHARGE_ALLOWED.get(row.get("Index"))
    if state is None:
        return False
    operations = [key for key in row if key.startswith("OperationType")]
    return (row.get("TriggerType") == "OnTimer" and row.get("TriggerValue") == ["1000", "1000"]
            and row.get("IgnoreStateType") == ["CC"] and operations == ["OperationType1"]
            and row.get("OperationType1") == "ModToughness" and not row.get("OperationValue1")
            and row.get("OperationTargetType1", "Self") in ("", "Self")
            and row.get("OperationDurationMs1", 0) >= FOREVER_MS and row.get("OperationState1") == state
            and row.get("TargetType", "") in ("", "Myself"))


def boss_kit_problems(rows: list[dict], kits: dict = BOSS_HERO_KITS) -> list[str]:
    """Return one message per boss mechanic found in a boss hero's skill rows."""
    problems = []
    for name, indexes in kits.items():
        for row in rows:
            index = row.get("Index")
            if not any(index in part for part in indexes):
                continue
            where = f"{name} SkillTable {index}"
            if is_soul_weapon_charge(row):
                continue
            if row.get("IgnoreStateType"):
                problems.append(f"{where}: IgnoreStateType {row['IgnoreStateType']}")
            for key, value in row.items():
                if key.startswith("OperationType") and value in BOSS_OPERATIONS:
                    target_skill = (row.get("OperationValue" + key[len("OperationType"):]) or [""])[0]
                    allowed = SET_SKILL_ALLOWED.get(index)
                    if value == "SetSkill" and allowed is not None and str(target_skill).isdigit() \
                            and int(target_skill) in allowed:
                        continue
                    problems.append(f"{where}: {key} {value}")
                if key.startswith("OperationDurationMs") and isinstance(value, int) and value >= FOREVER_MS:
                    number = key[len("OperationDurationMs"):]
                    target = row.get("OperationTargetType" + number, "Self")
                    if row.get("OperationType" + number) in FOREVER_ON_OTHERS_ALLOWED.get(index, ()) \
                            and row.get("TriggerType") == "OnStart":
                        continue
                    if row.get("TriggerType") != "OnStart" or target not in ("", "Self"):
                        problems.append(f"{where}: {key} {value} on {target}")
                if key.startswith("OperationValue") and isinstance(value, list) and any(str(v).strip().startswith("3591") for v in value):
                    problems.append(f"{where}: {key} refers to a boss skill {value}")
    return problems


def check_boss_kits() -> None:
    rows = []
    for patch in sorted(PATCHES.rglob("*.json")):
        data = json.loads(patch.read_text(encoding="utf-8"))
        if data.get("table") == "SkillTable":
            rows += data.get("upsert", [])
    problems = boss_kit_problems(rows)
    if problems:
        raise SystemExit("Boss mechanics in a boss hero's kit:\n  " + "\n  ".join(problems))


def tool() -> list[str]:
    subprocess.run(["dotnet", "build", str(TOOL), "-c", "Release", "-v", "q", "-nologo"], check=True, cwd=REPO / "client")
    return ["dotnet", str(TOOL / "bin/Release/net10.0/JitTables.dll")]


def generate(output: Path) -> list[str]:
    """Build every patch into output; return the generated relative paths."""
    source = baseline_input()
    for name in ("SPRK-NativeData.json", "SPRK-NativeLocalization.json"):
        # Start metadata from the tracked override when there is one, so other
        # override entries are kept; otherwise from the baseline.
        tracked = OVERRIDES / name
        if tracked.exists():
            shutil.copyfile(tracked, output / name)
    subprocess.run([*tool(), "build", str(source), str(PATCHES), str(output), str(SEEDS)], check=True)
    return sorted(p.relative_to(output).as_posix() for p in output.rglob("*.jit"))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="Compare instead of writing; exit 1 when stale")
    args = parser.parse_args()
    check_boss_kits()
    previous = json.loads(GENERATED.read_text(encoding="utf-8"))["files"] if GENERATED.exists() else []
    with tempfile.TemporaryDirectory(prefix="sprk-tables-") as temporary:
        output = Path(temporary)
        files = generate(output)
        metadata = [p.name for p in output.glob("SPRK-Native*.json")]
        stale = [f for f in files + metadata
                 if not (OVERRIDES / f).exists() or digest(OVERRIDES / f) != digest(output / f)]
        stale += [f for f in previous if f not in files and (OVERRIDES / f).exists()]
        if args.check:
            for name in stale:
                print("stale:", name)
            return 1 if stale else 0
        for name in previous:
            if name not in files:
                (OVERRIDES / name).unlink(missing_ok=True)
                print("removed", name)
        for name in files + metadata:
            target = OVERRIDES / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(output / name, target)
        GENERATED.write_text(json.dumps({"files": files}, indent=2) + "\n", encoding="utf-8")
        print(f"Wrote {len(files)} generated files and {len(metadata)} metadata files to {OVERRIDES.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
