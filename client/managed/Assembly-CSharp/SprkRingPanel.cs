using System;
using System.Collections;
using System.Collections.Generic;
using System.Text;
using MiniJSON;
using NGame2.NAccount;
using NGame2.NUI;
using NGame2.NUI.NComponent2.NStat;
using NGame2.NUI.NWindow;
using NShared;
using NVespa;
using NVespa.NGlobal;
using NVespa.NSingleton;
using NVespa.NWeb;
using UnityEngine;
using UnityEngine.Networking;

/// <summary>
/// The wedding ring's part of the equipment popup: its main stat, its fixed line and the
/// wife's two PvE lines, like the fixed options of other gear. Its level is raised on the
/// game's awakening screen (SprkRingAwaken), opened from the popup's anvil icon; this class
/// also holds the cost table and the calls to the server (api/wedding.rs).
/// </summary>
public static class SprkRingPanel
{
	public const string FixedOptionSubject = "Tùy chọn cố định";

	/// <summary>Upgrade buttons hidden for a ring, shown again for other gear.</summary>
	private static readonly HashSet<UIButton> hiddenUpgrade = new HashSet<UIButton>();

	/// <summary>The popup's stat area for a ring. Returns false for anything else.</summary>
	public static bool SetupStat(StatListComponent list, UILabel mainType, UILabel mainValue, EquipItemInfo ring, CachedHeroInfo hero)
	{
		if (ring == null || !SprkWeddingRing.Is(ring.ItemIndex))
		{
			return false;
		}
		if (SprkWeddingRing.MainStat(ring, hero, out StatType type, out int value))
		{
			UIHelper.EnableGameObject(mainType, enable: true);
			UIHelper.EnableGameObject(mainValue, enable: true);
			UIHelper.SetLabelText(mainType, type);
			UIHelper.SetLabelText(mainValue, StatData.GetStatDisplayValue(type, value, showSign: false));
		}
		else
		{
			UIHelper.EnableGameObject(mainType, enable: false);
			UIHelper.EnableGameObject(mainValue, enable: false);
		}
		if (list == null)
		{
			return true;
		}
		string sub = SprkWeddingRing.SubText(ring, out string subValue);
		if (sub != null)
		{
			list.AddOptionSubject(FixedOptionSubject);
			list.AddCustomStat(sub, subValue);
		}
		List<string> lines = SprkWeddingRing.EffectLines(ring, out string subject);
		if (lines.Count > 0)
		{
			list.AddOptionSubject(subject);
			foreach (string line in lines)
			{
				list.AddStringStat(line);
			}
		}
		return true;
	}

	/// <summary>Same table as the server's wedding_rings::cost: stones and gold.</summary>
	public static bool Cost(int level, out int stones, out long gold)
	{
		stones = 0;
		gold = 0L;
		if (level < 1 || level >= SprkWeddingRing.MaxLevel)
		{
			return false;
		}
		int tier = level / 10 + 1;
		stones = tier;
		gold = 100000 * tier;
		return true;
	}

	/// <summary>The popup's big upgrade button is not used by a ring (its anvil icon opens
	/// the forge instead): hidden while a ring is shown, back for other gear.</summary>
	public static void ShowUpgrade(UIButton button, bool ring)
	{
		if (button == null)
		{
			return;
		}
		if (ring)
		{
			if (button.gameObject.activeSelf)
			{
				hiddenUpgrade.Add(button);
			}
			UIHelper.EnableGameObject(button, enable: false);
		}
		else if (hiddenUpgrade.Remove(button))
		{
			UIHelper.EnableGameObject(button, enable: true);
		}
	}

	public static long Long(IDictionary reply, string key)
	{
		return reply != null && reply.Contains(key) && reply[key] != null ? Convert.ToInt64(reply[key]) : 0L;
	}

	public static int Int(IDictionary reply, string key)
	{
		return reply != null && reply.Contains(key) && reply[key] != null ? Convert.ToInt32(reply[key]) : 0;
	}

	/// <summary>POSTs /sprk/wedding/{action} for the ring in `slot`; onSuccess gets the
	/// reply, onFail runs after a failed call (a message is already shown).</summary>
	public static void Post(string action, int slot, Action<IDictionary> onSuccess, Action onFail = null)
	{
		WebServiceRequester requester = SingletonUpdater<WebServiceManager>.isValidInstance ? SingletonUpdater<WebServiceManager>.instance.Requester : null;
		if (requester == null || string.IsNullOrEmpty(requester.SessionKey) || string.IsNullOrEmpty(requester.Host))
		{
			CenterMessage.Open("Chưa đăng nhập.");
			onFail?.Invoke();
			return;
		}
		VespaCoroutine.Start(Send(requester.Host, requester.SessionKey, action, slot, onSuccess, onFail));
	}

	private static IEnumerator Send(string host, string key, string action, int slot, Action<IDictionary> onSuccess, Action onFail)
	{
		using UnityWebRequest web = new UnityWebRequest(host.TrimEnd('/') + "/sprk/wedding/" + action, "POST");
		web.uploadHandler = new UploadHandlerRaw(Encoding.UTF8.GetBytes("SessionKey=" + UnityWebRequest.EscapeURL(key) + "&EquipItemSlotIndex=" + slot));
		web.downloadHandler = new DownloadHandlerBuffer();
		web.timeout = 20;
		web.SetRequestHeader("Content-Type", "application/x-www-form-urlencoded");
		yield return web.SendWebRequest();
		if (web.result == UnityWebRequest.Result.Success && Json.Deserialize(web.downloadHandler.text) is IDictionary reply && reply["SprkRing"] != null && reply["Result"] as string == "Success")
		{
			onSuccess(reply);
		}
		else
		{
			Debug.LogWarning("SPRK: wedding/" + action + " failed: " + web.responseCode + " " + web.error);
			CenterMessage.Open("Chưa thực hiện được, thử lại nhé.");
			onFail?.Invoke();
		}
	}
}
