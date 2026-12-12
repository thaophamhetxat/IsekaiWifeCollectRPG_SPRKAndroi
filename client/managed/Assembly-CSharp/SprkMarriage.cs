using System.Linq;
using NShared;

/// <summary>
/// The marriage buff: fixed points on top of a married Hero's finished stats, so
/// the Hero screen and battles (both go through StatCalculator) show exactly
/// these numbers more. The server marks the Hero (HeroInfo.SprkMarried) and shows
/// the same numbers in the wedding hall (api/wedding.rs, compared by a test).
/// </summary>
public static class SprkMarriage
{
	public const int Attack = 1000;

	public const int MaxHp = 10000;

	public const int Defense = 500;

	public static void AddBuff(HeroInfo hero, StatData stats, StatType[] filteredTypes)
	{
		if (hero == null || hero.SprkMarried == 0)
		{
			return;
		}
		// ATK is the kind the Hero fights with; DEF is both kinds.
		bool magical = hero.CreatureData?.HeroAttrType == SkillAttrType.Magical;
		Add(stats, magical ? StatType.MagicalAttack : StatType.PhysicalAttack, Attack, filteredTypes);
		Add(stats, StatType.MaxHp, MaxHp, filteredTypes);
		Add(stats, StatType.PhysicalDefense, Defense, filteredTypes);
		Add(stats, StatType.MagicalDefense, Defense, filteredTypes);
	}

	private static void Add(StatData stats, StatType type, int value, StatType[] filteredTypes)
	{
		if (filteredTypes == null || filteredTypes.Contains(type))
		{
			stats.AddStat(type, value);
		}
	}
}
