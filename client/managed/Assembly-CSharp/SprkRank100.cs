using System.Collections.Generic;
using NShared;
using UnityEngine;

/// <summary>
/// Reward brackets of a 100-player board (the player and 99 bots), shared by
/// Solo 1v1, the League of Victory and the League of Honor: top 1, 2-5, 6-10,
/// 11-25, 26-50 and 51-100. The game's tables grade tens of thousands of
/// players and stay untouched: each bracket shows (and the server pays) the
/// table row of its source rank. Keep in step with the server's rank100.rs; a
/// server test compares the two lists.
/// </summary>
public static class SprkRank100
{
	public struct Bracket
	{
		public readonly int Min;

		public readonly int Max;

		public readonly int VictorySource;

		public readonly int HonorSource;

		public Bracket(int min, int max, int victorySource, int honorSource)
		{
			Min = min;
			Max = max;
			VictorySource = victorySource;
			HonorSource = honorSource;
		}
	}

	public static readonly Bracket[] Brackets = new Bracket[6]
	{
		new Bracket(1, 1, 1, 1),
		new Bracket(2, 5, 2, 2),
		new Bracket(6, 10, 6, 6),
		new Bracket(11, 25, 11, 11),
		new Bracket(26, 50, 31, 26),
		new Bracket(51, 100, 101, 51)
	};

	/// <summary>The badge everyone on a 100-player board wears: the top 100's.</summary>
	private const int VictoryTier = 70;

	private const int HonorTier = 80;

	private static List<MatchRewardData> victory;

	private static List<MatchBanPickTierRewardData> honor;

	/// <summary>League of Victory / Solo rewards, best bracket first.</summary>
	public static List<MatchRewardData> Victory()
	{
		if (victory != null && victory.Count == Brackets.Length)
		{
			return victory;
		}
		victory = new List<MatchRewardData>();
		foreach (Bracket bracket in Brackets)
		{
			foreach (MatchRewardData row in GameRoot.Instance.MatchRewardDataContainer.GetAllData())
			{
				if (bracket.VictorySource < row.MinRank || bracket.VictorySource > row.MaxRank)
				{
					continue;
				}
				victory.Add(Copy(new MatchRewardData(), row, bracket, VictoryTier));
				break;
			}
		}
		return victory;
	}

	/// <summary>League of Honor rewards, best bracket first.</summary>
	public static List<MatchBanPickTierRewardData> Honor()
	{
		if (honor != null && honor.Count == Brackets.Length)
		{
			return honor;
		}
		honor = new List<MatchBanPickTierRewardData>();
		foreach (Bracket bracket in Brackets)
		{
			foreach (MatchBanPickTierRewardData row in GameRoot.Instance.GlobalBanPickTierRewardDataContainer.GetAllData())
			{
				if (bracket.HonorSource < row.MinRank || bracket.HonorSource > row.MaxRank)
				{
					continue;
				}
				MatchBanPickTierRewardData shown = Copy(new MatchBanPickTierRewardData
				{
					WinReward = row.WinReward,
					AttendanceReward = row.AttendanceReward,
					WeeklyReward = row.WeeklyReward,
					WeeklyBoxReward = row.WeeklyBoxReward,
					ServerBuff = row.ServerBuff,
					ShowRewardIndex = row.ShowRewardIndex
				}, row, bracket, HonorTier);
				ReadShifted(shown, row);
				honor.Add(shown);
				break;
			}
		}
		return honor;
	}

	/// <summary>The shipped Honor table stores the weekly reward, its box and the
	/// season items under the ExpItem columns, which left them blank. The per-win
	/// column is shifted too but stays hidden: the server pays a flat amount.</summary>
	private static void ReadShifted(MatchBanPickTierRewardData shown, MatchBanPickTierRewardData row)
	{
		if (row.WeeklyBoxReward == 0 && int.TryParse(row.WeeklyRewardExpItemCode, out var weekly))
		{
			shown.WeeklyReward = weekly;
			shown.WeeklyBoxReward = row.WeeklyRewardExpItemCount;
			shown.WeeklyRewardExpItemCode = "";
			shown.WeeklyRewardExpItemCount = 0;
			if (row.ShowRewardIndex == 0)
			{
				shown.ShowRewardIndex = row.SeasonRewardExpItemCount;
				shown.SeasonRewardExpItemCount = 0;
			}
		}
	}

	/// <summary>The limit point line of a reward panel: the server stopped issuing
	/// that item, so it must not be promised.</summary>
	public static void HideLimitPoints(UILabel count)
	{
		if (count == null)
		{
			return;
		}
		Transform icon = count.transform.parent.Find("Sprite_Icon (1)");
		count.gameObject.SetActive(false);
		if (icon != null)
		{
			icon.gameObject.SetActive(false);
		}
	}

	private static T Copy<T>(T to, T row, Bracket bracket, int tier) where T : MatchRewardData
	{
		to.TierIndex = tier;
		to.MinRank = bracket.Min;
		to.MaxRank = bracket.Max;
		to.ShowMinRank = bracket.Min;
		to.ShowMaxRank = bracket.Max;
		to.DailyReward = row.DailyReward;
		to.SeasonReward = row.SeasonReward;
		to.FirstReward = row.FirstReward;
		to.DailyRewardExpItemCode = row.DailyRewardExpItemCode;
		to.DailyRewardExpItemCount = row.DailyRewardExpItemCount;
		to.WeeklyRewardExpItemCode = row.WeeklyRewardExpItemCode;
		to.WeeklyRewardExpItemCount = row.WeeklyRewardExpItemCount;
		to.SeasonRewardExpItemCode = row.SeasonRewardExpItemCode;
		to.SeasonRewardExpItemCount = row.SeasonRewardExpItemCount;
		return to;
	}

	/// <summary>TierChangePopup: the bracket rows when the player is in the top 100.</summary>
	public static List<T> ForTier<T>(List<T> original, List<T> brackets, int tier, int rank) where T : MatchRewardData
	{
		if (rank < 1 || rank > 100 || brackets.Count == 0 || brackets[0].TierIndex != tier)
		{
			return original;
		}
		return new List<T>(brackets);
	}
}
