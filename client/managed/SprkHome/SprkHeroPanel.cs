using System;
using System.Collections.Generic;
using System.Reflection;
using NGame2;
using NGame2.N3D;
using NGame2.NAccount;
using NGame2.NUI;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NGameAsset.NSound;
using NShared;
using NVespa;
using NVespa.NNGUIExtension;
using NVespa.NPrefab2;
using NVespa.NSingleton;
using NVespa.NTask.NRuntime;
using UnityEngine;

/// <summary>The list frame with its pink title and blue button: a scrolling grid of
/// Hero portraits, one of them chosen.</summary>
internal sealed class SprkHeroPanel : HeroPortraitComponent.Listener
{
	internal sealed class Entry
	{
		public CachedHeroInfo Hero;

		/// <summary>A second line under the name, or null.</summary>
		public string Line;

		/// <summary>The strip across the portrait, or null.</summary>
		public string Tag;

		/// <summary>Only the portrait: no name or line under it.</summary>
		public bool PortraitOnly;
	}

	private sealed class Cell
	{
		public HeroPortraitComponent Portrait;

		public GameObject Root;

		public GameObject Mark;

		public int Hero;
	}

	private const int Columns = 3;

	/// <summary>The frame's upper edge and the list's, below the screen's.</summary>
	private const float FrameTop = -130f;

	private const float ListTop = -236f;

	private static readonly Color Gold = new Color32(0xFF, 0xC8, 0x20, 0xFF);

	public readonly GameObject Root;

	public readonly UIButton Button;

	private readonly UIScrollView scroll;

	private readonly UIPanel panel;

	private readonly UISprite border;

	private readonly GameObject tagTemplate;

	private readonly UILabel title;

	private readonly Action<int> onChoose;

	private readonly List<Cell> cells = new List<Cell>();

	private float listHeight;

	public int Chosen { get; private set; }

	/// <summary>A portrait the player touched (after it is chosen), or null.</summary>
	public Action<int> OnTouch;

	public bool IsShown => Root.activeSelf;

	public SprkHeroPanel(SprkInnWindow.Kit kit, string name, Action<int> onChoose, EventDelegate.Callback onButton)
	{
		this.onChoose = onChoose;
		tagTemplate = kit.Tag;
		Root = new GameObject(name);
		Root.transform.SetParent(kit.Right, worldPositionStays: false);
		Root.transform.localPosition = new Vector3(-320f, 0f, 0f);
		SprkInnWindow.Place(kit.Frame, Root.transform, 0f, 0f);
		border = kit.Frame.GetComponent<UISprite>();
		SprkInnWindow.Place(kit.Title, Root.transform, 0f, -188f);
		title = kit.Title.GetComponentInChildren<UILabel>(includeInactive: true);
		Button = SprkInnWindow.BlueButton(kit.Blue, Root.transform, "Button_Home_confirm", "", 0f, 0f, 566, 71, onButton);

		GameObject view = new GameObject("ScrollView");
		view.transform.SetParent(Root.transform, worldPositionStays: false);
		panel = view.AddComponent<UIPanel>();
		panel.depth = 20;
		panel.clipping = UIDrawCall.Clipping.SoftClip;
		panel.clipSoftness = new Vector2(4f, 8f);
		scroll = view.AddComponent<UIScrollView>();
		// Not Movement.Vertical: UIScrollView.Awake runs when the panel is first shown and would make it horizontal.
		scroll.movement = UIScrollView.Movement.Custom;
		scroll.customMovement = new Vector2(0f, 1f);
		scroll.dragEffect = UIScrollView.DragEffect.MomentumAndSpring;
		scroll.disableDragIfFits = true;
		scroll.contentPivot = UIWidget.Pivot.Top;
		Resize(520, 404);
		Root.SetActive(value: false);
	}

	/// <summary>The frame's height and the part of it the list takes; the rest, below
	/// the list, is free.</summary>
	public void Resize(int height, int list)
	{
		listHeight = list;
		border.transform.localPosition = new Vector3(0f, FrameTop - height / 2f, 0f);
		border.width = 560;
		border.height = height;
		foreach (Transform child in border.transform)
		{
			UISprite sprite = child.GetComponent<UISprite>();
			if (sprite != null && sprite.spriteName == "box_popup_subframe")
			{
				sprite.width = 546;
				sprite.height = height - 12;
			}
			else if (child.localPosition.y < 0f)
			{
				child.localPosition = new Vector3(child.localPosition.x, 36f - height / 2f, 0f);
			}
		}
		Button.transform.localPosition = new Vector3(0f, FrameTop - height - 50f, 0f);
		SpringPanel spring = scroll.GetComponent<SpringPanel>();
		if (spring != null)
		{
			spring.enabled = false;
		}
		scroll.transform.localPosition = new Vector3(0f, ListTop - list / 2f, 0f);
		panel.clipOffset = Vector2.zero;
		panel.baseClipRegion = new Vector4(0f, 0f, 530f, list);
	}

	public void Name(string text, string button)
	{
		SprkHome.Caption(title, text, 36);
		Button.GetComponentInChildren<UILabel>(includeInactive: true).text = button;
	}

	public void Show(bool show)
	{
		Root.SetActive(show);
		if (!show)
		{
			Clear();
		}
	}

	public void Fill(IList<Entry> entries, int chosen, float rowHeight = 198f)
	{
		Clear();
		for (int i = 0; i < entries.Count; i++)
		{
			cells.Add(AddCell(entries[i], i, rowHeight));
		}
		Choose(chosen);
		scroll.InvalidateBounds();
		scroll.ResetPosition();
	}

	private Cell AddCell(Entry entry, int index, float rowHeight)
	{
		CachedHeroInfo hero = entry.Hero;
		Cell cell = new Cell { Hero = hero.HeroIndex, Root = new GameObject("Hero_" + hero.HeroIndex) };
		Transform t = cell.Root.transform;
		t.SetParent(scroll.transform, worldPositionStays: false);
		t.localPosition = new Vector3((index % Columns - (Columns - 1) / 2f) * 174f, listHeight / 2f - 80f - index / Columns * rowHeight, 0f);
		cell.Portrait = HeroPortraitComponent.SmallPrefabAuto.Factory.Create(t);
		cell.Portrait.transform.localPosition = Vector3.zero;
		cell.Portrait.transform.localScale = Vector3.one * 0.74f;
		cell.Portrait.Open(hero, this, null, HeroPortraitComponent.EPortraitMode.Icon);
		UIDragScrollView drag = cell.Portrait.GetComponent<UIDragScrollView>();
		if (drag != null)
		{
			drag.scrollView = scroll;
		}

		if (!entry.PortraitOnly)
		{
			AddLine(cell.Root, "Name", GameRoot.Instance.CreatureDataContainer.GetData(hero.HeroIndex)?.Name ?? "", -97f, 26);
		}
		if (entry.Line != null && !entry.PortraitOnly)
		{
			AddLine(cell.Root, "Line", entry.Line, -127f, 20);
		}

		// The kit's selection frame, in gold, around the chosen portrait.
		UISprite mark = NGUITools.AddChild<UISprite>(cell.Root);
		mark.name = "Chosen";
		mark.atlas = border.atlas;
		mark.spriteName = "Common_Select_Frame";
		mark.type = UIBasicSprite.Type.Sliced;
		mark.centerType = UIBasicSprite.AdvancedType.Invisible;
		mark.depth = 400;
		mark.width = 168;
		mark.height = 168;
		mark.color = Gold;
		cell.Mark = mark.gameObject;

		if (entry.Tag != null)
		{
			GameObject tag = UnityEngine.Object.Instantiate(tagTemplate, t, worldPositionStays: false);
			tag.name = "HomeTag";
			tag.SetActive(value: true);
			tag.transform.localPosition = new Vector3(0f, -40f, 0f);
			UISprite strip = tag.GetComponent<UISprite>();
			strip.width = 158;
			strip.height = 34;
			strip.depth = 420;
			UILabel text = tag.GetComponentInChildren<UILabel>(includeInactive: true);
			text.SetAnchor((Transform)null);
			text.transform.localPosition = Vector3.zero;
			text.width = 154;
			text.height = 32;
			text.depth = 421;
			SprkHome.Caption(text, entry.Tag, 24);
		}
		Vespa_Unity_GameObject_Extension_Method.ChangeLayerRecursive(cell.Root, Root.layer, forceRecursive: true);
		return cell;
	}

	private static void AddLine(GameObject cell, string name, string text, float y, int size)
	{
		UILabel label = NGUITools.AddChild<UILabel>(cell);
		label.name = name;
		label.depth = 130;
		label.overflowMethod = UILabel.Overflow.ShrinkContent;
		label.width = 158;
		label.height = size + 8;
		label.transform.localPosition = new Vector3(0f, y, 0f);
		SprkHome.Caption(label, text, size);
	}

	public void Clear()
	{
		foreach (Cell cell in cells)
		{
			if (cell.Portrait != null)
			{
				cell.Portrait.SetSelection(select: false);
				cell.Portrait.Close();
				cell.Portrait.transform.localScale = Vector3.one;
				FactoryBase.ReleaseComponent(cell.Portrait);
			}
			if (cell.Root != null)
			{
				UnityEngine.Object.Destroy(cell.Root);
			}
		}
		cells.Clear();
	}

	public void Choose(int hero)
	{
		Chosen = hero;
		foreach (Cell cell in cells)
		{
			bool selected = cell.Hero == hero;
			cell.Portrait.SetSelection(selected);
			cell.Mark.SetActive(selected);
		}
		onChoose(hero);
	}

	void HeroPortraitComponent.Listener.OnClick(HeroPortraitComponent portrait)
	{
		if (portrait.HeroInfo != null)
		{
			Choose(portrait.HeroInfo.HeroIndex);
			OnTouch?.Invoke(portrait.HeroInfo.HeroIndex);
		}
	}

	void HeroPortraitComponent.Listener.OnViewInfo(HeroPortraitComponent heroPortrait, bool isMine)
	{
	}

	void HeroPortraitComponent.Listener.OnLongClick(HeroPortraitComponent heroPortrait, CachedHeroInfo heroInfo)
	{
	}

	void HeroPortraitComponent.Listener.OnClickHeroNotify(HeroNotifyComponent.ENotifyInfo notifyInfo, CachedHeroInfo heroInfo)
	{
	}
}
