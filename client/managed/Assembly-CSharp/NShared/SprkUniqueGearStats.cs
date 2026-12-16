using System;

namespace NShared;

// Unique-weapon effects that SPRK applies as hero stats instead of battle operations, so the hero's
// status board shows them (StatCalculator.GetEquippedHeroStat, which also builds the battle stats).
//
// Siegfried's UW (90001030-35, one skill per star, Prompt Siegfried 3B2): Penetration and Crit.
// The skill rows keep them as Disabled operations 2 and 3 (the single source of the per-star
// values); being disabled, the battle does not apply them a second time. See docs/heroes/siegfried.md.
public static class SprkUniqueGearStats
{
	public static bool IsStatSkill(int skillIndex)
	{
		return skillIndex >= 90001030 && skillIndex <= 90001035;
	}

	public static void ForEachStat(int skillIndex, Action<OperationType, int> apply)
	{
		if (!IsStatSkill(skillIndex))
		{
			return;
		}
		SkillData data = GameRoot.Instance.SkillDataContainer.GetData(skillIndex);
		if (data == null)
		{
			return;
		}
		for (int no = 1; no <= SkillData.MaxOperationCount; no++)
		{
			OperationData operation = data.GetOperationData(no);
			if (operation == null || !operation.HasFlag(OperationFlag.Disabled))
			{
				continue;
			}
			if ((operation.Type == OperationType.ModPiercePower || operation.Type == OperationType.ModCriticalChance)
				&& operation.Values != null && operation.Values.Length > 0 && int.TryParse(operation.Values[0], out int value))
			{
				apply(operation.Type, value);
			}
		}
	}
}
