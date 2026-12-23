using System;
using System.Collections.Generic;
using LitJson;
using NGame2.N3D;
using NGame2.NAccount;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NManager;
using NGame2.NUI.NRender3D;
using NGameAsset;
using NGameAsset.NCreature;
using NShared;
using NVespa;
using NVespa.NGlobal;
using NVespa.NNGUIExtension;
using NVespa.NPrefab2;
using NVespa.NSingleton;
using UnityEngine;

namespace NGame2.NUI.NWindow;

public class BossMonsterInfoBook : BaseWindow
{
	[Serializable]
	public class AdjustCameraData : IBuilder, ILoadJson, IJsonInterface, IMakeJson
	{
		public int ChapterIndex;

		public int DungeonIndex;

		public float CreatureScale = 1f;

		public float CreatureDirAngle;

		public float CameraHeightAdd;

		public float CameraAngleX = 5f;

		public float CameraAngleY = 5f;

		bool ILoadJson.Load(JsonData json)
		{
			ChapterIndex = json["ChapterIndex"].GETINT(ChapterIndex);
			DungeonIndex = json["DungeonIndex"].GETINT(DungeonIndex);
			CreatureScale = json["CreatureScale"].GETFLOAT(CreatureScale);
			CreatureDirAngle = json["CreatureDirAngle"].GETFLOAT(CreatureDirAngle);
			CameraHeightAdd = json["CameraHeightAdd"].GETFLOAT(CameraHeightAdd);
			CameraAngleX = json["CameraAngleX"].GETFLOAT(CameraAngleX);
			CameraAngleY = json["CameraAngleY"].GETFLOAT(CameraAngleY);
			return true;
		}

		JsonData IMakeJson.MakeJson()
		{
			JsonData jsonData = new JsonData();
			jsonData.AddFieldLong("ChapterIndex", ChapterIndex);
			jsonData.AddFieldLong("DungeonIndex", DungeonIndex);
			jsonData.AddFieldDouble("CreatureScale", CreatureScale);
			jsonData.AddFieldDouble("CreatureDirAngle", CreatureDirAngle);
			jsonData.AddFieldDouble("CameraHeightAdd", CameraHeightAdd);
			jsonData.AddFieldDouble("CameraAngleX", CameraAngleX);
			jsonData.AddFieldDouble("CameraAngleY", CameraAngleY);
			return jsonData;
		}
	}

	public interface Listener
	{
		void OnPrevMonster();

		void OnNextMonster();

		void OnToggle(EToggle toggle);
	}

	public enum EToggle
	{
		None,
		Profile,
		Skill,
		Stat
	}

	[Serializable]
	public class TabInfo
	{
		public EToggle EToggleType;

		public UIToggle Toggle;

		public Transform DisableTransform;
	}

	public struct BossMonsterInfo
	{
		public Listener IListener;

		public ArchiveType ArchiveType;

		public MonsterHeroInfo MonsterHeroInfo;

		public string PreviewBg;
	}

	[HideInInspector]
	public AdjustCameraData DefaultAdjustCamera = new AdjustCameraData();

	public const string PrefabPath = "Resources/Prefab2/Window/IllustratedBook/BossMonsterInfoBook";

	public UILabel LabelMonsterName;

	public UILabel LabelNamePrefix;

	public UILabel LabelProfileName;

	public UILabel LabelProfileNamePrefix;

	public UIWidget PortraitWidget;

	public UIBundleLoader PortraitBundleTex;

	public UITexture MonsterPreviewTexture;

	public List<TabInfo> TabInfoList = new List<TabInfo>();

	public UIWidget WidgetProfile;

	public UIWidget WidgetSkill;

	public UIWidget WidgetStat;

	public UILabel Label_ArchiveStory;

	public UISimpleGrid AttrTypeIconGrid;

	public UILabel Label_Type;

	public UILabel Label_Hp;

	public UILabel Label_Attack;

	public UILabel Label_PDefense;

	public UILabel Label_MDefense;

	public UIScrollView Scroll_ArchiveStory;

	public RaidInfoSkillList SkillList;

	public Transform DisableSkillTabTransform;

	public Transform DisableStatTabTransform;

	[SerializeField]
	private UILabel LbMonsterTribe;

	private EToggle _toggle = EToggle.Profile;

	private Listener _listener;

	private MonsterHeroInfo _monsterInfo;

	private HeroPreview _monsterPreview;

	private CreatureData _monsterData;

	private ArchiveType _curArchiveType;

	private AdjustCameraData _bossAdjustCamera;

	private BossMonsterInfo? _bossMonsterInfo;

	// SPRK: Tower of Challenge floors 81-150 open this book as a popup (see OpenTower).
	private bool _towerMode;

	[NonSerialized]
	private bool _towerDestroyed;

	private const int TowerTierFirst = 50018100;

	private const int TowerTierLast = 50025099;

	private List<RaidSkillComponent> _skillComponentList = new List<RaidSkillComponent>();

	private List<SkillTypeIconComponent> _ListSkillTypeIcons = new List<SkillTypeIconComponent>();

	public MonsterHeroInfo MonsterInfo => _monsterInfo;

	private bool EnableSkillToggle
	{
		get
		{
			if (_towerMode)
			{
				return TowerHasSkills();
			}
			if (_curArchiveType == ArchiveType.GuildRaid)
			{
				if (_monsterData == null)
				{
					return false;
				}
				List<int> skillIndexList = _monsterData.GetSkillIndexList(includeExtra: true);
				if (__Extension_Method_ICollection__.IsNullOrEmpty(skillIndexList))
				{
					return false;
				}
				for (int i = 0; i < skillIndexList.Count; i++)
				{
					if (skillIndexList[i] > 0)
					{
						return true;
					}
				}
				return false;
			}
			if (_curArchiveType != ArchiveType.Conquest && _curArchiveType != ArchiveType.ChapterBoss)
			{
				return _curArchiveType != ArchiveType.Eclipse;
			}
			return false;
		}
	}

	private bool EnableStatToggle
	{
		get
		{
			if (_towerMode)
			{
				return true;
			}
			if (_curArchiveType != ArchiveType.Conquest && _curArchiveType != ArchiveType.ChapterBoss)
			{
				return _curArchiveType == ArchiveType.Eclipse;
			}
			return true;
		}
	}

	private string CirclePortraitPath
	{
		get
		{
			if (_monsterData == null)
			{
				return string.Empty;
			}
			if (_monsterInfo == null || _monsterInfo.HeroInfo == null)
			{
				return string.Empty;
			}
			sbyte star = _monsterInfo.HeroInfo.Star;
			string text = _monsterData.CodeName;
			if (_curArchiveType == ArchiveType.GuildRaid)
			{
				star = 0;
				text = GetGuildRaidEtcCirclePortraitPath("GuildRaidRefinementETC_1");
				if (String_Extension_Method.IsNullOrEmpty(text))
				{
					text = GetGuildRaidEtcCirclePortraitPath("GuildRaidRefinementETC_2");
				}
				if (String_Extension_Method.IsNullOrEmpty(text))
				{
					star = _monsterInfo.HeroInfo.Star;
					text = _monsterData.CodeName;
				}
			}
			return UIHelper.GetMonsterCirclePortraitPath(text, star);
		}
	}

	/// <summary>SPRK: true for a boss of the Tower of Challenge above floor 80 (its own MonsterTier rows).</summary>
	public static bool IsTowerBoss(MonsterHeroInfo info)
	{
		return info != null && info.HeroInfo != null && info.Tier >= TowerTierFirst && info.Tier <= TowerTierLast;
	}

	private static BossMonsterInfoBook _towerBook;

	/// <summary>SPRK: the tower boss page while it is open (for the automation probe).</summary>
	public static BossMonsterInfoBook TowerBook => _towerBook;

	private Transform _towerFrame;

	// One unit of the tower frame in units of this page (the two windows can sit under roots of different scale).
	private float _towerUnit = 1f;

	private const float TowerContentScale = 0.9f;

	private const float TowerTabScale = 0.8f;

	/// <summary>SPRK: shows the monster-book page of a tower boss inside the right frame of the
	/// tower window (under the title bar, over the boss card and the reward row). The page is
	/// the native one with its frames hidden and its parts re-laid out inside that frame; the
	/// MonsterHeroInfo of the floor is used as it is, so level and tier give the real stats.
	/// Returns false when no tower window is open (the caller then keeps the old popup).</summary>
	public static bool OpenTower(MonsterHeroInfo info)
	{
		Transform frame = FindTowerFrame();
		if (frame == null)
		{
			return false;
		}
		CloseTower();
		// The page is re-laid out for the tower, so it never goes back to the window pool: it is
		// registered without its prefab (the popup manager then only forgets it once it closes)
		// and destroys itself when it closes (Reset). A pooled page could be handed out again
		// while an earlier tower page still had its destruction pending.
		BossMonsterInfoBook book = new WindowPrefab<BossMonsterInfoBook>(PrefabPath, GameUIRoot.ELayerType.UI).instance;
		if (book == null)
		{
			return false;
		}
		book.OpenTowerInternal(info, frame);
		GlobalAutoBehaviour<PopupManegement>.instance.Add(null, book);
		return true;
	}

	/// <summary>SPRK: closes the tower boss page, if it is open (X button, floor change, window close).</summary>
	public static void CloseTower()
	{
		BossMonsterInfoBook book = _towerBook;
		_towerBook = null;
		if (book != null && book._towerMode)
		{
			// the boss card and the reward row come back at once, not after the page's fade
			book.RestoreTowerCard();
			if (book.IsOpen())
			{
				book.Close();
			}
		}
	}

	private static Transform FindTowerFrame()
	{
		NGame2.NUI.NWindow.NTower.ChallengeTowerWindow window = UnityEngine.Object.FindObjectOfType<NGame2.NUI.NWindow.NTower.ChallengeTowerWindow>();
		if (window == null)
		{
			return null;
		}
		foreach (UIWidget widget in window.GetComponentsInChildren<UIWidget>(includeInactive: true))
		{
			if (widget.name == "Sprite_Frame2")
			{
				return widget.transform;
			}
		}
		return null;
	}

	private void OpenTowerInternal(MonsterHeroInfo info, Transform frame)
	{
		base.Open();
		_towerMode = true;
		_towerBook = this;
		_towerFrame = frame;
		Vector3 rootScale = transform.localScale;
		transform.localScale = Vector3.one;
		try
		{
			_towerUnit = _towerFrame.lossyScale.x / Mathf.Max(transform.lossyScale.x, 0.0001f);
			LayoutTower(info);
		}
		catch (Exception ex)
		{
			Debug.LogError("SPRK tower boss book: layout failed: " + ex);
		}
		transform.localScale = rootScale;
		BossMonsterInfo value = default(BossMonsterInfo);
		value.ArchiveType = ArchiveType.None;
		value.IListener = null;
		value.MonsterHeroInfo = info;
		value.PreviewBg = "";
		Init(value);
		try
		{
			HideTowerDecor();
		}
		catch (Exception ex2)
		{
			Debug.LogError("SPRK tower boss book: decor failed: " + ex2);
		}
	}

	// A point of the tower frame (its own units, origin at its centre) in world space.
	private Vector3 TowerPoint(float x, float y)
	{
		return _towerFrame.TransformPoint(new Vector3(x, y, 0f));
	}

	// A length in the units of the frame, as a world vector.
	private Vector3 TowerSize(float x, float y)
	{
		return new Vector3(x, y, 0f) * transform.lossyScale.x;
	}

	private UITexture TowerRect(Transform parent, string name, float x, float y, float width, float height, Color color, int depth)
	{
		UITexture rect = NGUITools.AddChild<UITexture>(parent.gameObject);
		rect.name = name;
		rect.mainTexture = Texture2D.whiteTexture;
		rect.color = color;
		rect.width = Mathf.RoundToInt(width * _towerUnit);
		rect.height = Mathf.RoundToInt(height * _towerUnit);
		rect.depth = depth;
		rect.transform.position = TowerPoint(x, y);
		return rect;
	}

	private static Transform Child(Transform root, string path)
	{
		Transform found = root.Find(path);
		if (found == null)
		{
			throw new InvalidOperationException("tower boss book: missing " + path);
		}
		return found;
	}

	private void LayoutTower(MonsterHeroInfo info)
	{
		// The native page is full screen: its panels hide everything drawn under them (occlusion culling).
		// This page sits inside the tower window, which has to stay visible.
		foreach (UIPanel panel in GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			panel.OcclusionFullScreen = false;
			panel.OcclusionWidget = null;
		}
		Transform root = Child(transform, "Panel/Root");
		// An invisible plate over the boss card and the reward row, inside the frame's border and
		// below the title bar: it only takes the clicks of what it covers. The page stands on the
		// tower's own backdrop (black with the blue lightning mist), see HideTowerCard.
		// (Not fully transparent: NGUI ignores the collider of a widget it does not see.)
		UITexture plate = TowerRect(root, "SPRK Plate", 0f, -4f, 1232f, 636f, new Color(0f, 0f, 0f, 0.01f), 1);
		NGUITools.AddWidgetCollider(plate.gameObject);
		HideTowerCard();
		// Every frame, box and ornament of the native page goes; the tabs, the model and the
		// lists keep their own look.
		foreach (UIWidget widget in GetComponentsInChildren<UIWidget>(includeInactive: true))
		{
			if (widget == plate || widget == MonsterPreviewTexture || widget is UILabel || !(widget is UISprite || widget is UITileTexture || widget is UITexture))
			{
				continue;
			}
			if (IsTowerTabPart(widget.transform))
			{
				continue;
			}
			widget.enabled = false;
		}
		// Model (left): the render target takes the size of the texture, so it is set before Init.
		MonsterPreviewTexture.pivot = UIWidget.Pivot.Center;
		MonsterPreviewTexture.width = Mathf.RoundToInt(500f * _towerUnit);
		MonsterPreviewTexture.height = Mathf.RoundToInt(575f * _towerUnit);
		MonsterPreviewTexture.transform.position = TowerPoint(-362f, -25f);
		// Name and level above the model.
		LabelMonsterName.pivot = UIWidget.Pivot.Left;
		LabelMonsterName.alignment = NGUIText.Alignment.Left;
		// a long name shrinks instead of running into the level
		LabelMonsterName.overflowMethod = UILabel.Overflow.ShrinkContent;
		LabelMonsterName.width = 300;
		LabelMonsterName.transform.localScale = Vector3.one * _towerUnit;
		LabelMonsterName.transform.position = TowerPoint(-600f, 285f);
		LabelNamePrefix.gameObject.SetActive(value: false);
		PortraitWidget.gameObject.SetActive(value: false);
		UILabel level = UnityEngine.Object.Instantiate(LabelMonsterName.gameObject, LabelMonsterName.transform.parent).GetComponent<UILabel>();
		level.name = "SPRK Level";
		level.pivot = UIWidget.Pivot.Right;
		level.alignment = NGUIText.Alignment.Right;
		level.width = 150;
		level.transform.localScale = Vector3.one * _towerUnit;
		level.text = "Lv. " + info.HeroInfo.Level;
		level.transform.position = TowerPoint(-115f, 285f);
		// Tabs (top right).
		Transform tabRoot = Child(transform, "Panel/Root/TabRoot");
		tabRoot.localScale = Vector3.one * (TowerTabScale * _towerUnit);
		// a little left of the content's centre: the close button joins the row on the right
		tabRoot.position = TowerPoint(TowerTabX, 278f) - TowerSize(18f * TowerTabScale * _towerUnit, 12f * TowerTabScale * _towerUnit);
		SetupTowerTabs(tabRoot, info);
		CreateTowerCloseButton(tabRoot);
		// Content (below the tabs).
		Place(WidgetProfile.transform, 250f, -25f, 3f, -35f);
		Place(WidgetSkill.transform, 250f, -25f, 1f, 114f);
		Place(WidgetStat.transform, 250f, -25f, -4f, 51f);
		LabelProfileName.gameObject.SetActive(value: false);
		LabelProfileNamePrefix.gameObject.SetActive(value: false);
		Transform statTitle = WidgetStat.transform.Find("SkillBg/BG/GameObject (1)");
		if (statTitle != null)
		{
			statTitle.gameObject.SetActive(value: false);
		}
		TrimSkillList();
		StyleStatRows();
		HideTowerArrows();
	}

	private bool IsTowerTabPart(Transform t)
	{
		Transform tabRoot = Child(transform, "Panel/Root/TabRoot");
		return t.IsChildOf(tabRoot) && (t.name.StartsWith("Toggle_") || t.name.StartsWith("Disable") || (t.parent != null && (t.parent.name.StartsWith("Toggle_") || t.parent.name.StartsWith("Disable"))));
	}

	// Scales a content widget and puts the centre of its visible area (given in its own units) at (x, y) of the frame.
	private void Place(Transform content, float x, float y, float visibleX, float visibleY)
	{
		float scale = TowerContentScale * _towerUnit;
		content.localScale = Vector3.one * scale;
		content.position = TowerPoint(x, y) - TowerSize(visibleX * scale, visibleY * scale);
	}

	private void TrimSkillList()
	{
		if (SkillList == null || SkillList.ScrollViewSkillList == null)
		{
			return;
		}
		UIPanel panel = SkillList.ScrollViewSkillList.GetComponent<UIPanel>();
		if (panel != null)
		{
			Vector4 clip = panel.baseClipRegion;
			float top = clip.y + clip.w * 0.5f;
			panel.baseClipRegion = new Vector4(clip.x, top - 285f, clip.z, 570f);
		}
		UIDragScrollView drag = SkillList.GetComponentInChildren<UIDragScrollView>(includeInactive: true);
		UIWidget dragWidget = drag != null ? drag.GetComponent<UIWidget>() : null;
		if (dragWidget != null)
		{
			float dragTop = dragWidget.transform.localPosition.y + dragWidget.height * 0.5f;
			dragWidget.height = 570;
			dragWidget.transform.localPosition = new Vector3(dragWidget.transform.localPosition.x, dragTop - 285f, dragWidget.transform.localPosition.z);
		}
	}

	// Status rows: name on the left, value on the right, a thin gold line under each.
	private void StyleStatRows()
	{
		Transform grid = WidgetStat.transform.Find("SkillBg/BG/MonsterStatGrid");
		if (grid == null)
		{
			return;
		}
		foreach (Transform row in grid)
		{
			bool first = true;
			foreach (UILabel label in row.GetComponentsInChildren<UILabel>(includeInactive: true))
			{
				bool isName = first;
				first = false;
				foreach (UILocalizeEx localizeEx in label.GetComponents<UILocalizeEx>())
				{
					// the names keep their translation; only the layout changes
				}
				label.color = new Color(0.96f, 0.94f, 0.88f, 1f);
				label.pivot = isName ? UIWidget.Pivot.Left : UIWidget.Pivot.Right;
				label.alignment = isName ? NGUIText.Alignment.Left : NGUIText.Alignment.Right;
				label.width = isName ? 330 : 320;
				label.transform.localPosition = new Vector3(isName ? -320f : 330f, 0f, 0f);
			}
			UITexture line = NGUITools.AddChild<UITexture>(row.gameObject);
			line.name = "SPRK Line";
			line.mainTexture = Texture2D.whiteTexture;
			line.color = new Color(0.72f, 0.57f, 0.22f, 0.8f);
			line.width = 660;
			line.height = 2;
			line.depth = 8;
			line.transform.localPosition = new Vector3(0f, -36f, 0f);
		}
	}

	// Hides one tab of the native page and shows its grey twin (the page has twins for Skill and Stat only).
	private void SetupTowerTabs(Transform tabRoot, MonsterHeroInfo info)
	{
		TabInfo profile = null;
		Transform disableSkill = null;
		foreach (TabInfo tab in TabInfoList)
		{
			if (tab == null || tab.Toggle == null)
			{
				continue;
			}
			if (tab.EToggleType == EToggle.Profile)
			{
				profile = tab;
			}
			if (tab.EToggleType == EToggle.Skill)
			{
				disableSkill = tab.DisableTransform;
			}
			// The labels of the third tab ("General") and of the grey twins are fixed texts of the page.
			foreach (UILabel label in tab.Toggle.GetComponentsInChildren<UILabel>(includeInactive: true))
			{
				foreach (UILocalize localize in label.GetComponents<UILocalize>())
				{
					localize.enabled = tab.EToggleType != EToggle.Stat && localize.enabled;
				}
				if (tab.EToggleType == EToggle.Stat)
				{
					foreach (UILocalizeEx localizeEx in label.GetComponents<UILocalizeEx>())
					{
						localizeEx.enabled = false;
					}
					label.text = "Status";
				}
			}
		}
		if (profile != null && profile.DisableTransform == null && disableSkill != null)
		{
			GameObject twin = UnityEngine.Object.Instantiate(disableSkill.gameObject, disableSkill.parent);
			twin.name = "DisableProfileTab";
			// the twin's anchors point at the tab it was copied from and would pull it back there
			foreach (UIRect rect in twin.GetComponentsInChildren<UIRect>(includeInactive: true))
			{
				rect.leftAnchor.target = null;
				rect.rightAnchor.target = null;
				rect.bottomAnchor.target = null;
				rect.topAnchor.target = null;
			}
			twin.SetActive(value: false);
			profile.DisableTransform = twin.transform;
		}
		foreach (TabInfo tab2 in TabInfoList)
		{
			if (tab2 == null || tab2.Toggle == null)
			{
				continue;
			}
			// the three places of the row (the page keeps them in this order when every tab is live)
			Vector3 place = new Vector3(tab2.EToggleType == EToggle.Profile ? -212f : (tab2.EToggleType == EToggle.Skill ? 18f : 248f), 12f, 0f);
			tab2.Toggle.transform.localPosition = place;
			if (tab2.DisableTransform == null)
			{
				continue;
			}
			tab2.DisableTransform.localPosition = place;
			// a tab with nothing behind it is plainly grey
			foreach (UISprite grey in tab2.DisableTransform.GetComponentsInChildren<UISprite>(includeInactive: true))
			{
				grey.color = new Color(0.55f, 0.55f, 0.58f, 1f);
			}
			string tabText = tab2.EToggleType == EToggle.Profile ? LocalizationManager.GetStringDirect("ARCHIVE_MONSTER_INTRODUCE") : (tab2.EToggleType == EToggle.Skill ? LocalizationManager.GetStringDirect("ARCHIVE_SKILL") : "Status");
			foreach (UILabel twinLabel in tab2.DisableTransform.GetComponentsInChildren<UILabel>(includeInactive: true))
			{
				foreach (UILocalizeEx localizeEx2 in twinLabel.GetComponents<UILocalizeEx>())
				{
					localizeEx2.enabled = false;
				}
				foreach (UILocalize localize2 in twinLabel.GetComponents<UILocalize>())
				{
					localize2.enabled = false;
				}
				twinLabel.text = tabText;
				twinLabel.color = new Color(0.62f, 0.62f, 0.62f, 1f);
				twinLabel.MarkAsChanged();
			}
		}
	}

	// x of the tab row in the frame, and the close button's place and width in the row's units
	// (the tabs sit at -212, 18 and 248 and are 230 wide).
	private const float TowerTabX = 205f;

	private const float TowerCloseX = 437f;

	private const int TowerCloseWidth = 120;

	// The close button is a copy of the Status tab in its unselected look: same frame, same height,
	// at the right end of the tab row.
	private void CreateTowerCloseButton(Transform tabRoot)
	{
		Transform status = Child(tabRoot, "Toggle_Stat");
		GameObject button = UnityEngine.Object.Instantiate(status.gameObject, tabRoot);
		button.name = "SPRK Close";
		// no toggle: it would join the tab group and switch the page
		foreach (UIToggle toggle in button.GetComponentsInChildren<UIToggle>(includeInactive: true))
		{
			UnityEngine.Object.DestroyImmediate(toggle);
		}
		foreach (UIRect rect in button.GetComponentsInChildren<UIRect>(includeInactive: true))
		{
			rect.leftAnchor.target = null;
			rect.rightAnchor.target = null;
			rect.bottomAnchor.target = null;
			rect.topAnchor.target = null;
		}
		button.SetActive(value: true);
		UISprite frame = button.GetComponent<UISprite>();
		frame.color = Color.white;
		frame.width = TowerCloseWidth;
		button.transform.localPosition = new Vector3(TowerCloseX, 12f, 0f);
		// the highlight of a selected tab
		Transform selected = button.transform.Find("Sprite_Enable");
		if (selected != null)
		{
			selected.gameObject.SetActive(value: false);
		}
		foreach (UILabel label in button.GetComponentsInChildren<UILabel>(includeInactive: true))
		{
			foreach (UILocalizeEx localizeEx in label.GetComponents<UILocalizeEx>())
			{
				UnityEngine.Object.DestroyImmediate(localizeEx);
			}
			foreach (UILocalize localize in label.GetComponents<UILocalize>())
			{
				UnityEngine.Object.DestroyImmediate(localize);
			}
			label.width = TowerCloseWidth - 20;
			label.text = "X";
			label.MarkAsChanged();
		}
		BoxCollider box = button.GetComponent<BoxCollider>();
		if (box == null)
		{
			NGUITools.AddWidgetCollider(button);
		}
		else
		{
			NGUITools.UpdateWidgetCollider(button);
		}
		UIEventListener.Get(button).onClick = delegate
		{
			CloseTower();
		};
	}

	// The tower window parts the page replaces (boss card and reward row) are faded out, and the
	// black backdrop of the boss card (with its lightning mist) is stretched over the reward row,
	// so the page has the tower's own background. Restored by RestoreTowerCard.
	private readonly List<KeyValuePair<UIRect, float>> _towerHidden = new List<KeyValuePair<UIRect, float>>();

	private UIWidget _towerBackdrop;

	private int _towerBackdropHeight;

	private Vector3 _towerBackdropPosition;

	private readonly List<KeyValuePair<Transform, Vector3>> _towerBackdropChildren = new List<KeyValuePair<Transform, Vector3>>();

	private void HideTowerCard()
	{
		Transform tower = _towerFrame.parent;
		foreach (string name in new string[] { "Monsters", "Sprite_RewardBg", "Sprite_RewardBox", "RewardItemGrid" })
		{
			Transform part = tower.Find(name);
			UIRect rect = part != null ? part.GetComponent<UIRect>() : null;
			if (rect != null)
			{
				_towerHidden.Add(new KeyValuePair<UIRect, float>(rect, rect.alpha));
				rect.alpha = 0f;
			}
		}
		Transform backdrop = tower.Find("Sprite_Bg2");
		UIWidget frame = _towerFrame.GetComponent<UIWidget>();
		_towerBackdrop = backdrop != null ? backdrop.GetComponent<UIWidget>() : null;
		if (_towerBackdrop == null || frame == null)
		{
			return;
		}
		_towerBackdropHeight = _towerBackdrop.height;
		_towerBackdropPosition = _towerBackdrop.transform.localPosition;
		// both are children of the same node, with centre pivots
		float top = _towerBackdropPosition.y + _towerBackdropHeight * 0.5f;
		float bottom = _towerFrame.localPosition.y - frame.height * 0.5f + 12f;
		if (bottom >= top - _towerBackdropHeight)
		{
			return;
		}
		Vector3 shift = new Vector3(0f, (top + bottom) * 0.5f - _towerBackdropPosition.y, 0f);
		_towerBackdrop.height = Mathf.RoundToInt(top - bottom);
		_towerBackdrop.transform.localPosition = _towerBackdropPosition + shift;
		// the lightning mist (a 3D effect at the foot of the backdrop) follows the foot down
		foreach (Transform child in _towerBackdrop.transform)
		{
			_towerBackdropChildren.Add(new KeyValuePair<Transform, Vector3>(child, child.localPosition));
			child.localPosition += shift;
		}
	}

	private void RestoreTowerCard()
	{
		foreach (KeyValuePair<UIRect, float> item in _towerHidden)
		{
			if (item.Key != null)
			{
				item.Key.alpha = item.Value;
			}
		}
		_towerHidden.Clear();
		if (_towerBackdrop != null)
		{
			_towerBackdrop.height = _towerBackdropHeight;
			_towerBackdrop.transform.localPosition = _towerBackdropPosition;
		}
		foreach (KeyValuePair<Transform, Vector3> item2 in _towerBackdropChildren)
		{
			if (item2.Key != null)
			{
				item2.Key.localPosition = item2.Value;
			}
		}
		_towerBackdropChildren.Clear();
		_towerBackdrop = null;
	}

	// The preview camera is shared (pooled): what tower mode changes on it is put back on close.
	private Camera _towerCamera;

	private CameraClearFlags _towerCameraClear;

	private Color _towerCameraColor;

	private float _towerCameraFar;

	private GameObject _towerAlphaFill;

	private void RestoreTowerCamera()
	{
		if (_towerAlphaFill != null)
		{
			UnityEngine.Object.Destroy(_towerAlphaFill);
		}
		_towerAlphaFill = null;
		if (_towerCamera != null)
		{
			_towerCamera.clearFlags = _towerCameraClear;
			_towerCamera.backgroundColor = _towerCameraColor;
			if (_towerCameraFar > 0f)
			{
				_towerCamera.farClipPlane = _towerCameraFar;
			}
		}
		_towerCameraFar = 0f;
		_towerCamera = null;
	}

	// The model's shaders write no alpha, so on a clear background the picture would show nothing.
	// A plane far behind the model, drawn last with the depth test reversed, passes only where the
	// model stands in front of it and adds alpha 1 there (its colour adds nothing). Where nothing
	// was drawn the picture stays clear and the tower's backdrop shows through.
	private static GameObject CreateTowerAlphaFill(Camera camera)
	{
		Shader shader = Shader.Find("Hidden/Internal-Colored");
		if (shader == null)
		{
			// no such shader: a black picture, which still matches the black of the backdrop
			return null;
		}
		Material material = new Material(shader);
		material.hideFlags = HideFlags.HideAndDontSave;
		material.SetColor("_Color", new Color(0f, 0f, 0f, 1f));
		material.SetInt("_SrcBlend", (int)UnityEngine.Rendering.BlendMode.One);
		material.SetInt("_DstBlend", (int)UnityEngine.Rendering.BlendMode.One);
		material.SetInt("_Cull", (int)UnityEngine.Rendering.CullMode.Off);
		material.SetInt("_ZWrite", 0);
		material.SetInt("_ZTest", (int)UnityEngine.Rendering.CompareFunction.Greater);
		material.renderQueue = 4000;
		GameObject quad = GameObject.CreatePrimitive(PrimitiveType.Quad);
		quad.name = "SPRK Tower Alpha Fill";
		UnityEngine.Object.Destroy(quad.GetComponent<Collider>());
		// the preview renders only its own layer, which its camera is on
		quad.layer = camera.gameObject.layer;
		MeshRenderer renderer = quad.GetComponent<MeshRenderer>();
		renderer.sharedMaterial = material;
		renderer.shadowCastingMode = UnityEngine.Rendering.ShadowCastingMode.Off;
		renderer.receiveShadows = false;
		quad.transform.SetParent(camera.transform, worldPositionStays: false);
		PlaceTowerAlphaFill(camera, quad.transform);
		return quad;
	}

	private static void PlaceTowerAlphaFill(Camera camera, Transform quad)
	{
		float distance = camera.farClipPlane * 0.9f;
		quad.localPosition = new Vector3(0f, 0f, distance);
		quad.localRotation = Quaternion.identity;
		// generous: the field of view and the aspect may still change
		float height = 2f * distance * Mathf.Tan(Mathf.Min(camera.fieldOfView, 120f) * 0.5f * (Mathf.PI / 180f)) * 3f;
		quad.localScale = new Vector3(height * 3f, height, 1f);
	}

	/// <summary>SPRK: how the last tower model was framed (for the automation probe).</summary>
	public static string TowerFitReport = string.Empty;

	private Coroutine _towerFit;

	private HeroPreview _towerFitPreview;

	private Vector3 _towerFitOffset;

	private float _towerFitDistance;

	// Frames the whole boss: the camera keeps its angle and moves so that the bounds of the model
	// (gathered over the first seconds of its idle motion, weapons and wings included) fit the
	// picture with a margin. The picture stays hidden until the first framing.
	private System.Collections.IEnumerator FitTowerModel(HeroPreview preview)
	{
		MonsterPreviewTexture.alpha = 0f;
		float defaultDistance = preview.DefaultPerspective.ZoomOut_Distance;
		bool any = false;
		Bounds bounds = default(Bounds);
		float first = -1f;
		float start = Time.unscaledTime;
		// 1. A safe first framing from the bounds of the posed mesh (bind-pose bounds are far too big).
		List<SkinnedMeshRenderer> skinned = new List<SkinnedMeshRenderer>();
		while (TowerFitAlive(preview) && Time.unscaledTime - start < 2.5f && (first < 0f || Time.unscaledTime - first < 0.3f))
		{
			foreach (SkinnedMeshRenderer skin in preview.RenderFacade.GetComponentsInChildren<SkinnedMeshRenderer>())
			{
				if (!skin.updateWhenOffscreen && !skinned.Contains(skin))
				{
					skinned.Add(skin);
					skin.updateWhenOffscreen = true;
				}
			}
			foreach (Renderer renderer in preview.RenderFacade.GetComponentsInChildren<Renderer>())
			{
				if (!renderer.enabled || !(renderer is SkinnedMeshRenderer || renderer is MeshRenderer) || renderer.name.IndexOf("shadow", StringComparison.OrdinalIgnoreCase) >= 0)
				{
					continue;
				}
				Bounds b = renderer.bounds;
				if (b.size.sqrMagnitude <= 0f || b.size.magnitude > 200f)
				{
					continue;
				}
				if (any)
				{
					bounds.Encapsulate(b);
				}
				else
				{
					bounds = b;
					any = true;
				}
			}
			if (any)
			{
				ApplyTowerFit(preview, bounds, defaultDistance);
				if (first < 0f)
				{
					first = Time.unscaledTime;
				}
			}
			yield return null;
		}
		foreach (SkinnedMeshRenderer skin2 in skinned)
		{
			if (skin2 != null)
			{
				skin2.updateWhenOffscreen = false;
			}
		}
		// 2. The picture itself: the model's pixels (where the alpha fill wrote) are measured and the
		// camera moves so that they fill most of the picture, centred. Then, while the boss moves in
		// its idle for a few seconds, it steps back whenever a part comes near an edge.
		int pass = 0;
		while (any && _towerAlphaFill != null && TowerFitAlive(preview) && Time.unscaledTime - start < 6f)
		{
			yield return null;
			yield return null;
			if (!TowerFitAlive(preview))
			{
				break;
			}
			Rect box;
			if (!TowerPictureBox(preview, out box))
			{
				break;
			}
			if (pass < 3)
			{
				RefineTowerFit(preview, box, TowerFitFill / Mathf.Max(box.width, box.height * 1f), true, defaultDistance);
				pass++;
				if (pass == 3)
				{
					MonsterPreviewTexture.alpha = 1f;
				}
				continue;
			}
			if (box.xMin < TowerFitEdge || box.yMin < TowerFitEdge || box.xMax > 1f - TowerFitEdge || box.yMax > 1f - TowerFitEdge)
			{
				RefineTowerFit(preview, box, 1f / 1.08f, false, defaultDistance);
			}
			float wait = Time.unscaledTime + 0.2f;
			while (Time.unscaledTime < wait)
			{
				yield return null;
			}
		}
		MonsterPreviewTexture.alpha = 1f;
		_towerFit = null;
	}

	// The share of the picture the model takes along its longer side, and how near an edge it may come.
	private const float TowerFitFill = 0.86f;

	private const float TowerFitEdge = 0.02f;

	private bool TowerFitAlive(HeroPreview preview)
	{
		return _towerMode && preview != null && preview == _monsterPreview && preview.RenderFacade != null;
	}

	// The model's pixels in the picture, as fractions of it (0,0 at the bottom left).
	private static bool TowerPictureBox(HeroPreview preview, out Rect box)
	{
		box = default(Rect);
		RenderTexture target = preview.RenderTarget;
		if (target == null || !target.IsCreated())
		{
			return false;
		}
		RenderTexture active = RenderTexture.active;
		Texture2D read = new Texture2D(target.width, target.height, TextureFormat.RGBA32, mipChain: false);
		try
		{
			RenderTexture.active = target;
			read.ReadPixels(new Rect(0f, 0f, target.width, target.height), 0, 0, recalculateMipMaps: false);
			read.Apply(updateMipmaps: false);
		}
		finally
		{
			RenderTexture.active = active;
		}
		Color32[] pixels = read.GetPixels32();
		UnityEngine.Object.Destroy(read);
		int width = target.width;
		int height = target.height;
		int minX = width;
		int minY = height;
		int maxX = -1;
		int maxY = -1;
		for (int y = 0; y < height; y++)
		{
			int row = y * width;
			for (int x = 0; x < width; x++)
			{
				if (pixels[row + x].a > 8)
				{
					if (x < minX) minX = x;
					if (x > maxX) maxX = x;
					if (y < minY) minY = y;
					if (y > maxY) maxY = y;
				}
			}
		}
		if (maxX < 0)
		{
			return false;
		}
		box = Rect.MinMaxRect((float)minX / width, (float)minY / height, (float)(maxX + 1) / width, (float)(maxY + 1) / height);
		return true;
	}

	// Moves the camera's target to the middle of the model's pixels (when centre) and divides the
	// distance by zoom (above 1: closer).
	private void RefineTowerFit(HeroPreview preview, Rect box, float zoom, bool centre, float defaultDistance)
	{
		NGame2.NUI.NRender3D.NPreviewCamera.PerspectiveDefault camera = preview.DefaultPerspective;
		float distance = camera.ZoomOut_Distance;
		if (centre)
		{
			Quaternion look = Quaternion.AngleAxis(camera.LookAngleY, Vector3.up) * Quaternion.AngleAxis(camera.LookAngleX, Vector3.right);
			float tanY = Mathf.Tan(camera.FieldOfView * 0.5f * (Mathf.PI / 180f));
			float aspect = preview.MainCamera != null && preview.MainCamera.aspect > 0f ? preview.MainCamera.aspect : 1f;
			float u = box.center.x - 0.5f;
			float v = box.center.y - 0.5f;
			camera.ZoomOut_Offset += look * new Vector3(u * 2f * distance * tanY * aspect, v * 2f * distance * tanY, 0f);
		}
		distance /= Mathf.Clamp(zoom, 0.33f, 3f);
		camera.ZoomOut_Distance = distance;
		camera.ZoomOutRate = 1f;
		_towerFitOffset = camera.ZoomOut_Offset;
		_towerFitDistance = distance;
		ShowTowerFar(preview, distance);
		TowerFitReport = "distance=" + distance.ToString("0.00") + " default=" + defaultDistance.ToString("0.00") + " scale=" + (defaultDistance > 0f ? (defaultDistance / distance).ToString("0.00") : "-") + " box=" + box.width.ToString("0.00") + "x" + box.height.ToString("0.00");
	}

	// The largest bosses need the camera further away than the preview camera sees (Ascalon and the
	// punishment dragons: about 60 m), which left the picture empty. The alpha fill has to stay behind the model too.
	private void ShowTowerFar(HeroPreview preview, float distance)
	{
		Camera camera = preview.MainCamera;
		if (camera == null || camera.farClipPlane >= distance * 1.8f)
		{
			return;
		}
		if (_towerCameraFar <= 0f)
		{
			_towerCameraFar = camera.farClipPlane;
		}
		camera.farClipPlane = distance * 2f;
		if (_towerAlphaFill != null)
		{
			PlaceTowerAlphaFill(camera, _towerAlphaFill.transform);
		}
	}

	private const float TowerFitMargin = 1.06f;

	private void ApplyTowerFit(HeroPreview preview, Bounds bounds, float defaultDistance)
	{
		NGame2.NUI.NRender3D.NPreviewCamera.PerspectiveDefault camera = preview.DefaultPerspective;
		Quaternion look = Quaternion.AngleAxis(camera.LookAngleY, Vector3.up) * Quaternion.AngleAxis(camera.LookAngleX, Vector3.right);
		Quaternion inverse = Quaternion.Inverse(look);
		float tanY = Mathf.Tan(camera.FieldOfView * 0.5f * (Mathf.PI / 180f)) / TowerFitMargin;
		float aspect = preview.MainCamera != null && preview.MainCamera.aspect > 0f ? preview.MainCamera.aspect : (float)preview.Info.RenderTargetWidth / Mathf.Max(1, preview.Info.RenderTargetHeight);
		float tanX = tanY * aspect;
		Vector3 centre = bounds.center;
		float distance = 0.5f;
		for (int i = 0; i < 8; i++)
		{
			Vector3 corner = centre + Vector3.Scale(bounds.extents, new Vector3((i & 1) == 0 ? -1f : 1f, (i & 2) == 0 ? -1f : 1f, (i & 4) == 0 ? -1f : 1f));
			Vector3 c = inverse * (corner - centre);
			// a box corner is mostly empty space: its depth counts by half (perspective)
			distance = Mathf.Max(distance, Mathf.Abs(c.x) / tanX - c.z * 0.5f, Mathf.Abs(c.y) / tanY - c.z * 0.5f);
		}
		// the camera looks at Pos = up * ShapeBounds.extents.y + ZoomOut_Offset
		camera.ZoomOut_Offset = centre - Vector3.up * preview.RenderFacade.ShapeBounds.extents.y;
		camera.ZoomOut_Distance = distance;
		camera.ZoomOutRate = 1f;
		_towerFitOffset = camera.ZoomOut_Offset;
		_towerFitDistance = distance;
		ShowTowerFar(preview, distance);
		TowerFitReport = "size=" + bounds.size.ToString("0.00") + " distance=" + distance.ToString("0.00") + " default=" + defaultDistance.ToString("0.00") + " scale=" + (defaultDistance / distance).ToString("0.00");
	}

	// The previous/next arrows are the buttons that call OnClickPrevMonster / OnClickNextMonster.
	private void HideTowerArrows()
	{
		foreach (UIButton button in GetComponentsInChildren<UIButton>(includeInactive: true))
		{
			foreach (EventDelegate item in button.onClick)
			{
				if (item != null && (item.methodName == "OnClickPrevMonster" || item.methodName == "OnClickNextMonster"))
				{
					button.gameObject.SetActive(value: false);
				}
			}
		}
	}

	// What the page re-enables while it fills itself (the portrait, the skill rows' backgrounds).
	private void HideTowerDecor()
	{
		PortraitWidget.gameObject.SetActive(value: false);
		// the row of tabs: every tab and its grey twin share one place
		Transform tabRoot = transform.Find("Panel/Root/TabRoot");
		if (tabRoot != null)
		{
			foreach (Transform tab in tabRoot)
			{
				string name = tab.name;
				float x = name.EndsWith("Profile") || name.EndsWith("ProfileTab") ? -212f : (name.EndsWith("Skill") || name.EndsWith("SkillTab") ? 18f : (name.EndsWith("Stat") || name.EndsWith("StatTab") ? 248f : float.NaN));
				if (!float.IsNaN(x) && (name.StartsWith("Toggle_") || name.StartsWith("Disable")))
				{
					tab.localPosition = new Vector3(x, 12f, tab.localPosition.z);
				}
			}
		}
		if (SkillList != null && SkillList.TableSkillList != null)
		{
			int position = 0;
			foreach (RaidSkillComponent skill in SkillList.TableSkillList.GetComponentsInChildren<RaidSkillComponent>(includeInactive: true))
			{
				position++;
				// a skill whose name is missing from the translation would show its key
				if (skill.NameLabel != null && (string.IsNullOrWhiteSpace(skill.NameLabel.text) || skill.NameLabel.text.StartsWith("SKILL_NAME_")))
				{
					skill.NameLabel.text = (TowerVietnamese ? "Kỹ năng " : "Skill ") + position;
				}
				// a description missing from every translation comes back as its key (or the "Empty Desc" note)
				if (skill.DescLabel != null && TowerMissingText(skill.DescLabel.text, "SKILL_DESC_"))
				{
					skill.DescLabel.text = TowerAliasDesc(skill.SprkSkillIndex) ?? (TowerVietnamese ? "Chưa có mô tả" : "No description yet");
				}
				// a value the description's template has no number for ("Trong {1} lần") shows as "?"
				if (skill.DescLabel != null && skill.DescLabel.text.IndexOf('{') >= 0)
				{
					skill.DescLabel.text = System.Text.RegularExpressions.Regex.Replace(skill.DescLabel.text, "\\{\\d+\\}", "?");
				}
				// a skill without an icon of its own gets a neutral one instead of an empty grey box
				if (skill.IconTexture != null && skill.SprkSkillIndex != 0 && UIHelper.GetSkillIcon2(skill.SprkSkillIndex, null) == null)
				{
					AssetTexture fallback = TowerFallbackSkillIcon();
					if (fallback != null)
					{
						UIHelper.ResetPlaneAssetTextureAsync(skill, skill.IconTexture, fallback);
					}
				}
				foreach (Transform bg in skill.BgRoot)
				{
					if (bg != null)
					{
						bg.gameObject.SetActive(value: false);
					}
				}
				skill.Resize();
			}
			SkillList.TableSkillList.Reposition();
		}
	}

	private static bool TowerVietnamese => SingletonAuto<LocalizationManager>.instance.Language == SystemLanguage.Vietnamese;

	// A boss copied from another one (the ranked raid's Sithrael from the raid's) may have skills
	// whose descriptions were never written: the game's icon index then points such a skill at the
	// skill it copies ("Icon/Skill/770510" -> sprite 660510). With the same name, that skill's
	// description is the real one.
	private string TowerAliasDesc(int index)
	{
		if (index == 0 || _monsterInfo == null || _monsterInfo.HeroInfo == null || SingletonAuto<NGameAsset.NNguiAtlas.AtlasDataContainer>.instance == null)
		{
			return null;
		}
		NGameAsset.NNguiAtlas.AtlasDataContainer.AtlasLink link = SingletonAuto<NGameAsset.NNguiAtlas.AtlasDataContainer>.instance.GetAtlasLink(UIHelper.GetSkillIconPathOrigin(index));
		if (link == null || !int.TryParse(link.SpriteName, out int other) || other == index)
		{
			return null;
		}
		SkillData own = GameRoot.Instance.SkillDataContainer.GetData(index);
		SkillData source = GameRoot.Instance.SkillDataContainer.GetData(other);
		if (own == null || source == null || NGame2.NUI.NDescription.SkillDescContainer.GetSkillName(own) != NGame2.NUI.NDescription.SkillDescContainer.GetSkillName(source))
		{
			return null;
		}
		HeroInfo hero = _monsterInfo.HeroInfo;
		StatData stat = GameRoot.Instance.CreatureStatDataContainer.GetStatData(hero.HeroIndex, hero.Star, hero.Level, 0);
		string desc = SingletonAuto<NGame2.NUI.NDescription.SkillDescContainer>.instance.GetDesc(hero.HeroIndex, hero.Star, 0, 0, other, hero.Level, stat);
		return TowerMissingText(desc, "SKILL_DESC_") ? null : desc;
	}

	private static bool TowerMissingText(string text, string keyPrefix)
	{
		return string.IsNullOrWhiteSpace(text) || text.StartsWith(keyPrefix) || text.StartsWith("Empty Desc(");
	}

	// The generic "?" of the game's guides, from the same sprite index as the skill icons.
	private const string TowerFallbackIconPath = "Guide_Question";

	private static AssetTexture TowerFallbackSkillIcon()
	{
		if (SingletonAuto<NGameAsset.NNguiAtlas.AtlasDataContainer>.instance == null || SingletonAuto<NGameAsset.NNguiAtlas.AtlasDataContainer>.instance.GetAtlasLink(TowerFallbackIconPath) == null)
		{
			return null;
		}
		return UIHelper.GetPlainTexture(TowerFallbackIconPath);
	}

	private bool TowerHasLore()
	{
		if (_monsterData == null || string.IsNullOrWhiteSpace(_monsterData.ArchiveStory))
		{
			return false;
		}
		string story = LocalizationManager.GetStringDirect(_monsterData.ArchiveStory);
		return !string.IsNullOrWhiteSpace(story) && story != _monsterData.ArchiveStory;
	}

	private bool TowerHasSkills()
	{
		if (_monsterData == null)
		{
			return false;
		}
		if (_monsterData.GetSkillIndexBySlot(1) != 0 && GameRoot.Instance.SkillDataContainer.GetData(_monsterData.GetSkillIndexBySlot(1)) != null)
		{
			return true;
		}
		if (_monsterData.ShowInfoSkill != null)
		{
			foreach (int skill in _monsterData.ShowInfoSkill)
			{
				if (GameRoot.Instance.SkillDataContainer.GetData(skill) != null)
				{
					return true;
				}
			}
		}
		return false;
	}

	// The first tab that has something to show: lore, then skills, then the numbers.
	private EToggle FirstTowerTab()
	{
		if (TowerHasLore())
		{
			return EToggle.Profile;
		}
		return TowerHasSkills() ? EToggle.Skill : EToggle.Stat;
	}

	// 8.335.462.517 in Vietnamese, 8,335,462,517 elsewhere (no culture data needed).
	private static string TowerNumber(long value)
	{
		System.Globalization.NumberFormatInfo format = new System.Globalization.NumberFormatInfo();
		format.NumberGroupSeparator = SingletonAuto<LocalizationManager>.instance.Language == SystemLanguage.Vietnamese ? "." : ",";
		format.NumberDecimalDigits = 0;
		return value.ToString("N0", format);
	}

	private string TowerNoLoreText()
	{
		return SingletonAuto<LocalizationManager>.instance.Language == SystemLanguage.Vietnamese ? "Chưa có dữ liệu" : "No data yet";
	}

	public override void Reset()
	{
		base.Reset();
		if (_towerMode && !_towerDestroyed)
		{
			// the page was laid out for the tower window only and is not in the pool (OpenTower):
			// it goes at the end of this frame, after CloseInternal has unregistered it
			_towerDestroyed = true;
			UnityEngine.Object.Destroy(gameObject);
		}
		if (_towerBook == this)
		{
			_towerBook = null;
		}
		if (_towerMode)
		{
			RestoreTowerCard();
			RestoreTowerCamera();
		}
		_towerFitPreview = null;
		_towerFitDistance = 0f;
		_towerMode = false;
		Clear();
		UIHelper.CloseHero3dPreview(ref _monsterPreview, MonsterPreviewTexture);
	}

	private void Clear()
	{
		ClearProfile();
		ClearSkill();
		ClearStat();
	}

	private void ClearProfile()
	{
	}

	private void ClearSkill()
	{
		FactoryBase.ReleaseAndClearList(_skillComponentList);
	}

	private void ClearStat()
	{
		FactoryBase.ReleaseAndClearList(_ListSkillTypeIcons);
	}

	public string GetBackgroundImage(ArchiveType ArchiveType)
	{
		string result = "Normal";
		switch (ArchiveType)
		{
		case ArchiveType.Raid:
		case ArchiveType.ChallengeRaid:
		{
			IList<RaidData> allData = GameRoot.Instance.RaidDataContainer.GetAllData();
			if (allData == null)
			{
				break;
			}
			foreach (RaidData item in allData)
			{
				CampaignWaveData data2 = GameRoot.Instance.CampaignWaveDataContainer.GetData(item.ChapterIndex, item.DungeonIndex, DungeonDifficultyType.Easy, scenario: false, 1);
				if (data2 == null)
				{
					VespaDebug.LogError("wave data == nullchapterIndex : " + item.ChapterIndex + "dungeonIndex : " + item.DungeonIndex);
				}
				else if (data2.BossCreatureIndex == _monsterData.Index)
				{
					result = item.PreviewBg;
					break;
				}
			}
			break;
		}
		case ArchiveType.GuildRaid:
			result = _bossMonsterInfo.Value.PreviewBg;
			break;
		case ArchiveType.GuildSuppress:
		{
			ICollection<int> raidIndices = GameRoot.Instance.RaidDataContainer.GetRaidIndices(RaidType.GuildSuppress);
			if (raidIndices == null)
			{
				break;
			}
			foreach (int item2 in raidIndices)
			{
				foreach (int raidLevel in GameRoot.Instance.RaidDataContainer.GetRaidLevels(item2))
				{
					RaidData data3 = GameRoot.Instance.RaidDataContainer.GetData(item2, raidLevel);
					if (data3 != null && GameRoot.Instance.CampaignWaveDataContainer.GetData(data3.ChapterIndex, data3.DungeonIndex, DungeonDifficultyType.Easy, scenario: false, 1).BossCreatureIndex == _monsterData.Index)
					{
						result = data3.PreviewBg;
						break;
					}
				}
			}
			break;
		}
		case ArchiveType.WorldBoss:
		{
			IList<WorldBossData> allData2 = GameRoot.Instance.WorldBossDataContainer.GetAllData();
			if (allData2 == null)
			{
				break;
			}
			foreach (WorldBossData item3 in allData2)
			{
				if (GameRoot.Instance.CampaignWaveDataContainer.GetData(item3.ChapterIndex, item3.DungeonIndex, DungeonDifficultyType.Easy, scenario: false, 1).BossCreatureIndex == _monsterData.Index)
				{
					result = item3.PreviewBg;
					break;
				}
			}
			break;
		}
		case ArchiveType.ChapterBoss:
		case ArchiveType.Conquest:
		case ArchiveType.GodkingTrial:
		case ArchiveType.Eclipse:
		case ArchiveType.ShakmehDungeon:
		case ArchiveType.TechnoMagic:
		case ArchiveType.PunishmentRaid:
		{
			ClientCreatureData data = GameRoot.Instance.ClientCreatureDataContainer.GetData(_monsterData.CodeName);
			if (data != null)
			{
				result = data.ArchivePreviewBg;
			}
			break;
		}
		}
		return result;
	}

	public void Init(BossMonsterInfo? info)
	{
		if (info.HasValue)
		{
			_bossMonsterInfo = info;
			_curArchiveType = info.Value.ArchiveType;
			_listener = info.Value.IListener;
			_monsterInfo = info.Value.MonsterHeroInfo;
			if (_monsterInfo != null && _monsterInfo.HeroInfo != null)
			{
				_monsterData = GameRoot.Instance.CreatureDataContainer.GetData(_monsterInfo.HeroInfo.HeroIndex);
			}
			_toggle = _towerMode ? FirstTowerTab() : EToggle.Profile;
			_bossAdjustCamera = DefaultAdjustCamera;
			RefreshInfo();
		}
	}

	public void RefreshInfo()
	{
		Clear();
		InitToggle();
		InitMonsterName();
		SetupMonster3D();
		SetMonsterInfo();
	}

	private void InitToggle()
	{
		if (__Extension_Method_ICollection__.IsNullOrEmpty(TabInfoList))
		{
			return;
		}
		EToggle eToggle = _towerMode ? _toggle : EToggle.Profile;
		_ = EnableSkillToggle;
		TabInfo tabInfo = null;
		for (int i = 0; i < TabInfoList.Count; i++)
		{
			tabInfo = TabInfoList[i];
			if (tabInfo != null && !(tabInfo.Toggle == null))
			{
				tabInfo.Toggle.Set(eToggle == tabInfo.EToggleType);
				SetEnableToggle(tabInfo);
			}
		}
	}

	private void SetEnableToggle(TabInfo tabInfo)
	{
		if (tabInfo != null)
		{
			bool flag = true;
			if (_towerMode && tabInfo.EToggleType == EToggle.Profile)
			{
				flag = TowerHasLore();
			}
			else if (tabInfo.EToggleType == EToggle.Skill)
			{
				flag = EnableSkillToggle;
			}
			else if (tabInfo.EToggleType == EToggle.Stat)
			{
				flag = EnableStatToggle;
			}
			UIHelper.EnableToggle(tabInfo.Toggle, flag);
			UIHelper.EnableGameObject(tabInfo.Toggle, flag);
			UIHelper.EnableGameObject(tabInfo.DisableTransform, !flag);
		}
	}

	public void InitMonsterName()
	{
		string creatureName = string.Empty;
		string creatureNamePrefix = string.Empty;
		GameRoot.Instance.CreatureVisualDataContainer.GetCreatureName(_monsterData, _monsterInfo.VisualInfo, LocalizationManager.GetStringDirect, out creatureName, out creatureNamePrefix);
		UIHelper.SetLabelText(LabelMonsterName, creatureName);
		UIHelper.SetLabelText(LabelNamePrefix, creatureNamePrefix);
		UIHelper.SetBundleTexture(PortraitBundleTex, CirclePortraitPath);
		bool flag = _towerMode || GlobalAutoBehaviour<AccountManager>.instance.ArchiveManager.isClearMonster(_curArchiveType, _monsterInfo.HeroInfo.HeroIndex);
		if (PortraitWidget.isGrayscale == flag)
		{
			UIHelper.SetWidgetGrayScale(PortraitWidget, !flag);
			UIHelper.EnableGameObject(PortraitWidget, enable: false);
			UIHelper.EnableGameObject(PortraitWidget, enable: true);
		}
	}

	public void SetupMonster3D()
	{
		if (MonsterPreviewTexture == null)
		{
			return;
		}
		RenderFacadeBuilder renderFacadeBuilder = null;
		if (_monsterInfo != null)
		{
			renderFacadeBuilder = new RenderFacadeBuilder(null, TeamType.Right, _monsterInfo);
			renderFacadeBuilder.SetPreload(AnimationKeyData.EmptyPreloadSet);
		}
		string backgroundImage = _towerMode ? string.Empty : GetBackgroundImage(_curArchiveType);
		UIHelper.InitArchive3dPreview(ref _monsterPreview, MonsterPreviewTexture, (_monsterInfo != null) ? _monsterInfo.HeroInfo.HeroIndex : 0, 0, renderFacadeBuilder, backgroundImage);
		if (!(_monsterPreview != null))
		{
			return;
		}
		if (_towerMode && _monsterPreview.MainCamera != null)
		{
			// no scenery: the model stands on the tower's own backdrop, seen through the picture
			if (_towerCamera != _monsterPreview.MainCamera)
			{
				RestoreTowerCamera();
				_towerCamera = _monsterPreview.MainCamera;
				_towerCameraClear = _towerCamera.clearFlags;
				_towerCameraColor = _towerCamera.backgroundColor;
				_towerAlphaFill = CreateTowerAlphaFill(_towerCamera);
			}
			_monsterPreview.MainCamera.clearFlags = CameraClearFlags.SolidColor;
			// without the alpha fill a clear picture would hide the model: then plain black, like the backdrop
			_monsterPreview.MainCamera.backgroundColor = new Color(0f, 0f, 0f, _towerAlphaFill != null ? 0f : 1f);
		}
		_monsterPreview.RenderFacade.Action.SetBattleMode(isBattleAction: true, blendMotion: false);
		_monsterPreview.DefaultPerspective.ZoomOutRate = 1f;
		if (_bossAdjustCamera != null)
		{
			_monsterPreview.DefaultPerspective.ZoomOut_Offset += Vector3.up * _bossAdjustCamera.CameraHeightAdd;
			float lookAngleX = _bossAdjustCamera.CameraAngleX;
			float lookAngleY = _bossAdjustCamera.CameraAngleY;
			ClientCreatureData data = GameRoot.Instance.ClientCreatureDataContainer.GetData(_monsterData.CodeName);
			if (data != null)
			{
				if (data.ArchiveCameraAngleX != 0f)
				{
					lookAngleX = data.ArchiveCameraAngleX;
				}
				if (data.ArchiveCameraAngleY != 0f)
				{
					lookAngleY = data.ArchiveCameraAngleY;
				}
			}
			_monsterPreview.DefaultPerspective.LookAngleX = lookAngleX;
			_monsterPreview.DefaultPerspective.LookAngleY = lookAngleY;
			_monsterPreview.RenderFacade.SetRuntimeScale("BossMonsterInfoBook", _bossAdjustCamera.CreatureScale);
			VectorXZ direction = NVespa.Math.Rotate(new VectorXZ(0f, 1f), _bossAdjustCamera.CreatureDirAngle);
			_monsterPreview.RenderFacade.Action.SetDirection(direction, blendMotion: false);
		}
		if (!String_Extension_Method.IsNullOrEmpty(_monsterInfo.BookCustomIdle))
		{
			_monsterPreview.RenderFacade.Action.SetCustomIdle(new AnimationKeyData(DefineCreature.EMotion.NamedAction, _monsterInfo.BookCustomIdle));
		}
		// framed once per model (a tab change runs this again on the same preview)
		if (_towerMode && _towerFitPreview != _monsterPreview)
		{
			if (_towerFit != null)
			{
				StopCoroutine(_towerFit);
			}
			_towerFitPreview = _monsterPreview;
			_towerFit = StartCoroutine(FitTowerModel(_monsterPreview));
		}
		else if (_towerMode && _towerFitDistance > 0f)
		{
			// the native code above moved the camera back to its own framing
			_monsterPreview.DefaultPerspective.ZoomOut_Offset = _towerFitOffset;
			_monsterPreview.DefaultPerspective.ZoomOut_Distance = _towerFitDistance;
		}
	}

	public void SetMonsterInfo()
	{
		UIHelper.EnableGameObject(WidgetProfile, _toggle == EToggle.Profile);
		UIHelper.EnableGameObject(WidgetSkill, _toggle == EToggle.Skill);
		UIHelper.EnableGameObject(WidgetStat, _toggle == EToggle.Stat);
		switch (_toggle)
		{
		case EToggle.Profile:
			SetProfile();
			break;
		case EToggle.Skill:
			SetSkill();
			break;
		case EToggle.Stat:
			SetStat();
			break;
		}
	}

	private void SetProfile()
	{
		ClearProfile();
		if (Scroll_ArchiveStory != null)
		{
			Scroll_ArchiveStory.ResetPosition();
		}
		string creatureName = string.Empty;
		string creatureNamePrefix = string.Empty;
		string stringDirect = LocalizationManager.GetStringDirect(_monsterData.ArchiveStory);
		if (_towerMode && (string.IsNullOrWhiteSpace(stringDirect) || stringDirect == _monsterData.ArchiveStory))
		{
			stringDirect = TowerNoLoreText();
		}
		GameRoot.Instance.CreatureVisualDataContainer.GetCreatureName(_monsterData, _monsterInfo.VisualInfo, LocalizationManager.GetStringDirect, out creatureName, out creatureNamePrefix);
		UIHelper.SetLabelText(LabelProfileName, creatureName);
		UIHelper.SetLabelText(LabelProfileNamePrefix, creatureNamePrefix);
		UIHelper.SetLabelText(Label_ArchiveStory, stringDirect);
	}

	private void SetSkill()
	{
		if (!(SkillList == null))
		{
			SkillList.Open(_monsterInfo, null);
			if (_towerMode)
			{
				HideTowerDecor();
			}
		}
	}

	private void SetStat()
	{
		ClearStat();
		SkillAttrType skillAttrType = ((_monsterData != null && _monsterData.AttrType != null) ? _monsterData.AttrType[0] : SkillAttrType.None);
		if (skillAttrType != SkillAttrType.None)
		{
			SkillTypeIconComponent skillTypeIconComponent = UIHelper.AddGridItem(AttrTypeIconGrid, SkillTypeIconComponent.PrefabAuto);
			skillTypeIconComponent.Open(_monsterData.AttrType[0]);
			_ListSkillTypeIcons.Add(skillTypeIconComponent);
		}
		UIHelper.RepositionGrid(AttrTypeIconGrid);
		UIHelper.SetLabelText(Label_Type, LocalizationManager.GetString(_monsterData.AttrType[0]));
		if (LbMonsterTribe != null)
		{
			UIHelper.SetLabelText(LbMonsterTribe, _monsterData.Tribe);
		}
		if (_towerMode)
		{
			// SPRK: the icon of the attack type sits left of its (right-aligned) name.
			Label_Type.ProcessText();
			Vector3 iconPosition = AttrTypeIconGrid.transform.localPosition;
			AttrTypeIconGrid.transform.localPosition = new Vector3(330f - Label_Type.printedSize.x - 34f, iconPosition.y, iconPosition.z);
			if (LbMonsterTribe != null && string.IsNullOrWhiteSpace(LbMonsterTribe.text))
			{
				LbMonsterTribe.text = "-";
			}
			// SPRK: the numbers of the real fight (same rounding as BattleCreatureCreateInfo).
			StatData battleStat = BattleCreatureCreateInfo.Create(_monsterInfo.HeroInfo.HeroIndex, _monsterInfo.HeroInfo.Star, _monsterInfo.HeroInfo.Level, 0, _monsterInfo.Tier, _monsterInfo.Grade, 5).StatData;
			UIHelper.SetLabelText(Label_Attack, TowerNumber(battleStat.GetStat(skillAttrType == SkillAttrType.Magical ? StatType.MagicalAttack : StatType.PhysicalAttack)));
			UIHelper.SetLabelText(Label_Hp, TowerNumber(battleStat.GetStat(StatType.MaxHp)));
			UIHelper.SetLabelText(Label_PDefense, TowerNumber(battleStat.GetStat(StatType.PhysicalDefense)));
			UIHelper.SetLabelText(Label_MDefense, TowerNumber(battleStat.GetStat(StatType.MagicalDefense)));
			return;
		}
		StatData.GetHeroMainStats(skillAttrType);
		StatData heroStat = SceneAutoBehaviour<StatDataCache>.instance.GetHeroStat(_monsterInfo.HeroInfo);
		MonsterTierData data = GameRoot.Instance.MonsterTierDataContainer.GetData(_monsterInfo.Tier);
		switch (skillAttrType)
		{
		case SkillAttrType.Physical:
			UIHelper.SetLabelText(Label_Attack, heroStat.PhysicalAttack * data.PhysicalAttack / 1000);
			break;
		case SkillAttrType.Magical:
			UIHelper.SetLabelText(Label_Attack, heroStat.MagicalAttack * data.MagicalAttack / 1000);
			break;
		}
		UIHelper.SetLabelText(Label_Hp, heroStat.MaxHp * data.MaxHp / 1000);
		UIHelper.SetLabelText(Label_PDefense, heroStat.PhysicalDefense * data.PhysicalDefense / 1000);
		UIHelper.SetLabelText(Label_MDefense, heroStat.MagicalDefense * data.MagicalDefense / 1000);
	}

	public void SelectMonster(MonsterHeroInfo monsterInfo)
	{
		_monsterInfo = monsterInfo;
		_monsterData = GameRoot.Instance.CreatureDataContainer.GetData(monsterInfo.HeroInfo.HeroIndex);
		InitMonsterName();
	}

	private string GetGuildRaidEtcCirclePortraitPath(string key)
	{
		if (_curArchiveType != ArchiveType.GuildRaid)
		{
			return string.Empty;
		}
		string[] valueArray = GameRoot.Instance.ConstantDataContainer.GetValueArray<string>(key);
		if (!__Extension_Method_ICollection__.IsNullOrEmpty(valueArray) && valueArray.Length == 2)
		{
			if (!int.TryParse(valueArray[0], out var result))
			{
				return string.Empty;
			}
			if (_monsterInfo == null || _monsterInfo.HeroInfo == null)
			{
				return string.Empty;
			}
			if (result == _monsterInfo.HeroInfo.HeroIndex)
			{
				return valueArray[1];
			}
		}
		return string.Empty;
	}

	public void OnClickPrevMonster()
	{
		if (_listener != null)
		{
			_listener.OnPrevMonster();
		}
	}

	public void OnClickNextMonster()
	{
		if (_listener != null)
		{
			_listener.OnNextMonster();
		}
	}

	public void OnToggleChanged(UIToggle toggle)
	{
		if (__Extension_Method_ICollection__.IsNullOrEmpty(TabInfoList))
		{
			return;
		}
		TabInfo tabInfo = null;
		for (int i = 0; i < TabInfoList.Count; i++)
		{
			tabInfo = TabInfoList[i];
			// SPRK: a hidden tab (tower boss without lore) never started its toggle, and NGUI then
			// reports its prefab default (on): it would win over the tab just tapped.
			if (_towerMode && tabInfo != null && tabInfo.Toggle != null && !tabInfo.Toggle.gameObject.activeInHierarchy)
			{
				continue;
			}
			if (tabInfo != null && tabInfo.Toggle.value)
			{
				if (_toggle == tabInfo.EToggleType)
				{
					return;
				}
				_toggle = tabInfo.EToggleType;
				break;
			}
		}
		SetMonsterInfo();
		SingletonUpdater<GCManager>.instance.IPhoneLowMemCollectLite();
	}
}
