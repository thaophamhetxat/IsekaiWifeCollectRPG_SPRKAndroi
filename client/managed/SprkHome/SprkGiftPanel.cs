using System;
using NGame2.NUI;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NWindow;
using NShared;
using NVespa;
using NVespa.NPrefab2;
using NVespa.NSingleton;
using UnityEngine;
using NVespa.NNGUIExtension;
using Math = System.Math;

/// <summary>
/// The right side of the gift screen, made of the game's own friendship screen
/// (NPCRecruitView): its gift list frame with the gauge, the count and the red
/// button, two of its rows (the heart potion of the bag and the gold gift) and its
/// speech bubble. The screen's behaviour is not copied: <see cref="SprkHomeWindow"/>
/// asks the server, this only shows and counts.
/// </summary>
internal sealed class SprkGiftPanel
{
	private const string ViewPrefab = "Resources/Prefab2/Window/NPCRecruit/NPCRecruitView";

	/// <summary>Above the Inn's own widgets of the same UIPanel.</summary>
	private const int Depth = 100;

	/// <summary>The list's middle from the screen's top right corner (1920 x 1080).</summary>
	private static readonly Vector3 Place = new Vector3(-344f, -582f, 0f);

	private sealed class Row
	{
		public GameObject Selected;

		public UILabel Name;

		public UILabel Points;

		public ItemIconComponent Icon;
	}

	private readonly GameObject panel;

	/// <summary>The list's two panels.</summary>
	private readonly UIPanel[] inner;

	private readonly UILabel title;

	private readonly UILabel value;

	private readonly UILabel added;

	private readonly UIProgressBar current;

	private readonly UIProgressBar coming;

	private readonly UILabel count;

	private readonly GameObject bubble;

	private readonly UILabel speech;

	private readonly Row potionRow;

	private readonly Row goldRow;

	private SprkHomeState state;

	/// <summary>The chosen row is the potion.</summary>
	public bool Potion { get; private set; }

	public int Count { get; private set; }

	public int PointsEach => Potion ? state.PotionPoint : state.GiftPoint;

	public bool IsShown => panel.activeSelf;

	/// <summary>Why the chosen gift cannot be given now (a server reason), or null.</summary>
	public string Refusal
	{
		get
		{
			if (state.Point >= state.MaxPoint)
			{
				return "MaxPoint";
			}
			if (Count > 0)
			{
				return null;
			}
			return Potion ? "NoPotion" : (state.GiftsLeft <= 0 ? "NoGifts" : "NoGold");
		}
	}

	public SprkGiftPanel(SprkInnWindow.Kit kit, EventDelegate.Callback give)
	{
		GameObject holder = new GameObject("SprkGiftHolder");
		holder.SetActive(value: false);
		holder.transform.SetParent(kit.Root, worldPositionStays: false);
		try
		{
			// Under an inactive holder the screen's own behaviour never runs.
			Transform view = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>(ViewPrefab), holder.transform, worldPositionStays: false).transform;
			Transform list = SprkInnWindow.Find(view, "Panel/Root/Right/GiveGiftList");
			Transform talk = SprkInnWindow.Find(view, "Panel/Root/Sprite_SpeakBubble");
			Assign(list.gameObject);
			Assign(talk.gameObject);
			panel = new GameObject("SprkGifts");
			panel.layer = kit.Right.gameObject.layer;
			panel.transform.SetParent(kit.Right, worldPositionStays: false);
			panel.SetActive(value: false);
			panel.transform.localPosition = Place;
			list.SetParent(panel.transform, worldPositionStays: false);
			list.localPosition = Vector3.zero;
			Vespa_Unity_GameObject_Extension_Method.ChangeLayerRecursive(panel, kit.Right.gameObject.layer, forceRecursive: true);

			inner = list.GetComponentsInChildren<UIPanel>(includeInactive: true);
			// Widgets of the window's own panel go above the Inn's; those of the
			// list's inner panels are ordered by their panel.
			foreach (UIWidget widget in list.GetComponentsInChildren<UIWidget>(includeInactive: true))
			{
				if (!UnderPanel(widget.transform, list))
				{
					widget.depth += Depth;
				}
			}

			title = Label(list, "Title");
			title.overflowMethod = UILabel.Overflow.ShrinkContent;
			// The ornament would cross the words of this longer title.
			SprkInnWindow.Find(list, "Title/Sprite").gameObject.SetActive(value: false);
			value = Label(list, "Gauge/GaugeValue");
			added = Label(list, "Gauge/AddValue");
			current = SprkInnWindow.Find(list, "Gauge/CurrentGauge").GetComponent<UIProgressBar>();
			coming = SprkInnWindow.Find(list, "Gauge/AddedGauge").GetComponent<UIProgressBar>();
			SprkInnWindow.Find(list, "Label_None").gameObject.SetActive(value: false);

			Transform upper = SprkInnWindow.Find(list, "UpperPanel");
			count = Label(upper, "Count/Input");
			// A number to read, not to type.
			UnityEngine.Object.DestroyImmediate(count.GetComponent<UIInput>());
			UnityEngine.Object.DestroyImmediate(count.GetComponent<BoxCollider>());
			Click(upper, "Count/Minus", () => Set(Count - 1));
			Click(upper, "Count/Plus", () => Set(Count + 1));
			Click(upper, "Count/MaxButton", () => Set(Maximum()));
			SprkHome.Caption(Label(upper, "Count/MaxButton/Label"), "Tối đa");
			SprkInnWindow.Remove(upper, "OpenRewardListButton");
			Transform button = SprkInnWindow.Find(upper, "GiveGiftButton");
			button.localPosition = new Vector3(0f, button.localPosition.y, 0f);
			Click(upper, "GiveGiftButton", give);
			SprkHome.Caption(Label(upper, "GiveGiftButton/Label"), "Tặng quà");

			Transform grid = SprkInnWindow.Find(list, "Panel/GridRoot/Grid");
			potionRow = AddRow(grid, 0, () => Choose(potion: true));
			goldRow = AddRow(grid, 1, () => Choose(potion: false));
			ItemData item = GameRoot.Instance.ItemDataContainer.GetData(HeartPotion);
			potionRow.Name.text = item != null ? item.Name : "Lọ hồng hảo cảm";
			if (item != null)
			{
				Transform at = SprkInnWindow.Find(potionRow.Selected.transform.parent, "ItemIconPosition");
				potionRow.Icon = ItemIconComponent.PrefabAuto.Factory.Create(at);
				potionRow.Icon.Open(item);
				Vespa_Unity_Transform_Extension_Method.ResetLocalTM(potionRow.Icon.transform);
			}
			GoldIcon(SprkInnWindow.Find(goldRow.Selected.transform.parent, "ItemIconPosition"), kit);

			talk.SetParent(kit.Root, worldPositionStays: false);
			foreach (UIRect rect in talk.GetComponentsInChildren<UIRect>(includeInactive: true))
			{
				if (rect.transform == talk)
				{
					rect.SetAnchor((Transform)null);
				}
			}
			talk.localPosition = new Vector3(0f, -368f, 0f);
			foreach (UIWidget widget in talk.GetComponentsInChildren<UIWidget>(includeInactive: true))
			{
				widget.depth += Depth;
			}
			Vespa_Unity_GameObject_Extension_Method.ChangeLayerRecursive(talk.gameObject, kit.Root.gameObject.layer, forceRecursive: true);
			bubble = talk.gameObject;
			bubble.SetActive(value: false);
			speech = Label(talk, "Label_Speak");
			speech.overflowMethod = UILabel.Overflow.ShrinkContent;
		}
		finally
		{
			UnityEngine.Object.DestroyImmediate(holder);
		}
	}

	/// <summary>Server home.rs HEART_POTION.</summary>
	private const int HeartPotion = 43094;

	private static void Assign(GameObject go)
	{
		foreach (AtlasAssignerBase assigner in go.GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
		{
			try
			{
				assigner.Assign();
			}
			catch (Exception ex)
			{
				Debug.LogWarning("SPRK gifts: atlas " + assigner.name + ": " + ex.Message);
			}
		}
	}

	private static bool UnderPanel(Transform t, Transform root)
	{
		for (; t != null && t != root; t = t.parent)
		{
			if (t.GetComponent<UIPanel>() != null)
			{
				return true;
			}
		}
		return false;
	}

	private static UILabel Label(Transform parent, string path)
	{
		UILabel label = SprkInnWindow.Find(parent, path).GetComponent<UILabel>();
		SprkInnWindow.Unlocalize(label);
		return label;
	}

	private static void Click(Transform parent, string path, EventDelegate.Callback action)
	{
		SprkInnWindow.OnClick(SprkInnWindow.Find(parent, path).GetComponent<UIButton>(), action);
	}

	/// <summary>One of the friendship screen's gift rows.</summary>
	private static Row AddRow(Transform grid, int place, EventDelegate.Callback choose)
	{
		GameObject go = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>(NPCFriendshipItemComponent.PrefabPath), grid, worldPositionStays: false);
		go.name = "SprkGift" + place;
		Assign(go);
		NPCFriendshipItemComponent component = go.GetComponent<NPCFriendshipItemComponent>();
		Row row = new Row
		{
			Name = component.ItemNameLabel,
			Points = component.AddFriendshipPointLabel,
			Selected = component.SelectedSprtie.gameObject
		};
		component.RestrictionLabel.gameObject.SetActive(value: false);
		UnityEngine.Object.DestroyImmediate(component);
		foreach (UITooltipTrigger tooltip in go.GetComponentsInChildren<UITooltipTrigger>(includeInactive: true))
		{
			UnityEngine.Object.DestroyImmediate(tooltip);
		}
		foreach (UIDragScrollView drag in go.GetComponentsInChildren<UIDragScrollView>(includeInactive: true))
		{
			UnityEngine.Object.DestroyImmediate(drag);
		}
		SprkInnWindow.Unlocalize(row.Name);
		SprkInnWindow.Unlocalize(row.Points);
		row.Name.overflowMethod = UILabel.Overflow.ShrinkContent;
		row.Points.overflowMethod = UILabel.Overflow.ShrinkContent;
		go.transform.localPosition = new Vector3(0f, -130f * place, 0f);
		Vespa_Unity_GameObject_Extension_Method.ChangeLayerRecursive(go, grid.gameObject.layer, forceRecursive: true);
		go.SetActive(value: true);
		UIButton button = go.GetComponent<UIButton>();
		SprkInnWindow.OnClick(button, choose);
		// The prefab's row does not take touches until the friendship screen says so.
		button.enabled = true;
		go.GetComponent<BoxCollider>().enabled = true;
		row.Selected.SetActive(value: false);
		return row;
	}

	/// <summary>The gold picture of the window's Gold box.</summary>
	private static void GoldIcon(Transform at, SprkInnWindow.Kit kit)
	{
		UISprite source = SprkInnWindow.Find(kit.Right, "WidgetGold/Sprite_GoldIcon").GetComponent<UISprite>();
		UISprite icon = NGUITools.AddChild<UISprite>(at.gameObject);
		icon.atlas = source.atlas;
		icon.spriteName = source.spriteName;
		icon.depth = at.GetComponent<UIWidget>().depth + 1;
		icon.width = 150;
		icon.height = 150;
	}

	// ---- Showing ------------------------------------------------------------

	public void Show(bool show)
	{
		panel.SetActive(show);
		// The game moves a window's own panel when it opens it; the list's two
		// panels stay above it (the buttons' one on top).
		// Asked now: the panel found while the window is still being built is not the one that draws it.
		UIPanel window = panel.GetComponentInParent<UIPanel>();
		foreach (UIPanel part in inner)
		{
			part.depth = window.depth + (part.name == "UpperPanel" ? 2 : 1);
		}
		if (!show)
		{
			bubble.SetActive(value: false);
		}
	}

	/// <summary>Shows a reply. <paramref name="reset"/>: the screen has just opened,
	/// the potion is chosen when there is one.</summary>
	public void Fill(SprkHomeState reply, bool reset)
	{
		state = reply;
		if (reset)
		{
			Potion = reply.Potions > 0;
			Count = 1;
		}
		title.text = "Độ thân hữu · " + reply.LevelText;
		potionRow.Points.text = "+" + SprkInnWindow.Dots(reply.PotionPoint) + " độ thân hữu  ·  Có " + reply.Potions;
		potionRow.Icon?.SetItemCount(reply.Potions);
		goldRow.Name.text = "Quà vàng (" + SprkInnWindow.Dots(reply.GiftGold) + ")";
		goldRow.Points.text = "+" + reply.GiftPoint + " độ thân hữu  ·  Còn " + reply.GiftsLeft + "/" + reply.GiftsPerDay + " lượt";
		Set(Count);
	}

	/// <summary>The most of the chosen gift that is held (or affordable today) and
	/// still adds points; the last one may give more than is missing.</summary>
	private int Maximum()
	{
		long held = Potion ? state.Potions : state.GiftsLeft;
		if (!Potion && state.GiftGold > 0)
		{
			held = Math.Min(held, GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.UserManager.Gold / state.GiftGold);
		}
		int needed = PointsEach > 0 ? (Math.Max(0, state.MaxPoint - state.Point) + PointsEach - 1) / PointsEach : 0;
		return (int)Math.Max(0L, Math.Min(held, needed));
	}

	private void Choose(bool potion)
	{
		Potion = potion;
		Set(1);
	}

	private void Set(int wanted)
	{
		int most = Maximum();
		Count = Math.Min(Math.Max(wanted, 1), most);
		count.text = Count.ToString();
		potionRow.Selected.SetActive(Potion);
		goldRow.Selected.SetActive(!Potion);
		int gain = Math.Min(Count * PointsEach, Math.Max(0, state.MaxPoint - state.Point));
		current.value = (float)state.Point / state.MaxPoint;
		coming.value = (float)(state.Point + gain) / state.MaxPoint;
		value.text = state.Point + " / " + state.MaxPoint;
		added.text = gain > 0 ? "+" + gain : "";
	}

	/// <summary>The Hero's line, in the friendship screen's bubble.</summary>
	public void Speak(string line)
	{
		bubble.SetActive(value: true);
		speech.text = line;
		TweenAlpha fade = bubble.GetComponent<TweenAlpha>();
		if (fade != null)
		{
			fade.ResetToBeginning();
			fade.PlayForward();
			fade.SetOnFinished(delegate
			{
				bubble.SetActive(value: false);
			});
		}
	}
}
