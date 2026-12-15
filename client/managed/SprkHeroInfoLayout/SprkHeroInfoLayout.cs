using System.Collections.Generic;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NShared;
using NVespa.NSingleton;
using UnityEngine;

// Hero information screen (HeroList) layout, phase 1:
// - the Profile, Equip storage, Party preset and Costume icons join the zoom
//   button in one row at the top right (zoom stays at the end);
// - the left column reads Weapon, Armor, Helmet, Ring from the top, each slot level
//   with the right column's slot in the same row (Treasure first). The ring slot shows
//   the worn ring, else the grey Accessory silhouette; a tap lists the rings.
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

	/// <summary>The empty ring slot, built like the game's empty Helmet/Armor slots
	/// (PartsTypeIconSubComponent): the Common_Slot frame and, in place of the grey
	/// silhouette, the diamond ring silhouette (SprkRingEmpty.png: white, transparent
	/// around it, cropped to the ring) drawn at the Helmet silhouette's size and grey.</summary>
	private GameObject ringEmpty;

	/// <summary>Sizes of an empty slot's frame and silhouette area, as a part of the slot
	/// widget (measured on the game's empty Helmet slot: Sprite_Slot, Sprite_Icon).</summary>
	private const float EmptyFrameScale = 1.197f;

	private const float EmptyIconScale = 1.111f;

	/// <summary>The part of the silhouette area the Helmet silhouette's drawing fills:
	/// at 1280x720 it is 59 of the 79 px frame, centred; the ring picture (cropped to
	/// the ring) drawn at 0.81 of the area is as tall. Automation may change it.</summary>
	internal static float EmptyIconFill = 0.81f;

	/// <summary>The Helmet silhouette's grey (104,107,109), opaque over the frame's
	/// inside (42,54,61), as measured on screen. Automation may change it.</summary>
	internal static Color EmptyIconColor = new Color32(104, 107, 109, 255);

	private static Texture2D ringEmptyPicture;

	private const string RingEmptyResource = "SprkHeroInfoLayout.SprkRingEmpty.png";

	/// <summary>Automation only: the empty slot's picture is shown.</summary>
	public bool RingEmptyShown => ringEmpty != null && ringEmpty.activeSelf;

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
			// The game's own empty slot (OpenEmpty would add a second, larger
			// frame), under the grey ring picture; the Accessory silhouette stays
			// as the fallback when the picture cannot be read.
			ringIcon.Open(this, EquipPartType.None, hero);
			ringIcon.SetupPartsTypeIcon(EquipPartType.Accessory);
		}
		ShowRingEmpty(data == null);
	}

	private void ShowRingEmpty(bool show)
	{
		if (!show)
		{
			if (ringEmpty != null)
			{
				ringEmpty.SetActive(false);
			}
			return;
		}
		UIWidget slot = ringIcon.transform.parent != null ? ringIcon.transform.parent.GetComponent<UIWidget>() : null;
		if (ringEmpty == null)
		{
			Texture2D picture = RingEmptyPicture();
			if (picture == null || slot == null)
			{
				return;
			}
			// A sibling of the pooled icon, so the icon goes back to its pool unchanged.
			ringEmpty = NGUITools.AddChild(slot.gameObject);
			ringEmpty.name = "SprkRingEmpty";
			UISprite frame = NGUITools.AddChild<UISprite>(ringEmpty);
			frame.name = "Sprite_Slot";
			if (!CopySlotFrame(frame))
			{
				frame.enabled = false;
			}
			UITexture icon = NGUITools.AddChild<UITexture>(ringEmpty);
			icon.name = "Sprite_Icon";
			icon.mainTexture = picture;
		}
		int depth = 0;
		foreach (UIWidget w in ringIcon.GetComponentsInChildren<UIWidget>(includeInactive: false))
		{
			depth = Mathf.Max(depth, w.depth);
		}
		// Square, at the sizes of the other empty slots in the column.
		int frameSize = Mathf.RoundToInt(slot.width * EmptyFrameScale);
		int iconSize = Mathf.RoundToInt(slot.width * EmptyIconScale * EmptyIconFill);
		UISprite slotFrame = ringEmpty.transform.Find("Sprite_Slot").GetComponent<UISprite>();
		slotFrame.width = frameSize;
		slotFrame.height = frameSize;
		slotFrame.depth = depth + 1;
		UITexture slotIcon = ringEmpty.transform.Find("Sprite_Icon").GetComponent<UITexture>();
		slotIcon.width = iconSize;
		slotIcon.height = iconSize;
		slotIcon.depth = depth + 2;
		slotIcon.color = EmptyIconColor;
		ringEmpty.SetActive(true);
		ringIcon.SetupPartsTypeIcon(EquipPartType.None);
	}

	/// <summary>The empty slot frame of the game: the Sprite_Slot of the
	/// PartsTypeIconSubComponent prefab the empty Helmet/Armor slots use, copied so
	/// it is drawn the same way (another loaded Common_Slot may be drawn another way).</summary>
	private static bool CopySlotFrame(UISprite frame)
	{
		UISprite model = PartsTypeSlotFrame();
		FrameSource = (model != null) ? "prefab" : null;
		if (model == null)
		{
			// The prefab's atlas is assigned on its instances: an empty Helmet/Armor
			// slot's frame then, else any loaded Common_Slot.
			foreach (UISprite s in Resources.FindObjectsOfTypeAll<UISprite>())
			{
				if (s != null && s.spriteName == "Common_Slot" && s.atlas != null && (model == null || s.GetComponentInParent<NGame2.NUI.NComponent2.NItemIconSub.PartsTypeIconSubComponent>() != null))
				{
					model = s;
					FrameSource = (s.GetComponentInParent<NGame2.NUI.NComponent2.NItemIconSub.PartsTypeIconSubComponent>() != null) ? "parts-type slot" : "Common_Slot";
					if (FrameSource == "parts-type slot")
					{
						break;
					}
				}
			}
		}
		if (model != null)
		{
			frame.atlas = model.atlas;
			frame.type = model.type;
			frame.centerType = model.centerType;
			frame.flip = model.flip;
			frame.color = model.color;
			frame.fillDirection = model.fillDirection;
		}
		else
		{
			foreach (UIAtlas atlas in Resources.FindObjectsOfTypeAll<UIAtlas>())
			{
				if (atlas != null && atlas.name == "Common" && atlas.GetSprite("Common_Slot") != null)
				{
					frame.atlas = atlas;
					frame.type = UIBasicSprite.Type.Sliced;
					break;
				}
			}
		}
		if (frame.atlas == null)
		{
			return false;
		}
		frame.spriteName = "Common_Slot";
		return true;
	}

	/// <summary>Automation only: where the empty ring frame's look was copied from.</summary>
	internal static string FrameSource;

	private static UISprite PartsTypeSlotFrame()
	{
		GameObject prefab = NGame2.NUI.NComponent2.NItemIconSub.PartsTypeIconSubComponent.PrefabAuto.Value?.LoadGo;
		if (prefab == null)
		{
			return null;
		}
		foreach (UISprite s in prefab.GetComponentsInChildren<UISprite>(includeInactive: true))
		{
			if (s.name == "Sprite_Slot" && s.atlas != null)
			{
				return s;
			}
		}
		return null;
	}

	private static Texture2D RingEmptyPicture()
	{
		if (ringEmptyPicture == null)
		{
			byte[] bytes = SprkEmbeddedResources.Read(typeof(SprkHeroInfoLayout).Assembly, RingEmptyResource);
			if (bytes == null)
			{
				Debug.LogWarning("SPRK: ring slot picture missing: " + RingEmptyResource);
				return null;
			}
			Texture2D picture = new Texture2D(2, 2, TextureFormat.RGBA32, mipChain: false);
			picture.wrapMode = TextureWrapMode.Clamp;
			picture.LoadImage(bytes, markNonReadable: true);
			ringEmptyPicture = picture;
		}
		return ringEmptyPicture;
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
		Transform group = rootTransform.Find("EquipSlotGroup");
		CreateRingSlot(group);
		ReorderColumn(panel, group);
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

	/// <summary>The slots of the ring's column, top to bottom: Weapon, Armor, the other
	/// one (Helmet), Ring. Null when the prefab is not as expected.</summary>
	public static List<UIWidget> Column(Hero3DViewPanel panel, Transform group)
	{
		UIWidget ring = (group != null) ? FindWidget(group, RingSlotName) : null;
		if (ring == null || panel.EquipImpl == null || panel.EquipImpl.EquipIconParents == null)
		{
			return null;
		}
		float x = Center(ring, group).x;
		List<KeyValuePair<int, UIWidget>> found = new List<KeyValuePair<int, UIWidget>>();
		foreach (Hero3DViewEquipImpl.EquipIconRootInfo info in panel.EquipImpl.EquipIconParents)
		{
			UIWidget w = (info != null && info.Root != null && info.Root.parent == group) ? info.Root.GetComponent<UIWidget>() : null;
			if (w != null && Mathf.Abs(Center(w, group).x - x) < 2f)
			{
				found.Add(new KeyValuePair<int, UIWidget>((info.PartType == EquipPartType.Weapon) ? 0 : ((info.PartType == EquipPartType.Armor) ? 1 : 2), w));
			}
		}
		if (found.Count != 3)
		{
			return null;
		}
		found.Sort((a, b) => a.Key.CompareTo(b.Key));
		List<UIWidget> column = new List<UIWidget>();
		foreach (KeyValuePair<int, UIWidget> pair in found)
		{
			column.Add(pair.Value);
		}
		column.Add(ring);
		return column;
	}

	/// <summary>Center of a widget in the group's space.</summary>
	public static Vector3 Center(UIWidget w, Transform group)
	{
		Vector3[] c = w.worldCorners;
		return group.InverseTransformPoint((c[0] + c[2]) * 0.5f);
	}

	/// <summary>The right column's slots (Treasure's column), top to bottom: the rows the
	/// left column lines up with. Null when the prefab is not as expected.</summary>
	public static List<UIWidget> RightColumn(Hero3DViewPanel panel, Transform group)
	{
		if (group == null || panel.EquipImpl == null || panel.EquipImpl.EquipIconParents == null)
		{
			return null;
		}
		UIWidget treasure = null;
		foreach (Hero3DViewEquipImpl.EquipIconRootInfo info in panel.EquipImpl.EquipIconParents)
		{
			if (info != null && info.PartType == EquipPartType.Treasure && info.Root != null && info.Root.parent == group)
			{
				treasure = info.Root.GetComponent<UIWidget>();
			}
		}
		if (treasure == null)
		{
			return null;
		}
		float x = Center(treasure, group).x;
		float y = Center(treasure, group).y;
		List<UIWidget> right = new List<UIWidget>();
		foreach (Hero3DViewEquipImpl.EquipIconRootInfo info in panel.EquipImpl.EquipIconParents)
		{
			UIWidget w = (info != null && info.Root != null && info.Root.parent == group) ? info.Root.GetComponent<UIWidget>() : null;
			// From Treasure down (the rune button above it is not a row).
			if (w != null && !right.Contains(w) && Mathf.Abs(Center(w, group).x - x) < 2f && Center(w, group).y <= y + 1f)
			{
				right.Add(w);
			}
		}
		right.Sort((a, b) => Center(b, group).y.CompareTo(Center(a, group).y));
		return right;
	}

	/// <summary>Moves the column's slots, by their vertical anchor offsets, level with the right
	/// column's rows in the new order (evenly spaced over the old column if the right column
	/// has fewer than four slots).</summary>
	private static void ReorderColumn(Hero3DViewPanel panel, Transform group)
	{
		if (group == null)
		{
			return;
		}
		UIRect groupRect = group.GetComponent<UIRect>();
		if (groupRect != null)
		{
			groupRect.ResetAndUpdateAnchors();
		}
		foreach (Transform child in group)
		{
			UIWidget w = child.GetComponent<UIWidget>();
			if (w != null)
			{
				w.ResetAndUpdateAnchors();
			}
		}
		List<UIWidget> column = Column(panel, group);
		if (column == null)
		{
			return;
		}
		float top = float.MinValue;
		float bottom = float.MaxValue;
		foreach (UIWidget w in column)
		{
			float y = Center(w, group).y;
			top = Mathf.Max(top, y);
			bottom = Mathf.Min(bottom, y);
		}
		float step = (top - bottom) / (column.Count - 1);
		float[] targets = new float[column.Count];
		List<UIWidget> right = RightColumn(panel, group);
		for (int i = 0; i < column.Count; i++)
		{
			targets[i] = (right != null && right.Count >= column.Count) ? Center(right[i], group).y : (top - i * step);
		}
		// A slot may be anchored to another one: measure again after each pass.
		for (int pass = 0; pass < 4; pass++)
		{
			bool moved = false;
			for (int i = 0; i < column.Count; i++)
			{
				UIWidget w = column[i];
				float d = targets[i] - Center(w, group).y;
				if (Mathf.Abs(d) < 0.5f)
				{
					continue;
				}
				moved = true;
				int shift = Mathf.RoundToInt(d);
				if (w.bottomAnchor.target != null || w.topAnchor.target != null)
				{
					if (w.bottomAnchor.target != null)
					{
						w.bottomAnchor.absolute += shift;
					}
					if (w.topAnchor.target != null)
					{
						w.topAnchor.absolute += shift;
					}
				}
				else
				{
					w.transform.localPosition += new Vector3(0f, d, 0f);
				}
				foreach (UIWidget other in column)
				{
					other.ResetAndUpdateAnchors();
				}
			}
			if (!moved)
			{
				break;
			}
		}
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
