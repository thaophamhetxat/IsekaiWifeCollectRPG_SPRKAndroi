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

    def test_set_skill_is_allowed_only_for_s1_dark_on_his_own_skills(self):
        own = {"Index": 60010311, "TriggerType": "OnStart", "OperationType1": "SetSkill",
               "OperationValue1": ["10310", "1", "Value", "None", "2"]}
        self.assertEqual(build_tables.boss_kit_problems([own]), [])
        outside = dict(own, OperationValue1=["4410", "1", "Value", "None", "2"])
        other_perk = dict(own, Index=60010310)
        uw = dict(own, Index=90001030)
        for row in (outside, other_perk, uw):
            self.assertEqual(len(build_tables.boss_kit_problems([row])), 1, row)

    def test_permanent_ally_buff_is_allowed_only_for_t5_dark(self):
        t5 = {"Index": 60010351, "TriggerType": "OnStart", "TargetType": "Ally",
              "OperationType1": "ModPower", "OperationTargetType1": "Target", "OperationDurationMs1": 9999999,
              "OperationType2": "ModPhysicalDefence", "OperationTargetType2": "Target", "OperationDurationMs2": 999999}
        self.assertEqual(build_tables.boss_kit_problems([t5]), [])
        # Another perk, another operation or a non-OnStart trigger are still refused.
        self.assertEqual(len(build_tables.boss_kit_problems([dict(t5, Index=60010350)])), 2)
        self.assertEqual(len(build_tables.boss_kit_problems([dict(t5, OperationType2="ModDefence")])), 1)
        self.assertEqual(len(build_tables.boss_kit_problems([dict(t5, TriggerType="OnTimer")])), 2)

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


if __name__ == "__main__":
    unittest.main()
