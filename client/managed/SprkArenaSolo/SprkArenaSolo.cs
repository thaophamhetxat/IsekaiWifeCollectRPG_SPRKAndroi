using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using MiniJSON;
using NGame2;
using NGame2.NAccount;
using NGame2.NBattleContext;
using NGame2.NMatch;
using NGame2.NScene;
using NGame2.NScene.NLobby;
using NGame2.NUI;
using NGame2.NUI.NManager;
using NGame2.NUI.NManager.NBattle;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWindow.NBattle;
using NShared;
using NShared.NLocalization;
using NVespa;
using NVespa.NGlobal;
using NVespa.NNGUIExtension;
using NVespa.NSingleton;
using NVespa.NWeb;
using UnityEngine;
using UnityEngine.Networking;

/// <summary>
/// Solo 1v1: a card on the Arena select screen (a copy of the Victory card,
/// like Arena Practice, with its own title and text). It opens the Solo ranking
/// (SprkSoloBoard), whose Ready button lets the player field exactly one Hero; the server (/sprk/solo/*) picks one Hero of one of the bots, the
/// match is fought on the device like an offline Victory match, and the result
/// is settled by the Solo routes only (never the real Arena score).
/// </summary>
public static class SprkArenaSolo
{
	private sealed class PartyListener : BattlePartySetting.Listener
	{
		public void StartBattle(EnterDungeonData enter, BattlePartySetting.BattlePartyInfo party, BattlePartySetting.ExtraOptionData option)
		{
			int[] heroes = (party?.heroIndices ?? new int[0]).Where((int x) => x != 0).Distinct().ToArray();
			if (heroes.Length != 1)
			{
				MessagePopup.Open(Title, "Solo 1v1 chỉ cho phép chọn đúng 1 anh hùng.");
				return;
			}
			Selecting = false;
			int hero = heroes[0];
			PlayerPrefs.SetInt(LastHeroPref, hero);
			PlayerPrefs.Save();
			StartMatch(hero);
		}

		public bool OnCloseRequest(BattlePartySetting window)
		{
			Selecting = false;
			return true;
		}

		public void OpenHeroDetailView(CachedHeroInfo hero)
		{
		}

		public bool OpenAutoNextBattleSelect()
		{
			return false;
		}
	}

	private sealed class ReturnState : BaseEntryMenuReturnState
	{
		public override void Execute(LobbyScene2.ReturnStateInfo info, Action onEnd)
		{
			int hero = retryHero;
			Clear();
			SceneAutoBehaviour<MatchManagement>.instance.OpenMatchSelect(immediately: true);
			if (hero != 0)
			{
				// "Retry" on the result screen: the same Hero again, straight to VS.
				StartMatch(hero);
			}
			else
			{
				SprkSoloBoard.Open();
			}
			onEnd?.Invoke();
		}
	}

	private sealed class Runner : MonoBehaviour
	{
	}

	public const string CardName = "SPRK Arena Solo";

	public const string Title = "Solo 1v1";

	public const string Description = "Đấu 1 chọi 1 với cao thủ, dùng 1 anh hùng cùng trang bị đang mặc.";

	private const string LastHeroPref = "SprkArenaSoloHero";

	private static MonoBehaviour runner;

	private static long matchUid;

	/// <summary>The Hero of the match being fought, for "Retry".</summary>
	private static int lastHero;

	/// <summary>Set by "Retry": the Hero the lobby starts the next match with.</summary>
	private static int retryHero;

	/// <summary>The player's Arena tier, which the native result screen needs for its badge.</summary>
	private static int arenaTier;

	/// <summary>Labels of shared windows renamed for Solo, with the localizers to restore.</summary>
	private static readonly Dictionary<UILabel, List<UILocalizeEx>> renamed = new Dictionary<UILabel, List<UILocalizeEx>>();

	public const string ScoreTitle = "Điểm Solo";

	public const string RankTitle = "Xếp hạng Solo";

	/// <summary>The native result screen shows a Solo match (PvpResult, ArenaManagement).</summary>
	public static bool ResultShowing { get; private set; }

	/// <summary>A Solo match is being fought (OfflineArenaContext reports to Solo).</summary>
	public static bool Active { get; private set; }

	/// <summary>The Solo party screen is open: one Hero at most.</summary>
	public static bool Selecting { get; private set; }

	/// <summary>Last settled result, for probes.</summary>
	internal static IDictionary LastResult;

	public static void Clear()
	{
		Active = false;
		Selecting = false;
		matchUid = 0L;
		retryHero = 0;
		ResultShowing = false;
	}

	/// <summary>Another Arena's result is opening: it keeps its own labels.</summary>
	public static void EndResult()
	{
		ResultShowing = false;
	}

	/// <summary>BattlePartySetting: one Hero per player while Solo selects.</summary>
	public static int MaxPartyMembers(int original)
	{
		return Selecting ? 1 : original;
	}

	/// <summary>BattlePartySetting: no "fill the empty slots?" prompt for Solo.</summary>
	public static bool SkipFullPartyCheck()
	{
		return Selecting;
	}

	/// <summary>MatchSelect: the Solo card, before every other Arena.</summary>
	public static void AddCard(MatchSelect view)
	{
		try
		{
			Place(view);
		}
		catch (Exception ex)
		{
			Debug.LogWarning("SPRK solo: card failed: " + ex);
		}
	}

	private static void Place(MatchSelect view)
	{
		if (view == null || view.Grid == null)
		{
			return;
		}
		Transform existing = view.Grid.transform.Find(CardName);
		if (existing != null)
		{
			existing.gameObject.SetActive(value: true);
			existing.SetAsFirstSibling();
			view.Grid.Reposition();
			return;
		}
		MatchSelect.ButtonGroup group = view.PvpButtonGroups.FirstOrDefault((MatchSelect.ButtonGroup x) => x.ArenaType == MatchArenaType.Normal);
		if (group == null || group.Button == null)
		{
			throw new InvalidOperationException("League of Victory card is unavailable.");
		}
		// The same card Arena Practice is cut from: same picture and frame.
		Transform source = group.Button.transform;
		while (source.parent != view.Grid.transform && source.parent != null)
		{
			source = source.parent;
		}
		if (source.parent == null)
		{
			throw new InvalidOperationException("Arena card is outside the Arena grid.");
		}
		GameObject card = UnityEngine.Object.Instantiate(source.gameObject, view.Grid.transform, worldPositionStays: false);
		card.name = CardName;
		card.transform.SetAsFirstSibling();
		UIButton button = card.transform.Find(RelativePath(source, group.Button.transform)).GetComponent<UIButton>();
		button.onClick.Clear();
		EventDelegate.Add(button.onClick, delegate
		{
			SprkSoloBoard.Open();
		});
		button.gameObject.SetActive(value: true);
		button.isEnabled = true;
		if (group.WidgetLocked != null)
		{
			card.transform.Find(RelativePath(source, group.WidgetLocked.transform)).gameObject.SetActive(value: false);
		}
		if (group.Enable != null)
		{
			card.transform.Find(RelativePath(source, group.Enable.transform)).gameObject.SetActive(value: true);
		}
		if (group.WidgetLockedBg != null)
		{
			UIHelper.SetWidgetGrayScale(card.transform.Find(RelativePath(source, group.WidgetLockedBg.transform)).GetComponent<UIWidget>(), grayScale: false);
		}
		foreach (UILabel label in card.GetComponentsInChildren<UILabel>(includeInactive: true))
		{
			UILocalizeEx localize = label.GetComponent<UILocalizeEx>();
			if (localize != null)
			{
				localize.enabled = false;
				UnityEngine.Object.Destroy(localize);
			}
			string path = RelativePath(card.transform, label.transform).ToLowerInvariant();
			if (label.transform.IsChildOf(button.transform))
			{
				label.text = "Vào";
			}
			else if (path.Contains("desc") || label.name == "Label_Info")
			{
				label.text = Description;
			}
			else if (!path.Contains("lock"))
			{
				label.text = Title;
			}
		}
		card.SetActive(value: true);
		view.Grid.Reposition();
		UIHelper.RepositionGrid(view.ScrollView);
	}

	private static string RelativePath(Transform root, Transform child)
	{
		List<string> list = new List<string>();
		while (child != root)
		{
			list.Insert(0, child.name);
			child = child.parent;
			if (child == null)
			{
				throw new Exception("Invalid card binding");
			}
		}
		return string.Join("/", list.ToArray());
	}

	/// <summary>The ranking screen's Ready button: choose the one Hero.</summary>
	public static void OpenParty()
	{
		Clear();
		Selecting = true;
		MatchManagement instance = SceneAutoBehaviour<MatchManagement>.instance;
		DefaultBattlePartySettingDataProdiver dataProvider = new DefaultBattlePartySettingDataProdiver("SprkArenaSolo", StaminaType.None, 0, Battle.MATCH_START_BUTTON_LABEL, new EnterDungeonData());
		instance.GetInstance<BattlePartySetting>().Open(new PartyListener(), dataProvider);
	}

	/// <summary>Asks the server for an opponent and starts the match.</summary>
	private static void StartMatch(int hero)
	{
		Call("match", "&HeroIndex=" + hero, delegate(IDictionary reply)
		{
			try
			{
				Begin(reply, hero);
			}
			catch (Exception ex)
			{
				Clear();
				Debug.LogWarning("SPRK solo: start failed: " + ex);
				MessagePopup.Open(Title, "Không bắt đầu được trận Solo: " + ex.Message, SprkSoloBoard.Open);
			}
		}, delegate(string error)
		{
			MessagePopup.Open(Title, error, SprkSoloBoard.Open);
		});
	}

	private static void Begin(IDictionary reply, int hero)
	{
		if (!(reply["MatchedNpcInfo"] is IDictionary npcData) || !(reply["MyInfo"] is IDictionary myData))
		{
			throw new InvalidOperationException("Server không trả về đối thủ.");
		}
		MatchedAccountInfo npc = JsonMarshaler.Parse<MatchedAccountInfo>(Json.Serialize(npcData));
		MatchedAccountInfo me = JsonMarshaler.Parse<MatchedAccountInfo>(Json.Serialize(myData));
		if (npc?.HeroInfos == null || npc.HeroInfos.Count != 1)
		{
			throw new InvalidOperationException("Đối thủ Solo phải có đúng 1 anh hùng.");
		}
		matchUid = Number(reply, "MatchUid");
		lastHero = hero;
		// The badge needs a Victory tier; the Solo rank picks which one it shows.
		arenaTier = (me.TierIndex > 0) ? me.TierIndex : SprkRank100.VictoryTier;
		int chapter = (int)Number(reply, "ChapterIndex");
		int dungeon = (int)Number(reply, "DungeonIndex");
		Active = true;
		ResultShowing = false;
		LobbyScene2.ListReturnState.Clear();
		LobbyScene2.ListReturnState.Add(new ReturnState());
		MatchManager matches = SingletonUpdater<MatchManager>.instance;
		matches.SetMatchArenaType(MatchArenaType.Normal);
		matches.SetMatchDuelType(MatchDuelType.Arena);
		matches.InitVsLoadingPlayer(me, isLeft: true, isOnline: true);
		matches.StartOfflineArena_Pvp(me, npc, new int[1] { hero }, hero, chapter, dungeon);
	}

	/// <summary>OfflineArenaContext.BattleEnd while Solo is active: settle the
	/// match with the Solo routes and show it on the game's result screen
	/// (VICTORY/LOSE, Solo points and rank, then the participation reward).
	/// "Exit" goes back to the Solo ranking, "Retry" fights again with the same Hero.</summary>
	public static void Finish(bool win, Action returnToLobby)
	{
		long uid = matchUid;
		Active = false;
		matchUid = 0L;
		SingletonUpdater<MatchManager>.instance.OfflinePlaying = false;
		Call("result", "&MatchUid=" + uid + "&Win=" + (win ? 1 : 0), delegate(IDictionary reply)
		{
			LastResult = reply;
			ApplyGold(reply);
			if (!OpenResult(reply))
			{
				MessagePopup.Open(Title, ResultText(reply), returnToLobby);
			}
		}, delegate(string error)
		{
			MessagePopup.Open(Title, (win ? "Thắng" : "Thua") + "\nKhông ghi được kết quả: " + error, returnToLobby);
		});
	}

	private static bool OpenResult(IDictionary reply)
	{
		if (!SceneAutoBehaviour<ArenaManagement>.isValidInstance)
		{
			return false;
		}
		try
		{
			ResultShowing = true;
			SceneAutoBehaviour<ArenaManagement>.instance.OpenPvpResult_Solo(ResultInfo(reply, arenaTier));
			return true;
		}
		catch (Exception ex)
		{
			ResultShowing = false;
			Debug.LogWarning("SPRK solo: result screen failed: " + ex);
			return false;
		}
	}

	/// <summary>A settled Solo match in the shape of the native Arena result: Solo
	/// points and Solo rank (one-based from the server, zero-based natively), gold.</summary>
	internal static MatchResultInfo ResultInfo(IDictionary reply, int tier)
	{
		int rank = (int)Number(reply, "Rank");
		int prev = (int)Number(reply, "PrevRank");
		if (prev <= 0)
		{
			prev = rank;
		}
		int score = (int)Number(reply, "Score");
		int points = (int)Number(reply, "Points");
		long gold = Number(reply, "Gold");
		return new MatchResultInfo
		{
			ArenaType = MatchArenaType.Normal,
			Win = reply["Win"] is bool w && w,
			GainedMatchScore = points,
			NewMatchScore = score,
			NewTierIndex = tier,
			PrevTierIndex = tier,
			NewTierRank = rank - 1,
			NewTotalRank = rank - 1,
			PrevTierRank = prev - 1,
			PrevTotalRank = prev - 1,
			ItemResults = new ItemResultInfo[0],
			HeroExpResults = new HeroExpResultInfo[0],
			CurrencyResults = (gold > 0) ? new CurrencyResultInfo3[1]
			{
				new CurrencyResultInfo3
				{
					CurrencyType = CurrencyType.Gold,
					AddValue = gold,
					NewValue = Number(reply, "GoldBalance")
				}
			} : new CurrencyResultInfo3[0]
		};
	}

	/// <summary>PvpResult: when today's rewards are used up the participation
	/// reward window still opens, empty, and says so.</summary>
	public static BaseRewardPopup NoRewardPopup()
	{
		if (!ResultShowing || LastResult == null || (LastResult["Rewarded"] is bool rewarded && rewarded))
		{
			return null;
		}
		BaseRewardPopup popup = BaseRewardPopup.PrefabAuto.Factory.Create(GameUIRoot.instance.ContentsGroup.transform);
		popup.SprkEmptyMessage = NoRewardText();
		string title = LocalizationManager.GetString(GuildRaid.GUILDRAID_DEFAULT_REWARD_TITLE);
		if (!popup.OpenWithData(new BaseRewardPopup.PopupOpenData().SetTitle(title), isGlobal: false, null, isOpenWithNoReward: true))
		{
			return null;
		}
		popup.SetTitle(title);
		popup.ActiveLabel(NoRewardText());
		return popup;
	}

	internal static string NoRewardText()
	{
		long limit = Number(LastResult, "RewardLimit");
		return "Đã hết lượt thưởng hôm nay (" + ((limit > 0) ? limit : 10) + " trận).\nTrận này vẫn được tính thắng/thua nhưng không có thưởng.";
	}

	/// <summary>PvpResult: "Solo points" and "Solo rank" while a Solo result shows,
	/// the Arena's own titles otherwise.</summary>
	public static void LabelResult(PvpResultScoreInfo score)
	{
		if (score == null)
		{
			return;
		}
		Rename(TitleOf((score.Label_MatchScore != null) ? score.Label_MatchScore.GetComponent<UILabel>() : null, score.Label_MatchScoreDiff), ResultShowing ? ScoreTitle : null);
		Rename(TitleOf(score.Label_TierRank, score.Label_TierRankDiff), ResultShowing ? RankTitle : null);
	}

	/// <summary>PvpLoading: "Solo rank" over the rank of each side during a Solo match.</summary>
	public static void LabelVs(Component rankingRoot, UILabel rank)
	{
		if (rankingRoot == null)
		{
			return;
		}
		Rename(TitleOf(rank, null, rankingRoot.transform), Active ? RankTitle : null);
	}

	/// <summary>The title next to a value label: a localized label beside it.</summary>
	internal static UILabel TitleOf(UILabel value, UILabel other, Transform root = null)
	{
		Transform scope = root ?? ((value != null) ? value.transform.parent : null);
		if (scope == null)
		{
			return null;
		}
		return scope.GetComponentsInChildren<UILabel>(includeInactive: true).FirstOrDefault((UILabel x) => x != value && x != other && x.GetComponent<UILocalizeEx>() != null);
	}

	/// <summary>Sets a label's text, or (null) gives it back to its localizer.</summary>
	private static void Rename(UILabel label, string text)
	{
		if (label == null)
		{
			return;
		}
		if (text == null)
		{
			if (renamed.TryGetValue(label, out var localizers))
			{
				renamed.Remove(label);
				foreach (UILocalizeEx localize in localizers.Where((UILocalizeEx x) => x != null))
				{
					localize.enabled = true;
				}
			}
			return;
		}
		if (!renamed.ContainsKey(label))
		{
			List<UILocalizeEx> localizers2 = label.GetComponents<UILocalizeEx>().Where((UILocalizeEx x) => x.enabled).ToList();
			foreach (UILocalizeEx item in localizers2)
			{
				item.enabled = false;
			}
			renamed.Add(label, localizers2);
		}
		label.text = text;
	}

	/// <summary>ArenaManagement: "Retry" on a Solo result.</summary>
	public static void RequestRetry()
	{
		retryHero = lastHero;
		ResultShowing = false;
		LobbyScene2.ListReturnState.Clear();
		LobbyScene2.ListReturnState.Add(new ReturnState());
	}

	internal static string ResultText(IDictionary reply)
	{
		StringBuilder text = new StringBuilder();
		bool win = reply["Win"] is bool w && w;
		if (Text(reply, "Result") == "AlreadySettled")
		{
			text.Append("Trận này đã được ghi kết quả trước đó.\n");
		}
		else
		{
			text.Append(win ? "THẮNG!" : "THUA");
			text.Append('\n');
			if (reply["Rewarded"] is bool rewarded && rewarded)
			{
				text.Append("+" + Money(Number(reply, "Gold")) + " vàng");
				if (Number(reply, "Points") > 0)
				{
					text.Append(", +" + Number(reply, "Points") + " điểm Solo");
				}
				text.Append('\n');
			}
			else
			{
				text.Append("Đã hết lượt thưởng hôm nay (" + Number(reply, "RewardLimit") + " trận) — trận này không có thưởng.\n");
			}
		}
		text.Append("Điểm Solo: " + Number(reply, "Score") + " · Hạng " + Number(reply, "Rank") + "/" + Number(reply, "Entries"));
		text.Append("\nThắng " + Number(reply, "Wins") + " · Thua " + Number(reply, "Losses") + " · Thưởng hôm nay " + Number(reply, "RewardedToday") + "/" + Number(reply, "RewardLimit"));
		return text.ToString();
	}

	private static void ApplyGold(IDictionary reply)
	{
		try
		{
			if (reply.Contains("GoldBalance") && GlobalAutoBehaviour<AccountManager>.isValidInstance)
			{
				GlobalAutoBehaviour<AccountManager>.instance.UserManager?.SetGold(Number(reply, "GoldBalance"));
			}
		}
		catch (Exception ex)
		{
			Debug.LogWarning("SPRK solo: gold refresh failed: " + ex.Message);
		}
	}

	private static string Money(long value)
	{
		return value.ToString("#,0").Replace(',', '.');
	}

	internal static string Text(IDictionary d, string key)
	{
		return (d != null && d.Contains(key) && d[key] != null) ? Convert.ToString(d[key]) : "";
	}

	internal static long Number(IDictionary d, string key)
	{
		if (d == null || !d.Contains(key) || d[key] == null)
		{
			return 0L;
		}
		try
		{
			return Convert.ToInt64(d[key]);
		}
		catch
		{
			return 0L;
		}
	}

	private static MonoBehaviour Host()
	{
		if (runner == null)
		{
			GameObject go = new GameObject("SprkArenaSoloRunner");
			UnityEngine.Object.DontDestroyOnLoad(go);
			runner = go.AddComponent<Runner>();
		}
		return runner;
	}

	/// <summary>POST /sprk/solo/{action}.</summary>
	internal static void Call(string action, string fields, Action<IDictionary> onSuccess, Action<string> onFail)
	{
		WebServiceRequester requester = SingletonUpdater<WebServiceManager>.isValidInstance ? SingletonUpdater<WebServiceManager>.instance.Requester : null;
		if (requester == null || string.IsNullOrEmpty(requester.SessionKey) || string.IsNullOrEmpty(requester.Host))
		{
			onFail?.Invoke("Chưa đăng nhập.");
			return;
		}
		Host().StartCoroutine(Send(requester.Host, requester.SessionKey, action, fields, onSuccess, onFail));
	}

	private static IEnumerator Send(string host, string key, string action, string fields, Action<IDictionary> onSuccess, Action<string> onFail)
	{
		using UnityWebRequest web = new UnityWebRequest(host.TrimEnd('/') + "/sprk/solo/" + action, "POST");
		web.uploadHandler = new UploadHandlerRaw(Encoding.UTF8.GetBytes("SessionKey=" + UnityWebRequest.EscapeURL(key) + fields));
		web.downloadHandler = new DownloadHandlerBuffer();
		web.timeout = 60;
		web.SetRequestHeader("Content-Type", "application/x-www-form-urlencoded");
		yield return web.SendWebRequest();
		IDictionary reply = web.result == UnityWebRequest.Result.Success ? Json.Deserialize(web.downloadHandler.text) as IDictionary : null;
		string result = Text(reply, "Result");
		if (reply != null && reply["SprkSolo"] != null && (result == "Success" || result == "AlreadySettled"))
		{
			onSuccess?.Invoke(reply);
		}
		else if (web.result != UnityWebRequest.Result.Success && web.responseCode == 0)
		{
			onFail?.Invoke("Lỗi kết nối: " + web.error);
		}
		else
		{
			string code = Text(reply, "Result");
			onFail?.Invoke(code == "SoloNoOpponent" ? "Chưa có đối thủ bot nào sẵn sàng." : ("Server từ chối trận Solo" + (string.IsNullOrEmpty(code) ? "." : (": " + code))));
		}
	}
}
