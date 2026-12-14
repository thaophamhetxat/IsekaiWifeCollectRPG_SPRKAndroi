using System.Collections;
using System.Collections.Generic;
using NGame2.NAccount;
using NGame2.NUI;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NComponent2.NStat;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NShared;
using NVespa.NPrefab2;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// The wedding ring on the game's own awakening screen (HeroEquipAwaken), opened from the
/// forge popup of the ring's anvil icon. One awakening raises the ring one level: always
/// successful, paid with Linh hồn tình yêu kết tinh and gold (SprkRingPanel.Cost, server
/// api/wedding.rs ring_level_up). The screen keeps its prefab; this fills its target,
/// result, material, success rate, price and before/after lines, shows only the ring in
/// the list, and plays the game's awakening success scene (EquipAwakenScene).
/// </summary>
public sealed class SprkRingAwaken : MonoBehaviour, EquipAwakenScene.IDataProvider
{
	/// <summary>A tier 10 item's detail row, whose awakening cinema the ring plays.</summary>
	private const int CinemaDetailIndex = 90001;

	public const string UpperMessage = "Dùng " + SprkWeddingRing.MaterialName + " và vàng để nâng Lv nhẫn. Luôn thành công.";

	private HeroEquipAwaken window;

	private int slot = -1;

	private bool busy;

	private ItemIconComponent targetIcon;

	private ItemIconComponent resultIcon;

	private ItemIconComponent materialIcon;

	private ItemIconComponent listIcon;

	private StatListComponent statList;

	private readonly List<GameObject> hidden = new List<GameObject>();

	private int resultBefore;

	private int resultAfter;

	private EquipItemInfo resultRing;

	public bool Active => window != null;

	public static bool CanLevelUp(EquipItemInfo ring)
	{
		return ring != null && SprkWeddingRing.Is(ring.ItemIndex) && SprkWeddingRing.Level(ring) < SprkWeddingRing.MaxLevel;
	}

	public static EquipItemDetailData CinemaDetail()
	{
		EquipItemDetailDataContainer details = GameRoot.Instance.EquipItemDetailDataContainer;
		EquipItemDetailData data = details.GetData(CinemaDetailIndex);
		if (data != null && !string.IsNullOrEmpty(data.ForgeAwakeSuccessNodeTree))
		{
			return data;
		}
		foreach (EquipItemDetailData candidate in details.GetAllData())
		{
			if (candidate != null && !string.IsNullOrEmpty(candidate.ForgeAwakeSuccessNodeTree))
			{
				return candidate;
			}
		}
		return data;
	}

	public void Enter(HeroEquipAwaken owner, EquipItemInfo ring)
	{
		window = owner;
		slot = ring.SlotIndex;
		HideFailBonus();
		Refresh();
	}

	public void Exit()
	{
		ReleaseIcons();
		foreach (GameObject go in hidden)
		{
			if (go != null)
			{
				go.SetActive(value: true);
			}
		}
		hidden.Clear();
		window = null;
		slot = -1;
		busy = false;
	}

	private void OnDestroy()
	{
		ReleaseIcons();
	}

	private void ReleaseIcons()
	{
		FactoryBase.SafeReleaseComponent(ref targetIcon);
		FactoryBase.SafeReleaseComponent(ref resultIcon);
		FactoryBase.SafeReleaseComponent(ref materialIcon);
		FactoryBase.SafeReleaseComponent(ref listIcon);
		FactoryBase.SafeReleaseComponent(ref statList);
	}

	/// <summary>The ring in the account now (its level changes after each awakening).</summary>
	public EquipItemInfo Ring()
	{
		AccountManager account = GlobalAutoBehaviour<AccountManager>.instance;
		return (account != null && account.EquipItemManager != null) ? account.EquipItemManager.GetEquipItemBySlotIndex(slot) : null;
	}

	/// <summary>No "fail bonus": the label and its caption under the success rate.</summary>
	private void HideFailBonus()
	{
		if (window.WidgetChance == null)
		{
			return;
		}
		float rateY = (window.LabelBaseChance != null) ? window.WidgetChance.transform.InverseTransformPoint(window.LabelBaseChance.transform.position).y : float.MaxValue;
		foreach (UILabel label in window.WidgetChance.GetComponentsInChildren<UILabel>(includeInactive: true))
		{
			if (label == window.LabelBaseChance || !label.gameObject.activeSelf || hidden.Contains(label.gameObject))
			{
				continue;
			}
			float y = window.WidgetChance.transform.InverseTransformPoint(label.transform.position).y;
			if (label == window.LabelAddedChance || y < rateY - 1f)
			{
				hidden.Add(label.gameObject);
				label.gameObject.SetActive(value: false);
			}
		}
	}

	public void Refresh()
	{
		if (!Active)
		{
			return;
		}
		EquipItemInfo ring = Ring();
		ItemData data = (ring != null) ? GameRoot.Instance.ItemDataContainer.GetData(ring.ItemIndex) : null;
		if (data == null)
		{
			return;
		}
		AccountManager account = GlobalAutoBehaviour<AccountManager>.instance;
		int level = SprkWeddingRing.Level(ring);
		bool canLevel = SprkRingPanel.Cost(level, out int stones, out long gold);
		int next = canLevel ? (level + 1) : level;
		EquipItemInfo after = ring.Clone();
		after.Level = next;
		targetIcon = Icon(targetIcon, window.TargetEquipItemRoot);
		targetIcon.Open(data, ring, null);
		resultIcon = Icon(resultIcon, window.ResultEquipItemRoot);
		resultIcon.Open(data, after, null);
		if (SprkWeddingRing.StarOfLevel(next) > SprkWeddingRing.StarOfLevel(level))
		{
			resultIcon.SetStarBlink();
		}
		// The material: one crystal icon, "held/needed".
		int held = account.ItemManager.GetItemCount(SprkWeddingRing.Material);
		if (materialIcon == null)
		{
			materialIcon = UIHelper.AddGridItem(window.MaterialEquipItemGrid, ItemIconComponent.PrefabAuto);
		}
		ItemData crystal = GameRoot.Instance.ItemDataContainer.GetData(SprkWeddingRing.Material);
		if (materialIcon != null && crystal != null)
		{
			materialIcon.Open(crystal, null);
			UIHelper.EnableGameObject(materialIcon, canLevel);
			materialIcon.SprkSetItemCountReq(held, System.Math.Max(stones, 1), (held >= stones) ? Color.white : Color.red);
			UIHelper.RepositionGrid(window.MaterialEquipItemGrid);
		}
		// Success rate: always 100%.
		UIHelper.SetLabelText(window.Label_UpperMsg, canLevel ? UpperMessage : "Nhẫn đã đạt Lv tối đa.");
		UIHelper.EnableGameObject(window.WidgetChance, canLevel);
		UIHelper.SetLabelText(window.LabelBaseChance, "100%");
		UIHelper.SetLabelColor(window.LabelBaseChance, window.SuccessRateColor);
		// Price: gold.
		bool enoughGold = gold <= account.UserInfo.Gold;
		UIHelper.EnableGameObject(window.OriginalPriceLabel, enable: false);
		UIHelper.SetLabelText(window.PriceLabel, Vespa_Int_Extension_Method.ToCommaString(gold));
		UIHelper.SetLabelColor(window.PriceLabel, enoughGold ? window.NormalGoldLabelColor : window.WarningGoldLabelColor);
		if (window.PriceLabelAligner != null)
		{
			window.PriceLabelAligner.Align();
		}
		UIHelper.EnableButton(window.Button_Awaken, canLevel && !busy);
		// Before → after.
		FactoryBase.SafeReleaseComponent(ref statList);
		statList = StatListComponent.Create(window.StatChangePanel, 2);
		AddLines(statList, ring, level, next, StatListComponent.EStatChangeTemplate.ForStarUpgrade, StatListComponent.EOptionChangeTemplate.ForStarUpgrade);
		if ((bool)window.StatChangeScrollView)
		{
			window.StatChangeScrollView.ResetPosition();
		}
		// The list holds only the ring, checked like a chosen target.
		if (listIcon == null)
		{
			listIcon = UIHelper.AddGridItem(window.AwakeInvenItemListGrid, ItemIconComponent.PrefabAuto);
		}
		if (listIcon != null)
		{
			listIcon.Open(data, ring, null);
			listIcon.SetSelected(selected: true);
			// The scroll grid makes items hidden until it culls them; like the game's material icons.
			UIHelper.EnableGameObject(listIcon, enable: true);
			UIHelper.RepositionGrid(window.AwakeInvenItemListGrid);
		}
	}

	private static ItemIconComponent Icon(ItemIconComponent icon, Transform parent)
	{
		if (icon == null)
		{
			icon = ItemIconComponent.PrefabAuto.Factory.Create(parent);
			icon.transform.localScale = Vector3.one;
			icon.transform.localPosition = Vector3.zero;
		}
		return icon;
	}

	private void AddLines(StatListComponent list, EquipItemInfo ring, int before, int after, StatListComponent.EStatChangeTemplate statTemplate, StatListComponent.EOptionChangeTemplate optionTemplate)
	{
		StatListComponent.ColorInfo field = new StatListComponent.ColorInfo(window.StatFieldColor);
		StatListComponent.ColorInfo beforeColor = new StatListComponent.ColorInfo(window.StatBeforeValueColor);
		StatListComponent.ColorInfo afterColor = new StatListComponent.ColorInfo(window.StatAfterColor);
		list.AddIntegerStatChange("Lv", before, after, statTemplate, new StatListComponent.ColorInfos
		{
			StatColor = field,
			BeforeValueColor = beforeColor,
			AfterPlusValueColor = afterColor,
			AfterMinusValueColor = afterColor
		});
		List<string> was = SprkWeddingRing.EffectLines(ring, before, out string _);
		List<string> now = SprkWeddingRing.EffectLines(ring, after, out string _);
		for (int i = 0; i < was.Count && i < now.Count; i++)
		{
			list.SprkAddTextChange(was[i], now[i], beforeColor, afterColor, optionTemplate);
		}
	}

	/// <summary>The awakening button: one level, after checking the price here and on the server.</summary>
	public void Upgrade()
	{
		EquipItemInfo ring = Ring();
		if (busy || ring == null)
		{
			return;
		}
		int level = SprkWeddingRing.Level(ring);
		if (!SprkRingPanel.Cost(level, out int stones, out long gold))
		{
			CenterMessage.Open("Nhẫn đã đạt Lv tối đa.");
			return;
		}
		AccountManager account = GlobalAutoBehaviour<AccountManager>.instance;
		if (account.UserInfo.Gold < gold)
		{
			CenterMessage.Open("Không đủ vàng: cần " + Vespa_Int_Extension_Method.ToCommaString(gold) + ".");
			return;
		}
		if (account.ItemManager.GetItemCount(SprkWeddingRing.Material) < stones)
		{
			CenterMessage.Open("Không đủ " + SprkWeddingRing.MaterialName + ": cần " + stones + ".");
			return;
		}
		busy = true;
		UIHelper.EnableButton(window.Button_Awaken, enable: false);
		int ringSlot = slot;
		SprkRingPanel.Post("ring_level_up", ringSlot, delegate(IDictionary reply)
		{
			busy = false;
			Applied(ringSlot, level, reply);
		}, delegate
		{
			busy = false;
			Refresh();
		});
	}

	private void Applied(int ringSlot, int before, IDictionary reply)
	{
		string reason = reply["Reason"] as string ?? "";
		AccountManager account = GlobalAutoBehaviour<AccountManager>.instance;
		account.ItemManager.Apply(new ItemResultInfo
		{
			ItemIndex = SprkWeddingRing.Material,
			AddCount = 0,
			NewCount = SprkRingPanel.Int(reply, "Material")
		});
		if (reason != "")
		{
			CenterMessage.Open((reason == "NotEnoughGold") ? "Không đủ vàng." : (reason == "NotEnoughMaterial") ? ("Không đủ " + SprkWeddingRing.MaterialName + ".") : (reason == "MaxLevel") ? "Nhẫn đã đạt Lv tối đa." : "Chưa nâng được Lv.");
			Refresh();
			return;
		}
		if (reply["GoldResult"] is IDictionary goldResult)
		{
			account.UserManager.Apply(new GoldResultInfo
			{
				AddValue = SprkRingPanel.Long(goldResult, "AddValue"),
				NewValue = SprkRingPanel.Long(goldResult, "NewValue")
			});
		}
		EquipItemInfo ring = account.EquipItemManager.GetEquipItemBySlotIndex(ringSlot);
		int level = SprkRingPanel.Int(reply, "Level");
		if (ring != null)
		{
			account.EquipItemManager.ApplyLevel(new UpdatedEquipItemInfo
			{
				SlotIndex = ringSlot,
				ItemIndex = ring.ItemIndex,
				Level = level
			});
			ring = account.EquipItemManager.GetEquipItemBySlotIndex(ringSlot);
		}
		Refresh();
		if (ring == null)
		{
			return;
		}
		// The game's own awakening success scene, as for other gear.
		resultBefore = before;
		resultAfter = level;
		resultRing = ring;
		BlacksmithManagement blacksmith = SceneAutoBehaviour<BlacksmithManagement>.instance;
		EquipAwakenScene scene = (blacksmith != null) ? blacksmith.GetInstance<EquipAwakenScene>() : null;
		if (scene != null)
		{
			scene.Open(ring, this, EquipAwakenScene.CinemaType.Equip_Awaken, isSuccess: true, null);
		}
		else
		{
			CenterMessage.Open("Nhẫn lên Lv." + level + "!");
		}
	}

	/// <summary>The success scene's lines: the level and the two PvE lines before → after.</summary>
	public void AddResultLines(StatListComponent list)
	{
		if (resultRing != null && window != null)
		{
			AddLines(list, resultRing, resultBefore, resultAfter, StatListComponent.EStatChangeTemplate.ForStarUpgradeResult, StatListComponent.EOptionChangeTemplate.ForStarUpgradeResult);
		}
	}

	StatData EquipAwakenScene.IDataProvider.GetBeforeStat()
	{
		return null;
	}

	StatData EquipAwakenScene.IDataProvider.GetAfterStat()
	{
		return null;
	}

	int EquipAwakenScene.IDataProvider.GetBeforeStar()
	{
		return SprkWeddingRing.StarOfLevel(resultBefore);
	}

	int EquipAwakenScene.IDataProvider.GetAfterStar()
	{
		return SprkWeddingRing.StarOfLevel(resultAfter);
	}

	EquipItemData EquipAwakenScene.IDataProvider.GetTargetEquipItemData()
	{
		return null;
	}

	EquipItemInfo EquipAwakenScene.IDataProvider.GetTargetEquipItemInfo()
	{
		return resultRing;
	}

	Color EquipAwakenScene.IDataProvider.GetFieldColor()
	{
		return (window != null) ? window.StatFieldColor : Color.white;
	}

	Color EquipAwakenScene.IDataProvider.GetBeforeColor()
	{
		return (window != null) ? window.StatBeforeValueColor : Color.white;
	}

	Color EquipAwakenScene.IDataProvider.GetAfterColor()
	{
		return (window != null) ? window.StatAfterColor : Color.white;
	}
}
