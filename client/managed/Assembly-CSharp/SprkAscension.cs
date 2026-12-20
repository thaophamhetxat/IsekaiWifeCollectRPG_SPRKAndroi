using System.Linq;
using NGame2;
using NShared;

/// <summary>
/// Transcendence 6-9 (HeroInfo.SprkAscend 1-4, server heroes.ascend): the stat bonus
/// and the items that belong to it.
/// </summary>
public static class SprkAscension
{
	public const int StatPercentPerStep = 2;

	/// <summary>Blue EXP potion: only for Heroes from Lv100 on (the server refuses it below).</summary>
	public const int BluePotionItemIndex = 43093;

	public const int BluePotionMinLevel = 100;

	public const int Steps = 4;

	public const int FirstTrialDungeon = 15;

	// The server's costs (api/heroes: ASCEND_*).
	private const int Essence = 250;

	private const int StoneItemIndex = 43090;

	private static readonly int[] Stones = new int[Steps] { 10, 15, 20, 25 };

	private static readonly int[] PurifyGold = new int[Steps] { 1000000, 1200000, 1400000, 1600000 };

	private static readonly int[] RequiredLevels = new int[Steps] { 100, 120, 140, 160 };

	/// <summary>Transcendence 5, so the next stage (if any) is 6-9.</summary>
	public static bool IsFifth(HeroInfo hero)
	{
		return hero != null && hero.Star == 5 && hero.Transcended == 5;
	}

	public static bool HasNextStep(HeroInfo hero)
	{
		return IsFifth(hero) && hero.SprkAscend >= 0 && hero.SprkAscend < Steps;
	}

	/// <summary>The next step is shown: the Hero reached its level, or the stage is already open.</summary>
	public static bool IsOpen(HeroInfo hero)
	{
		return HasNextStep(hero) && (hero.Level >= RequiredLevels[hero.SprkAscend] || hero.EnterDungeon != 0);
	}

	/// <summary>The steps shown above transcendence 5 (0 when none).</summary>
	public static int Shown(HeroInfo hero)
	{
		return IsFifth(hero) && hero.SprkAscend > 0 && hero.SprkAscend <= Steps ? hero.SprkAscend : 0;
	}

	/// <summary>The next stage's costs; above transcendence 5 it is the T5 row with that step's costs.</summary>
	public static CreatureStarData NextStarData(HeroInfo hero)
	{
		CreatureStarDataContainer stars = GameRoot.Instance.CreatureStarDataContainer;
		if (!IsFifth(hero))
		{
			return stars.GetNextData(hero.Star, hero.Transcended);
		}
		if (!HasNextStep(hero))
		{
			return null;
		}
		CreatureStarData t5 = stars.GetData(5, 5);
		return new CreatureStarData
		{
			Star = t5.Star,
			Transcended = t5.Transcended,
			GetHeroTeamExp = t5.GetHeroTeamExp,
			AwakeHeroTeamExp = t5.AwakeHeroTeamExp,
			MaxHeroLevel = t5.MaxHeroLevel,
			HeroAwakeItemCount = Essence,
			HeroTranscendItemIndex = StoneItemIndex,
			HeroTranscendItemCount = Stones[hero.SprkAscend],
			MaxPurified = t5.MaxPurified,
			Gold = PurifyGold[hero.SprkAscend],
			PurifyAmount1 = t5.PurifyAmount1,
			Rate1 = t5.Rate1,
			PurifyAmount2 = t5.PurifyAmount2,
			Rate2 = t5.Rate2,
			PurifyAmount3 = t5.PurifyAmount3,
			Rate3 = t5.Rate3
		};
	}

	public static void AddBuff(HeroInfo hero, StatData stats, StatType[] filteredTypes)
	{
		if (hero == null || hero.SprkAscend < 1 || hero.SprkAscend > 4)
		{
			return;
		}
		int percent = StatPercentPerStep * hero.SprkAscend;
		Raise(stats, StatType.MaxHp, percent, filteredTypes);
		Raise(stats, StatType.PhysicalAttack, percent, filteredTypes);
		Raise(stats, StatType.MagicalAttack, percent, filteredTypes);
		Raise(stats, StatType.PhysicalDefense, percent, filteredTypes);
		Raise(stats, StatType.MagicalDefense, percent, filteredTypes);
	}

	private static void Raise(StatData stats, StatType type, int percent, StatType[] filteredTypes)
	{
		if (filteredTypes == null || filteredTypes.Contains(type))
		{
			stats.AddStat(type, stats.GetStat(type) * percent / 100);
		}
	}
}
