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
/// The wedding ring's part of the equipment popup (Hero Info 5A): its stats, the wife's
/// two PvE lines and the "Nâng Lv" button, which is the popup's own upgrade button
/// pointed at /sprk/wedding/ring_level_up while a ring is shown (server api/wedding.rs).
/// </summary>
public static class SprkRingPanel
{
	private sealed class SavedButton
	{
		public List<EventDelegate> OnClick;

		public string Label;
	}

	private static readonly Dictionary<UIButton, SavedButton> saved = new Dictionary<UIButton, SavedButton>();

	private static bool busy;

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
			list.AddOptionSubject("Dòng phụ");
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
		int level = SprkWeddingRing.Level(ring);
		list.AddOptionSubject("Lv." + level + "/" + SprkWeddingRing.MaxLevel + " · " + SprkWeddingRing.StarOfLevel(level) + " sao");
		if (Cost(level, out int stones, out int bond))
		{
			list.AddStringStat("Nâng Lv." + (level + 1) + ": " + stones + " " + SprkWeddingRing.MaterialName + " + " + bond + " điểm tình nghĩa");
		}
		else
		{
			list.AddStringStat("Đã đạt Lv tối đa");
		}
		return true;
	}

	/// <summary>Same table as the server's wedding_rings::cost.</summary>
	public static bool Cost(int level, out int stones, out int bond)
	{
		stones = 0;
		bond = 0;
		if (level < 1 || level >= SprkWeddingRing.MaxLevel)
		{
			return false;
		}
		int tier = level / 10 + 1;
		stones = tier;
		bond = 50 * tier;
		return true;
	}

	/// <summary>Points the popup's upgrade button at the ring's level-up while a ring is
	/// shown, and gives the button back as it was for anything else.</summary>
	public static void Bind(BaseWindow window, UIButton button, EquipItemInfo shown, Action refresh)
	{
		if (button == null)
		{
			return;
		}
		bool ring = shown != null && SprkWeddingRing.Is(shown.ItemIndex);
		UILabel label = button.GetComponentInChildren<UILabel>(includeInactive: true);
		if (!ring)
		{
			if (saved.TryGetValue(button, out SavedButton old))
			{
				button.onClick = old.OnClick;
				if (label != null)
				{
					label.text = old.Label;
				}
				saved.Remove(button);
			}
			return;
		}
		if (!saved.ContainsKey(button))
		{
			saved[button] = new SavedButton
			{
				OnClick = button.onClick,
				Label = label != null ? label.text : null
			};
		}
		int slot = shown.SlotIndex;
		button.onClick = new List<EventDelegate>
		{
			new EventDelegate(delegate
			{
				LevelUp(slot, refresh);
			})
		};
		if (label != null)
		{
			label.text = "Nâng Lv";
		}
		UIHelper.EnableGameObject(button, enable: true);
		UIHelper.EnableButton(button, enable: true);
	}

	private static void LevelUp(int slot, Action refresh)
	{
		if (busy)
		{
			return;
		}
		busy = true;
		Post("ring_info", slot, delegate(IDictionary info)
		{
			busy = false;
			int level = Int(info, "Level");
			if (Int(info, "CostMaterial") <= 0)
			{
				CenterMessage.Open("Nhẫn đã đạt Lv tối đa.");
				return;
			}
			string text = "Lv." + level + " → Lv." + (level + 1) + "\n" + SprkWeddingRing.MaterialName + ": " + Int(info, "Material") + "/" + Int(info, "CostMaterial") + "\nĐiểm tình nghĩa: " + Int(info, "Bond") + "/" + Int(info, "CostBond");
			if (Int(info, "Material") < Int(info, "CostMaterial") || Int(info, "Bond") < Int(info, "CostBond"))
			{
				MessagePopup.Open("Nâng Lv nhẫn", text + "\n\nChưa đủ để nâng Lv.");
				return;
			}
			MessagePopup.Open("Nâng Lv nhẫn", text, delegate
			{
				Confirm(slot, refresh);
			}, delegate
			{
			});
		});
	}

	private static void Confirm(int slot, Action refresh)
	{
		if (busy)
		{
			return;
		}
		busy = true;
		Post("ring_level_up", slot, delegate(IDictionary reply)
		{
			busy = false;
			string reason = reply["Reason"] as string ?? "";
			if (reason != "")
			{
				CenterMessage.Open(reason == "NotEnoughBond" ? "Chưa đủ điểm tình nghĩa." : reason == "NotEnoughMaterial" ? "Chưa đủ " + SprkWeddingRing.MaterialName + "." : reason == "MaxLevel" ? "Nhẫn đã đạt Lv tối đa." : "Chưa nâng được Lv.");
				return;
			}
			AccountManager account = GlobalAutoBehaviour<AccountManager>.instance;
			EquipItemInfo ring = account.EquipItemManager.GetEquipItemBySlotIndex(slot);
			int level = Int(reply, "Level");
			if (ring != null)
			{
				account.EquipItemManager.ApplyLevel(new UpdatedEquipItemInfo
				{
					SlotIndex = slot,
					ItemIndex = ring.ItemIndex,
					Level = level
				});
			}
			account.ItemManager.Apply(new ItemResultInfo
			{
				ItemIndex = SprkWeddingRing.Material,
				AddCount = 0,
				NewCount = Int(reply, "Material")
			});
			CenterMessage.Open("Nhẫn lên Lv." + level + "!");
			refresh?.Invoke();
		});
	}

	private static int Int(IDictionary reply, string key)
	{
		return reply != null && reply.Contains(key) && reply[key] != null ? Convert.ToInt32(reply[key]) : 0;
	}

	private static void Post(string action, int slot, Action<IDictionary> onSuccess)
	{
		WebServiceRequester requester = SingletonUpdater<WebServiceManager>.isValidInstance ? SingletonUpdater<WebServiceManager>.instance.Requester : null;
		if (requester == null || string.IsNullOrEmpty(requester.SessionKey) || string.IsNullOrEmpty(requester.Host))
		{
			busy = false;
			CenterMessage.Open("Chưa đăng nhập.");
			return;
		}
		VespaCoroutine.Start(Send(requester.Host, requester.SessionKey, action, slot, onSuccess));
	}

	private static IEnumerator Send(string host, string key, string action, int slot, Action<IDictionary> onSuccess)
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
			busy = false;
			Debug.LogWarning("SPRK: wedding/" + action + " failed: " + web.responseCode + " " + web.error);
			CenterMessage.Open("Chưa thực hiện được, thử lại nhé.");
		}
	}
}
