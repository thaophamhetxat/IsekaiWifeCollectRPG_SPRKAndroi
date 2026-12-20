using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using MiniJSON;
using NGame2.NAccount;
using NGame2.NUI;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NShared;
using NShared.NLocalization;
using NVespa;
using NVespa.NGlobal;
using NVespa.NNGUIExtension;
using NVespa.NPrefab2;
using NVespa.NSingleton;
using NVespa.NTask;
using NVespa.NTask.NRuntime;
using NVespa.NUtil;
using UnityEngine;

/// <summary>
/// The Solo 1v1 ranking screen, opened by the Solo card before a Hero is chosen.
/// It is the League of Victory's own screen (MatchMenu, GlobalMatchRanking,
/// MatchMyInfo and MatchTotalInfo as the guide) filled from /sprk/solo/ranking
/// while <see cref="Showing"/>. The windows are shared with the real Arena, so
/// every label and object changed here is put back by <see cref="Leave"/>,
/// which runs before any Arena opens them.
/// </summary>
public static class SprkSoloBoard
{
	private sealed class SavedLabel
	{
		public UILabel Label;

		public string Text;

		public UIFont Font;

		public Color Color;

		public bool Gradient;

		public Color Top;

		public Color Bottom;

		public UILabel.Effect Effect;

		public Color EffectColor;

		public List<UILocalizeEx> Localizers;
	}

	public const string ReadyText = "Sẵn sàng Solo";

	public const string GuideText = "Hướng dẫn và Phần thưởng";

	public const string MyInfoText = "Thông tin Solo của tôi";

	public const string BoardText = "Bảng xếp hạng Solo";

	public const string MyRankText = "Đến hạng của tôi";

	private const string MarkName = "SPRK Mine";

	private static readonly Color GoldTop = new Color32(0xFF, 0xEE, 0x78, 0xFF);

	private static readonly Color GoldBottom = new Color32(0xFF, 0xA8, 0x00, 0xFF);

	private static readonly Dictionary<UILabel, SavedLabel> labels = new Dictionary<UILabel, SavedLabel>();

	private static readonly Dictionary<GameObject, bool> objects = new Dictionary<GameObject, bool>();

	private static HeroPortraitTextureName portrait;

	private static IDictionary info;

	private static IDictionary firstPage;

	private static bool opening;

	private static int loads;

	/// <summary>The shared Arena windows currently show Solo.</summary>
	public static bool Showing { get; private set; }

	/// <summary>The Solo card, and the way back from a Solo battle.</summary>
	public static void Open()
	{
		if (opening)
		{
			return;
		}
		opening = true;
		SprkArenaSolo.Clear();
		SprkArenaSolo.Call("ranking", "&Prev=0&Page=0", delegate(IDictionary reply)
		{
			opening = false;
			if (SceneAutoBehaviour<MatchManagement>.isValidInstance)
			{
				OpenWindows(SceneAutoBehaviour<MatchManagement>.instance, reply);
			}
		}, delegate(string error)
		{
			opening = false;
			MessagePopup.Open(SprkArenaSolo.Title, "Không tải được bảng xếp hạng Solo: " + error);
		});
	}

	private static void OpenWindows(MatchManagement arena, IDictionary reply)
	{
		Begin(reply);
		MatchManagement.SelectedPvpType = MatchPvpType.Normal;
		new GroupTask().ADDTASK(arena.TaskFactory.Open<MatchMenu>()).ADDTASK(arena.TaskFactory.Open(delegate(MatchMyInfo window)
		{
			window.InitMyInfo(arena, MatchPvpType.Normal);
		})).ADDTASK(arena.TaskFactory.Open(delegate(GlobalMatchRanking window)
		{
			window.Init(MatchPvpType.Normal, MatchTierType.Challenger);
		}))
			.Commit();
	}

	internal static void Begin(IDictionary reply)
	{
		Leave();
		info = reply;
		firstPage = reply;
		Showing = true;
	}

	/// <summary>Gives the shared windows back to the Arena.</summary>
	public static void Leave()
	{
		Showing = false;
		loads++;
		info = null;
		firstPage = null;
		foreach (SavedLabel saved in labels.Values)
		{
			UILabel label = saved.Label;
			if (label == null)
			{
				continue;
			}
			label.bitmapFont = saved.Font;
			label.color = saved.Color;
			label.applyGradient = saved.Gradient;
			label.gradientTop = saved.Top;
			label.gradientBottom = saved.Bottom;
			label.effectStyle = saved.Effect;
			label.effectColor = saved.EffectColor;
			label.text = saved.Text;
			foreach (UILocalizeEx localize in saved.Localizers.Where((UILocalizeEx x) => x != null))
			{
				localize.enabled = true;
			}
		}
		labels.Clear();
		foreach (KeyValuePair<GameObject, bool> saved in objects)
		{
			if (saved.Key != null)
			{
				saved.Key.SetActive(saved.Value);
			}
		}
		objects.Clear();
		if (portrait != null)
		{
			FactoryBase.SafeReleaseComponent(ref portrait);
		}
		portrait = null;
	}

	/// <summary>Changes a label until <see cref="Leave"/>; <paramref name="title"/> adds
	/// the bold reference font with the gold gradient and black outline.</summary>
	private static void SetText(UILabel label, string text, bool title = false)
	{
		if (label == null)
		{
			return;
		}
		if (!labels.ContainsKey(label))
		{
			SavedLabel saved = new SavedLabel
			{
				Label = label,
				Text = label.text,
				Font = label.bitmapFont,
				Color = label.color,
				Gradient = label.applyGradient,
				Top = label.gradientTop,
				Bottom = label.gradientBottom,
				Effect = label.effectStyle,
				EffectColor = label.effectColor,
				Localizers = label.GetComponents<UILocalizeEx>().Where((UILocalizeEx x) => x.enabled).ToList()
			};
			labels.Add(label, saved);
			foreach (UILocalizeEx localize in saved.Localizers)
			{
				localize.enabled = false;
			}
		}
		if (title)
		{
			FontSelector fonts = FontSelector.instance;
			if (fonts != null && fonts.ReferenceBoldFont != null)
			{
				label.bitmapFont = fonts.ReferenceBoldFont;
			}
			label.color = Color.white;
			label.applyGradient = true;
			label.gradientTop = GoldTop;
			label.gradientBottom = GoldBottom;
			label.effectStyle = UILabel.Effect.Outline8;
			label.effectColor = Color.black;
		}
		label.text = text;
	}

	private static void SetActive(Component part, bool active)
	{
		if (part == null)
		{
			return;
		}
		if (!objects.ContainsKey(part.gameObject))
		{
			objects.Add(part.gameObject, part.gameObject.activeSelf);
		}
		part.gameObject.SetActive(active);
	}

	private static UILabel Label(Component root, string name)
	{
		return root == null ? null : root.GetComponentsInChildren<UILabel>(includeInactive: true).FirstOrDefault((UILabel x) => x.name == name);
	}

	private static UILabel ButtonLabel(UIButton button)
	{
		return button == null ? null : button.GetComponentInChildren<UILabel>(includeInactive: true);
	}

	private static string Comma(long value)
	{
		return value.ToString("#,0").Replace(',', '.');
	}

	/// <summary>MatchMyInfo: the Solo card of the player, instead of their Arena one.</summary>
	public static void FillInfo(MatchMyInfo window)
	{
		long wins = SprkArenaSolo.Number(info, "Wins");
		long losses = SprkArenaSolo.Number(info, "Losses");
		long score = SprkArenaSolo.Number(info, "Score");
		long rank = SprkArenaSolo.Number(info, "Rank");
		long entries = SprkArenaSolo.Number(info, "Entries");
		bool played = wins + losses > 0;
		SetText(window.LabelTitle, MyInfoText, title: true);
		SetText(ButtonLabel(window.ButtonPartySelect), ReadyText);
		UIButton guide = window.GetComponentsInChildren<UIButton>(includeInactive: true).FirstOrDefault((UIButton x) => x.name == "Button_RewardInfo");
		SetText(ButtonLabel(guide), GuideText);
		SetActive(window.ButtonPartySelect, active: true);
		SetActive(window.ButtonBanPickPartySelect, active: false);
		SetActive(window.ButtonBanPickHeroView, active: false);
		SetActive(window.Info, played);
		SetActive(window.InfoNotJoined, !played);
		SetText(window.Label_NotJoined, "Mùa này bạn chưa đấu trận Solo nào.\nĐiểm Solo: " + Comma(score) + "\nHạng: " + rank + "/" + entries + "\nĐấu ít nhất 1 trận để nhận thưởng cuối mùa.");
		SetText(Label(window.Info, "Label_RankTitle"), "Hạng Solo");
		SetText(Label(window.Info, "Label_ScoreTitle"), "Điểm Solo");
		SetActive(window.TierRankLabel, active: true);
		SetText(window.TierRankLabel, rank > 0 ? rank.ToString() : "-");
		SetText(window.MatchScoreLabel, Comma(score));
		SetActive(window.MatchScorePercentageLabel, active: true);
		int tier = SprkRank100.TierOf((int)rank);
		SetText(window.MatchScorePercentageLabel, (tier >= 0) ? SprkRank100.TierNames[tier] : ("(" + entries + " người)"));
		if (tier >= 0)
		{
			SprkRank100.StyleTier(window.MatchScorePercentageLabel, tier);
		}
		SetText(window.WinLabel, wins.ToString());
		SetText(window.LoseLabel, losses.ToString());
		SetText(window.SuccessiveWinLabel, SprkArenaSolo.Number(info, "Streak").ToString());
		SetText(window.WinRatioLabel, (played ? wins * 100 / (wins + losses) : 0) + "%");
		long remain = SprkArenaSolo.Number(info, "SeasonRemain");
		long length = System.Math.Max(1L, SprkArenaSolo.Number(info, "SeasonLength"));
		TimeSpan left = TimeSpan.FromSeconds(remain);
		SetActive(window.SeasonRemainLabel, active: true);
		SetText(window.SeasonRemainLabel, LocalizationManager.GetString((left.Days == 0 && left.Hours == 0) ? Match.MATCH_SEASON_REMAIN_LABEL_MINUTE : Match.MATCH_SEASON_REMAIN_LABEL, left.Days, left.Hours, left.Minutes, left.Seconds));
		SetActive(window.SeasonProgressSprite, active: true);
		UIHelper.SetSpriteFillAmount(window.SeasonProgressSprite, Mathf.Clamp01(1f - (float)remain / (float)length));
		FillPortrait(window);
	}

	/// <summary>The player's Solo Hero on the flag where the Arena shows a tier badge.</summary>
	private static void FillPortrait(MatchMyInfo window)
	{
		IDictionary hero = (info != null && info["MyHero"] is IList list && list.Count > 0) ? list[0] as IDictionary : null;
		int index = (int)SprkArenaSolo.Number(hero, "Index");
		if (index == 0 || window.IconParent == null)
		{
			return;
		}
		if (portrait == null)
		{
			portrait = HeroPortraitTextureName.PrefabAuto.Factory.Create(window.IconParent);
		}
		portrait.transform.localPosition = Vector3.zero;
		portrait.transform.localRotation = Quaternion.identity;
		portrait.transform.localScale = Vector3.one;
		portrait.Open(index, (int)SprkArenaSolo.Number(hero, "Star"), 0, printName: false);
	}

	/// <summary>GlobalMatchRanking: loads one page (-1: the player's) of this or the
	/// last season.</summary>
	public static void Load(GlobalMatchRanking window, bool previous, int page)
	{
		SetText(window.TierLabel, BoardText, title: true);
		SetText(ButtonLabel(window.Button_History), MyRankText);
		SetText(window.EmptyLabel, "Chưa có bảng xếp hạng Solo.");
		SetActive(window.PrevTierBtn, active: false);
		SetActive(window.NextTierBtn, active: false);
		foreach (RecordsOfHonorShortcut shortcut in window.GetComponentsInChildren<RecordsOfHonorShortcut>(includeInactive: true))
		{
			SetActive(shortcut, active: false);
		}
		int ticket = ++loads;
		if (!previous && page == 0 && firstPage != null)
		{
			IDictionary first = firstPage;
			firstPage = null;
			Show(window, first, toMine: false);
			return;
		}
		SprkArenaSolo.Call("ranking", "&Prev=" + (previous ? 1 : 0) + "&Page=" + page, delegate(IDictionary reply)
		{
			if (ticket == loads && Showing && window != null)
			{
				Show(window, reply, page < 0);
			}
		}, delegate(string error)
		{
			if (ticket == loads && Showing)
			{
				MessagePopup.Open(SprkArenaSolo.Title, "Không tải được bảng xếp hạng Solo: " + error);
			}
		});
	}

	private static void Show(GlobalMatchRanking window, IDictionary reply, bool toMine)
	{
		List<MatchRankerInfo> rows = new List<MatchRankerInfo>();
		int mine = -1;
		foreach (object item in reply["Rankers"] as IList ?? new object[0])
		{
			IDictionary row = item as IDictionary;
			if (row["IsMe"] is bool me && me)
			{
				mine = rows.Count;
			}
			rows.Add(Parse(row));
		}
		window.ShowSprkSolo(rows.ToArray(), (int)SprkArenaSolo.Number(reply, "Page"), (int)SprkArenaSolo.Number(reply, "Pages"));
		UIScrollView scroll = window.RankerGrid == null ? null : window.RankerGrid.GetComponentInChildren<UIScrollView>(includeInactive: true);
		if (scroll != null)
		{
			// Four and a half rows are in view; the player's own goes near the middle.
			scroll.SetDragAmount(0f, (toMine && mine >= 0) ? Mathf.Clamp01((mine - 1.5f) / Mathf.Max(1f, rows.Count - 4.5f)) : 0f, updateScrollbars: false);
		}
	}

	internal static MatchRankerInfo Parse(IDictionary row)
	{
		return new MatchRankerInfo
		{
			Rank = (int)SprkArenaSolo.Number(row, "Rank"),
			MatchScore = (int)SprkArenaSolo.Number(row, "MatchScore"),
			CountryCode = SprkArenaSolo.Text(row, "CountryCode"),
			UserInfo = JsonMarshaler.Parse<CachedUserInfo>(Json.Serialize(row["UserInfo"])),
			HeroInfos = (from object hero in row["HeroInfos"] as IList ?? new object[0]
				select JsonMarshaler.Parse<DeckHeroInfo>(Json.Serialize(hero))).Take(1).ToArray()
		};
	}

	/// <summary>MatchRankerComponent: rows are pooled and shared with the Arena, so
	/// every row is set either way.</summary>
	public static void Mark(MatchRankerComponent row)
	{
		UserManager user = GlobalAutoBehaviour<AccountManager>.isValidInstance ? GlobalAutoBehaviour<AccountManager>.instance.UserManager : null;
		SetMark(row, Showing && user != null && row.RankerInfo?.UserInfo != null && row.RankerInfo.UserInfo.AccountId == user.Id);
	}

	internal static void SetMark(MatchRankerComponent row, bool mine)
	{
		Transform mark = row.transform.Find(MarkName);
		if (!mine)
		{
			if (mark != null)
			{
				mark.gameObject.SetActive(value: false);
			}
			return;
		}
		if (mark == null)
		{
			Transform back = row.transform.Find("Sprite_Bg");
			if (back == null)
			{
				return;
			}
			mark = UnityEngine.Object.Instantiate(back.gameObject, row.transform, worldPositionStays: false).transform;
			mark.name = MarkName;
			UIWidget widget = mark.GetComponent<UIWidget>();
			widget.depth = back.GetComponent<UIWidget>().depth + 1;
			widget.color = new Color32(0xFF, 0xC8, 0x3C, 0xFF);
		}
		mark.gameObject.SetActive(value: true);
		UIHelper.SetLabelText(row.Label_Name, row.RankerInfo.UserInfo.Nick + " (Bạn)");
	}

	/// <summary>The guide button: the League of Victory's guide window, about Solo.</summary>
	public static void OpenGuide()
	{
		SceneAutoBehaviour<MatchManagement>.instance.GetInstance<MatchTotalInfo>().Open(MatchPvpType.Normal);
	}

	/// <summary>MatchTotalInfo: Solo rules instead of the Arena's. The sudden-death
	/// section stays: Solo is fought by the same rule.</summary>
	public static void FillGuide(MatchTotalInfo window)
	{
		SetText(Label(window, "Label_Title"), GuideText, title: true);
		Transform rule = window.RuleTable == null ? null : window.RuleTable.transform.Find("RuleDesc_1");
		SetText(Label(rule, "Label_RuleDesc (1)"), "Luật Solo 1v1");
		SetText(Label(rule, "Label_RuleDesc (2)"), "Mỗi bên chỉ dùng 1 anh hùng cùng trang bị đang mặc, đánh 1 trận phân thắng bại. Hết giờ, bên còn nhiều máu hơn thắng.\nThắng: +30.000 vàng và +20 điểm Solo. Thua: +10.000 vàng.\nMỗi ngày 10 trận đầu có thưởng.");
		Transform season = window.RuleTable == null ? null : window.RuleTable.transform.Find("RuleDesc_Season");
		SetText(Label(season, "Label_RuleTitle"), "Mùa Solo 1v1");
		SetText(Label(season, "Label_RuleDesc_Season"), "Bảng có 100 người, mỗi mùa 1 tuần. Cuối mùa quà gửi vào hộp thư theo bậc: " + SprkRank100.TierGuide() + ".\nCần đấu ít nhất 1 trận trong mùa để nhận quà. Sang mùa mới điểm Solo về 1.000.");
	}
}

/// <summary>Chains and padlocks over the three party slots Solo does not use.</summary>
public static class SprkSoloLocks
{
	public const string LockName = "SPRK Solo Lock";

	public const string Message = "Solo 1v1 chỉ dùng 1 anh hùng, không thể thêm anh hùng nào nữa.";

	/// <summary>BattlePartySetting, after its slots are laid out. Other modes share
	/// the window, so anything but Solo removes the locks.</summary>
	public static void Apply(Squard squard)
	{
		try
		{
			if (squard == null)
			{
				return;
			}
			for (int i = 0; i < squard.GetMainSquardSlotCount(); i++)
			{
				PartySlotComponent slot = squard.GetMainEmptySlotByIndex(i);
				if (slot != null)
				{
					Set(slot, SprkArenaSolo.Selecting && i > 0);
				}
			}
		}
		catch (Exception ex)
		{
			Debug.LogWarning("SPRK solo: slot locks failed: " + ex);
		}
	}

	public static void Set(PartySlotComponent slot, bool locked, string message = Message)
	{
		Transform old = slot.transform.Find(LockName);
		if (old != null)
		{
			if (locked)
			{
				return;
			}
			UnityEngine.Object.DestroyImmediate(old.gameObject);
		}
		if (!locked)
		{
			return;
		}
		UIWidget frame = slot.GetComponent<UIWidget>();
		int width = frame != null ? frame.width : 236;
		int height = frame != null ? frame.height : 400;
		int depth = (frame != null ? frame.depth : 34) + 10;
		UIWidget root = NGUITools.AddChild<UIWidget>(slot.gameObject);
		root.name = LockName;
		root.width = width;
		root.height = height;
		root.depth = depth;
		BoxCollider box = root.gameObject.AddComponent<BoxCollider>();
		box.size = new Vector3(width, height, 0f);
		UIEventListener.Get(root.gameObject).onClick = delegate
		{
			CenterMessage.Open(message);
		};
		// The padlocked card of the Arena select screen has the art.
		MatchSelect art = VespaResource.Load<GameObject>(MatchSelect.PrefabPath).GetComponent<MatchSelect>();
		Transform card = art.Grid.transform.Cast<Transform>().First((Transform x) => x.Find("Sprite_Chain") != null);
		Copy(card.Find("Sprite_Chain"), root.transform, width - 12, height - 12, depth + 1);
		Copy(card.Find("Sprite_Lock"), root.transform, 110, 154, depth + 2);
	}

	private static void Copy(Transform source, Transform parent, int width, int height, int depth)
	{
		GameObject copy = UnityEngine.Object.Instantiate(source.gameObject, parent, worldPositionStays: false);
		copy.name = source.name;
		copy.layer = parent.gameObject.layer;
		UIWidget widget = copy.GetComponent<UIWidget>();
		widget.SetAnchor((Transform)null);
		widget.width = width;
		widget.height = height;
		widget.depth = depth;
		copy.transform.localPosition = Vector3.zero;
		copy.SetActive(value: true);
	}
}
