using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using MiniJSON;
using NGame2.NAccount;
using NGame2.NBattleContext;
using NGame2.NMatch;
using NGame2.NScene;
using NGame2.NScene.NLobby;
using NGame2.NUI;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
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
/// like Arena Practice, with its own title and text). The player fields exactly
/// one Hero; the server (/sprk/solo/*) picks one Hero of one of the bots, the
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
					MessagePopup.Open(Title, "Không bắt đầu được trận Solo: " + ex.Message);
				}
			}, delegate(string error)
			{
				MessagePopup.Open(Title, error);
			});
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
			Clear();
			SceneAutoBehaviour<MatchManagement>.instance.OpenMatchSelect(immediately: true);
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

	/// <summary>MatchSelect: the Solo card, right after the Arena Practice card.</summary>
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
		Transform practice = view.Grid.transform.Find(SprkArenaPractice.CardName);
		Transform existing = view.Grid.transform.Find(CardName);
		if (existing != null)
		{
			existing.gameObject.SetActive(value: true);
			if (practice != null)
			{
				existing.SetSiblingIndex(practice.GetSiblingIndex() + 1);
			}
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
		card.transform.SetSiblingIndex(practice != null ? practice.GetSiblingIndex() + 1 : source.GetSiblingIndex() + 1);
		UIButton button = card.transform.Find(RelativePath(source, group.Button.transform)).GetComponent<UIButton>();
		button.onClick.Clear();
		EventDelegate.Add(button.onClick, delegate
		{
			OpenParty();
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

	public static void OpenParty()
	{
		Clear();
		Selecting = true;
		MatchManagement instance = SceneAutoBehaviour<MatchManagement>.instance;
		DefaultBattlePartySettingDataProdiver dataProvider = new DefaultBattlePartySettingDataProdiver("SprkArenaSolo", StaminaType.None, 0, Battle.MATCH_START_BUTTON_LABEL, new EnterDungeonData());
		instance.GetInstance<BattlePartySetting>().Open(new PartyListener(), dataProvider);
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
		int chapter = (int)Number(reply, "ChapterIndex");
		int dungeon = (int)Number(reply, "DungeonIndex");
		Active = true;
		LobbyScene2.ListReturnState.Clear();
		LobbyScene2.ListReturnState.Add(new ReturnState());
		MatchManager matches = SingletonUpdater<MatchManager>.instance;
		matches.SetMatchArenaType(MatchArenaType.Normal);
		matches.SetMatchDuelType(MatchDuelType.Arena);
		matches.InitVsLoadingPlayer(me, isLeft: true, isOnline: true);
		matches.StartOfflineArena_Pvp(me, npc, new int[1] { hero }, hero, chapter, dungeon);
	}

	/// <summary>OfflineArenaContext.BattleEnd while Solo is active: settle the
	/// match with the Solo routes, show the result, then go back to Arena select.</summary>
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
			MessagePopup.Open(Title, ResultText(reply), returnToLobby);
		}, delegate(string error)
		{
			MessagePopup.Open(Title, (win ? "Thắng" : "Thua") + "\nKhông ghi được kết quả: " + error, returnToLobby);
		});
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
		if (reply["Top"] is IList top && top.Count > 0)
		{
			text.Append("\n\nBảng xếp hạng Solo:");
			foreach (object row in top.Cast<object>().Take(5))
			{
				IDictionary r = row as IDictionary;
				text.Append("\n" + Number(r, "Rank") + ". " + Text(r, "Nick") + " — " + Number(r, "Score"));
			}
		}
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
