using System.Collections.Generic;
using NNguiExtension;
using NShared;
using NVespa.NUtil;
using UnityEngine;

/// <summary>
/// Reward brackets of a 100-player board (the player and 99 bots), shared by
/// Solo 1v1, the League of Victory and the League of Honor. Each bracket is a
/// tier: Master (top 1), Grandmaster 2-5, Diamond 6-10, Platinum 11-25, Gold
/// 26-50, Silver 51-75 and Bronze 76-100. The game's tables grade tens of thousands of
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

	public static readonly Bracket[] Brackets = new Bracket[7]
	{
		new Bracket(1, 1, 1, 1),
		new Bracket(2, 5, 2, 2),
		new Bracket(6, 10, 6, 6),
		new Bracket(11, 25, 11, 11),
		new Bracket(26, 50, 31, 26),
		new Bracket(51, 75, 101, 51),
		new Bracket(76, 100, 201, 76)
	};

	/// <summary>The tier of each bracket, best first.</summary>
	public static readonly string[] TierNames = new string[7] { "Bậc thầy", "Cao thủ", "Kim cương", "Bạch kim", "Vàng", "Bạc", "Đồng" };

	/// <summary>The game's badge each tier wears.</summary>
	public static readonly MatchTierType[] TierBadges = new MatchTierType[7]
	{
		MatchTierType.Challenger,
		MatchTierType.Master,
		MatchTierType.Diamond,
		MatchTierType.Platinum,
		MatchTierType.Gold,
		MatchTierType.Silver,
		MatchTierType.Bronze
	};

	/// <summary>Gradient (top, bottom) of each tier's name, the colours of its badge.</summary>
	private static readonly Color32[,] TierColors = new Color32[7, 2]
	{
		{ new Color32(byte.MaxValue, 238, 120, byte.MaxValue), new Color32(byte.MaxValue, 120, 40, byte.MaxValue) },
		{ new Color32(245, 170, byte.MaxValue, byte.MaxValue), new Color32(170, 70, 230, byte.MaxValue) },
		{ new Color32(200, 250, byte.MaxValue, byte.MaxValue), new Color32(60, 170, 250, byte.MaxValue) },
		{ new Color32(200, byte.MaxValue, 235, byte.MaxValue), new Color32(60, 200, 170, byte.MaxValue) },
		{ new Color32(byte.MaxValue, 238, 120, byte.MaxValue), new Color32(byte.MaxValue, 168, 0, byte.MaxValue) },
		{ new Color32(byte.MaxValue, byte.MaxValue, byte.MaxValue, byte.MaxValue), new Color32(170, 185, 200, byte.MaxValue) },
		{ new Color32(byte.MaxValue, 210, 160, byte.MaxValue), new Color32(190, 110, 50, byte.MaxValue) }
	};

	private const string TierLabelName = "SPRK Tier Name";

	/// <summary>The tier (bracket index) of a one-based rank on the board, or -1.</summary>
	public static int TierOf(int rank)
	{
		for (int i = 0; i < Brackets.Length; i++)
		{
			if (rank >= Brackets[i].Min && rank <= Brackets[i].Max)
			{
				return i;
			}
		}
		return -1;
	}

	/// <summary>Boards of 100 players: the League of Victory (and Solo 1v1, which
	/// borrows its screens) and the League of Honor.</summary>
	public static bool OnBoard(MatchArenaType arenaType)
	{
		return arenaType == MatchArenaType.Normal || arenaType == MatchArenaType.BanPick;
	}

	/// <summary>The tier of a rank in an Arena with a 100-player board, or -1.</summary>
	public static int TierOf(int rank, MatchArenaType arenaType)
	{
		return OnBoard(arenaType) ? TierOf(rank) : (-1);
	}

	/// <summary>"Bậc thầy (hạng 1)", "Cao thủ (hạng 2-5)", ...</summary>
	public static string TierRange(int tier)
	{
		Bracket b = Brackets[tier];
		return TierNames[tier] + " (hạng " + ((b.Min == b.Max) ? b.Min.ToString() : (b.Min + "-" + b.Max)) + ")";
	}

	/// <summary>The guide line every board shows: the tiers and their ranks.</summary>
	public static string TierGuide()
	{
		List<string> parts = new List<string>();
		for (int i = 0; i < Brackets.Length; i++)
		{
			parts.Add(TierRange(i));
		}
		return string.Join(", ", parts.ToArray());
	}

	public const string BoardTitle = "Bảng xếp hạng 100 người";

	private const string RowTierName = "SPRK Row Tier";

	/// <summary>Title look: the bold reference font, gold gradient, black outline.</summary>
	public static void StyleTitle(UILabel label)
	{
		if (label == null)
		{
			return;
		}
		FontSelector fonts = FontSelector.instance;
		if (fonts != null && fonts.ReferenceBoldFont != null)
		{
			label.bitmapFont = fonts.ReferenceBoldFont;
		}
		label.color = Color.white;
		label.applyGradient = true;
		label.gradientTop = TierColors[4, 0];
		label.gradientBottom = TierColors[4, 1];
		label.effectStyle = UILabel.Effect.Outline8;
		label.effectColor = Color.black;
	}

	private const string BesideName = "SPRK Tier Beside";

	/// <summary>A tier name just right of <paramref name="anchor"/> (the result
	/// screen's rank change), or none when <paramref name="tier"/> is -1.</summary>
	public static void TierBeside(UILabel anchor, int tier)
	{
		if (anchor == null || anchor.transform.parent == null)
		{
			return;
		}
		Transform parent = anchor.transform.parent;
		Transform found = parent.Find(BesideName);
		if (tier < 0)
		{
			if (found != null)
			{
				found.gameObject.SetActive(value: false);
			}
			return;
		}
		UILabel label = (found != null) ? found.GetComponent<UILabel>() : null;
		if (label == null)
		{
			label = NGUITools.AddWidget<UILabel>(parent.gameObject);
			label.name = BesideName;
			label.overflowMethod = UILabel.Overflow.ResizeFreely;
			label.alignment = NGUIText.Alignment.Left;
			label.pivot = UIWidget.Pivot.Left;
			label.depth = anchor.depth + 1;
		}
		label.fontSize = Mathf.Max(26, anchor.fontSize);
		StyleTier(label, tier);
		anchor.ProcessText();
		Bounds bounds = NGUIMath.CalculateRelativeWidgetBounds(parent, anchor.transform);
		label.transform.localPosition = new Vector3(bounds.max.x + 28f, bounds.center.y, 0f);
		label.gameObject.SetActive(value: true);
	}

	/// <summary>MatchRankerComponent: the row's tier name under its rank, over the
	/// rank medal (rows are pooled, so every row is set either way).</summary>
	public static void MarkRow(NGame2.NUI.NComponent2.MatchRankerComponent row, int tier)
	{
		if (row == null || row.Label_Rank == null)
		{
			return;
		}
		Transform found = row.transform.Find(RowTierName);
		if (tier < 0)
		{
			if (found != null)
			{
				found.gameObject.SetActive(value: false);
			}
			return;
		}
		UILabel label = (found != null) ? found.GetComponent<UILabel>() : null;
		if (label == null)
		{
			label = NGUITools.AddWidget<UILabel>(row.gameObject);
			label.name = RowTierName;
			label.overflowMethod = UILabel.Overflow.ResizeFreely;
			label.alignment = NGUIText.Alignment.Center;
			label.pivot = UIWidget.Pivot.Center;
			int depth = row.Label_Rank.depth;
			foreach (UIWidget widget in row.GetComponentsInChildren<UIWidget>(includeInactive: true))
			{
				depth = Mathf.Max(depth, widget.depth);
			}
			label.depth = depth + 2;
			label.fontSize = 20;
		}
		Vector3 rank = row.transform.InverseTransformPoint(row.Label_Rank.transform.position);
		label.transform.localPosition = new Vector3(rank.x, rank.y - 36f, 0f);
		StyleTier(label, tier);
		label.gameObject.SetActive(value: true);
	}

	/// <summary>Writes a tier's name on <paramref name="label"/>: the bold reference
	/// font, its colours and a black outline.</summary>
	public static void StyleTier(UILabel label, int tier)
	{
		if (label == null || tier < 0)
		{
			return;
		}
		FontSelector fonts = FontSelector.instance;
		if (fonts != null && fonts.ReferenceBoldFont != null)
		{
			label.bitmapFont = fonts.ReferenceBoldFont;
		}
		label.color = Color.white;
		label.applyGradient = true;
		label.gradientTop = TierColors[tier, 0];
		label.gradientBottom = TierColors[tier, 1];
		label.effectStyle = UILabel.Effect.Outline8;
		label.effectColor = Color.black;
		label.text = TierNames[tier];
	}

	/// <summary>The tier name shown in place of a badge's (English) name art, or
	/// the art back when <paramref name="tier"/> is -1. The label sits under the
	/// art, so hiding the art's object hides both.</summary>
	public static void ShowTierName(UISpriteSelector art, int tier, int fontSize = 24)
	{
		if (art != null)
		{
			ShowTierName(art.gameObject, tier, fontSize);
		}
	}

	/// <summary>Widgets of name art hidden under a tier name, to show again.</summary>
	private static readonly HashSet<UIWidget> hiddenArt = new HashSet<UIWidget>();

	/// <summary>The tier name in place of every widget under <paramref name="root"/>
	/// (the game's name art), or the art back when <paramref name="tier"/> is -1.</summary>
	public static void ShowTierName(GameObject root, int tier, int fontSize = 24)
	{
		if (root == null)
		{
			return;
		}
		Transform found = root.transform.Find(TierLabelName);
		int depth = 0;
		foreach (UIWidget widget in root.GetComponentsInChildren<UIWidget>(includeInactive: true))
		{
			if (found != null && widget.transform == found)
			{
				continue;
			}
			depth = Mathf.Max(depth, widget.depth);
			if (tier >= 0)
			{
				if (widget.enabled)
				{
					widget.enabled = false;
					hiddenArt.Add(widget);
				}
			}
			else if (hiddenArt.Remove(widget))
			{
				widget.enabled = true;
			}
		}
		if (tier < 0)
		{
			if (found != null)
			{
				found.gameObject.SetActive(value: false);
			}
			return;
		}
		UILabel label = (found != null) ? found.GetComponent<UILabel>() : null;
		if (label == null)
		{
			label = NGUITools.AddWidget<UILabel>(root);
			label.name = TierLabelName;
			label.overflowMethod = UILabel.Overflow.ResizeFreely;
			label.alignment = NGUIText.Alignment.Center;
			label.pivot = UIWidget.Pivot.Center;
			label.transform.localPosition = Vector3.zero;
			label.depth = depth + 2;
		}
		label.fontSize = fontSize;
		label.fontStyle = FontStyle.Normal;
		StyleTier(label, tier);
		label.gameObject.SetActive(value: true);
	}

	/// <summary>The badge everyone on a 100-player board wears: the top 100's.</summary>
	public const int VictoryTier = 70;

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
