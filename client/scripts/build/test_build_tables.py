import unittest

from client.scripts.build import build_tables


class BossKitTests(unittest.TestCase):
    def test_tracked_patches_have_no_boss_mechanics(self):
        build_tables.check_boss_kits()

    def test_boss_operations_are_reported(self):
        rows = [
            {"Index": 10330, "TriggerType": "OnAuto", "OperationType1": "DisableSkillSlotToTarget"},
            {"Index": 10331, "IgnoreStateType": ["CC"], "OperationType1": "EscapeDeath"},
            {"Index": 10310, "OperationType3": "ModDefence", "OperationTargetType3": "Parent", "OperationDurationMs3": 999999},
            {"Index": 10345, "OperationType1": "GetMana", "OperationValue1": ["3591041", "1"]},
        ]
        problems = build_tables.boss_kit_problems(rows)
        self.assertEqual(len(problems), 5, problems)

    def test_permanent_self_passive_is_allowed(self):
        rows = [
            {"Index": 10340, "TriggerType": "OnStart", "OperationType1": "ModBlockChance", "OperationDurationMs1": 9999999},
            {"Index": 3591010, "OperationType3": "ModDefence", "OperationDurationMs3": 999999},
        ]
        self.assertEqual(build_tables.boss_kit_problems(rows), [])

    def test_unique_gear_and_perks_are_scanned(self):
        rows = [
            {"Index": 90001035, "OperationType1": "EscapeDeath"},
            {"Index": 91010345, "OperationType1": "ModSkill", "OperationValue1": ["3591040", "1", "Value", "10"]},
            {"Index": 60010341, "TriggerType": "OnAuto", "OperationType1": "ModCriticalChance", "OperationDurationMs1": 999999},
        ]
        self.assertEqual(len(build_tables.boss_kit_problems(rows)), 3)

    def test_set_skill_and_forever_ally_buffs_are_refused_for_every_perk(self):
        set_skill = {"Index": 60010311, "TriggerType": "OnStart", "OperationType1": "SetSkill",
                     "OperationValue1": ["10310", "1", "Value", "None", "2"]}
        self.assertEqual(len(build_tables.boss_kit_problems([set_skill])), 1)
        t5 = {"Index": 60010351, "TriggerType": "OnStart", "TargetType": "Ally",
              "OperationType1": "ModPower", "OperationTargetType1": "Target", "OperationDurationMs1": 9999999}
        self.assertEqual(len(build_tables.boss_kit_problems([t5])), 1)

    def test_perk_passives_are_scanned_up_to_60010359(self):
        row = {"Index": 60010352, "TriggerType": "OnBaseAttack", "OperationType1": "ModAttackByBoss",
               "OperationDurationMs1": 99999999}
        self.assertEqual(len(build_tables.boss_kit_problems([row])), 1)
        self.assertEqual(build_tables.boss_kit_problems([dict(row, OperationDurationMs1=900000)]), [])

    def test_soul_weapon_is_scanned_and_only_its_native_charge_is_allowed(self):
        charge = {"Index": 93010310, "TriggerType": "OnTimer", "TriggerValue": ["1000", "1000"],
                  "IgnoreStateType": ["CC"], "OperationType1": "ModToughness", "OperationDurationMs1": 999999,
                  "OperationState1": "SoulWeapon103"}
        self.assertEqual(build_tables.boss_kit_problems([charge]), [])
        # The same pattern on another index, an extra operation, a value or another state is refused.
        self.assertEqual(len(build_tables.boss_kit_problems([dict(charge, Index=93010300)])), 2)
        self.assertEqual(len(build_tables.boss_kit_problems([dict(charge, OperationType2="ImmuneCc")])), 2)
        self.assertEqual(len(build_tables.boss_kit_problems([dict(charge, OperationValue1=["500"])])), 2)
        self.assertEqual(len(build_tables.boss_kit_problems([dict(charge, OperationState1="SoulWeapon44")])), 2)
        # Boss operations in the soul weapon's own skills are refused.
        for row in ({"Index": 93010300, "OperationType1": "EscapeDeath"},
                    {"Index": 93010301, "OperationType1": "IgnoreStateType"},
                    {"Index": 93010302, "IgnoreStateType": ["CC"]},
                    {"Index": 93010300, "OperationType1": "ModPowerR", "OperationDurationMs1": 999999}):
            self.assertEqual(len(build_tables.boss_kit_problems([row])), 1, row)


class SoulstoneSelectorTests(unittest.TestCase):
    def test_client_soulstone_tickets_match_the_server_pools(self):
        # The soulstone ticket window (SoulStoneSelect) lists WeaponUniqueSelectItemTable, not
        # SelectItemTable: a soulstone the server's selector accepts must be listed there too,
        # or the hero is missing from bought and crafted tickets (Siegfried 111103).
        import json
        import subprocess
        import tempfile
        from pathlib import Path
        server = json.loads((build_tables.REPO / "server/tables/InventorySupport.json").read_text(encoding="utf-8"))
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "rows.json"
            subprocess.run([*build_tables.tool(), "dump", str(build_tables.OVERRIDES / "TableJit"),
                            "WeaponUniqueSelectItemTable", str(out)], check=True, capture_output=True)
            client = {row["ItemCode"]: row["ItemIndices"]
                      for row in json.loads(out.read_text(encoding="utf-8"))["upsert"]}
        checked = 0
        for selector in server["Selectors"].values():
            code = selector["ItemCode"]
            if code.startswith("SOULSTONE_SELECT_ITEM") and code in client:
                self.assertEqual(sorted(client[code]), sorted(selector["ItemIndices"]), code)
                checked += 1
        self.assertGreaterEqual(checked, 4)
        for code in ("SOULSTONE_SELECT_ITEM", "SOULSTONE_SELECT_ITEM_WARRIOR",
                     "SOULSTONE_SELECT_ITEM_GATCHA", "SOULSTONE_SELECT_ITEM_WARRIOR_GATCHA"):
            self.assertIn(111103, client[code], code)


if __name__ == "__main__":
    unittest.main()
