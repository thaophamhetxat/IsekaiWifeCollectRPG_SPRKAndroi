using System;
using System.Collections;
using System.Collections.Generic;
using NGame2;
using NGame2.N3D;
using NGame2.NAccount;
using NGame2.NRender;
using NGame2.NRender.NRenderFacade;
using NGame2.NUI;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWindow.NBattle;
using NGame2.NUI.NWorldMap;
using NGameAsset;
using NGameAsset.NCreature;
using NShared;
using NVespa;
using NVespa.NNGUIExtension;
using NVespa.NSingleton;
using NVespa.NTask.NRuntime;
using UnityEngine;

/// <summary>
/// Lễ đường, made of the Inn's window: the hall (who can be proposed to, who is
/// married) and the ceremony room (the player's avatar and the Hero before the
/// altar, the priest behind it). The server decides everything
/// (<see cref="SprkWedding"/>); this only shows its replies.
/// </summary>
public sealed class SprkWeddingWindow : SprkInnWindow
{
	private enum List
	{
		None,
		Eligible,
		Spouses
	}

	private const int DefaultAvatar = 1;

	/// <summary>Baudouin, a priest; what stands at the altar is only "Cha xứ".</summary>
	internal static int PriestHero = 24;

	/// <summary>The priest's model is his five-star one (Hero_Baudouin_Vari05).</summary>
	private const int PriestStar = 5;

	/// <summary>The priest's motions, as his creature data names them.</summary>
	internal static readonly AnimationKeyData PriestVictory = new AnimationKeyData(DefineCreature.EMotion.NamedAction, "Victory");

	private static readonly AnimationKeyData PriestTalk = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "Talk");

	/// <summary>"Sao mới thánh linh" (SKILL_NAME_2410), Baudouin's first skill.</summary>
	private static readonly AnimationKeyData PriestBlessing = new AnimationKeyData(DefineCreature.EMotion.NamedAction, "Skill1");

	/// <summary>Skill1's clip length (3.1 s): the wedding is asked for only after it.</summary>
	private const float BlessingTime = 3.1f;

	/// <summary>When the clip did not start (model not loaded), no longer than this.</summary>
	private const float BlessingLimit = 5f;

	/// <summary>Pixels per metre of a model, its feet's height and its place.</summary>
	private const float CoupleScale = 440f;

	private const float CoupleFeet = -500f;

	private const float AvatarX = -386f;

	private const float HeroX = 450f;

	private const float PriestScale = 330f;

	private const float PriestFeet = -430f;

	private const float PriestZ = -700f;

	/// <summary>How long the ring is shown before the way back to Orvel.</summary>
	private const float RingTime = 4.5f;

	[NonSerialized]
	private UIButton propose;

	[NonSerialized]
	private UIButton enter;

	[NonSerialized]
	private UIButton spouses;

	[NonSerialized]
	private UIButton interact;

	[NonSerialized]
	private UIButton marry;

	[NonSerialized]
	private SprkHeroPanel panel;

	[NonSerialized]
	private UILabel empty;

	[NonSerialized]
	private GameObject chat;

	[NonSerialized]
	private GameObject plate;

	[NonSerialized]
	private GameObject ring;

	[NonSerialized]
	private UILabel ringText;

	[NonSerialized]
	private Texture2D ringPicture;

	[NonSerialized]
	private Transform avatarRoot;

	[NonSerialized]
	private Transform priestRoot;

	[NonSerialized]
	private RenderFacade avatar;

	[NonSerialized]
	private RenderFacade priest;

	private SprkWeddingState state;

	/// <summary>The Hero in the ceremony room, or 0 in the hall.</summary>
	private int partner;

	private List shown;

	private SprkWeddingLines.Line[] lines;

	private int line;

	/// <summary>A request is under way or the rooms change.</summary>
	private bool waiting;

	/// <summary>When to leave after the wedding, or 0.</summary>
	private float leaveTime;

	/// <summary>When the game's reward popup for the new ring opens (Prompt 7), or 0.</summary>
	private float rewardTime;

	/// <summary>The ring the wedding gave, shown in the reward popup.</summary>
	private EquipItemInfo[] rewardRings;

	/// <summary>The reward popup is open: Orvel waits until it is closed.</summary>
	private bool rewardOpen;

	[NonSerialized]
	private Item3dModelPopup direction;

	/// <summary>Set while the effect is still loading.</summary>
	[NonSerialized]
	private EquipItemInfo[] directionRings;

	[NonSerialized]
	private float directionDeadline;

	private const float DirectionLoadLimit = 8f;

	/// <summary>The ring scene is shown this long before the reward popup opens.</summary>
	private const float RewardDelay = 1.5f;

	/// <summary>When the priest began the blessing before a wedding, or 0.</summary>
	private float blessStart;

	/// <summary>The Hero the blessing is for.</summary>
	private int blessHero;

	private bool Married => state != null && state.Spouse(partner) != null;

	// ---- Layout -------------------------------------------------------------

	internal override void Layout(Kit kit)
	{
		ringPicture = new Texture2D(2, 2, TextureFormat.RGBA32, mipChain: false);
		ringPicture.wrapMode = TextureWrapMode.Clamp;
		ringPicture.LoadImage(SprkEmbeddedResources.Read(typeof(SprkImageRecovery).Assembly, "SprkIcons.Item." + SprkWeddingRing.FallbackIcon + ".png"), markNonReadable: false);

		UIAtlas frames = kit.Frame.GetComponent<UISprite>().atlas;

		propose = MenuButton(kit.Left, "Button_Wedding_propose", "Cầu hôn", 232f, 850f, () => OnClickList(List.Eligible));
		enter = MenuButton(kit.Left, "Button_Wedding_enter", "Vào lễ đường", 232f, 850f, () => Go(state.Fiancee));
		spouses = MenuButton(kit.Left, "Button_Wedding_spouses", "Danh sách bạn đời", 232f, 752f, () => OnClickList(List.Spouses));
		interact = MenuButton(kit.Left, "Button_Wedding_interact", "Tương tác", 232f, 850f, OnClickInteract);
		marry = BlueButton(kit.Blue, kit.Root, "Button_Wedding_marry", "Cầu hôn", 32f, -60f, 480, 120, OnClickMarry);
		marry.GetComponent<UISprite>().depth = 90;
		UILabel big = marry.GetComponentInChildren<UILabel>(includeInactive: true);
		big.depth = 91;
		big.fontSize = 56;

		panel = new SprkHeroPanel(kit, "SprkWeddingPanel", OnChoose, OnClickPanel);
		panel.OnTouch = OnTouchHero;
		empty = AddText(panel.Root, "Empty", -390f, 500, 240, 30, NGUIText.Alignment.Center);

		kit.Actions.gameObject.SetActive(value: false);
		chat = HeroChatLabel.transform.parent.gameObject;
		plate = heroName.transform.parent.gameObject;
		UIWidget touch = NGUITools.AddChild<UIWidget>(chat);
		touch.name = "SprkNextLine";
		touch.depth = 85;
		touch.width = 2360;
		touch.height = 348;
		touch.gameObject.AddComponent<BoxCollider>().size = new Vector3(touch.width, touch.height, 0f);
		EventDelegate.Add(touch.gameObject.AddComponent<UIEventTrigger>().onClick, OnTouchLine);

		ring = new GameObject("SprkWeddingRing");
		ring.transform.SetParent(kit.Root, worldPositionStays: false);
		AddRing(ring, frames, 200, 210).transform.localPosition = new Vector3(0f, 130f, 0f);
		ringText = AddText(ring, "Text", -40f, 1500, 120, 46, NGUIText.Alignment.Center);
		ringText.depth = 212;
		UISprite back = NGUITools.AddChild<UISprite>(ring);
		back.name = "Back";
		back.atlas = frames;
		back.spriteName = "box_popup_subframe";
		back.type = UIBasicSprite.Type.Sliced;
		back.depth = 205;
		back.width = 1600;
		back.height = 110;
		back.transform.localPosition = new Vector3(0f, -40f, 0f);
	}

	/// <summary>The ring's picture in the kit's thin gold frame, like an item.</summary>
	private UITexture AddRing(GameObject parent, UIAtlas frames, int size, int depth)
	{
		UITexture picture = NGUITools.AddChild<UITexture>(parent);
		picture.name = "Ring";
		picture.mainTexture = ringPicture;
		picture.width = size;
		picture.height = size;
		picture.depth = depth;
		UISprite edge = NGUITools.AddChild<UISprite>(picture.gameObject);
		edge.name = "Frame";
		edge.atlas = frames;
		edge.spriteName = "Common_Main_Frame_Small";
		edge.type = UIBasicSprite.Type.Sliced;
		edge.centerType = UIBasicSprite.AdvancedType.Invisible;
		edge.depth = depth + 1;
		edge.width = size + 8;
		edge.height = size + 8;
		return picture;
	}

	private static UILabel AddText(GameObject parent, string name, float y, int width, int height, int size, NGUIText.Alignment alignment)
	{
		UILabel label = NGUITools.AddChild<UILabel>(parent);
		label.name = name;
		label.depth = 30;
		label.overflowMethod = UILabel.Overflow.ShrinkContent;
		label.alignment = alignment;
		label.width = width;
		label.height = height;
		label.transform.localPosition = new Vector3(0f, y, 0f);
		SprkHome.Caption(label, "", size);
		return label;
	}

	// ---- The hall and the ceremony room -------------------------------------

	internal void Enter(SprkWeddingState reply)
	{
		// The Inn's window cannot open without a Hero; in the hall nobody is shown.
		CachedHeroInfo[] heroes = GlobalAutoBehaviour<AccountManager>.instance.GetHeroInfos();
		if (heroes.Length == 0)
		{
			CenterMessage.Open("Chưa có hero nào.");
			return;
		}
		state = reply;
		partner = 0;
		waiting = true;
		new DelegateTask(OpenAsync(heroes[0], isSelectHero: false)).Commit();
	}

	/// <summary>To the ceremony room with this Hero, or (0) back to the hall.</summary>
	private void Go(int hero)
	{
		HeroInfo info = hero == 0 ? HeroInfo : SprkHome.Owned(hero);
		if (waiting || info == null)
		{
			return;
		}
		waiting = true;
		partner = hero;
		new DelegateTask(ReloadAsync(info)).Commit();
	}

	/// <summary>Called under the black screen, before the Heroes appear.</summary>
	public override void UpdateUI(bool bSelectHero, bool BaseSpeakAction = true)
	{
		bool hall = partner == 0;
		Background.Show(hall ? SprkHomeBackground.Hall : SprkHomeBackground.Altar);
		spouses.gameObject.SetActive(hall);
		interact.gameObject.SetActive(!hall);
		marry.gameObject.SetActive(value: false);
		ring.SetActive(value: false);
		leaveTime = 0f;
		rewardTime = 0f;
		rewardRings = null;
		directionRings = null;
		blessStart = 0f;
		EndTalk();
		ShowList(List.None);
		ShowMoney();
		waiting = false;
	}

	protected override void InitHeroModel(string npcCode = "")
	{
		if (partner == 0)
		{
			return;
		}
		base.InitHeroModel(npcCode);
		Quaternion front = HeroTransform.localRotation;
		Stand(HeroTransform, CoupleScale, HeroX, CoupleFeet, HeroTransform.localPosition.z);

		if (avatarRoot == null)
		{
			avatarRoot = AddRoot("SprkAvatarRoot", HeroTransform.parent);
		}
		BuildAvatar(avatarRoot);
		Stand(avatarRoot, CoupleScale, AvatarX, CoupleFeet, HeroTransform.localPosition.z);
		avatarRoot.localRotation = front;

		// On the picture's camera, between it and the altar's copy.
		priestRoot = AddRoot("SprkPriestRoot", Background.Behind);
		InitHeroModel(ref priest, Priest(), priestRoot);
		priest.Action.SetCustomIdle(PriestTalk);
		Stand(priestRoot, PriestScale, 0f, PriestFeet, PriestZ);
		priestRoot.localRotation = front;
	}

	private static Transform AddRoot(string name, Transform parent)
	{
		GameObject root = new GameObject(name);
		root.layer = parent.gameObject.layer;
		root.transform.SetParent(parent, worldPositionStays: false);
		return root.transform;
	}

	private static void Stand(Transform root, float scale, float x, float y, float z)
	{
		root.localScale = new Vector3(scale, scale, scale);
		root.localPosition = new Vector3(x, y, z);
	}

	private static HeroInfo Stranger(int hero)
	{
		return new CachedHeroInfo(GameRoot.Instance.CreatureDataContainer.GetData(hero));
	}

	/// <summary>Baudouin as the priest: his five-star model.</summary>
	internal static HeroInfo Priest()
	{
		HeroInfo priest = Stranger(PriestHero);
		priest.Star = PriestStar;
		return priest;
	}

	/// <summary>The player's avatar as it walks in Orvel; the default Hero when the
	/// avatar is the very Hero at the altar.</summary>
	private void BuildAvatar(Transform root)
	{
		int index = GlobalAutoBehaviour<AccountManager>.instance.UserManager.AvatarHeroIndex;
		if (new UIAvatarHelper.AvatarInfo(index).HeroIndex == partner)
		{
			InitHeroModel(ref avatar, Stranger(DefaultAvatar), root);
			return;
		}
		RenderFacadeBuilder builder = MapLayout.CreateAvatarHeroRenderFacadeBuilder(index);
		builder.ParentTm = root;
		builder.LoadLevel = CreatureStock.ELoadLevel.IncludeFacial;
		avatar = builder.Build().DISABLEGROUNDCLIP();
		avatar.Action.SetCustomIdle(new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "Normal"));
		avatar.Action.SetDirection(VectorXZ.zero, blendMotion: false);
	}

	private void ReleaseGuests()
	{
		RenderFacadeBuilder.ReleaseRenderFacade(avatar);
		RenderFacadeBuilder.ReleaseRenderFacade(priest);
		avatar = null;
		priest = null;
		if (priestRoot != null)
		{
			Destroy(priestRoot.gameObject);
			priestRoot = null;
		}
	}

	public override void Reset()
	{
		base.Reset();
		ReleaseGuests();
	}

	public override void UpdateDerived()
	{
		base.UpdateDerived();
		if (avatar != null)
		{
			avatar.ChainUpdate();
		}
		if (priest != null)
		{
			priest.ChainUpdate();
		}
		if (leaveTime > 0f && Time.unscaledTime >= leaveTime)
		{
			Leave();
		}
		if (rewardTime > 0f && Time.unscaledTime >= rewardTime)
		{
			rewardTime = 0f;
			OpenReward();
		}
		WatchDirection();
		if (blessStart > 0f && Blessed(Time.unscaledTime - blessStart))
		{
			blessStart = 0f;
			Wed(blessHero);
		}
	}

	/// <summary>To Orvel, where the avatar still stands at Lễ đường.</summary>
	private void Leave()
	{
		leaveTime = 0f;
		rewardTime = 0f;
		OnClickClose();
	}

	/// <summary>The new ring shown like a new unique weapon; tapping it away leads back to Orvel.
	/// Without a ring in the reply (she held hers already) Orvel comes after RingTime.</summary>
	private void OpenReward()
	{
		EquipItemInfo[] rings = rewardRings;
		rewardRings = null;
		if (rings == null || rings.Length == 0 || !IsOpen())
		{
			leaveTime = Time.unscaledTime + RingTime - RewardDelay;
			return;
		}
		rewardOpen = true;
		int item = rings[0].ItemIndex;
		direction = SprkWeddingRingDirection.Open(SprkWeddingRing.Name(item), HeroName(item - SprkWeddingRing.First), RingPng(item), RewardClosed);
		if (direction != null)
		{
			directionRings = rings;
			directionDeadline = Time.unscaledTime + DirectionLoadLimit;
			return;
		}
		OpenPlainReward(rings);
	}

	private void RewardClosed()
	{
		direction = null;
		directionRings = null;
		rewardOpen = false;
		if (IsOpen())
		{
			leaveTime = Time.unscaledTime + 0.3f;
		}
	}

	/// <summary>Only when the effect cannot load: the game's plain reward popup.</summary>
	private void OpenPlainReward(EquipItemInfo[] rings)
	{
		BaseRewardPopup popup = BaseRewardPopup.OpenPopup(new BaseRewardPopup.PopupOpenData().SetTitle(SprkWeddingRing.Name(rings[0].ItemIndex)).SetEquipResultInfos(rings), isGlobal: true, RewardClosed);
		if (popup == null)
		{
			rewardOpen = false;
		}
	}

	/// <summary>Falls back to the plain popup when the effect's scene never opens.</summary>
	private void WatchDirection()
	{
		if (directionRings == null)
		{
			return;
		}
		if (direction.IsOpen())
		{
			directionRings = null;
		}
		else if (Time.unscaledTime >= directionDeadline)
		{
			EquipItemInfo[] rings = directionRings;
			direction.Reset();
			direction = null;
			directionRings = null;
			OpenPlainReward(rings);
		}
	}

	/// <summary>Automation only: the popup for the new ring is up.</summary>
	internal bool RewardOpen => rewardOpen;

	private static byte[] RingPng(int item)
	{
		return SprkEmbeddedResources.Read(typeof(SprkImageRecovery).Assembly, SprkWeddingRing.IconResource(item))
			?? SprkEmbeddedResources.Read(typeof(SprkImageRecovery).Assembly, "SprkIcons.Item." + SprkWeddingRing.FallbackIcon + ".png");
	}

	/// <summary>The wife's ring icon in the ring scene (her own, or the shared one).</summary>
	private void ShowRingPicture(int hero)
	{
		byte[] png = RingPng(SprkWeddingRing.First + hero);
		if (png != null)
		{
			ringPicture.LoadImage(png, markNonReadable: false);
		}
	}

	protected override void OnClickExit()
	{
		if (leaveTime > 0f || rewardTime > 0f || rewardOpen || (partner == 0 && !waiting))
		{
			Leave();
		}
		else
		{
			Go(0);
		}
	}

	public override void OnSystemBackButton()
	{
		if (panel.IsShown)
		{
			ShowList(List.None);
			return;
		}
		OnClickExit();
	}

	public override void OnClosing()
	{
		blessStart = 0f;
		panel.Clear();
		ReleaseGuests();
		base.OnClosing();
	}

	protected override void OnDestroy()
	{
		ReleaseGuests();
		Destroy(ringPicture);
		base.OnDestroy();
	}

	// ---- The hall's lists ---------------------------------------------------

	private void OnClickList(List list)
	{
		if (!waiting)
		{
			ShowList(shown == list ? List.None : list);
		}
	}

	private void ShowList(List list)
	{
		shown = list;
		propose.gameObject.SetActive(partner == 0 && state.Fiancee == 0);
		enter.gameObject.SetActive(partner == 0 && state.Fiancee != 0);
		Select(propose, list == List.Eligible);
		Select(spouses, list == List.Spouses);
		panel.Show(list != List.None);
		if (list == List.None)
		{
			return;
		}
		bool wives = list == List.Spouses;
		panel.Name(wives ? "Người bạn đời" : "Đủ điều kiện kết hôn", wives ? "Vào lễ đường" : "Cầu hôn");
		panel.Resize(520, 404);
		List<SprkHeroPanel.Entry> entries = new List<SprkHeroPanel.Entry>();
		foreach (SprkWeddingState.Person person in wives ? state.Spouses : state.Eligible)
		{
			if (SprkHome.Owned(person.Hero) is CachedHeroInfo hero)
			{
				// The wives are only portraits; touching one shows the card.
				entries.Add(new SprkHeroPanel.Entry { Hero = hero, Line = person.Title, PortraitOnly = wives });
			}
		}
		empty.text = entries.Count > 0 ? ""
			: wives ? "Bạn chưa kết hôn với ai."
			: "Chưa có ai đủ điều kiện kết hôn.\n\nHero nữ trưởng thành cần đạt " + Dots(state.Point) + " độ thân hữu ở phòng Nhà.";
		panel.Button.gameObject.SetActive(entries.Count > 0);
		panel.Fill(entries, entries.Count > 0 ? entries[0].Hero.HeroIndex : 0, wives ? 180f : 226f);
	}

	private void OnChoose(int hero)
	{
	}

	/// <summary>A wife's portrait: the game's item card with her ring.</summary>
	private void OnTouchHero(int hero)
	{
		SprkWeddingState.Person wife = shown == List.Spouses && !waiting ? state.Spouse(hero) : null;
		if (wife == null)
		{
			return;
		}
		SprkSpouseCard.Open(SprkWeddingRing.First + hero, HeroName(hero), SpouseText(wife));
	}

	/// <summary>What the card says about a wife.</summary>
	internal string SpouseText(SprkWeddingState.Person wife)
	{
		return "Tình trạng hôn nhân: Đã kết hôn"
			+ "\nNgày kết hôn: " + wife.Date
			+ "\nThời gian đã kết hôn: " + wife.Days + " ngày"
			+ "\nBuff hôn nhân: ATK +" + Dots(state.Buff[0]) + " / HP +" + Dots(state.Buff[1]) + " / DEF +" + Dots(state.Buff[2]);
	}

	private void OnClickPanel()
	{
		int hero = panel.Chosen;
		if (waiting || hero == 0)
		{
			return;
		}
		if (shown == List.Spouses)
		{
			Go(hero);
			return;
		}
		Request("propose", hero, delegate
		{
			ShowList(List.None);
		});
	}

	/// <summary>Automation only: the panel's "Cầu hôn" then the altar, or the wedding the
	/// confirmation's Yes starts.</summary>
	internal void AutomationWed(string step, int hero)
	{
		if (step == "propose")
		{
			Request("propose", hero, delegate
			{
				ShowList(List.None);
				Go(hero);
			});
		}
		else
		{
			Marry();
		}
	}

	private static string HeroName(int hero)
	{
		return GameRoot.Instance.CreatureDataContainer.GetData(hero)?.Name ?? "";
	}

	// ---- The ceremony -------------------------------------------------------

	private void OnClickInteract()
	{
		if (waiting || lines != null)
		{
			return;
		}
		marry.gameObject.SetActive(value: false);
		lines = Married ? new SprkWeddingLines.Line[1] { new SprkWeddingLines.Line(priest: false, Pick(SprkWeddingLines.Couple)) } : SprkWeddingLines.Ceremony;
		line = -1;
		OnTouchLine();
	}

	/// <summary>The next line, or the end of the talk.</summary>
	private void OnTouchLine()
	{
		if (waiting || lines == null)
		{
			return;
		}
		if (++line >= lines.Length)
		{
			EndTalk();
			marry.gameObject.SetActive(!Married);
			return;
		}
		chat.SetActive(value: true);
		plate.SetActive(value: true);
		heroName.text = lines[line].Priest ? SprkWeddingLines.PriestName : HeroName(partner);
		HeroChatLabel.text = lines[line].Text;
		if (!lines[line].Priest)
		{
			Gesture(FriendlyActionType.Conversation, voice: false);
		}
	}

	/// <summary>Automation only: "speaker: line", or nothing.</summary>
	internal string Talk => lines != null ? heroName.text + ": " + HeroChatLabel.text : "";

	private void EndTalk()
	{
		lines = null;
		chat.SetActive(value: false);
		plate.SetActive(value: false);
	}

	private void OnClickMarry()
	{
		if (!waiting)
		{
			MessagePopup.Open("Cầu hôn", SprkWeddingLines.Confirm(HeroName(partner)), Marry, delegate
			{
			});
		}
	}

	/// <summary>The priest first blesses the couple ("Sao mới thánh linh"); only
	/// when that is over is the wedding asked for and the ring given.</summary>
	private void Marry()
	{
		int hero = partner;
		if (waiting || hero == 0 || !IsOpen())
		{
			return;
		}
		waiting = true;
		marry.gameObject.SetActive(value: false);
		interact.gameObject.SetActive(value: false);
		EndTalk();
		blessHero = hero;
		blessStart = Mathf.Max(Time.unscaledTime, 0.001f);
		if (priest != null)
		{
			priest.Action.Motion(new NGame2.NRender.NRenderFacade.AnimationData.StockData
			{
				State = NGame2.NRender.NRenderFacade.AnimationData.EState.Action,
				AnimationKey = PriestBlessing,
				MotionEnd = DefineCreature.EMotionEnd.End
			}, blendMotion: true, null);
		}
	}

	/// <summary>The whole clip has played and the priest is back to talking (or
	/// there is no priest, or the clip never started).</summary>
	private bool Blessed(float elapsed)
	{
		if (elapsed >= BlessingLimit || priest == null)
		{
			return true;
		}
		return elapsed >= BlessingTime && priest.Action.IsIdle();
	}

	/// <summary>Automation only: the blessing is under way.</summary>
	internal bool Blessing => blessStart > 0f;

	private void Wed(int hero)
	{
		waiting = false;
		if (hero != partner || !IsOpen())
		{
			return;
		}
		Request("marry", hero, delegate
		{
			marry.gameObject.SetActive(value: false);
			interact.gameObject.SetActive(value: false);
			ShowRingPicture(hero);
			ringText.text = SprkWeddingLines.Ring(HeroName(hero));
			ring.SetActive(value: true);
			Gesture(FriendlyActionType.Gift);
			// Nothing more to press: the reward popup opens, then the way back to Orvel
			// comes by itself once it is closed.
			waiting = true;
			rewardRings = Rings(state, hero);
			rewardTime = Time.unscaledTime + RewardDelay;
		}, delegate
		{
			// Not married: the buttons come back and the priest still talks.
			interact.gameObject.SetActive(value: true);
			marry.gameObject.SetActive(!Married);
		});
	}

	/// <summary>Asks the server. What a wedding changed counts even when the window
	/// was left before the reply; only <paramref name="onDone"/> is then skipped.</summary>
	private void Request(string action, int hero, System.Action onDone, System.Action onFail = null)
	{
		waiting = true;
		SprkWedding.Call(action, hero, delegate(SprkWeddingState reply)
		{
			waiting = false;
			Apply(reply);
			if (!IsOpen())
			{
				return;
			}
			state = reply;
			if (reply.Reason != "")
			{
				CenterMessage.Open(reply.Reason == "Married" ? HeroName(hero) + " đã là bạn đời của bạn rồi." : HeroName(hero) + " chưa đủ điều kiện kết hôn.");
				onFail?.Invoke();
				return;
			}
			onDone();
		}, delegate(string error)
		{
			waiting = false;
			CenterMessage.Open(error);
			if (IsOpen())
			{
				onFail?.Invoke();
			}
		});
	}

	/// <summary>The wife's ring in a marry reply (none when she held it already).</summary>
	private static EquipItemInfo[] Rings(SprkWeddingState reply, int hero)
	{
		List<EquipItemInfo> rings = new List<EquipItemInfo>();
		if (reply != null)
		{
			foreach (IDictionary item in reply.EquipItems)
			{
				EquipItemInfo info = JM_NShared_EquipItemInfo.Parse(item);
				if (info != null && info.ItemIndex == SprkWeddingRing.First + hero)
				{
					rings.Add(info);
				}
			}
		}
		return rings.ToArray();
	}

	/// <summary>The ring goes to the bag and the buff to the wives' stats.</summary>
	private static void Apply(SprkWeddingState reply)
	{
		AccountManager account = GlobalAutoBehaviour<AccountManager>.instance;
		if (reply.Items.Count > 0)
		{
			List<ItemResultInfo> items = new List<ItemResultInfo>();
			foreach (IDictionary item in reply.Items)
			{
				items.Add(JM_NShared_ItemResultInfo.Parse(item));
			}
			account.ItemManager.Apply(items.ToArray());
		}
		if (reply.EquipItems.Count > 0)
		{
			List<EquipItemInfo> equips = new List<EquipItemInfo>();
			foreach (IDictionary item in reply.EquipItems)
			{
				equips.Add(JM_NShared_EquipItemInfo.Parse(item));
			}
			account.EquipItemManager.Apply(equips);
		}
		foreach (SprkWeddingState.Person wife in reply.Spouses)
		{
			HeroInfo hero = account.GetHeroInfo(wife.Hero);
			if (hero != null)
			{
				hero.SprkMarried = 1;
			}
		}
	}
}
