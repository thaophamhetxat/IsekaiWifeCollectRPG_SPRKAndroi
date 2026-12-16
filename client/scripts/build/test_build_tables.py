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


if __name__ == "__main__":
    unittest.main()
