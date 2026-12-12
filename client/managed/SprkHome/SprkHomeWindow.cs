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

/// <summary>
/// The Nhà room. It is a copy of the Inn's window (HeroInnView): the Hero, the
/// dialogue box and name plate, the Exit button, the Gold/Heart boxes, the
/// Kinship bar with its red buttons, the list frame with its pink title and the
/// blue button all are the Inn's own objects, moved to the room's layout. The
/// Inn's behaviour is removed, so nothing here talks to the Inn's server calls.
/// </summary>
public sealed class SprkHomeWindow : HeroRecruitView, IUserObserver<UserManager.UserStatInfo>, IUserObserver, HeroPortraitComponent.Listener
{
	private sealed class Cell
	{
		public HeroPortraitComponent Portrait;

		public GameObject Root;

		public GameObject Mark;

		public int Hero;
	}

	private const string InnPrefab = "Resources/Prefab2/Window/FullScene/HeroInnView";

	private const string Greeting = "Chào mừng về nhà! Hôm nay của bạn thế nào?";

	private const string Nobody = "Chưa có hero nữ nào ở nhà.";

	/// <summary>How long an answer stays before a new level's own line follows.</summary>
	private const float AnswerTime = 2.5f;

	private const float ReactionTime = 2.5f;

	/// <summary>The Hero stands right of the middle, clear of the left buttons.</summary>
	private const float HeroShift = 130f;

	private const int Columns = 3;

	private static readonly Color Dim = new Color(0.5f, 0.52f, 0.6f);

	private static readonly Color Gold = new Color32(0xFF, 0xC8, 0x20, 0xFF);

	private readonly SprkHomeBackground background = new SprkHomeBackground();

	private readonly List<Cell> cells = new List<Cell>();

	private readonly Dictionary<string, UIButton> menu = new Dictionary<string, UIButton>();

	[NonSerialized]
	private UILabel gold;

	[NonSerialized]
	private UILabel heart;

	[NonSerialized]
	private UILabel heroName;

	[NonSerialized]
	private UILabel friendship;

	[NonSerialized]
	private UISprite friendshipBar;

	[NonSerialized]
	private GameObject interact;

	[NonSerialized]
	private GameObject heroPanel;

	[NonSerialized]
	private UIScrollView scroll;

	[NonSerialized]
	private UIButton change;

	[NonSerialized]
	private GameObject tagTemplate;

	[NonSerialized]
	private UISprite border;

	[NonSerialized]
	private UILabel level;

	[NonSerialized]
	private UIButton[] choices;

	[NonSerialized]
	private UISprite heartIcon;

	[NonSerialized]
	private Transform effects;

	/// <summary>The last reply: the server counts the points, the turns and the gold.</summary>
	private SprkHomeState state;

	private readonly List<int> asked = new List<int>();

	/// <summary>The question waiting for an answer, or -1.</summary>
	private int question = -1;

	/// <summary>The left button shows answer B.</summary>
	private bool swapped;

	private string lastLine;

	private string nextLine;

	private float nextLineTime;

	private float reactUntil;

	private string room = SprkHomeBackground.Living;

	private int chosen;

	/// <summary>A request is under way.</summary>
	private bool waiting;

	internal SprkHomeBackground Background => background;

	internal static SprkHomeWindow Build()
	{
		GameObject source = VespaResource.Load<GameObject>(InnPrefab);
		LayerInfo layer = GameUIRoot.instance.GetLayerInfo(GameUIRoot.ELayerType.UI);
		// Under an inactive holder nothing of the copy runs until the Inn's behaviour is gone.
		GameObject holder = new GameObject("SprkHomeHolder");
		holder.SetActive(value: false);
		holder.transform.SetParent(GameUIRoot.instance.ContentsGroup.transform, worldPositionStays: false);
		try
		{
			GameObject root = UnityEngine.Object.Instantiate(source, holder.transform, worldPositionStays: false);
			root.name = "SprkHomeWindow";
			SprkHomeWindow window = root.AddComponent<SprkHomeWindow>();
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

	// ---- Layout -------------------------------------------------------------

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

		Transform root = inn.WindowRoot;
		Transform left = Find(root, "TopLeftAnchor");
		Transform right = Find(root, "WidgetFriendly/RightTopAnchor");
		Transform bottom = Find(root, "WidgetFriendly/BottomAnchor");
		Transform actions = Find(bottom, "Widget");
		gold = inn.GoldValueLabel;
		heart = inn.FriendshipValueLabel;
		heroName = inn.HeroNameLabel;
		friendship = inn.Label_FriendlyProgress;
		friendshipBar = inn.Sprite_FriendlyGauge;
		UIButton close = inn.CloseButton != null ? inn.CloseButton : Find(root, "TopAnchor/Button_CloseNormal").GetComponent<UIButton>();

		Unlocalize(HeroChatLabel);
		Unlocalize(heroName);

		// Only now: the Inn's own behaviours go, with everything the room does not use.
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

		tagTemplate = Find(left, "SimpleGrid/Grid/Portrait/Select").gameObject;
		tagTemplate.transform.SetParent(root, worldPositionStays: false);
		tagTemplate.SetActive(value: false);
		Transform blue = Find(left, "Button_MiniGame");
		Transform frame = Find(left, "BG_Frame");
		Transform title = Find(left, "Title");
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

		OnClick(close, OnClickClose);
		Place(Find(right, "WidgetFriendshipPoint"), right, -190f, -52f);
		Place(Find(right, "WidgetGold"), right, -525f, -52f);

		heartIcon = Find(right, "WidgetFriendshipPoint/Sprite_FriendshipPoint").GetComponent<UISprite>();
		effects = Find(root, "WidgetFriendly");
		BuildTouch(root);
		BuildMenu(blue, left);
		BuildInteract(actions);
		BuildChoices(blue, bottom);
		BuildHeroPanel(frame, title, blue, right);
		blue.gameObject.SetActive(value: false);
	}

	private void BuildMenu(Transform template, Transform parent)
	{
		string[] keys = new string[5] { SprkHomeBackground.Living, SprkHomeBackground.Bedroom, SprkHomeBackground.Dressing, "interact", "change" };
		string[] names = new string[5] { "Phòng khách", "Phòng ngủ", "Phòng thay đồ", "Tương tác", "Đổi hero" };
		EventDelegate.Callback[] actions = new EventDelegate.Callback[5]
		{
			() => ShowRoom(SprkHomeBackground.Living),
			() => ShowRoom(SprkHomeBackground.Bedroom),
			() => ShowRoom(SprkHomeBackground.Dressing),
			() => ShowInteract(!interact.activeSelf),
			() => ShowHeroPanel(!heroPanel.activeSelf)
		};
		for (int i = 0; i < keys.Length; i++)
		{
			menu[keys[i]] = BlueButton(template, parent, "Button_Home_" + keys[i], names[i], 232f, 850f - 98f * i, 340, 80, actions[i]);
		}
	}

	private void BuildInteract(Transform actions)
	{
		// The title ornament, the bar and the three red buttons show and hide together.
		interact = Find(actions, "WidgetDoFriendly").gameObject;
		Transform ornament = Find(actions, "Sprite_Deco");
		ornament.SetParent(interact.transform, worldPositionStays: true);
		SprkHome.Caption(Find(interact.transform, "WidgetFriendlyBar/LabelFriendlyPrefix").GetComponent<UILabel>(), "Độ thân hữu");
		string[] buttons = new string[3] { "Button_ScoutGreeting", "Button_ScoutConversation", "Button_ScoutGift" };
		string[] names = new string[3] { "Chào", "Trò chuyện", "Tặng quà" };
		EventDelegate.Callback[] clicks = new EventDelegate.Callback[3] { OnClickGreet, OnClickTalk, OnClickGift };
		for (int i = 0; i < buttons.Length; i++)
		{
			Transform button = Find(interact.transform, buttons[i]);
			foreach (UILabel label in button.GetComponentsInChildren<UILabel>(includeInactive: true))
			{
				if (label.name != "Label")
				{
					label.gameObject.SetActive(value: false);
					continue;
				}
				label.transform.localPosition = new Vector3(0f, 2f, 0f);
				label.height = 60;
				SprkHome.Caption(label, names[i], 42);
			}
			OnClick(button.GetComponent<UIButton>(), clicks[i]);
		}
		level = NGUITools.AddChild<UILabel>(interact);
		level.name = "Level";
		level.depth = 79;
		level.overflowMethod = UILabel.Overflow.ShrinkContent;
		level.width = 560;
		level.height = 44;
		level.transform.localPosition = new Vector3(1f, 298f, 0f);
		SprkHome.Caption(level, "", 34);
		interact.SetActive(value: false);
	}

	/// <summary>The two answers to a question, right above the dialogue box.</summary>
	private void BuildChoices(Transform template, Transform bottom)
	{
		choices = new UIButton[2];
		for (int i = 0; i < choices.Length; i++)
		{
			int index = i;
			choices[i] = BlueButton(template, bottom, "Button_Home_choice" + i, "", i == 0 ? -322f : 322f, 372f, 600, 84, () => OnClickChoice(index));
			choices[i].GetComponent<UISprite>().depth = 90;
			UILabel label = choices[i].GetComponentInChildren<UILabel>(includeInactive: true);
			label.overflowMethod = UILabel.Overflow.ShrinkContent;
			label.depth = 91;
			choices[i].gameObject.SetActive(value: false);
		}
	}

	/// <summary>Touching the Hero: a collider over them, under every button.</summary>
	private void BuildTouch(Transform root)
	{
		UIWidget touch = NGUITools.AddChild<UIWidget>(root.gameObject);
		touch.name = "SprkHeroTouch";
		touch.depth = 14;
		touch.width = 440;
		touch.height = 760;
		touch.transform.localPosition = new Vector3(HeroShift, 80f, 0f);
		BoxCollider box = touch.gameObject.AddComponent<BoxCollider>();
		box.size = new Vector3(touch.width, touch.height, 0f);
		EventDelegate.Add(touch.gameObject.AddComponent<UIEventTrigger>().onClick, OnTouchHero);
	}

	private void BuildHeroPanel(Transform frame, Transform title, Transform blue, Transform right)
	{
		heroPanel = new GameObject("SprkHeroPanel");
		heroPanel.transform.SetParent(right, worldPositionStays: false);
		heroPanel.transform.localPosition = new Vector3(-320f, 0f, 0f);
		Place(frame, heroPanel.transform, 0f, -390f);
		border = frame.GetComponent<UISprite>();
		border.width = 560;
		border.height = 520;
		foreach (Transform child in frame)
		{
			UISprite sprite = child.GetComponent<UISprite>();
			if (sprite != null && sprite.spriteName == "box_popup_subframe")
			{
				sprite.width = 546;
				sprite.height = 508;
			}
			else if (child.localPosition.y < 0f)
			{
				child.localPosition = new Vector3(child.localPosition.x, -224f, 0f);
			}
		}
		Place(title, heroPanel.transform, 0f, -188f);
		SprkHome.Caption(title.GetComponentInChildren<UILabel>(includeInactive: true), "Chọn anh hùng", 36);
		change = BlueButton(blue, heroPanel.transform, "Button_Home_confirm", "Đổi", 0f, -700f, 566, 71, OnClickChange);

		GameObject view = new GameObject("ScrollView");
		view.transform.SetParent(heroPanel.transform, worldPositionStays: false);
		view.transform.localPosition = new Vector3(0f, -438f, 0f);
		UIPanel panel = view.AddComponent<UIPanel>();
		panel.depth = 20;
		panel.clipping = UIDrawCall.Clipping.SoftClip;
		panel.clipSoftness = new Vector2(4f, 8f);
		panel.baseClipRegion = new Vector4(0f, 0f, 530f, 404f);
		scroll = view.AddComponent<UIScrollView>();
		// Not Movement.Vertical: UIScrollView.Awake runs when the panel is first shown and would make it horizontal.
		scroll.movement = UIScrollView.Movement.Custom;
		scroll.customMovement = new Vector2(0f, 1f);
		scroll.dragEffect = UIScrollView.DragEffect.MomentumAndSpring;
		scroll.disableDragIfFits = true;
		scroll.contentPivot = UIWidget.Pivot.Top;
		heroPanel.SetActive(value: false);
	}

	private static UIButton BlueButton(Transform template, Transform parent, string name, string text, float x, float y, int width, int height, EventDelegate.Callback action)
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
		SprkHome.Caption(label, text, 36);
		UIButton button = go.GetComponent<UIButton>();
		OnClick(button, action);
		return button;
	}

	private static Transform Find(Transform parent, string path)
	{
		return parent.Find(path) ?? throw new InvalidOperationException("The Inn window has no " + path);
	}

	private static void Remove(Transform parent, string path)
	{
		DestroyImmediate(Find(parent, path).gameObject);
	}

	private static void Place(Transform t, Transform parent, float x, float y)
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

	private static void OnClick(UIButton button, EventDelegate.Callback action)
	{
		button.onClick.Clear();
		EventDelegate.Add(button.onClick, action);
	}

	private static void Unlocalize(UILabel label)
	{
		foreach (UILocalizeEx localize in label.GetComponents<UILocalizeEx>())
		{
			DestroyImmediate(localize);
		}
	}

	// ---- Opening and closing ------------------------------------------------

	internal void Enter(SprkHomeState home)
	{
		HeroInfo hero = SprkHome.Owned(home.Hero);
		bool empty = hero == null;
		if (empty)
		{
			// The Inn's window cannot open without a Hero: it gets one, but nobody is shown.
			CachedHeroInfo[] heroes = GlobalAutoBehaviour<AccountManager>.instance.GetHeroInfos();
			if (heroes.Length == 0)
			{
				CenterMessage.Open(Nobody);
				return;
			}
			hero = heroes[0];
		}
		state = home;
		room = SprkHomeBackground.Living;
		asked.Clear();
		waiting = false;
		new DelegateTask(OpenAsync(hero, isSelectHero: false, isInitModel: !empty)).Commit();
	}

	private bool Empty => state == null || state.Hero == 0;

	/// <summary>Called under the black screen, before the Hero appears.</summary>
	public override void UpdateUI(bool bSelectHero, bool BaseSpeakAction = true)
	{
		ShowInteract(show: false);
		ShowHeroPanel(show: false);
		ShowRoom(room);
		ShowMoney();
		heroName.text = CreatureData != null && !Empty ? CreatureData.Name : "";
		if (BaseSpeakAction)
		{
			Say(Empty ? Nobody : Greeting);
		}
		reactUntil = 0f;
		ShowFriendship();
	}

	private void ShowFriendship()
	{
		friendshipBar.fillAmount = (float)state.Point / state.MaxPoint;
		friendship.text = state.Point + "/" + state.MaxPoint;
		level.text = Empty ? "" : state.LevelText;
	}

	/// <summary>The dialogue box; <paramref name="then"/> follows a moment later.</summary>
	private void Say(string line, string then = null)
	{
		HeroChatLabel.text = line;
		nextLine = then;
		nextLineTime = Time.unscaledTime + AnswerTime;
	}

	protected override void InitHeroModel(string npcCode = "")
	{
		base.InitHeroModel(npcCode);
		HeroTransform.localPosition += new Vector3(HeroShift, 0f, 0f);
	}

	public override void UpdateDerived()
	{
		base.UpdateDerived();
		if (IsOpen())
		{
			background.Update();
			if (nextLine != null && Time.unscaledTime >= nextLineTime)
			{
				Say(nextLine);
			}
		}
	}

	public override void OnSystemBackButton()
	{
		if (heroPanel.activeSelf)
		{
			ShowHeroPanel(show: false);
			return;
		}
		if (CloseChoices())
		{
			return;
		}
		base.OnSystemBackButton();
	}

	public override void OnClosing()
	{
		CloseChoices();
		ClearCells();
		background.Hide();
		base.OnClosing();
	}

	protected override void OnDestroy()
	{
		background.Hide();
		base.OnDestroy();
	}

	// ---- The left column ----------------------------------------------------

	internal void ShowRoom(string name)
	{
		CloseChoices();
		room = name;
		background.Show(name);
		Highlight();
	}

	private void Highlight()
	{
		foreach (KeyValuePair<string, UIButton> item in menu)
		{
			bool lit = item.Key == room || (item.Key == "interact" && interact.activeSelf) || (item.Key == "change" && heroPanel.activeSelf);
			Tint(item.Value, lit ? Color.white : Dim);
		}
	}

	private static void Tint(UIButton button, Color color)
	{
		button.defaultColor = color;
		button.hover = color;
		button.pressed = color * 0.85f;
		button.GetComponent<UISprite>().color = color;
	}

	private void ShowInteract(bool show)
	{
		CloseChoices();
		interact.SetActive(show);
		if (show)
		{
			ShowHeroPanel(show: false);
			if (!Empty && nextLine == null)
			{
				// A sad line from a touch does not go with this friendly gesture.
				Say(Greeting);
			}
			Gesture(FriendlyActionType.Conversation, voice: false);
		}
		Highlight();
	}

	/// <summary>The Hero's gesture and voice at the Inn for this action; a
	/// <paramref name="feeling"/> (one of the Hero's own gestures) replaces the gesture.</summary>
	private void Gesture(FriendlyActionType action, bool voice = true, string feeling = null)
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

	// ---- Greeting, talking, gifts -------------------------------------------

	/// <summary>False while a request runs or a new level's line is still to come.</summary>
	private bool Ready()
	{
		if (Empty)
		{
			CenterMessage.Open(Nobody);
			return false;
		}
		return !waiting && nextLine == null;
	}

	/// <summary>Asks the server. A reply that comes after the room was left or the
	/// Hero changed is not shown (the server has counted it).</summary>
	private void Request(string action, string fields, Action<SprkHomeState> onReply)
	{
		int hero = HeroIndex;
		waiting = true;
		SprkHome.Call(action, fields, delegate(SprkHomeState reply)
		{
			waiting = false;
			if (reply.Gold >= 0L)
			{
				GlobalAutoBehaviour<AccountManager>.instance.UserManager.SetGold(reply.Gold);
			}
			if (IsOpen() && hero == HeroIndex && reply.Hero == hero)
			{
				state = reply;
				ShowFriendship();
				onReply(reply);
			}
		}, delegate(string error)
		{
			waiting = false;
			CenterMessage.Open(error);
		});
	}

	/// <summary>The Hero's line, the points they gave and, with it, a new level.</summary>
	private void Respond(SprkHomeState reply, string line, FriendlyActionType action)
	{
		string then = null;
		if (reply.LevelUp)
		{
			SprkHomeLines.LevelUp.TryGetValue(reply.Level, out then);
			CenterMessage.Open(reply.LevelText);
		}
		Say(line, then);
		if (reply.Added > 0)
		{
			FloatPoints(reply.Added);
		}
		Gesture(action);
		reactUntil = Time.unscaledTime + ReactionTime;
	}

	private void OnClickGreet()
	{
		if (!Ready())
		{
			return;
		}
		CloseChoices();
		Request("greet", "", delegate(SprkHomeState reply)
		{
			if (reply.Reason != "")
			{
				Say(SprkHomeLines.GreetedToday);
				return;
			}
			Respond(reply, Pick(SprkHomeBackground.IsDay(SprkHomeBackground.Hour) ? SprkHomeLines.GreetDay : SprkHomeLines.GreetNight), FriendlyActionType.Greeting);
		});
	}

	private void OnClickTalk()
	{
		if (question >= 0 || !Ready())
		{
			return;
		}
		int count = SprkHomeLines.Questions.Length;
		if (asked.Count >= count)
		{
			// All asked in this visit: start over, but not with the last one.
			asked.RemoveRange(0, asked.Count - 1);
		}
		do
		{
			question = UnityEngine.Random.Range(0, count);
		}
		while (asked.Contains(question));
		asked.Add(question);
		swapped = UnityEngine.Random.Range(0, 2) == 1;
		SprkHomeLines.Question q = SprkHomeLines.Questions[question];
		for (int i = 0; i < choices.Length; i++)
		{
			choices[i].GetComponentInChildren<UILabel>(includeInactive: true).text = q.Choices[Choice(i)];
			choices[i].gameObject.SetActive(value: true);
		}
		Say(q.Text);
	}

	private int Choice(int button)
	{
		return swapped ? 1 - button : button;
	}

	private void OnClickChoice(int button)
	{
		if (question < 0 || waiting)
		{
			return;
		}
		int choice = Choice(button);
		int index = question;
		CloseChoices();
		Request("talk", "&Question=" + index + "&Choice=" + choice, delegate(SprkHomeState reply)
		{
			Respond(reply, SprkHomeLines.Questions[index].Answers[choice], FriendlyActionType.Conversation);
		});
	}

	/// <summary>Takes an unanswered question away; nothing is sent.</summary>
	private bool CloseChoices()
	{
		if (question < 0)
		{
			return false;
		}
		question = -1;
		foreach (UIButton button in choices)
		{
			button.gameObject.SetActive(value: false);
		}
		Say(Greeting);
		return true;
	}

	private void OnClickGift()
	{
		if (!Ready())
		{
			return;
		}
		CloseChoices();
		// Asked again first: the day may have changed since the last reply.
		Request("get", "", delegate(SprkHomeState reply)
		{
			if (reply.GiftsLeft <= 0)
			{
				RefuseGift("NoGifts");
			}
			else if (reply.Point >= reply.MaxPoint)
			{
				RefuseGift("MaxPoint");
			}
			else if (GlobalAutoBehaviour<AccountManager>.instance.UserManager.Gold < reply.GiftGold)
			{
				RefuseGift("NoGold");
			}
			else
			{
				MessagePopup.Open("Tặng quà", "Tặng quà tốn " + Dots(reply.GiftGold) + " vàng, +" + reply.GiftPoint + " độ thân hữu.\nCòn " + reply.GiftsLeft + "/" + reply.GiftsPerDay + " lượt hôm nay.", SendGift, delegate
				{
				});
			}
		});
	}

	private void SendGift()
	{
		if (!IsOpen() || !Ready())
		{
			return;
		}
		Request("gift", "", delegate(SprkHomeState reply)
		{
			ShowMoney();
			if (reply.Reason != "")
			{
				RefuseGift(reply.Reason);
				return;
			}
			Respond(reply, Pick(SprkHomeLines.Thanks), FriendlyActionType.Gift);
		});
	}

	private void RefuseGift(string reason)
	{
		switch (reason)
		{
		case "NoGifts":
			CenterMessage.Open("Hôm nay đã tặng đủ " + state.GiftsPerDay + " lần, mai tặng tiếp nhé.");
			break;
		case "NoGold":
			CenterMessage.Open("Không đủ vàng, cần " + Dots(state.GiftGold) + " vàng.");
			break;
		default:
			CenterMessage.Open("Độ thân hữu đã đầy.");
			break;
		}
	}

	private static string Dots(int value)
	{
		return value.ToString("#,0", System.Globalization.CultureInfo.InvariantCulture).Replace(',', '.');
	}

	/// <summary>A random line, never the one picked last.</summary>
	private string Pick(string[] lines)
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

	/// <summary>"+10" with the kit's heart, rising beside the Hero's head.</summary>
	private void FloatPoints(int points)
	{
		UIWidget group = NGUITools.AddChild<UIWidget>(effects.gameObject);
		group.name = "SprkPoints";
		group.transform.localPosition = new Vector3(HeroShift + 250f, 120f, 0f);
		UILabel label = NGUITools.AddChild<UILabel>(group.gameObject);
		label.overflowMethod = UILabel.Overflow.ResizeFreely;
		label.depth = 201;
		label.transform.localPosition = new Vector3(-20f, 0f, 0f);
		SprkHome.Caption(label, "+" + points, 64);
		UISprite symbol = NGUITools.AddChild<UISprite>(group.gameObject);
		symbol.atlas = heartIcon.atlas;
		symbol.spriteName = heartIcon.spriteName;
		symbol.depth = 201;
		symbol.width = 76;
		symbol.height = 76;
		symbol.transform.localPosition = new Vector3(76f, 0f, 0f);
		TweenPosition.Begin(group.gameObject, 1.6f, group.transform.localPosition + new Vector3(0f, 190f, 0f));
		TweenAlpha fade = UITweener.Begin<TweenAlpha>(group.gameObject, 0.6f);
		fade.from = 1f;
		fade.to = 0f;
		fade.delay = 1f;
		Destroy(group.gameObject, 1.7f);
	}

	// ---- Touching the Hero --------------------------------------------------

	/// <summary>A random feeling: a line and the Hero's own gesture for it when they
	/// have one, else their Inn gesture. The Inn's gesture and voice are cheerful, so
	/// a sad or annoyed line goes without them. One at a time; it gives no points and
	/// takes no turn.</summary>
	private void OnTouchHero()
	{
		if (Empty || question >= 0 || waiting || nextLine != null || Reacting())
		{
			return;
		}
		SprkHomeLines.Feeling feeling = SprkHomeLines.Feelings[UnityEngine.Random.Range(0, SprkHomeLines.Feelings.Length)];
		Say(Pick(feeling.Lines));
		List<string> fitting = new List<string>();
		foreach (string motion in GameRoot.Instance.HeroProfileDataContainer.GetData(HeroIndex)?.Emoti ?? new string[0])
		{
			if (feeling.Motions.Contains(motion))
			{
				fitting.Add(motion);
			}
		}
		if (fitting.Count > 0 || feeling.Cheerful)
		{
			Gesture(FriendlyActionType.Greeting, feeling.Cheerful, fitting.Count > 0 ? fitting[UnityEngine.Random.Range(0, fitting.Count)] : null);
		}
		reactUntil = Time.unscaledTime + ReactionTime;
	}

	/// <summary>Until the line has had its time and the gesture is over (a few seconds
	/// more at most, should a gesture not end).</summary>
	private bool Reacting()
	{
		float now = Time.unscaledTime;
		return now < reactUntil || (now < reactUntil + 5f && _renderFacade != null && !_renderFacade.Action.IsIdle());
	}

	// ---- Choosing the Hero --------------------------------------------------

	private void ShowHeroPanel(bool show)
	{
		CloseChoices();
		heroPanel.SetActive(show);
		if (show)
		{
			interact.SetActive(value: false);
			FillHeroes();
		}
		else
		{
			ClearCells();
		}
		Highlight();
	}

	private void FillHeroes()
	{
		ClearCells();
		List<CachedHeroInfo> heroes = new List<CachedHeroInfo>(GlobalAutoBehaviour<AccountManager>.instance.GetHeroInfos());
		// Only those the server lets live here.
		heroes.RemoveAll((CachedHeroInfo hero) => !state.Heroes.Contains(hero.HeroIndex));
		heroes.Sort(delegate(CachedHeroInfo a, CachedHeroInfo b)
		{
			int order = (b.HeroIndex == HeroIndex).CompareTo(a.HeroIndex == HeroIndex);
			if (order == 0)
			{
				order = b.Star.CompareTo(a.Star);
			}
			if (order == 0)
			{
				order = b.Level.CompareTo(a.Level);
			}
			return order != 0 ? order : a.HeroIndex.CompareTo(b.HeroIndex);
		});
		for (int i = 0; i < heroes.Count; i++)
		{
			cells.Add(AddCell(heroes[i], i));
		}
		Choose(HeroIndex);
		scroll.InvalidateBounds();
		scroll.ResetPosition();
	}

	private Cell AddCell(CachedHeroInfo hero, int index)
	{
		Cell cell = new Cell { Hero = hero.HeroIndex, Root = new GameObject("Hero_" + hero.HeroIndex) };
		Transform t = cell.Root.transform;
		t.SetParent(scroll.transform, worldPositionStays: false);
		t.localPosition = new Vector3((index % Columns - (Columns - 1) / 2f) * 174f, 122f - index / Columns * 198f, 0f);
		cell.Portrait = HeroPortraitComponent.SmallPrefabAuto.Factory.Create(t);
		cell.Portrait.transform.localPosition = Vector3.zero;
		cell.Portrait.transform.localScale = Vector3.one * 0.74f;
		cell.Portrait.Open(hero, this, null, HeroPortraitComponent.EPortraitMode.Icon);
		UIDragScrollView drag = cell.Portrait.GetComponent<UIDragScrollView>();
		if (drag != null)
		{
			drag.scrollView = scroll;
		}

		UILabel name = NGUITools.AddChild<UILabel>(cell.Root);
		name.name = "Name";
		name.depth = 130;
		name.overflowMethod = UILabel.Overflow.ShrinkContent;
		name.width = 168;
		name.height = 34;
		name.transform.localPosition = new Vector3(0f, -97f, 0f);
		SprkHome.Caption(name, GameRoot.Instance.CreatureDataContainer.GetData(hero.HeroIndex)?.Name ?? "", 26);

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

		if (hero.HeroIndex == HeroIndex)
		{
			GameObject tag = Instantiate(tagTemplate, t, worldPositionStays: false);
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
			SprkHome.Caption(text, "Đang ở nhà", 24);
		}
		Vespa_Unity_GameObject_Extension_Method.ChangeLayerRecursive(cell.Root, gameObject.layer, forceRecursive: true);
		return cell;
	}

	private void ClearCells()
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
				Destroy(cell.Root);
			}
		}
		cells.Clear();
	}

	private void Choose(int hero)
	{
		chosen = hero;
		foreach (Cell cell in cells)
		{
			bool selected = cell.Hero == hero;
			cell.Portrait.SetSelection(selected);
			cell.Mark.SetActive(selected);
		}
		bool canChange = hero != HeroIndex && !Empty;
		change.isEnabled = canChange;
	}

	private void OnClickChange()
	{
		HeroInfo hero = SprkHome.Owned(chosen);
		if (waiting || hero == null || chosen == HeroIndex)
		{
			return;
		}
		waiting = true;
		SprkHome.Call("save", "&HeroIndex=" + chosen, delegate(SprkHomeState reply)
		{
			waiting = false;
			if (IsOpen())
			{
				state = reply;
				new DelegateTask(ReloadAsync(hero)).Commit();
			}
		}, delegate(string error)
		{
			waiting = false;
			CenterMessage.Open(error);
		});
	}

	void HeroPortraitComponent.Listener.OnClick(HeroPortraitComponent portrait)
	{
		if (portrait.HeroInfo != null)
		{
			Choose(portrait.HeroInfo.HeroIndex);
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

	// ---- Gold and Heart -----------------------------------------------------

	private void ShowMoney()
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
