using System;
using System.Collections.Generic;
using System.Reflection;
using NGame2;
using NGame2.N3D;
using NGame2.NAccount;
using NGame2.NUI;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NComponent2.NPayShop;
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

/// <summary>
/// A window made of the Inn's (HeroInnView): the Hero, the dialogue box and name
/// plate, the Exit button, the Gold/Heart boxes, the red buttons, the list frame
/// with its pink title and the blue button all are the Inn's own objects, which
/// <see cref="Layout"/> arranges anew. The Inn's behaviour is removed, so nothing
/// here talks to the Inn's server calls.
/// </summary>
public abstract class SprkInnWindow : HeroRecruitView, IUserObserver<UserManager.UserStatInfo>, IUserObserver
{
	/// <summary>The Inn's objects a window is arranged from.</summary>
	internal sealed class Kit
	{
		public Transform Root;

		public Transform Left;

		public Transform Right;

		public Transform Bottom;

		/// <summary>The Kinship bar and the red buttons.</summary>
		public Transform Actions;

		public Transform Blue;

		public Transform Frame;

		public Transform Title;

		public GameObject Tag;

		public UILabel Friendship;

		public UISprite FriendshipBar;
	}

	private const string InnPrefab = "Resources/Prefab2/Window/FullScene/HeroInnView";

	/// <summary>The Shop's (PayShop) category button, the left column's model.</summary>
	private const string MenuPrefab = "Resources/Prefab2/Component/PayShop2/PayShopCategoryComponent";

	/// <summary>The left column's button: frame, text box, and how far above the
	/// window's other objects (depth 16-19) its pictures are drawn.</summary>
	internal const int MenuWidth = 440;

	internal const int MenuHeight = 92;

	internal const int MenuTextWidth = 300;

	private const int MenuDepth = 20;

	[NonSerialized]
	private UILabel gold;

	[NonSerialized]
	private UILabel heart;

	[NonSerialized]
	protected UILabel heroName;

	private string lastLine;

	internal SprkHomeBackground Background { get; } = new SprkHomeBackground();

	/// <summary>A window made of a copy of the Inn's.</summary>
	internal static T Build<T>() where T : SprkInnWindow
	{
		GameObject source = VespaResource.Load<GameObject>(InnPrefab);
		LayerInfo layer = GameUIRoot.instance.GetLayerInfo(GameUIRoot.ELayerType.UI);
		// Under an inactive holder nothing of the copy runs until the Inn's behaviour is gone.
		GameObject holder = new GameObject("SprkInnHolder");
		holder.SetActive(value: false);
		holder.transform.SetParent(GameUIRoot.instance.ContentsGroup.transform, worldPositionStays: false);
		try
		{
			GameObject root = UnityEngine.Object.Instantiate(source, holder.transform, worldPositionStays: false);
			root.name = typeof(T).Name;
			T window = root.AddComponent<T>();
			window.Arrange(root.GetComponent<HeroInnView>());
			Vespa_Unity_GameObject_Extension_Method.ChangeLayerRecursive(root, layer.Camera.gameObject.layer, forceRecursive: true);
			root.SetActive(value: false);
			root.transform.SetParent(GameUIRoot.instance.ContentsGroup.transform, worldPositionStays: false);
			return window;
		}
		finally
		{
			UnityEngine.Object.Destroy(holder);
		}
	}

	/// <summary>Arranges the Inn's objects; the blue button is only a template.</summary>
	internal abstract void Layout(Kit kit);

	/// <summary>The Exit button.</summary>
	protected virtual void OnClickExit()
	{
		OnClickClose();
	}

	private void Arrange(HeroInnView inn)
	{
		// The window settings and the Hero's root and speech label.
		for (Type type = typeof(HeroRecruitView); type != null && type != typeof(MonoBehaviour); type = type.BaseType)
		{
			foreach (FieldInfo field in type.GetFields(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly))
			{
				if (!field.IsInitOnly && !field.IsNotSerialized)
				{
					field.SetValue(this, field.GetValue(inn));
				}
			}
		}
		foreach (AtlasAssignerBase assigner in GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
		{
			try
			{
				assigner.Assign();
			}
			catch (Exception ex)
			{
				Debug.LogWarning("SPRK home: atlas " + assigner.name + ": " + ex.Message);
			}
		}

		Kit kit = new Kit();
		Transform root = kit.Root = inn.WindowRoot;
		Transform left = kit.Left = Find(root, "TopLeftAnchor");
		Transform right = kit.Right = Find(root, "WidgetFriendly/RightTopAnchor");
		Transform bottom = kit.Bottom = Find(root, "WidgetFriendly/BottomAnchor");
		Transform actions = kit.Actions = Find(bottom, "Widget");
		gold = inn.GoldValueLabel;
		heart = inn.FriendshipValueLabel;
		heroName = inn.HeroNameLabel;
		kit.Friendship = inn.Label_FriendlyProgress;
		kit.FriendshipBar = inn.Sprite_FriendlyGauge;
		UIButton close = inn.CloseButton != null ? inn.CloseButton : Find(root, "TopAnchor/Button_CloseNormal").GetComponent<UIButton>();

		Unlocalize(HeroChatLabel);
		Unlocalize(heroName);

		// Only now: the Inn's own behaviours go, with everything its copies do not use.
		foreach (HeroInnViewButton b in GetComponentsInChildren<HeroInnViewButton>(includeInactive: true))
		{
			DestroyImmediate(b);
		}
		foreach (HeroInnViewButtonGroup g in GetComponentsInChildren<HeroInnViewButtonGroup>(includeInactive: true))
		{
			DestroyImmediate(g);
		}
		DestroyImmediate(inn);
		foreach (MonoBehaviour m in GetComponents<MonoBehaviour>())
		{
			if (m != this)
			{
				DestroyImmediate(m);
			}
		}

		kit.Tag = Find(left, "SimpleGrid/Grid/Portrait/Select").gameObject;
		kit.Tag.transform.SetParent(root, worldPositionStays: false);
		kit.Tag.SetActive(value: false);
		kit.Blue = Find(left, "Button_MiniGame");
		kit.Frame = Find(left, "BG_Frame");
		kit.Title = Find(left, "Title");
		Remove(left, "SimpleGrid");
		Remove(root, "BottomAnchor/Button_ShowDetail");
		Remove(root, "WidgetSelect");
		Remove(right, "Button_ChangeRecruit");
		Remove(bottom, "Button_Scout");
		Remove(actions, "Friendly");
		Remove(actions, "Btn_Ani");
		Remove(actions, "Closeness_Connect");
		Remove(actions, "WidgetCloseness");
		Remove(actions, "WidgetConnectTalk");
		Remove(actions, "WidgetDoFriendly/Event");
		Find(root, "WidgetFriendly").gameObject.SetActive(value: true);

		OnClick(close, OnClickExit);
		Place(Find(right, "WidgetFriendshipPoint"), right, -190f, -52f);
		Place(Find(right, "WidgetGold"), right, -525f, -52f);

		Layout(kit);
		kit.Blue.gameObject.SetActive(value: false);
	}

	protected internal static UIButton BlueButton(Transform template, Transform parent, string name, string text, float x, float y, int width, int height, EventDelegate.Callback action)
	{
		GameObject go = Instantiate(template.gameObject, parent, worldPositionStays: false);
		go.name = name;
		go.SetActive(value: true);
		Place(go.transform, parent, x, y);
		UISprite sprite = go.GetComponent<UISprite>();
		sprite.width = width;
		sprite.height = height;
		BoxCollider box = go.GetComponent<BoxCollider>();
		if (box != null)
		{
			box.center = Vector3.zero;
			box.size = new Vector3(width, height, 0f);
		}
		UILabel label = go.GetComponentInChildren<UILabel>(includeInactive: true);
		label.SetAnchor((Transform)null);
		label.transform.localPosition = new Vector3(0f, 2f, 0f);
		label.width = width - 30;
		label.height = height;
		label.overflowMethod = UILabel.Overflow.ShrinkContent;
		label.multiLine = false;
		SprkHome.Caption(label, text, 36);
		UIButton button = go.GetComponent<UIButton>();
		OnClick(button, action);
		return button;
	}

	/// <summary>
	/// A left-column button in the Shop's style: a copy of the Shop's category
	/// button, brown, or blue while selected (<see cref="Select"/>), with its text
	/// in the Shop's font and colours, without the icon and the ribbon. Its own
	/// behaviour and opening animation go, so it shows at once, fully opaque.
	/// </summary>
	protected internal static UIButton MenuButton(Transform parent, string name, string text, float x, float y, EventDelegate.Callback action)
	{
		GameObject go = Instantiate(VespaResource.Load<GameObject>(MenuPrefab), parent, worldPositionStays: false);
		go.name = name;
		foreach (OpenAnimationClass animation in go.GetComponentsInChildren<OpenAnimationClass>(includeInactive: true))
		{
			DestroyImmediate(animation);
		}
		foreach (PayShopCategoryComponent category in go.GetComponentsInChildren<PayShopCategoryComponent>(includeInactive: true))
		{
			DestroyImmediate(category);
		}
		foreach (AtlasAssignerBase assigner in go.GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
		{
			try
			{
				assigner.Assign();
			}
			catch (Exception ex)
			{
				Debug.LogWarning("SPRK home: atlas " + assigner.name + ": " + ex.Message);
			}
		}
		go.SetActive(value: true);
		Fit(go.GetComponent<UIWidget>(), new Vector3(x, y, 0f));
		Transform root = Find(go.transform, "Root");
		root.localScale = Vector3.one;
		Fit(root.GetComponent<UIWidget>(), Vector3.zero).alpha = 1f;
		Find(root, "Sprite_MenuIcon").gameObject.SetActive(value: false);
		Find(root, "Flag").gameObject.SetActive(value: false);
		foreach (string state in new string[2] { "Group_Off", "Group_On" })
		{
			Fit(Find(root, state).GetComponent<UIWidget>(), Vector3.zero);
			UILabel label = Find(root, state + "/Label_Name").GetComponent<UILabel>();
			label.SetAnchor((Transform)null);
			label.pivot = UIWidget.Pivot.Center;
			label.alignment = NGUIText.Alignment.Center;
			label.transform.localPosition = Vector3.zero;
			label.width = MenuTextWidth;
			label.height = MenuHeight - 20;
			label.overflowMethod = UILabel.Overflow.ShrinkContent;
			label.multiLine = false;
			label.text = text;
		}
		foreach (UIWidget widget in go.GetComponentsInChildren<UIWidget>(includeInactive: true))
		{
			widget.depth += MenuDepth;
		}
		foreach (UIRect rect in go.GetComponentsInChildren<UIRect>(includeInactive: true))
		{
			rect.ResetAndUpdateAnchors();
		}
		BoxCollider box = go.GetComponent<BoxCollider>();
		box.center = Vector3.zero;
		box.size = new Vector3(MenuWidth, MenuHeight, 0f);
		UIButton button = go.GetComponent<UIButton>();
		OnClick(button, action);
		Select(button, selected: false);
		return button;
	}

	/// <summary>A menu button's look: blue while it is the current one, else brown.</summary>
	protected internal static void Select(UIButton button, bool selected)
	{
		Transform root = Find(button.transform, "Root");
		Find(root, "Group_On").gameObject.SetActive(selected);
		Find(root, "Group_Off").gameObject.SetActive(!selected);
	}

	/// <summary>A menu button's part as large as the button, centred on its place,
	/// held by nothing. (A new pivot moves the widget, so the place comes last.)</summary>
	private static UIWidget Fit(UIWidget widget, Vector3 place)
	{
		widget.SetAnchor((Transform)null);
		widget.pivot = UIWidget.Pivot.Center;
		widget.width = MenuWidth;
		widget.height = MenuHeight;
		widget.transform.localPosition = place;
		return widget;
	}

	protected internal static Transform Find(Transform parent, string path)
	{
		return parent.Find(path) ?? throw new InvalidOperationException("The Inn window has no " + path);
	}

	protected internal static void Remove(Transform parent, string path)
	{
		DestroyImmediate(Find(parent, path).gameObject);
	}

	protected internal static void Place(Transform t, Transform parent, float x, float y)
	{
		UIRect rect = t.GetComponent<UIRect>();
		if (rect != null)
		{
			rect.SetAnchor((Transform)null);
		}
		if (t.parent != parent)
		{
			t.SetParent(parent, worldPositionStays: false);
		}
		t.localPosition = new Vector3(x, y, 0f);
	}

	protected internal static void OnClick(UIButton button, EventDelegate.Callback action)
	{
		button.onClick.Clear();
		EventDelegate.Add(button.onClick, action);
	}

	protected internal static void Unlocalize(UILabel label)
	{
		foreach (UILocalizeEx localize in label.GetComponents<UILocalizeEx>())
		{
			DestroyImmediate(localize);
		}
	}

	// ---- The window ---------------------------------------------------------

	public override void UpdateDerived()
	{
		base.UpdateDerived();
		if (IsOpen())
		{
			Background.Update();
		}
	}

	public override void OnClosing()
	{
		Background.Hide();
		base.OnClosing();
	}

	protected override void OnDestroy()
	{
		Background.Hide();
		base.OnDestroy();
	}

	/// <summary>The Hero's gesture and voice at the Inn for this action; a
	/// <paramref name="feeling"/> (one of the Hero's own gestures) replaces the gesture.</summary>
	protected void Gesture(FriendlyActionType action, bool voice = true, string feeling = null)
	{
		HeroFriendlyActionData data = GameRoot.Instance.HeroFriendlyActionDataContainer.GetData(HeroIndex);
		EntryMenuManagement.GetActionValues(data?.GetResponse(action) ?? data?.ActionResponse1, out var _, out var sound, out var motion);
		motion = feeling ?? motion;
		if (_renderFacade == null || string.IsNullOrEmpty(motion))
		{
			return;
		}
		voice &= !string.IsNullOrEmpty(sound);
		ResponseAction(motion, voice ? SoundHelper.GetSoundCode(sound, SoundHelper.GetCostumeVoicePostfix(HeroInfo)) : "");
	}

	protected internal static string Dots(int value)
	{
		return value.ToString("#,0", System.Globalization.CultureInfo.InvariantCulture).Replace(',', '.');
	}

	/// <summary>A random line, never the one picked last.</summary>
	protected string Pick(string[] lines)
	{
		string line;
		do
		{
			line = lines[UnityEngine.Random.Range(0, lines.Length)];
		}
		while (line == lastLine);
		lastLine = line;
		return line;
	}

	// ---- Gold and Heart -----------------------------------------------------

	protected void ShowMoney()
	{
		UserManager user = GlobalAutoBehaviour<AccountManager>.instance.UserManager;
		gold.text = Vespa_Long_Extension_Method.ToCommaString(user.Gold);
		heart.text = user.FriendshipPoint + "/" + GameRoot.Instance.ConstantDataContainer.GetValueInt("MaxFriendshipPoint");
	}

	bool IUserObserver.IsGlobal()
	{
		return false;
	}

	void IUserObserver<UserManager.UserStatInfo>.OnChanged(UserManager.UserStatInfo info)
	{
		ShowMoney();
	}
}
