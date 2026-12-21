using System;
using System.Collections;
using System.Collections.Generic;
using System.Text;
using MiniJSON;
using NGame2.NAccount;
using NGame2.NScene;
using NGame2.NUI.NManager.NLobby;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWindow.NEventCalendar;
using NShared;
using NVespa;
using NVespa.NGlobal;
using NVespa.NSingleton;
using NVespa.NWeb;
using UnityEngine;
using UnityEngine.Networking;

/// <summary>
/// Trợ lý (SPRK assistant). Adds an "Trợ lý" button to the Etc menu
/// (<see cref="EtcMenuWindow"/>) next to Calendar; it opens a window built on
/// the Calendar window's frame, listing the chores the server can do with one
/// checkbox each, the last run and the last summary, and a Run button.
/// The server runs the ticked chores at login (catching up days away) and on
/// Run (/sprk/assistant/*); the lobby shows a new summary once.
/// </summary>
public static class SprkAssistant
{
	internal sealed class Task
	{
		public string Key;
		public string Name;
		public string Description;
		public bool Available;
		public string Reason;
		public bool Checked;
		public string LastDay;
	}

	internal static IDictionary Last;

	private static MonoBehaviour runner;

	private static string lobbySession;

	private static float lobbyCheckAt;

	private const string ShownPref = "SprkAssistantShownSummary_";

	/// <summary>EtcMenuWindow.Setup: put the Trợ lý button in the menu grid.</summary>
	public static void AttachMenu(EtcMenuWindow menu)
	{
		try
		{
			SprkAssistantMenuButton.Ensure(menu);
		}
		catch (Exception ex)
		{
			Debug.LogWarning("SPRK assistant: menu button failed: " + ex);
		}
	}

	/// <summary>LobbyManagement.ChainUpdate: once per session, show the summary of
	/// the run the server did at login (only if it has not been shown yet).</summary>
	public static void LobbyTick(LobbyManagement lobby)
	{
		WebServiceRequester requester = Requester();
		string session = requester?.SessionKey;
		if (string.IsNullOrEmpty(session) || session == lobbySession)
		{
			return;
		}
		if (lobbyCheckAt <= 0f)
		{
			lobbyCheckAt = Time.unscaledTime + 3f;
			return;
		}
		if (Time.unscaledTime < lobbyCheckAt || (GlobalAutoBehaviour<LoadingManager>.isValidInstance && GlobalAutoBehaviour<LoadingManager>.instance.IsSceneLoading))
		{
			return;
		}
		lobbySession = session;
		lobbyCheckAt = 0f;
		Call("get", "", delegate(IDictionary reply)
		{
			Last = reply;
			IDictionary summary = reply["Summary"] as IDictionary;
			string time = Text(summary, "Time");
			if (summary == null || string.IsNullOrEmpty(time) || !HasWork(summary))
			{
				return;
			}
			string key = ShownPref + AccountKey();
			if (PlayerPrefs.GetString(key, "") == time)
			{
				return;
			}
			PlayerPrefs.SetString(key, time);
			PlayerPrefs.Save();
			SprkAssistantPopup.Show(summary);
		}, null);
	}

	internal static WebServiceRequester Requester()
	{
		if (!SingletonUpdater<WebServiceManager>.isValidInstance)
		{
			return null;
		}
		return SingletonUpdater<WebServiceManager>.instance.Requester;
	}

	private static string AccountKey()
	{
		try
		{
			if (GlobalAutoBehaviour<AccountManager>.isValidInstance)
			{
				return (GlobalAutoBehaviour<AccountManager>.instance.UserManager?.Id ?? 0L).ToString();
			}
		}
		catch
		{
		}
		return "0";
	}

	internal static MonoBehaviour Runner()
	{
		if (runner == null)
		{
			GameObject go = new GameObject("SprkAssistantRunner");
			UnityEngine.Object.DontDestroyOnLoad(go);
			runner = go.AddComponent<SprkAssistantRunner>();
		}
		return runner;
	}

	/// <summary>POST /sprk/assistant/{action}; onDone(null) on any failure.</summary>
	internal static void Call(string action, string fields, Action<IDictionary> onSuccess, Action<string> onFail)
	{
		WebServiceRequester requester = Requester();
		if (requester == null || string.IsNullOrEmpty(requester.SessionKey) || string.IsNullOrEmpty(requester.Host))
		{
			onFail?.Invoke("Chưa đăng nhập.");
			return;
		}
		Runner().StartCoroutine(Send(requester.Host, requester.SessionKey, action, fields, onSuccess, onFail));
	}

	private static IEnumerator Send(string host, string key, string action, string fields, Action<IDictionary> onSuccess, Action<string> onFail)
	{
		using UnityWebRequest web = new UnityWebRequest(host.TrimEnd('/') + "/sprk/assistant/" + action, "POST");
		web.uploadHandler = new UploadHandlerRaw(Encoding.UTF8.GetBytes("SessionKey=" + UnityWebRequest.EscapeURL(key) + fields));
		web.downloadHandler = new DownloadHandlerBuffer();
		web.timeout = 120;
		web.SetRequestHeader("Content-Type", "application/x-www-form-urlencoded");
		yield return web.SendWebRequest();
		// The marker tells these routes from the server's generic fallback.
		if (web.result == UnityWebRequest.Result.Success && Json.Deserialize(web.downloadHandler.text) is IDictionary reply && reply["SprkAssistant"] != null && reply["Result"] as string == "Success")
		{
			onSuccess?.Invoke(reply);
		}
		else
		{
			onFail?.Invoke(web.result == UnityWebRequest.Result.Success ? "Server chưa hỗ trợ trợ lý." : ("Lỗi kết nối: " + web.error));
		}
	}

	internal static List<Task> Tasks(IDictionary reply)
	{
		List<Task> list = new List<Task>();
		if (reply?["Tasks"] is IList rows)
		{
			foreach (object row in rows)
			{
				if (row is IDictionary t)
				{
					list.Add(new Task
					{
						Key = Text(t, "Key"),
						Name = Text(t, "Name"),
						Description = Text(t, "Description"),
						Available = Bool(t, "Available"),
						Reason = Text(t, "Reason"),
						Checked = Bool(t, "Checked"),
						LastDay = Text(t, "LastDay")
					});
				}
			}
		}
		return list;
	}

	internal static string Text(IDictionary d, string key)
	{
		return (d != null && d.Contains(key) && d[key] != null) ? Convert.ToString(d[key]) : "";
	}

	internal static bool Bool(IDictionary d, string key)
	{
		return d != null && d.Contains(key) && d[key] is bool b && b;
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

	private static bool HasWork(IDictionary summary)
	{
		if (summary?["Tasks"] is IList tasks)
		{
			foreach (object t in tasks)
			{
				string status = Text(t as IDictionary, "Status");
				if (status == "done" || status == "error")
				{
					return true;
				}
			}
		}
		return false;
	}

	internal static string StatusText(string status)
	{
		switch (status)
		{
		case "done":
			return "Xong";
		case "already":
			return "Đã nhận hôm nay";
		case "nothing":
			return "Chưa có thưởng";
		case "skipped":
			return "Bỏ qua";
		case "error":
			return "Lỗi";
		default:
			return status;
		}
	}

	internal static string Money(long value)
	{
		return value.ToString("#,0").Replace(',', '.');
	}

	internal static string AbsentLine(IDictionary s)
	{
		long absent = Number(s, "AbsentDays");
		return absent > 0 ? ("Sư Huynh vắng " + absent + " ngày — đã chạy bù (tối đa 7 ngày).") : "Không có ngày vắng cần bù.";
	}

	internal static string TaskLine(IDictionary t)
	{
		return Text(t, "Name") + " — " + StatusText(Text(t, "Status")) + ": " + Text(t, "Detail");
	}

	internal static string SpentLine(IDictionary s)
	{
		List<string> spent = new List<string>();
		if (Number(s, "GoldSpent") > 0)
		{
			spent.Add(Money(Number(s, "GoldSpent")) + " vàng");
		}
		if (Number(s, "StaminaSpent") > 0)
		{
			spent.Add(Money(Number(s, "StaminaSpent")) + " năng lượng (Dispatch)");
		}
		return "Tốn: " + (spent.Count > 0 ? string.Join(", ", spent) : "không") + ". Không dùng ruby.";
	}

	/// <summary>The window's short summary of a run (server JSON).</summary>
	internal static string SummaryText(IDictionary s)
	{
		if (s == null || string.IsNullOrEmpty(Text(s, "Time")))
		{
			return "Chưa có lần chạy nào.";
		}
		StringBuilder sb = new StringBuilder();
		sb.AppendLine(AbsentLine(s));
		if (s["Tasks"] is IList tasks)
		{
			foreach (object o in tasks)
			{
				sb.AppendLine("• " + TaskLine(o as IDictionary));
			}
		}
		List<string> got = new List<string>();
		if (Number(s, "Gold") > 0)
		{
			got.Add("+" + Money(Number(s, "Gold")) + " vàng");
		}
		if (Number(s, "Gem") > 0)
		{
			got.Add("+" + Money(Number(s, "Gem")) + " ruby");
		}
		if (Number(s, "Stamina") > 0)
		{
			got.Add("+" + Money(Number(s, "Stamina")) + " năng lượng");
		}
		long kinds = 0L;
		long pieces = 0L;
		if (s["Items"] is IList items)
		{
			foreach (object i in items)
			{
				kinds++;
				pieces += Number(i as IDictionary, "Count");
			}
		}
		if (kinds > 0)
		{
			got.Add(kinds + " loại vật phẩm (" + Money(pieces) + " cái)");
		}
		if (Number(s, "Equipment") > 0)
		{
			got.Add(Number(s, "Equipment") + " trang bị");
		}
		if (s["Currencies"] is IDictionary other)
		{
			foreach (DictionaryEntry e in other)
			{
				got.Add("+" + Money(Number(other, (string)e.Key)) + " " + e.Key);
			}
		}
		sb.AppendLine("Nhận: " + (got.Count > 0 ? string.Join(", ", got) : "không có"));
		sb.Append(SpentLine(s));
		return sb.ToString();
	}

	/// <summary>After a Run: the reply carries the refreshed missions in the
	/// common response fields. This request bypasses the native requester, so
	/// apply them here as OnBaseResponse does for every native reply.</summary>
	internal static void ApplyMissions(IDictionary reply)
	{
		try
		{
			WebServiceRequester requester = Requester();
			if (reply == null || requester?.OnBaseResponse == null)
			{
				return;
			}
			// CompleteTutorial.Response parses every NShared.Response base field.
			NShared.Response response = JM_NShared_CompleteTutorial_Response.Parse(reply);
			if (response != null && response.BaseResult == BaseResultType.Success)
			{
				requester.OnBaseResponse(response);
			}
		}
		catch (Exception ex)
		{
			Debug.LogWarning("SPRK assistant: mission refresh failed: " + ex);
		}
	}

	/// <summary>After a Run in the lobby: show the new balances at once (the
	/// rest of the inventory refreshes as its windows reload).</summary>
	internal static void ApplyBalances(IDictionary summary)
	{
		try
		{
			IDictionary b = summary?["Balances"] as IDictionary;
			if (b == null || !GlobalAutoBehaviour<AccountManager>.isValidInstance)
			{
				return;
			}
			UserManager user = GlobalAutoBehaviour<AccountManager>.instance.UserManager;
			user?.SetGold(Number(b, "Gold"));
			user?.SetGem(Number(b, "Gem"));
			user?.SetStamina(StaminaType.Chicken, Number(b, "Stamina"));
			if (SceneAutoBehaviour<LobbyManagement>.isValidInstance)
			{
				SceneAutoBehaviour<LobbyManagement>.instance.RequestCheckNewMailArrived();
			}
		}
		catch (Exception ex)
		{
			Debug.LogWarning("SPRK assistant: balance refresh failed: " + ex.Message);
		}
	}

	/// <summary>Open the window over the Etc menu.</summary>
	internal static void Open(EtcMenuWindow menu)
	{
		SprkAssistantWindow.Open(menu);
	}
}

public sealed class SprkAssistantRunner : MonoBehaviour
{
}
