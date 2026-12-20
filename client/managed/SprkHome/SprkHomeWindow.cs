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
using Math = System.Math;

/// <summary>The Nhà room, made of the Inn's window.</summary>
public sealed class SprkHomeWindow : SprkInnWindow
{
	private const string Greeting = "Chào mừng về nhà! Hôm nay của bạn thế nào?";

	private const string Nobody = "Chưa có hero nữ nào ở nhà.";

	/// <summary>How long an answer stays before a new level's own line follows.</summary>
	private const float AnswerTime = 2.5f;

	private const float ReactionTime = 2.5f;

	/// <summary>The Hero stands right of the middle, clear of the left buttons.</summary>
	private const float HeroShift = 130f;

	private readonly Dictionary<string, UIButton> menu = new Dictionary<string, UIButton>();

	[NonSerialized]
	private UILabel friendship;

	[NonSerialized]
	private UISprite friendshipBar;

	[NonSerialized]
	private GameObject interact;

	[NonSerialized]
	private SprkHeroPanel heroPanel;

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

	private string nextLine;

	private float nextLineTime;

	private float reactUntil;

	private string room = SprkHomeBackground.Living;

	/// <summary>A request is under way.</summary>
	private bool waiting;

	/// <summary>The gift screen; null when its prefabs did not load.</summary>
	[NonSerialized]
	private SprkGiftPanel giftPanel;

	[NonSerialized]
	private GameObject touch;

	[NonSerialized]
	private GameObject[] dialogue;

	// ---- Layout -------------------------------------------------------------

	internal override void Layout(Kit kit)
	{
		friendship = kit.Friendship;
		friendshipBar = kit.FriendshipBar;
		heartIcon = Find(kit.Right, "WidgetFriendshipPoint/Sprite_FriendshipPoint").GetComponent<UISprite>();
		effects = Find(kit.Root, "WidgetFriendly");
		BuildTouch(kit.Root);
		BuildMenu(kit.Left);
		BuildInteract(kit.Actions);
		BuildChoices(kit.Blue, kit.Bottom);
		heroPanel = new SprkHeroPanel(kit, "SprkHeroPanel", OnChoose, OnClickChange);
		heroPanel.Name("Chọn anh hùng", "Đổi");
		dialogue = new GameObject[2]
		{
			Find(kit.Bottom, "Sprite_FriendlyChat_Frame").gameObject,
			Find(kit.Bottom, "Sprite_HeroName_Frame").gameObject
		};
		try
		{
			giftPanel = new SprkGiftPanel(kit, OnClickGiveGift);
		}
		catch (Exception ex)
		{
			Debug.LogError("SPRK home: gift screen: " + ex);
		}
	}

	private void BuildMenu(Transform parent)
	{
		string[] keys = new string[5] { SprkHomeBackground.Living, SprkHomeBackground.Bedroom, SprkHomeBackground.Dressing, "interact", "change" };
		string[] names = new string[5] { "Phòng khách", "Phòng ngủ", "Phòng thay đồ", "Tương tác", "Đổi hero" };
		EventDelegate.Callback[] actions = new EventDelegate.Callback[5]
		{
			() => ShowRoom(SprkHomeBackground.Living),
			() => ShowRoom(SprkHomeBackground.Bedroom),
			() => ShowRoom(SprkHomeBackground.Dressing),
			() => ShowInteract(!interact.activeSelf),
			() => ShowHeroPanel(!heroPanel.IsShown)
		};
		for (int i = 0; i < keys.Length; i++)
		{
			menu[keys[i]] = MenuButton(parent, "Button_Home_" + keys[i], names[i], 232f, 850f - 98f * i, actions[i]);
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
		this.touch = touch.gameObject;
		touch.depth = 14;
		touch.width = 440;
		touch.height = 760;
		touch.transform.localPosition = new Vector3(HeroShift, 80f, 0f);
		BoxCollider box = touch.gameObject.AddComponent<BoxCollider>();
		box.size = new Vector3(touch.width, touch.height, 0f);
		EventDelegate.Add(touch.gameObject.AddComponent<UIEventTrigger>().onClick, OnTouchHero);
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
		ShowGifts(show: false);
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
		friendship.text = state.Point + "/" + state.MaxPoint + (state.Married ? "  Tình nghĩa " + state.Bond : "");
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
			if (nextLine != null && Time.unscaledTime >= nextLineTime)
			{
				Say(nextLine);
			}
		}
	}

	protected override void OnClickExit()
	{
		// From the gift screen back to the room.
		if (GiftsShown)
		{
			ShowGifts(show: false);
			return;
		}
		base.OnClickExit();
	}

	public override void OnSystemBackButton()
	{
		if (GiftsShown)
		{
			ShowGifts(show: false);
			return;
		}
		if (heroPanel.IsShown)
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
		ShowGifts(show: false);
		CloseChoices();
		heroPanel.Clear();
		base.OnClosing();
	}

	// ---- The left column ----------------------------------------------------

	internal void ShowRoom(string name)
	{
		CloseChoices();
		room = name;
		Background.Show(name);
		Highlight();
	}

	private void Highlight()
	{
		foreach (KeyValuePair<string, UIButton> item in menu)
		{
			bool lit = item.Key == room || (item.Key == "interact" && interact.activeSelf) || (item.Key == "change" && heroPanel.IsShown);
			Select(item.Value, lit);
		}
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
		if (GiftsShown)
		{
			giftPanel.Speak(then ?? line);
		}
		else
		{
			Say(line, then);
		}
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
		if (giftPanel == null)
		{
			CenterMessage.Open("Chưa mở được màn Tặng quà.");
			return;
		}
		CloseChoices();
		// Asked again first: the day and the bag may have changed since the last reply.
		Request("get", "", delegate(SprkHomeState reply)
		{
			ShowGifts(show: true);
		});
	}

	// ---- The gift screen ----------------------------------------------------

	private bool GiftsShown => giftPanel != null && giftPanel.IsShown;

	/// <summary>The gift screen: the Hero in the middle of the same room, the gifts on
	/// the right, without the left column and the dialogue box.</summary>
	private void ShowGifts(bool show)
	{
		if (giftPanel == null || show == giftPanel.IsShown)
		{
			return;
		}
		if (show)
		{
			ShowInteract(show: false);
			ShowHeroPanel(show: false);
			nextLine = null;
		}
		giftPanel.Show(show);
		foreach (UIButton button in menu.Values)
		{
			button.gameObject.SetActive(!show);
		}
		foreach (GameObject part in dialogue)
		{
			part.SetActive(!show);
		}
		touch.SetActive(!show);
		HeroTransform.localPosition += new Vector3(show ? 0f - HeroShift : HeroShift, 0f, 0f);
		if (show)
		{
			giftPanel.Fill(state, reset: true);
		}
		else
		{
			Say(Greeting);
			ShowInteract(show: true);
		}
	}

	/// <summary>The panel's red button: the points before and after are shown first.</summary>
	private void OnClickGiveGift()
	{
		if (!Ready())
		{
			return;
		}
		// Counted again from a fresh reply: the confirmation shows what will happen.
		Request("get", "", delegate(SprkHomeState reply)
		{
			giftPanel.Fill(reply, reset: false);
			string refusal = giftPanel.Refusal;
			if (refusal != null)
			{
				RefuseGift(refusal);
				return;
			}
			bool potion = giftPanel.Potion;
			int count = giftPanel.Count;
			int gain = giftPanel.PointsEach * count;
			int after = Math.Min(reply.Point + gain, reply.MaxPoint);
			int lost = reply.Point + gain - after;
			string question = potion ? "Tặng " + count + " Lọ hồng hảo cảm?" : "Tặng " + count + " quà vàng, tốn " + Dots(reply.GiftGold * count) + " vàng?";
			string points = "Độ thân hữu: " + Dots(reply.Point) + " → " + Dots(after) + " (+" + Dots(after - reply.Point) + ")"
				+ (lost > 0 ? "\nPhần thừa " + Dots(lost) + " điểm sẽ bị cắt." : "");
			// The game's popup with both buttons (the plain one only has "Có").
			MessagePopup.Open2("Tặng quà", question, points, delegate
			{
				SendGift(potion, count);
			}, delegate
			{
			});
		});
	}

	private void SendGift(bool potion, int count)
	{
		if (!IsOpen() || !GiftsShown || !Ready())
		{
			return;
		}
		Request("gift", "&Kind=" + (potion ? "Potion" : "Gold") + "&Count=" + count, delegate(SprkHomeState reply)
		{
			ShowMoney();
			if (reply.Items.Count > 0)
			{
				List<ItemResultInfo> items = new List<ItemResultInfo>();
				foreach (System.Collections.IDictionary item in reply.Items)
				{
					items.Add(JM_NShared_ItemResultInfo.Parse(item));
				}
				GlobalAutoBehaviour<AccountManager>.instance.ItemManager.Apply(items.ToArray());
			}
			giftPanel.Fill(reply, reset: false);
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
		case "NoPotion":
			CenterMessage.Open("Không có đủ Lọ hồng hảo cảm. Mua ở Cửa hàng.");
			break;
		case "TooMany":
			CenterMessage.Open("Số lượng nhiều hơn mức cần để đầy, chọn lại nhé.");
			break;
		default:
			CenterMessage.Open("Độ thân hữu đã đầy.");
			break;
		}
	}

	/// <summary>"+10" with the kit's heart, rising beside the Hero's head.</summary>
	private void FloatPoints(int points)
	{
		UIWidget group = NGUITools.AddChild<UIWidget>(effects.gameObject);
		group.name = "SprkPoints";
		group.transform.localPosition = new Vector3((GiftsShown ? 0f : HeroShift) + 250f, 120f, 0f);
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
		heroPanel.Show(show);
		if (show)
		{
			interact.SetActive(value: false);
			FillHeroes();
		}
		Highlight();
	}

	private void FillHeroes()
	{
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
		List<SprkHeroPanel.Entry> entries = new List<SprkHeroPanel.Entry>();
		foreach (CachedHeroInfo hero in heroes)
		{
			entries.Add(new SprkHeroPanel.Entry { Hero = hero, Tag = hero.HeroIndex == HeroIndex ? "Đang ở nhà" : null });
		}
		heroPanel.Fill(entries, HeroIndex);
	}

	private void OnChoose(int hero)
	{
		heroPanel.Button.isEnabled = hero != HeroIndex && !Empty;
	}

	private void OnClickChange()
	{
		int chosen = heroPanel.Chosen;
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
}
