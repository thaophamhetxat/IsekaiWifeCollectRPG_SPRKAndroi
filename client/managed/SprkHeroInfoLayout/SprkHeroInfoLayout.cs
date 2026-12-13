using NGame2.NUI.NComponent2;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NShared;
using NVespa.NSingleton;
using UnityEngine;

// Hero information screen (HeroList) layout, phase 1:
// - the Profile, Equip storage, Party preset and Costume icons join the zoom
//   button in one row at the top right (zoom stays at the end);
// - the wedding ring slot sits in the left column, level with Treasure: the worn
//   ring, else the grey Accessory silhouette. A tap lists the rings.
// Runtime only: the prefab is untouched, and other screens that reuse
// Hero3DViewPanel (HeroBook, ban/pick, dispatch...) keep the original layout.
public sealed class SprkHeroInfoLayout : MonoBehaviour, ItemIconComponent.Listener
{
	public const string RingSlotName = "EquipIcon_ExtraSlot";

	// Left to right; the last one (zoom) keeps its original right edge.
	private static readonly string[] RowWidgets = new string[5] { "WidgetHeroProfile", "WidgetEquipStorage", "WidgetHeroPresetStorage", "WidgetCostumeShortCut", "WidgetCharacterView" };

	private const float Step = 96f;

	private const float NodeSize = 100f;

	private const float RightMargin = 20f;

	private const float TopMargin = 3f;

	// Left limit of the row: the EXP flask, level and EXP bar end near x = 480.
	private const float LeftLimit = 490f;

	private const float RowWidth = 4f * Step + NodeSize;

	private UIWidget root;

	private readonly UIWidget[] row = new UIWidget[5];

	private int laidOutWidth = -1;

	private ItemIconComponent ringIcon;

	public ItemIconComponent RingIcon => ringIcon;

	public float RowScaleNow => (root != null) ? RowScale(root.width) : 1f;

	public static void Apply(Hero3DViewPanel panel)
	{
		if (panel == null || !IsHeroListPanel(panel))
		{
			return;
		}
		SprkHeroInfoLayout layout = panel.GetComponent<SprkHeroInfoLayout>();
		if (layout == null)
		{
			layout = panel.gameObject.AddComponent<SprkHeroInfoLayout>();
			if (!layout.Bind(panel))
			{
				Destroy(layout);
				return;
			}
		}
		layout.Refresh();
		RefreshRing(panel);
	}

	/// <summary>Shows the ring the panel's Hero wears.</summary>
	public static void RefreshRing(Hero3DViewPanel panel)
	{
		SprkHeroInfoLayout layout = (panel != null) ? panel.GetComponent<SprkHeroInfoLayout>() : null;
		if (layout != null)
		{
			layout.ShowRing(panel.CachedHeroInfo);
		}
	}

	private void ShowRing(CachedHeroInfo hero)
	{
		if (ringIcon == null)
		{
			return;
		}
		EquipItemInfo ring = hero?.GetEquipItemInfoByPartIndex(SprkWeddingRing.Slot);
		ItemData data = (ring != null) ? GameRoot.Instance.ItemDataContainer.GetData(ring.ItemIndex) : null;
		if (data != null)
		{
			ringIcon.Open(data, ring, this, hero);
			ringIcon.SetupPartsTypeIcon(EquipPartType.None);
		}
		else
		{
			// It looks like the game's own empty Accessory slot (its grey
			// silhouette sprite); OpenEmpty would add a second, larger frame.
			ringIcon.Open(this, EquipPartType.None, hero);
			ringIcon.SetupPartsTypeIcon(EquipPartType.Accessory);
		}
	}

	public static float RowScale(float rootWidth)
	{
		return Mathf.Clamp((rootWidth - LeftLimit - RightMargin) / RowWidth, 0.1f, 1f);
	}

	private static bool IsHeroListPanel(Hero3DViewPanel panel)
	{
		if (panel.GetComponentInParent<HeroList>() != null)
		{
			return true;
		}
		HeroList[] lists = Resources.FindObjectsOfTypeAll<HeroList>();
		for (int i = 0; i < lists.Length; i++)
		{
			if (lists[i] != null && lists[i].Hero3DViewPanel == panel)
			{
				return true;
			}
		}
		return false;
	}

	private bool Bind(Hero3DViewPanel panel)
	{
		Transform rootTransform = panel.transform.Find("Panel/Root");
		root = (rootTransform != null) ? rootTransform.GetComponent<UIWidget>() : null;
		if (root == null)
		{
			return false;
		}
		for (int i = 0; i < RowWidgets.Length; i++)
		{
			Transform t = rootTransform.Find(RowWidgets[i]);
			row[i] = (t != null) ? t.GetComponent<UIWidget>() : null;
			if (row[i] == null)
			{
				return false;
			}
		}
		Transform costume = row[3].transform.Find("CostumeButton");
		if (costume != null)
		{
			Vector3 p = costume.localPosition;
			costume.localPosition = new Vector3(p.x, 0f, p.z);
		}
		CreateRingSlot(rootTransform.Find("EquipSlotGroup"));
		return true;
	}

	private void Refresh()
	{
		laidOutWidth = -1;
		LayoutRow();
		if (ringIcon != null && !ringIcon.gameObject.activeSelf)
		{
			ringIcon.gameObject.SetActive(true);
		}
	}

	private void LateUpdate()
	{
		LayoutRow();
	}

	private void LayoutRow()
	{
		if (root == null)
		{
			return;
		}
		int width = root.width;
		if (width == laidOutWidth)
		{
			return;
		}
		laidOutWidth = width;
		float s = RowScale(width);
		float half = NodeSize * 0.5f;
		float centerY = -TopMargin - half * s;
		for (int i = 0; i < row.Length; i++)
		{
			UIWidget w = row[i];
			if (w == null)
			{
				continue;
			}
			// i = 4 (zoom) is right-most; each icon to the left is one step further.
			float centerX = -RightMargin - half * s - (row.Length - 1 - i) * Step * s;
			Transform target = root.transform;
			w.leftAnchor.Set(target, 1f, Mathf.RoundToInt(centerX - half));
			w.rightAnchor.Set(target, 1f, Mathf.RoundToInt(centerX + half));
			w.bottomAnchor.Set(target, 1f, Mathf.RoundToInt(centerY - half));
			w.topAnchor.Set(target, 1f, Mathf.RoundToInt(centerY + half));
			w.transform.localScale = new Vector3(s, s, 1f);
			w.ResetAndUpdateAnchors();
		}
	}

	private void CreateRingSlot(Transform group)
	{
		if (group == null)
		{
			return;
		}
		Transform existing = group.Find(RingSlotName);
		GameObject slot = (existing != null) ? existing.gameObject : null;
		if (slot == null)
		{
			slot = new GameObject(RingSlotName);
			slot.layer = group.gameObject.layer;
			slot.transform.SetParent(group, false);
			slot.transform.localScale = new Vector3(0.9f, 0.9f, 1f);
			UIWidget widget = slot.AddComponent<UIWidget>();
			widget.width = 117;
			widget.height = 117;
			UIWidget armor = FindWidget(group, "EquipIcon_Armor");
			widget.depth = (armor != null) ? armor.depth : 56;
			// Same column as EquipIcon_Armor, level with EquipIcon_Tresure (center y 206.5).
			widget.leftAnchor.Set(group, 0f, 0f);
			widget.rightAnchor.Set(group, 0f, 117f);
			widget.bottomAnchor.Set(group, 0.5f, 148f);
			widget.topAnchor.Set(group, 0.5f, 265f);
			// Like the prefab's EquipIcon_* (a new UIRect defaults to OnStart).
			widget.updateAnchors = UIRect.AnchorUpdate.OnUpdate;
			widget.ResetAndUpdateAnchors();
		}
		ringIcon = ItemIconComponent.PrefabAuto.Factory.Create(slot.transform);
		if (ringIcon == null)
		{
			return;
		}
		ringIcon.transform.localPosition = Vector3.zero;
		ringIcon.transform.localRotation = Quaternion.identity;
		ringIcon.transform.localScale = Vector3.one;
		ShowRing(null);
	}

	private static UIWidget FindWidget(Transform parent, string name)
	{
		Transform t = parent.Find(name);
		return (t != null) ? t.GetComponent<UIWidget>() : null;
	}

	void ItemIconComponent.Listener.OnClick(ItemIconComponent itemIconComponent)
	{
		MyHeroManagement management = SceneAutoBehaviour<MyHeroManagement>.instance;
		if (management != null)
		{
			management.SprkOpenRingSlot(itemIconComponent);
		}
	}
}
