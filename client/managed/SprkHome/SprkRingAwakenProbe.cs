using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWindow.NInventory;
using NGameAsset;
using NShared;
using NShared.NJit;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Check of the ring UI fix (client automation "home-probe", profile "home-*", Login screen,
/// no server). Text "ring-awaken": the ring popup (no big upgrade button, the anvil and a
/// grey chest icon, "Tùy chọn cố định", no level/cost line), the forge popup (only
/// awakening lit, none at Lv50) and the awakening screen in ring mode (material held/needed,
/// gold, 100%, no fail bonus, before/after lines, only the ring listed, a level applied).
/// "ring-popup-show", "ring-forge-show", "ring-awaken-show" leave that window open.
/// </summary>
public static class SprkRingAwakenProbe
{
	private const int RingSlot = 900001;

	private const int GearSlot = 900002;

	private static readonly List<GameObject> shown = new List<GameObject>();

	public static string Run(string mode)
	{
		foreach (GameObject go in shown)
		{
			if (go != null)
			{
				UnityEngine.Object.DestroyImmediate(go);
			}
		}
		shown.Clear();
		TableRoot.Instance.SetPatchDownLoadComplete(isComplete: true);
		GameRoot.Instance.SetJsonLoader(new JsonAssetAsyncLoader());
		GameRoot.Instance.SetAiScriptLoader(new TextAssetSyncLoader());
		GameRoot.Instance.InitForClient();
		GameRoot.Instance.OnDataContainerLoaded(editorVerify: false);
		Type ticket = Assembly.Load("SprkTicketSearch").GetType("SprkTicketSearchProbe");
		ticket.GetMethod("EnsureAccount", BindingFlags.Static | BindingFlags.NonPublic).Invoke(null, null);
		StringBuilder report = new StringBuilder();
		EquipItemInfo ring = Fixture(level: 1, gold: 1000000L, crystals: 7);
		Costs(report);
		if (mode == "ring-popup-show" || mode == "ring-awaken")
		{
			Popup(ticket, ring, report);
			if (mode == "ring-popup-show")
			{
				return "SHOWN: " + report;
			}
		}
		if (mode == "ring-forge-show" || mode == "ring-awaken")
		{
			Forge(ticket, ring, report);
			if (mode == "ring-forge-show")
			{
				return "SHOWN: " + report;
			}
			Fixture(level: 50, gold: 1000000L, crystals: 7);
			Forge(ticket, ring, report);
			Fixture(level: 1, gold: 1000000L, crystals: 7);
		}
		Awaken(ticket, report, keep: mode == "ring-awaken-show");
		return ((mode == "ring-awaken-show") ? "SHOWN: " : "PASS: ") + report;
	}

	private static void Check(bool condition, string message)
	{
		if (!condition)
		{
			throw new InvalidOperationException(message);
		}
	}

	/// <summary>The ring (Frey's, level `level`) and a T10 weapon in the fixture account,
	/// with gold and crystals.</summary>
	private static EquipItemInfo Fixture(int level, long gold, int crystals)
	{
		AccountManagerAccess account = new AccountManagerAccess();
		EquipItemInfo ring = new EquipItemInfo
		{
			SlotIndex = RingSlot,
			ItemIndex = SprkWeddingRing.First + 2,
			Level = level,
			Identified = 1,
			EnchantOptionIndex1 = SprkWeddingRing.MainAtk,
			EnchantOptionStep1 = 833,
			EnchantOptionIndex2 = 4,
			EnchantOptionStep2 = 63
		};
		account.Equip.Apply(RingSlot, ring);
		account.Items.Apply(new ItemResultInfo
		{
			ItemIndex = SprkWeddingRing.Material,
			AddCount = 0,
			NewCount = crystals
		});
		account.SetGold(gold);
		return account.Equip.GetEquipItemBySlotIndex(RingSlot);
	}

	private sealed class AccountManagerAccess
	{
		public readonly NGame2.NAccount.UserEquipItemManager Equip;

		public readonly NGame2.NAccount.UserItemManager Items;

		private readonly NGame2.NAccount.UserManager user;

		public AccountManagerAccess()
		{
			NGame2.NAccount.AccountManager manager = GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance;
			Equip = manager.EquipItemManager;
			Items = manager.ItemManager;
			user = manager.UserManager;
			if (user == null)
			{
				// The ticket probe's fixture account has no UserManager: give it one with a
				// blank UserInfo, for the gold.
				object managers = typeof(NGame2.NAccount.AccountManager).GetProperty("AccountManagers", BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic).GetValue(manager, null);
				user = new NGame2.NAccount.UserManager(manager, new UserInfo(), new PlayerMiscInfo(), new PlayerGuildPointInfo());
				MemberInfo[] members = managers.GetType().GetMember("UserManager", BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
				foreach (MemberInfo member in members)
				{
					if (member is FieldInfo field)
					{
						field.SetValue(managers, user);
					}
					else if (member is PropertyInfo property && property.CanWrite)
					{
						property.SetValue(managers, user, null);
					}
				}
				user = manager.UserManager;
			}
			Check(Equip != null, "fixture EquipItemManager");
			Check(Items != null, "fixture ItemManager");
			Check(user != null, "fixture UserManager");
		}

		public void SetGold(long gold)
		{
			FieldInfo field = typeof(NGame2.NAccount.UserManager).GetField("_userInfo", BindingFlags.Instance | BindingFlags.NonPublic);
			if (field.GetValue(user) == null)
			{
				field.SetValue(user, new UserInfo());
			}
			UserInfo info = user.UserInfo;
			info.Gold = gold;
			Check(user.UserInfo.Gold == gold, "fixture gold " + user.UserInfo.Gold);
		}
	}

	private static void Costs(StringBuilder report)
	{
		long total = 0L;
		int stones = 0;
		for (int level = 1; level < SprkWeddingRing.MaxLevel; level++)
		{
			Check(SprkRingPanel.Cost(level, out int s, out long g), "cost at Lv" + level);
			stones += s;
			total += g;
		}
		Check(stones == 149 && total == 14900000L, "Lv1→50 costs " + stones + " stones and " + total + " gold");
		Check(!SprkRingPanel.Cost(50, out int _, out long _), "no cost at Lv50");
		Check(SprkRingPanel.Cost(9, out int s9, out long g9) && s9 == 1 && g9 == 100000L && SprkRingPanel.Cost(10, out int s10, out long g10) && s10 == 2 && g10 == 200000L, "Lv9/Lv10 cost");
		report.Append("cost table 149 stones, 14 900 000 gold; ");
	}

	private static readonly Dictionary<string, string> Paths = new Dictionary<string, string>
	{
		{ "InvenEquipInfoUIContainer", "Resources/Prefab2/Window/Inventory/invenEquipInfouiContainer" }
	};

	private static GameObject Show(Type ticket, string window)
	{
		if (Paths.TryGetValue(window, out string path))
		{
			GameObject made = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>(path), UnityEngine.Object.FindObjectOfType<UIRoot>().transform, worldPositionStays: false);
			made.name = "RingProbe_" + window;
			foreach (UIPanel p in made.GetComponentsInChildren<UIPanel>(includeInactive: true))
			{
				p.depth += 500;
			}
			made.SetActive(value: true);
			bool patch = NGameAsset.Define.PatchDownloaded;
			NGameAsset.Define.PatchDownloaded = true;
			try
			{
				foreach (NGame2.NUI.NAtlasAssignComponent.AtlasAssignerBase a in made.GetComponentsInChildren<NGame2.NUI.NAtlasAssignComponent.AtlasAssignerBase>(includeInactive: true))
				{
					a.Assign();
				}
			}
			finally
			{
				NGameAsset.Define.PatchDownloaded = patch;
			}
			ticket.GetMethod("LoadSpecAtlases", BindingFlags.Static | BindingFlags.NonPublic).Invoke(null, new object[1] { made });
			shown.Add(made);
			return made;
		}
		string result = (string)ticket.GetMethod("Run").Invoke(null, new object[1] { "show:" + window });
		Check(result.StartsWith("shown "), result);
		GameObject go = (GameObject)ticket.GetField("shown", BindingFlags.Static | BindingFlags.NonPublic).GetValue(null);
		// Keep it: the next Show would destroy the ticket probe's current window.
		ticket.GetField("shown", BindingFlags.Static | BindingFlags.NonPublic).SetValue(null, null);
		shown.Add(go);
		foreach (UIPanel p in go.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.alpha = 1f;
		}
		return go;
	}

	private static bool Lit(Component c)
	{
		UIButton button = (c != null) ? (c as UIButton ?? c.GetComponentInChildren<UIButton>(includeInactive: true)) : null;
		return button != null && button.gameObject.activeInHierarchy && button.isEnabled;
	}

	private static bool Visible(Component c)
	{
		return c != null && c.gameObject.activeInHierarchy;
	}

	private static void Popup(Type ticket, EquipItemInfo ring, StringBuilder report)
	{
		GameObject go = Show(ticket, "InvenEquipInfoUIContainer");
		InvenEquipInfoUIContainer container = go.GetComponentInChildren<InvenEquipInfoUIContainer>(includeInactive: true);
		// Ordinary gear first: how the game shows it before any ring.
		EquipItemInfo gear = OrdinaryGear();
		bool[] gearBefore = null;
		if (gear != null)
		{
			gearBefore = GearState(container.Open(InvenEquipInfoUIContainer.WindowPosType.Center, null, gear, null, null));
		}
		InvenEquipInfo popup = container.Open(InvenEquipInfoUIContainer.WindowPosType.Center, null, ring, null, null);
		Check(popup != null && popup.IsOpen(), "ring popup open");
		foreach (UIPanel p in go.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.alpha = 1f;
		}
		Check(!Visible(popup.UpgradeButton), "no big upgrade button");
		Check(Visible(popup.UnequipButton) || Visible(popup.EquipButton), "equip/unequip button stays");
		Check(Lit(popup.ForgeShortCut.Button.GetComponentInChildren<UIButton>(includeInactive: true)), "anvil icon lit");
		Check(!Visible(popup.ValanceShortCut.Button.GetComponentInChildren<UIButton>(includeInactive: true)), "no technomagic icon");
		Check(Visible(popup.Button_Keep) && !popup.Button_Keep.isEnabled, "chest icon shown grey");
		Check(Visible(popup.Button_Lock) || Visible(popup.Button_UnLock), "lock icon");
		Check(popup.ItemLinkButtonRoot != null && popup.ItemLinkButtonRoot.activeInHierarchy, "copy icon");
		List<string> texts = new List<string>();
		foreach (UILabel label in popup.StatPanel.GetComponentsInChildren<UILabel>(includeInactive: false))
		{
			if (!string.IsNullOrEmpty(label.text))
			{
				texts.Add(label.text);
			}
		}
		string all = string.Join(" | ", texts.ToArray());
		Check(all.Contains(SprkRingPanel.FixedOptionSubject), "fixed option subject: " + all);
		Check(!all.Contains("Dòng phụ") && !all.Contains("Nâng Lv") && !all.Contains("/50") && !all.Contains("điểm tình nghĩa"), "no sub-line label or level cost: " + all);
		Check(all.Contains("Hiệu ứng PvE"), "PvE lines: " + all);
		// The icon row: copy, chest, anvil, lock from left to right.
		float copy = popup.ItemLinkButtonRoot.transform.position.x;
		float keep = popup.Button_Keep.transform.position.x;
		float anvil = popup.ForgeShortCut.Button.transform.position.x;
		UIButton lockButton = Visible(popup.Button_Lock) ? popup.Button_Lock : popup.Button_UnLock;
		Check(copy < keep && keep < anvil && anvil < lockButton.transform.position.x, "icon order copy<chest<anvil<lock");
		report.Append("popup: no upgrade button, copy/chest(grey)/anvil/lock, '" + SprkRingPanel.FixedOptionSubject + "', no level line; ");
		// Ordinary gear in the same popup is shown as before the ring.
		if (gear != null)
		{
			bool[] gearAfter = GearState(container.Open(InvenEquipInfoUIContainer.WindowPosType.Center, null, gear, null, null));
			Check(string.Join(",", gearBefore) == string.Join(",", gearAfter), "ordinary gear unchanged after a ring: " + string.Join(",", gearBefore) + " vs " + string.Join(",", gearAfter));
			report.Append("ordinary gear unchanged (upgrade,anvil,keep,valance=" + string.Join(",", gearAfter) + "); ");
			container.Open(InvenEquipInfoUIContainer.WindowPosType.Center, null, ring, null, null);
		}
	}

	private static bool[] GearState(InvenEquipInfo popup)
	{
		return new bool[6]
		{
			Visible(popup.UpgradeButton),
			Lit(popup.UpgradeButton),
			Lit(popup.ForgeShortCut.Button.GetComponentInChildren<UIButton>(includeInactive: true)),
			Visible(popup.Button_Keep),
			Lit(popup.Button_Keep),
			Visible(popup.ValanceShortCut.Button.GetComponentInChildren<UIButton>(includeInactive: true))
		};
	}

	private static EquipItemInfo OrdinaryGear()
	{
		foreach (ItemData data in GameRoot.Instance.ItemDataContainer.GetAllData())
		{
			EquipItemData equip = (data != null && data.Type == ItemType.Equip) ? data.GetSubData<EquipItemData>() : null;
			if (equip != null && equip.PartType == EquipPartType.Armor && equip.Tier == 10)
			{
				EquipItemInfo gear = new EquipItemInfo
				{
					SlotIndex = GearSlot,
					ItemIndex = data.Index,
					Level = 1,
					Identified = 1
				};
				GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.EquipItemManager.Apply(GearSlot, gear);
				return GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.EquipItemManager.GetEquipItemBySlotIndex(GearSlot);
			}
		}
		return null;
	}

	private static void Forge(Type ticket, EquipItemInfo ring, StringBuilder report)
	{
		ring = GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.EquipItemManager.GetEquipItemBySlotIndex(RingSlot);
		GameObject popupGo = Show(ticket, "InvenEquipInfoUIContainer");
		InvenEquipInfo popup = popupGo.GetComponentInChildren<InvenEquipInfoUIContainer>(includeInactive: true).Open(InvenEquipInfoUIContainer.WindowPosType.Center, null, ring, null, null);
		NPCData npc = GameRoot.Instance.NPCDataContainer.GetData(popup.ForgeShortCut.LinkedNpcCode);
		Check(npc != null, "forge NPC " + popup.ForgeShortCut.LinkedNpcCode);
		UnityEngine.Object.DestroyImmediate(popupGo);
		GameObject go = Show(ticket, "ForgeShortCutWindow");
		ForgeShortCutWindow forge = go.GetComponentInChildren<ForgeShortCutWindow>(includeInactive: true);
		forge.Open(npc, ring, popup.ForgeShortCut.EntrySubMenuIndex, new List<object> { null, ring }, ForgeShortCutWindow.ShortCutType.Forge);
		foreach (UIPanel p in go.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.alpha = 1f;
		}
		IDictionary buttons = (IDictionary)typeof(ForgeShortCutWindow).GetField("_componentDic", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(forge);
		Check(buttons.Count >= 4 && buttons.Contains("OpenEquipAwaken"), "forge buttons: " + buttons.Count);
		bool max = SprkWeddingRing.Level(ring) >= SprkWeddingRing.MaxLevel;
		List<string> states = new List<string>();
		foreach (DictionaryEntry entry in buttons)
		{
			UIButton button = ((Component)entry.Value).GetComponent<UIButton>();
			bool lit = button.isEnabled;
			states.Add(entry.Key + "=" + (lit ? "lit" : "grey"));
			Check(lit == ((string)entry.Key == "OpenEquipAwaken" && !max), "forge " + entry.Key + " at Lv" + SprkWeddingRing.Level(ring) + " is " + (lit ? "lit" : "grey"));
		}
		report.Append("forge Lv" + SprkWeddingRing.Level(ring) + ": " + string.Join(",", states.ToArray()) + "; ");
	}

	private static void Awaken(Type ticket, StringBuilder report, bool keep)
	{
		GameObject go = Show(ticket, "HeroEquipAwaken");
		HeroEquipAwaken window = go.GetComponentInChildren<HeroEquipAwaken>(includeInactive: true);
		EquipItemInfo ring = GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.EquipItemManager.GetEquipItemBySlotIndex(RingSlot);
		string opened = "open";
		try
		{
			window.Open(null);
		}
		catch (Exception e)
		{
			// The fixture account has no heroes; ring mode needs none.
			opened = "open: " + (e.InnerException ?? e).GetType().Name;
		}
		window.SelectAwakenItem(ring);
		foreach (UIPanel p in go.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.alpha = 1f;
		}
		Check(window.SprkRingMode, "ring mode (" + opened + ")");
		SprkRingAwaken mode = window.GetComponent<SprkRingAwaken>();
		ItemIconComponent target = window.TargetEquipItemRoot.GetComponentInChildren<ItemIconComponent>(includeInactive: false);
		ItemIconComponent result = window.ResultEquipItemRoot.GetComponentInChildren<ItemIconComponent>(includeInactive: false);
		Check(target != null && target.EquipItemInfo != null && target.EquipItemInfo.Level == 1, "target ring Lv1");
		Check(result != null && result.EquipItemInfo != null && result.EquipItemInfo.Level == 2, "result ring Lv2");
		ItemIconComponent[] materials = window.MaterialEquipItemGrid.GetComponentsInChildren<ItemIconComponent>(includeInactive: false);
		Check(materials.Length == 1 && materials[0].ItemData.Index == SprkWeddingRing.Material, "one crystal material (" + materials.Length + ")");
		Check(materials[0].ItemCount == 7, "crystal held 7: " + materials[0].ItemCount);
		Check(window.PriceLabel.text.Replace(".", ",").Contains("100,000"), "price 100 000: " + window.PriceLabel.text);
		Check(window.LabelBaseChance.text == "100%" && Visible(window.WidgetChance), "100%: " + window.LabelBaseChance.text);
		Check(!Visible(window.LabelAddedChance), "no fail bonus");
		Check(!Visible(window.Label_NoAwakenEquipItem), "no 'no gear' message over the ring");
		Check(window.Button_Awaken.isEnabled, "awaken button lit");
		Check(window.Label_UpperMsg.text == SprkRingAwaken.UpperMessage, "upper message: " + window.Label_UpperMsg.text);
		ItemIconComponent[] list = window.AwakeInvenItemListGrid.GetComponentsInChildren<ItemIconComponent>(includeInactive: false);
		if (list.Length == 0)
		{
			ItemIconComponent[] any = window.AwakeInvenItemListGrid.GetComponentsInChildren<ItemIconComponent>(includeInactive: true);
			string path = "";
			for (Transform t = (any.Length > 0) ? any[0].transform : window.AwakeInvenItemListGrid.transform; t != null && t != window.transform; t = t.parent)
			{
				path = t.name + (t.gameObject.activeSelf ? "" : "(off)") + "/" + path;
			}
			Check(false, "only the ring listed: 0 active, " + any.Length + " in all; inv root " + window.InventoryEquipRoot.gameObject.activeInHierarchy + " hero root " + window.HeroEquipRoot.gameObject.activeInHierarchy + " path " + path);
		}
		Check(list.Length == 1 && list[0].EquipItemInfo != null && list[0].EquipItemInfo.SlotIndex == RingSlot, "only the ring listed (" + list.Length + ")");
		List<string> lines = new List<string>();
		foreach (UILabel label in window.StatChangePanel.GetComponentsInChildren<UILabel>(includeInactive: false))
		{
			if (!string.IsNullOrEmpty(label.text))
			{
				lines.Add(NGUIText.StripSymbols(label.text));
			}
		}
		string all = string.Join(" | ", lines.ToArray());
		List<string> was = SprkWeddingRing.EffectLines(ring, 1, out string _);
		List<string> now = SprkWeddingRing.EffectLines(ring, 2, out string _);
		Check(was.Count == 3 && now.Count == 3 && was.All((string l) => all.Contains(l)) && now.All((string l) => all.Contains(l)), "before/after lines (kin, class, wife): " + all);
		Check(all.Contains("Lv"), "level line: " + all);
		report.Append("awaken: crystal 7/1, " + window.PriceLabel.text + " gold, 100%, no fail bonus, lines [" + all + "]; ");
		if (keep)
		{
			return;
		}
		// Not enough gold: a clear message, nothing sent.
		new AccountManagerAccess().SetGold(99999L);
		mode.Refresh();
		Check(window.PriceLabel.color != window.NormalGoldLabelColor || window.NormalGoldLabelColor == window.WarningGoldLabelColor, "price turns to the warning colour");
		new AccountManagerAccess().SetGold(1000000L);
		// A level up as the server answers it.
		Hashtable reply = new Hashtable
		{
			["Reason"] = "",
			["Level"] = 2,
			["Material"] = 6,
			["GoldResult"] = new Hashtable
			{
				["AddValue"] = -100000L,
				["NewValue"] = 900000L
			}
		};
		typeof(SprkRingAwaken).GetMethod("Applied", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(mode, new object[3] { RingSlot, 1, reply });
		EquipItemInfo after = GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.EquipItemManager.GetEquipItemBySlotIndex(RingSlot);
		Check(after.Level == 2, "ring Lv2 after the reply");
		Check(GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.UserInfo.Gold == 900000L, "gold 900 000 after the reply");
		Check(GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.ItemManager.GetItemCount(SprkWeddingRing.Material) == 6, "6 crystals after the reply");
		result = window.ResultEquipItemRoot.GetComponentInChildren<ItemIconComponent>(includeInactive: false);
		Check(result.EquipItemInfo.Level == 3, "result now Lv3");
		EquipItemDetailData detail = SprkRingAwaken.CinemaDetail();
		Check(detail != null && !string.IsNullOrEmpty(detail.ForgeAwakeSuccessNodeTree), "success cinema of a T10 item");
		report.Append("applied Lv1→2 (gold 900 000, crystals 6), cinema " + detail.ForgeAwakeSuccessNodeTree + "; ");
		// Back to ordinary gear: the screen leaves ring mode.
		window.SetTargetItem(null);
		Check(!window.SprkRingMode && window.LabelAddedChance.gameObject.activeSelf, "ring mode left, fail bonus label back");
		window.Close();
	}
}
