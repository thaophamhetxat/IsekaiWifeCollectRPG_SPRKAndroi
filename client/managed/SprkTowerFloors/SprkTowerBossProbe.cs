using System;
using System.Collections.Generic;
using System.Text;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NWindow;
using NNguiExtension;
using NGameAsset;
using NShared;
using NShared.NJit;
using NVespa;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Client automation "tower-boss-probe" (profile "tower-boss-*", Login screen, no server): opens
/// the monster-book page of a tower boss the way the tower window does and reports what it shows.
/// "tower-boss-show:&lt;floor&gt;" opens it, "tower-boss-status" reports the labels, tabs, stats
/// (checked against the stats of a real battle creature) and textures, "tower-boss-tab:&lt;n&gt;"
/// switches tab (0 profile, 1 skill, 2 status), "tower-boss-close" closes it.
/// </summary>
public static class SprkTowerBossProbe
{
	private static bool _loaded;

	private static BossMonsterInfoBook _book;

	private static MonsterHeroInfo _info;

	public static string Run(string mode)
	{
		Load();
		if (mode.StartsWith("tower-boss-show:"))
		{
			int floor = int.Parse(mode.Substring("tower-boss-show:".Length));
			List<MonsterHeroInfo> list = NGame2.NUI.UIHelper.GetMonsterInfoFromDungeon(5001, floor, DungeonDifficultyType.Easy, isScenario: false, showDuplicated: true);
			if (list.Count == 0)
			{
				throw new InvalidOperationException("no wave for floor " + floor);
			}
			_info = list[0];
			if (!BossMonsterInfoBook.IsTowerBoss(_info))
			{
				throw new InvalidOperationException("floor " + floor + " tier " + _info.Tier + " is not a tower boss");
			}
			if (FindFrame() == null)
			{
				ShowWindow();
			}
			if (!BossMonsterInfoBook.OpenTower(_info))
			{
				throw new InvalidOperationException("tower window not found");
			}
			_book = BossMonsterInfoBook.TowerBook;
			if (_book != null)
			{
				// the real game stacks the page over the tower window; the fixture window is raised by 500
				foreach (UIPanel panel in _book.GetComponentsInChildren<UIPanel>(true))
				{
					panel.depth += 2000;
				}
			}
			return "PASS: opened floor " + floor + " creature " + _info.HeroInfo.HeroIndex + " tier " + _info.Tier + " book=" + (_book != null);
		}
		if (mode.StartsWith("tower-boss-tab:"))
		{
			int tab = int.Parse(mode.Substring("tower-boss-tab:".Length));
			BossMonsterInfoBook.TabInfo info = _book.TabInfoList[tab];
			info.Toggle.value = true;
			_book.OnToggleChanged(info.Toggle);
			return "PASS: tab " + tab + " " + info.EToggleType;
		}
		if (mode == "tower-boss-assets")
		{
			StringBuilder report = new StringBuilder();
			AssetFileManager files = SingletonAuto<AssetFileManager>.instance;
			for (int floor = 81; floor <= 150; floor++)
			{
				MonsterHeroInfo boss = NGame2.NUI.UIHelper.GetMonsterInfoFromDungeon(5001, floor, DungeonDifficultyType.Easy, isScenario: false, showDuplicated: true)[0];
				CreatureData creature = GameRoot.Instance.CreatureDataContainer.GetData(boss.HeroInfo.HeroIndex);
				ClientCreatureData client = GameRoot.Instance.ClientCreatureDataContainer.GetData(creature.CodeName);
				string path = NGame2.NUI.UIHelper.GetMonsterCirclePortraitPath(creature.CodeName, boss.HeroInfo.Star);
				report.Append(floor).Append(' ').Append(creature.CodeName).Append(" circle=").Append(path).Append(" in=").Append(files.ExistInAssetInfos(path) || files.ExistInAssetInfos(path.ToLowerInvariant()) || files.TableExist(path, showLog: false))
					.Append(" bg=").Append(client != null ? client.ArchivePreviewBg : "<noClientData>").Append(" idle=").Append(boss.BookCustomIdle).Append('\n');
			}
			return "PASS: " + report;
		}
		if (mode.StartsWith("tower-window-show"))
		{
			return ShowWindow(mode.Contains(":") ? float.Parse(mode.Substring(mode.IndexOf(':') + 1), System.Globalization.CultureInfo.InvariantCulture) : 0f);
		}
		if (mode == "tower-window-dump")
		{
			return DumpWindow(_window);
		}
		if (mode == "tower-boss-dump")
		{
			return DumpWindow(_book.gameObject);
		}
		if (mode == "tower-boss-status")
		{
			return Status();
		}
		if (mode == "tower-boss-close")
		{
			BossMonsterInfoBook.CloseTower();
			return "PASS: closed";
		}
		if (mode == "tower-boss-raise")
		{
			// the popup manager renumbers the page's panels after it opens; in the game they land above the tower window
			foreach (UIPanel panel in _book.GetComponentsInChildren<UIPanel>(true))
			{
				panel.depth += 2000;
			}
			return "PASS: raised";
		}
		if (mode == "tower-boss-preview")
		{
			System.Reflection.FieldInfo field = typeof(BossMonsterInfoBook).GetField("_monsterPreview", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
			NGame2.NUI.NRender3D.HeroPreview preview = (NGame2.NUI.NRender3D.HeroPreview)field.GetValue(_book);
			if (preview == null)
			{
				return "PASS: preview null";
			}
			StringBuilder sb = new StringBuilder("PASS: ");
			sb.Append("facade=").Append(preview.RenderFacade != null).Append(" target=").Append(preview.RenderTarget != null ? preview.RenderTarget.width + "x" + preview.RenderTarget.height : "null");
			sb.Append(" camera=").Append(preview.MainCamera != null && preview.MainCamera.enabled).Append(" camPos=").Append(preview.MainCamera.transform.position).Append(" heroRoot=").Append(preview.HeroRoot != null ? preview.HeroRoot.activeInHierarchy + "@" + preview.HeroRoot.transform.position : "null");
			if (preview.RenderFacade != null)
			{
				Renderer[] renderers = preview.RenderFacade.GetComponentsInChildren<Renderer>(true);
				sb.Append(" renderers=").Append(renderers.Length).Append(" enabled=").Append(System.Linq.Enumerable.Count(renderers, r => r.enabled && r.gameObject.activeInHierarchy));
				foreach (Transform child in preview.RenderFacade.transform)
				{
					sb.Append(" child[").Append(child.name).Append(child.gameObject.activeSelf ? "" : " off").Append(" kids=").Append(child.childCount).Append(']');
				}
				sb.Append(" facadePos=").Append(preview.RenderFacade.transform.position).Append(" layer=").Append(preview.RenderFacade.gameObject.layer).Append(" camMask=").Append(preview.MainCamera.cullingMask);
			}
			return sb.ToString();
		}
		if (mode.StartsWith("tower-boss-bg:"))
		{
			System.Reflection.FieldInfo field = typeof(BossMonsterInfoBook).GetField("_monsterPreview", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
			NGame2.NUI.NRender3D.HeroPreview preview = (NGame2.NUI.NRender3D.HeroPreview)field.GetValue(_book);
			string[] v = mode.Substring("tower-boss-bg:".Length).Split(',');
			if (v.Length >= 4)
			{
				preview.MainCamera.backgroundColor = new Color(float.Parse(v[0], System.Globalization.CultureInfo.InvariantCulture), float.Parse(v[1], System.Globalization.CultureInfo.InvariantCulture), float.Parse(v[2], System.Globalization.CultureInfo.InvariantCulture), float.Parse(v[3], System.Globalization.CultureInfo.InvariantCulture));
			}
			if (v.Length >= 5)
			{
				_book.MonsterPreviewTexture.shader = Shader.Find(v[4]);
			}
			UITexture tex = _book.MonsterPreviewTexture;
			RenderTexture rt = preview.RenderTarget;
			return "PASS: texAlpha=" + tex.alpha + " final=" + tex.finalAlpha + " shader=" + (tex.shader != null ? tex.shader.name : "null") + " mat=" + (tex.material != null ? tex.material.shader.name : "null") + " rt=" + (rt != null ? rt.format.ToString() : "null") + " bg=" + preview.MainCamera.backgroundColor + " clear=" + preview.MainCamera.clearFlags + " active=" + tex.gameObject.activeInHierarchy + " pos=" + tex.transform.position + " size=" + tex.width + "x" + tex.height;
		}
		if (mode == "tower-boss-bbox")
		{
			// the model's pixels in the picture (alpha written by the alpha fill): a box touching an edge is cut
			System.Reflection.FieldInfo field = typeof(BossMonsterInfoBook).GetField("_monsterPreview", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
			NGame2.NUI.NRender3D.HeroPreview preview = (NGame2.NUI.NRender3D.HeroPreview)field.GetValue(_book);
			RenderTexture rt = preview.RenderTarget;
			RenderTexture active = RenderTexture.active;
			RenderTexture.active = rt;
			Texture2D read = new Texture2D(rt.width, rt.height, TextureFormat.RGBA32, false);
			read.ReadPixels(new Rect(0, 0, rt.width, rt.height), 0, 0);
			read.Apply();
			RenderTexture.active = active;
			Color32[] pixels = read.GetPixels32();
			UnityEngine.Object.Destroy(read);
			int minX = rt.width, minY = rt.height, maxX = -1, maxY = -1;
			for (int y = 0; y < rt.height; y++)
			{
				for (int x = 0; x < rt.width; x++)
				{
					if (pixels[y * rt.width + x].a > 8)
					{
						minX = System.Math.Min(minX, x); maxX = System.Math.Max(maxX, x); minY = System.Math.Min(minY, y); maxY = System.Math.Max(maxY, y);
					}
				}
			}
			bool cut = maxX < 0 || minX <= 0 || minY <= 0 || maxX >= rt.width - 1 || maxY >= rt.height - 1;
			return "PASS: rt=" + rt.width + "x" + rt.height + " box=" + minX + ".." + maxX + "," + minY + ".." + maxY + " fillW=" + ((maxX - minX + 1) * 100 / rt.width) + "% fillH=" + ((maxY - minY + 1) * 100 / rt.height) + "% cut=" + cut + " " + BossMonsterInfoBook.TowerFitReport;
		}
		if (mode == "tower-boss-fit")
		{
			return "PASS: fit " + BossMonsterInfoBook.TowerFitReport;
		}
		if (mode == "tower-title")
		{
			UILabel name = null;
			foreach (UILabel label in _window != null ? _window.GetComponentsInChildren<UILabel>(true) : UnityEngine.Object.FindObjectOfType<NGame2.NUI.NWindow.NTower.ChallengeTowerWindow>().GetComponentsInChildren<UILabel>(true))
			{
				if (label.name == "Label_Name")
				{
					name = label;
				}
			}
			return "PASS: title='" + (name != null ? name.text : "?") + "'";
		}
		if (mode.StartsWith("tower-window-floor:"))
		{
			NGame2.NUI.NWindow.NTower.ChallengeTowerWindow window = UnityEngine.Object.FindObjectOfType<NGame2.NUI.NWindow.NTower.ChallengeTowerWindow>();
			int floor = int.Parse(mode.Substring("tower-window-floor:".Length));
			typeof(NGame2.NUI.NWindow.NTower.ChallengeTowerWindow).GetProperty("FloorIndex").SetValue(window, floor);
			typeof(NGame2.NUI.NWindow.NTower.ChallengeTowerWindow).GetMethod("SetFloorTitle", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic).Invoke(window, null);
			return "PASS: floor title set";
		}
		if (mode == "tower-boss-all")
		{
			return All();
		}
		if (mode == "tower-boss-state")
		{
			UIPanel panel = _book.GetComponentInChildren<UIPanel>(true);
			return "PASS: active=" + _book.gameObject.activeInHierarchy + " scale=" + _book.transform.localScale + " pos=" + _book.transform.position + " alpha=" + panel.alpha + " depth=" + panel.depth + " layer=" + _book.gameObject.layer + " parent=" + _book.transform.parent.name + " open=" + _book.IsOpen();
		}
		if (mode == "tower-boss-tabs")
		{
			return Tabs();
		}
		if (mode == "tower-boss-skilldata")
		{
			return SkillData();
		}
		if (mode == "tower-boss-skillall")
		{
			return SkillAll();
		}
		if (mode == "tower-boss-skillrows")
		{
			return SkillRows();
		}
		if (mode.StartsWith("tower-boss-tabshot:"))
		{
			// switches tab the way a tap does and saves the next frames as pictures
			int tab = int.Parse(mode.Substring("tower-boss-tabshot:".Length));
			_book.StartCoroutine(TabShots(tab));
			return "PASS: tabshot started " + tab;
		}
		if (mode == "tower-boss-atlas")
		{
			// the sprite index the game loads after its patch check (LoaderPlaying), which Login lacks
			string pack = NGameAsset.NBundleManager.BundleHelper.GetBundlePath("BundlePack.bin", NGameAsset.DefinePlatform.PlatformName, string.Empty, checkExist: true);
			if (string.IsNullOrEmpty(pack))
			{
				pack = System.IO.Path.Combine(Application.dataPath, "Documents/Patch/StandaloneWindows/Assetbundle/BundlePack.bin");
			}
			JsonBin.JsonRead root;
			JsonBin.JsonRead.CreateRoot(System.IO.File.ReadAllBytes(pack), out root);
			SingletonAuto<NGameAsset.NNguiAtlas.AtlasDataContainer>.instance.Load(root["NguiAtlas"], root["NguiAsset"]);
			return "PASS: atlas loaded from " + pack + " 770510->" + SingletonAuto<NGameAsset.NNguiAtlas.AtlasDataContainer>.instance.GetAtlasLink("Icon/Skill/770510")?.SpriteName + " question=" + (SingletonAuto<NGameAsset.NNguiAtlas.AtlasDataContainer>.instance.GetAtlasLink("Guide_Question") != null);
		}
		if (mode == "tower-boss-health")
		{
			return Health();
		}
		if (mode.StartsWith("tower-replay-reward:"))
		{
			return ReplayReward(int.Parse(mode.Substring("tower-replay-reward:".Length)));
		}
		if (mode == "tower-summon-tiers")
		{
			return SummonTiers();
		}
		if (mode.StartsWith("tower-fight:"))
		{
			string[] fight = mode.Split(':');
			StringBuilder fights = new StringBuilder("PASS:");
			for (int floor = int.Parse(fight[1]); floor <= int.Parse(fight[2]); floor++)
			{
				string line;
				try
				{
					line = Fight(floor, int.Parse(fight[3]), fight.Length > 4 ? double.Parse(fight[4], System.Globalization.CultureInfo.InvariantCulture) : 0.0);
				}
				catch (Exception e)
				{
					line = "FAIL floor " + floor + " " + e;
				}
				fights.Append('\n').Append(line);
			}
			return fights.ToString();
		}
		if (mode.StartsWith("tower-sim:"))
		{
			string[] parts = mode.Split(':');
			return Simulate(int.Parse(parts[1]), int.Parse(parts[2]));
		}
		throw new InvalidOperationException("unknown tower boss probe " + mode);
	}

	/// <summary>Lobby modes (automation "tower-lobby-probe"): "tower-open:&lt;floor&gt;" opens the
	/// Challenge Tower window at a floor; "tower-party" opens its party screen; "tower-state"
	/// reports the tower info, the selected floor's price and the reward row's icons.</summary>
	public static string Lobby(string mode)
	{
		NGame2.NUI.NManager.TowerManagement towers = NGame2.NUI.NManager.TowerManagement.instance;
		if (mode.StartsWith("tower-open:"))
		{
			towers.OpenTower(21, int.Parse(mode.Substring("tower-open:".Length)));
			return "PASS: opening tower";
		}
		if (mode == "tower-boss-preview" || mode == "tower-boss-bbox")
		{
			// the page opened from the tower window by a tap on the boss card
			_book = BossMonsterInfoBook.TowerBook;
			return Run(mode) + " " + Renderers();
		}
		if (mode == "tower-meter")
		{
			return Meter();
		}
		if (mode == "tower-party")
		{
			towers.OpenBattlePartySetting();
			return "PASS: opening party";
		}
		if (mode == "tower-state")
		{
			TowerInfo info = NGame2.NUI.NHelper.NTower.SprkTowerReplay.Info();
			TowerFloorData floor = towers.FloorData;
			StringBuilder report = new StringBuilder();
			report.Append("completed ").Append(info?.CompletedFloor).Append(" claimed ").Append(info?.SprkClaimedFloors == null ? "null" : string.Join(",", Array.ConvertAll(info.SprkClaimedFloors, (int v) => v.ToString())));
			if (floor != null)
			{
				report.Append(" floor ").Append(floor.Floor).Append(" passed ").Append(NGame2.NUI.NHelper.NTower.SprkTowerReplay.IsPassed(floor, info))
					.Append(" price ").Append(NGame2.NUI.NHelper.NTower.SprkTowerReplay.Cost(floor, floor.BattleStartCost + floor.BattleEndCost));
			}
			NGame2.NUI.NWindow.NTower.ChallengeTowerWindow window = UnityEngine.Object.FindObjectOfType<NGame2.NUI.NWindow.NTower.ChallengeTowerWindow>();
			if (window != null)
			{
				report.Append(" windowGO=").Append(window.gameObject.name).Append(" parent=").Append(window.transform.parent?.name);
				NGame2.NUI.NComponent2.ItemIconComponent first = window.ItemGrid.GetComponentInChildren<NGame2.NUI.NComponent2.ItemIconComponent>(true);
				if (first != null)
				{
					report.Append(" icon:");
					foreach (Transform t in first.GetComponentsInChildren<Transform>(true))
					{
						UILabel l = t.GetComponent<UILabel>();
						report.Append(" ").Append(t.name).Append(t.gameObject.activeSelf ? "" : "(off)").Append('@').Append(t.localPosition.y.ToString("0"));
						if (l != null) report.Append("'").Append(l.text).Append("'");
					}
				}
				report.Append(" rewards:");
				foreach (Transform child in window.ItemGrid.transform.GetComponentsInChildren<Transform>(false))
				{
					UILabel label = child.GetComponent<UILabel>();
					if (label != null && !string.IsNullOrEmpty(label.text) && label.gameObject.activeInHierarchy)
					{
						report.Append(" [").Append(label.name).Append('=').Append(label.text).Append(']');
					}
				}
			}
			return "PASS: " + report;
		}
		throw new InvalidOperationException("unknown tower lobby probe " + mode);
	}

	/// <summary>The battle's DPS/HPS/STAT panel: every row as drawn (portrait's hero, labels,
	/// gauges, screen rectangle) next to the battle's own numbers for that creature, and every
	/// allied creature so a missing row shows.</summary>
	private static string Meter()
	{
		NGame2.NUI.NWindow.NBattle.DamageMeter meter = UnityEngine.Object.FindObjectOfType<NGame2.NUI.NWindow.NBattle.DamageMeter>();
		if (meter == null)
		{
			throw new InvalidOperationException("no damage meter");
		}
		UICamera uiCamera = UICamera.FindCameraForLayer(meter.gameObject.layer);
		Camera camera = uiCamera != null ? uiCamera.GetComponent<Camera>() : Camera.main;
		StringBuilder text = new StringBuilder();
		text.Append("screen ").Append(Screen.width).Append('x').Append(Screen.height)
			.Append(" cell ").Append(meter.HeroGrid.Grid.cellWidth).Append('x').Append(meter.HeroGrid.Grid.cellHeight)
			.Append(' ').Append(meter.HeroGrid.Grid.arrangement).Append(' ').Append(meter.HeroGrid.Grid.pivot)
			.Append(" grid ").Append(meter.HeroGrid.Grid.transform.localPosition).Append(" scale ").Append(meter.HeroGrid.Grid.transform.localScale.x)
			.Append(" item ").Append(meter.HeroGrid.GridItemScale);
		foreach (NGame2.NUI.NComponent2.NBattle.DamageMeterComponent row in meter.HeroGrid.GetComponentsInChildren<NGame2.NUI.NComponent2.NBattle.DamageMeterComponent>(false))
		{
			NGame2.NBattleField.BattleFacade.CreatureCacheData data = NVespa.SingletonAuto<NGame2.NBattleField.BattleFacade>.instance.GetCreatureCache(row.CreatureUid);
			Vector3[] corners = row.ParentWidget.worldCorners;
			Vector3 low = camera.WorldToScreenPoint(corners[0]);
			Vector3 high = camera.WorldToScreenPoint(corners[2]);
			text.Append("\nrow ").Append(row.name).Append(" hero ").Append(row.SprkHeroIndex).Append(" uid ").Append(row.CreatureUid)
				.Append(" ai ").Append(data.CreateInfo?.IsAi).Append(" rect ").Append(low.x.ToString("0")).Append(',').Append(low.y.ToString("0")).Append("..").Append(high.x.ToString("0")).Append(',').Append(high.y.ToString("0"))
				.Append(" total '").Append(row.DamageTotalLabel.text).Append("' per s '").Append(row.DpsPrefixLabel.text).Append(' ').Append(row.DpsAmountLabel.text)
				.Append("' hp gauge ").Append(row.HpTotalGauge.fillAmount.ToString("0.000")).Append(" mp gauge ").Append(row.Mana_Gauge_Normal.fillAmount.ToString("0.000"))
				.Append(" status ").Append(row.StatusGuageWidget.gameObject.activeSelf)
				.Append(" | battle dmg ").Append(data.TotalDamage).Append(" heal ").Append(data.TotalHeal).Append(" hp ").Append(data.HpRatioM).Append(" mp ").Append(data.Mp).Append('/').Append(data.MaxMp).Append(" ms ").Append(row.CurrentTimeMs).Append(" dead ").Append(data.IsDead);
		}
		text.Append("\nallies");
		for (int i = 0; i < NVespa.SingletonAuto<NGame2.NBattleField.BattleFacade>.instance.GetCreatureCount(); i++)
		{
			NGame2.NBattleField.BattleFacade.CreatureCacheData data = NVespa.SingletonAuto<NGame2.NBattleField.BattleFacade>.instance.GetCreatureCacheByIndex(i);
			if (data != null && data.Uid != 0 && data.Player != null && data.Player.Id != 0L)
			{
				text.Append(' ').Append(data.HeroInfo?.HeroIndex).Append(data.CreateInfo.IsAi ? "(ai" : "(").Append(data.SprkSummonerUid != 0 ? " summon)" : ")");
			}
		}
		return "PASS: " + text;
	}

	private static string Renderers()
	{
		System.Reflection.FieldInfo field = typeof(BossMonsterInfoBook).GetField("_monsterPreview", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
		NGame2.NUI.NRender3D.HeroPreview preview = (NGame2.NUI.NRender3D.HeroPreview)field.GetValue(_book);
		StringBuilder text = new StringBuilder("renderers:");
		if (preview != null && preview.RenderFacade != null)
		{
			foreach (Renderer renderer in preview.RenderFacade.GetComponentsInChildren<Renderer>(true))
			{
				text.Append(' ').Append(renderer.GetType().Name).Append('/').Append(renderer.name).Append(renderer.enabled && renderer.gameObject.activeInHierarchy ? "" : "(off)")
					.Append(renderer.bounds.size.ToString("0.0")).Append('@').Append(renderer.bounds.center.ToString("0.0")).Append(renderer.sharedMaterial != null && renderer.sharedMaterial.shader != null ? renderer.sharedMaterial.shader.name : "nomat");
			}
		}
		return text.ToString();
	}

	private static GameObject _window;

	private static object FindFrame()
	{
		return UnityEngine.Object.FindObjectOfType<NGame2.NUI.NWindow.NTower.ChallengeTowerWindow>();
	}

	private static string ShowWindow(float scale = 0f)
	{
		if (_window != null)
		{
			UnityEngine.Object.DestroyImmediate(_window);
		}
		UIRoot root = UnityEngine.Object.FindObjectOfType<UIRoot>();
		_window = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>(NGame2.NUI.NWindow.NTower.ChallengeTowerWindow.PrefabPath), root.transform, worldPositionStays: false);
		_window.name = "TowerWindowShow";
		foreach (UIPanel panel in _window.GetComponentsInChildren<UIPanel>(true))
		{
			panel.depth += 500;
			panel.alpha = 1f;
		}
		if (scale > 0f)
		{
			_window.transform.localScale = Vector3.one * scale;
		}
		_window.SetActive(true);
		bool patch = Define.PatchDownloaded;
		Define.PatchDownloaded = true;
		try
		{
			foreach (AtlasAssignerBase assigner in _window.GetComponentsInChildren<AtlasAssignerBase>(true))
			{
				assigner.Assign();
			}
		}
		finally
		{
			Define.PatchDownloaded = patch;
		}
		return "PASS: window shown";
	}

	/// <summary>Draws a floor's reward row of the open tower window as a passed floor (the replay
	/// reward) and reports the icons: currency amounts, item counts and drop rates.</summary>
	private static string ReplayReward(int floor)
	{
		NGame2.NUI.NWindow.NTower.ChallengeTowerWindow window = UnityEngine.Object.FindObjectOfType<NGame2.NUI.NWindow.NTower.ChallengeTowerWindow>();
		if (window == null)
		{
			throw new InvalidOperationException("tower window not shown");
		}
		TowerFloorData data = GameRoot.Instance.TowerFloorDataContainer.GetData(21, floor);
		List<Component> icons = new List<Component>();
		foreach (Transform child in window.ItemGrid.transform)
		{
			UnityEngine.Object.Destroy(child.gameObject);
		}
		NGame2.NUI.NHelper.NTower.TowerHelper.SetupReward(data, floor, window.ItemGrid, icons, isShowEventDungeonPoint3: true);
		StringBuilder report = new StringBuilder();
		report.Append("floor ").Append(floor).Append(" reward ").Append(data.RepeatRewardIndex[0]).Append(" icons=").Append(icons.Count);
		foreach (Component icon in icons)
		{
			report.Append(" [").Append(icon.GetType().Name);
			foreach (UILabel label in icon.GetComponentsInChildren<UILabel>(false))
			{
				if (!string.IsNullOrEmpty(label.text))
				{
					report.Append(' ').Append(label.name).Append("='").Append(label.text).Append('\'');
				}
			}
			report.Append(']');
		}
		return "PASS: " + report;
	}

	/// <summary>For every floor 81-150: the boss tier, the tier SpawnCreature gives what the
	/// boss spawns (SprkTowerSummonTier), and the HP of the dragons' and other known spawns
	/// under each, so a spawn never carries the boss's HP multiplier.</summary>
	private static string SummonTiers()
	{
		System.Reflection.MethodInfo remap = typeof(NShared.NOperationRuntime.SpawnCreature).GetMethod("SprkTowerSummonTier", System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.NonPublic);
		Dictionary<int, int> spawns = new Dictionary<int, int> { { 94, 32007 }, { 146, 3412 }, { 147, 26004 }, { 148, 44031 } };
		StringBuilder report = new StringBuilder();
		int remapped = 0;
		for (int floor = 81; floor <= 150; floor++)
		{
			MonsterHeroInfo boss = NGame2.NUI.UIHelper.GetMonsterInfoFromDungeon(5001, floor, DungeonDifficultyType.Easy, isScenario: false, showDuplicated: true)[0];
			int summon = (int)remap.Invoke(null, new object[] { boss.Tier });
			if (summon != boss.Tier - 1)
			{
				throw new InvalidOperationException("floor " + floor + " tier " + boss.Tier + " remapped to " + summon);
			}
			remapped++;
			MonsterTierData bossRow = GameRoot.Instance.MonsterTierDataContainer.GetData(boss.Tier);
			MonsterTierData summonRow = GameRoot.Instance.MonsterTierDataContainer.GetData(summon);
			if (spawns.TryGetValue(floor, out int creature))
			{
				long withBoss = BattleCreatureCreateInfo.Create(creature, boss.HeroInfo.Star, boss.HeroInfo.Level, 0, boss.Tier, MonsterGradeType.Normal, 0).StatData.GetStat(StatType.MaxHp);
				long withSummon = BattleCreatureCreateInfo.Create(creature, boss.HeroInfo.Star, boss.HeroInfo.Level, 0, summon, MonsterGradeType.Normal, 0).StatData.GetStat(StatType.MaxHp);
				report.Append(" ").Append(floor).Append(":spawn ").Append(creature).Append(" hp ").Append(withBoss).Append("->").Append(withSummon)
					.Append(" (boss row ").Append(bossRow.MaxHp).Append(", summon row ").Append(summonRow.MaxHp).Append(')');
			}
		}
		int other = (int)remap.Invoke(null, new object[] { 50018014 });
		return "PASS: remapped " + remapped + " floors; floor 80 tier stays " + other + report;
	}

	/// <summary>
	/// Runs floor <paramref name="floor"/>'s real battle logic headless for <paramref name="seconds"/>
	/// (NShared.BattleTest's loop). The test party carries the boss's tier so it lives and hurts the
	/// boss (HP phases fire); it is healed every tick. Reports every enemy seen: index, tier, max HP,
	/// so a spawned creature's tier and HP can be checked against the boss's.
	/// </summary>
	private static string Simulate(int floor, int seconds)
	{
		MonsterHeroInfo boss = NGame2.NUI.UIHelper.GetMonsterInfoFromDungeon(5001, floor, DungeonDifficultyType.Easy, isScenario: false, showDuplicated: true)[0];
		GameRoot.Instance.BattleLogFactory.SetSerializer(JsonMarshaler.EncodeJsonString);
		GameRoot.Instance.BattleLogFactory.SetDeserializer(JsonMarshaler.Parse);
		BattleCreatureCreateInfo[] party = new BattleCreatureCreateInfo[4];
		for (int hero = 0; hero < 4; hero++)
		{
			party[hero] = BattleCreatureCreateInfo.Create(hero + 1, 5, boss.HeroInfo.Level, 7 + hero, boss.Tier, MonsterGradeType.Normal, 5);
			party[hero].IsAi = true;
		}
		List<IBattleLogRuntime> players = new List<IBattleLogRuntime>
		{
			new PlayerEnterBattleLog
			{
				PlayerCreateInfo = new BattlePlayerCreateInfo { Id = 900001L, TeamType = TeamType.Left },
				CreatureCreateInfos = party
			}
		};
		BattleInstanceBuilder builder = new BattleInstanceBuilder();
		builder.SetCampaignDungeon(5001, floor, 0);
		builder.SetEnterPlayerBattleLogList(players);
		NShared.NCampaign.CampaignUpdater updater = builder.BuildUpdater<BattleInstance>(7, 1);
		updater.StartBattle();
		BattleInstance battle = updater.BattleInstance;
		updater.StartBattle();
		Dictionary<long, string> seen = new Dictionary<long, string>();
		long bossMax = 0L;
		long bossHp = 0L;
		int ticks = 0;
		while (battle.GlobalTimer.GetCurrentTimeMs() < seconds * 1000L && ticks++ < 2000000)
		{
			foreach (BattleCreature ally in battle.CreatureContainer.GetAllCreatures())
			{
				if (ally.TeamController.TeamType == TeamType.Left && !ally.StatController.IsDead())
				{
					ally.StatController.SetHp(ally.StatController.GetMaxHp());
				}
			}
			updater.Update();
			battle.UpdateTick(false);
			SnapshotObjectPoolContainer.FlushPendingRelease();
			foreach (BattleCreature enemy in battle.CreatureContainer.GetAllCreatures())
			{
				if (enemy.TeamController.TeamType != TeamType.Right)
				{
					continue;
				}
				if (!seen.ContainsKey(enemy.Uid))
				{
					seen[enemy.Uid] = enemy.CreatureIndex + "@" + (battle.GlobalTimer.GetCurrentTimeMs() / 1000) + "s tier " + enemy.CreateInfo.Tier + " maxHp " + enemy.StatController.GetMaxHp();
				}
				if (enemy.CreateInfo.Tier == boss.Tier)
				{
					bossMax = enemy.StatController.GetMaxHp();
					bossHp = enemy.StatController.Hp;
				}
			}
			if (battle.IsBattleEnded())
			{
				break;
			}
		}
		StringBuilder report = new StringBuilder();
		report.Append("floor ").Append(floor).Append(" t=").Append(battle.GlobalTimer.GetCurrentTimeMs() / 1000).Append("s ended=").Append(battle.IsBattleEnded())
			.Append(" boss ").Append(boss.HeroInfo.HeroIndex).Append(" hp ").Append(bossHp).Append('/').Append(bossMax).Append(" enemies=").Append(seen.Count);
		foreach (string line in seen.Values)
		{
			report.Append(" | ").Append(line);
		}
		return "PASS: " + report;
	}

	/// <summary>
	/// Whether a floor can be won: its real battle logic headless with six party members that are
	/// healed to full every tick, while the boss takes steady hits worth its maximum HP in
	/// <paramref name="killSeconds"/> through the normal damage pipeline (locks, shields, veils and
	/// regeneration count). Reports when the boss dies, the lowest HP it hangs at, party members
	/// killed outright, the damage each takes as a share of its maximum HP per minute, and the
	/// spawned creatures' maximum HP against the boss's.
	/// </summary>
	private static string Fight(int floor, int killSeconds, double rawArmour = 0.0)
	{
		MonsterHeroInfo boss = NGame2.NUI.UIHelper.GetMonsterInfoFromDungeon(5001, floor, DungeonDifficultyType.Easy, isScenario: false, showDuplicated: true)[0];
		GameRoot.Instance.BattleLogFactory.SetSerializer(JsonMarshaler.EncodeJsonString);
		GameRoot.Instance.BattleLogFactory.SetDeserializer(JsonMarshaler.Parse);
		BattleCreatureCreateInfo[] party = new BattleCreatureCreateInfo[6];
		for (int hero = 0; hero < party.Length; hero++)
		{
			party[hero] = BattleCreatureCreateInfo.Create(hero + 1, 5, boss.HeroInfo.Level, 7 + hero, boss.Tier, MonsterGradeType.Normal, 5);
			party[hero].IsAi = true;
		}
		BattleInstanceBuilder builder = new BattleInstanceBuilder();
		builder.SetCampaignDungeon(5001, floor, 0);
		builder.SetEnterPlayerBattleLogList(new List<IBattleLogRuntime>
		{
			new PlayerEnterBattleLog
			{
				PlayerCreateInfo = new BattlePlayerCreateInfo { Id = 900001L, TeamType = TeamType.Left },
				CreatureCreateInfos = party
			}
		});
		NShared.NCampaign.CampaignUpdater updater = builder.BuildUpdater<BattleInstance>(7, 1);
		updater.StartBattle();
		BattleInstance battle = updater.BattleInstance;
		updater.StartBattle();
		System.Diagnostics.Stopwatch clock = System.Diagnostics.Stopwatch.StartNew();
		Dictionary<long, long> before = new Dictionary<long, long>();
		Dictionary<long, string> dead = new Dictionary<long, string>();
		Dictionary<int, long> spawned = new Dictionary<int, long>();
		double taken = 0.0;
		long bossMax = 0L;
		int lowest = 1000;
		long lowestAt = 0L;
		long nextHit = 0L;
		long spawnedAt = -1L;
		OperationInfo hit = new OperationInfo();
		SkillData blow = GameRoot.Instance.SkillDataContainer.GetData(100); // Kasel's basic attack: HP-ratio triggers need a skill
		int hitter = 0;
		int hits = 0;
		int blocked = 0;
		double power = rawArmour > 0.0 ? rawArmour : 1.0;
		double toughest = 0.0;
		double toughSum = 0.0;
		double healed = 0.0;
		double worst = 0.0;
		Dictionary<long, KeyValuePair<long, double>> second = new Dictionary<long, KeyValuePair<long, double>>();
		long lastHp = -1L;
		Dictionary<string, int> reasons = new Dictionary<string, int>();
		string end = "timeout";
		long time = 0L;
		while (time < 300000L && clock.ElapsedMilliseconds < 25000L)
		{
			List<BattleCreature> allies = new List<BattleCreature>();
			BattleCreature enemy = null;
			foreach (BattleCreature creature in battle.CreatureContainer.GetAllCreatures())
			{
				if (creature.TeamController.TeamType == TeamType.Left)
				{
					if (creature.StatController.IsDead())
					{
						if (before.ContainsKey(creature.Uid) && !dead.ContainsKey(creature.Uid))
						{
							dead[creature.Uid] = creature.CreatureIndex + "@" + time / 1000;
						}
						continue;
					}
					long max = creature.StatController.GetMaxHp();
					if (before.TryGetValue(creature.Uid, out long hp))
					{
						double lost = System.Math.Max(0.0, (double)(hp - creature.StatController.Hp) / max);
						taken += lost;
						if (!second.TryGetValue(creature.Uid, out KeyValuePair<long, double> window) || time - window.Key >= 1000L)
						{
							window = new KeyValuePair<long, double>(time, 0.0);
						}
						second[creature.Uid] = new KeyValuePair<long, double>(window.Key, window.Value + lost);
						worst = System.Math.Max(worst, window.Value + lost);
					}
					creature.StatController.SetHp(max);
					before[creature.Uid] = max;
					allies.Add(creature);
				}
				else if (creature.CreateInfo.Tier == boss.Tier && creature.CreatureIndex == boss.HeroInfo.HeroIndex)
				{
					enemy = creature;
				}
				else if (!spawned.ContainsKey(creature.CreatureIndex))
				{
					spawned[creature.CreatureIndex] = creature.StatController.GetMaxHp();
				}
			}
			if (enemy != null)
			{
				bossMax = enemy.StatController.GetMaxHp();
				if (lastHp >= 0)
				{
					healed += System.Math.Max(0L, enemy.StatController.Hp - lastHp);
				}
				if (spawnedAt < 0)
				{
					spawnedAt = time;
				}
				int ratio = enemy.StatController.GetHpRatioM();
				if (ratio < lowest)
				{
					lowest = ratio;
					lowestAt = time;
				}
				if (enemy.StatController.IsDead())
				{
					end = "boss dead";
					break;
				}
				while (allies.Count > 0 && nextHit <= time)
				{
					nextHit = System.Math.Max(nextHit, time - 1000L) + 100L;
					DamageFlag flag = ((hitter & 1) == 0 ? DamageFlag.Physical : DamageFlag.Magical) | DamageFlag.NoCritical;
					// Aim at a fixed HP share per hit: the raw amount follows the boss's armour.
					double share = (rawArmour > 0.0 && bossMax < 60000000000L ? 10.0 : 1.0) * bossMax / (killSeconds * 10.0);
					DamageResultType result = enemy.StatController.GiveDamage((long)(share * power), allies[hitter++ % allies.Count], hit, 0L, 0, blow, blow, 1, 1, null, ref flag, out long dealt);
					hits++;
					if (dealt > 0)
					{
						double mitigation = share * power / dealt;
						toughest = System.Math.Max(toughest, mitigation);
						if (rawArmour <= 0.0)
						{
							power = System.Math.Min(500.0, System.Math.Max(0.2, power * 0.5 + mitigation * 0.5));
						}
						toughSum += mitigation;
					}
					else
					{
						blocked++;
						string reason = result.ToString();
						reasons.TryGetValue(reason, out int count);
						reasons[reason] = count + 1;
					}
				}
			}
			else if (spawnedAt >= 0)
			{
				end = "boss gone";
				break;
			}
			if (allies.Count == 0 && before.Count > 0)
			{
				end = "party dead";
				break;
			}
			if (battle.IsBattleEnded())
			{
				end = "battle ended";
				break;
			}
			lastHp = enemy != null ? enemy.StatController.Hp : -1L;
			updater.Update();
			battle.UpdateTick(false);
			SnapshotObjectPoolContainer.FlushPendingRelease();
			time = battle.GlobalTimer.GetCurrentTimeMs();
		}
		StringBuilder report = new StringBuilder();
		report.Append(floor).Append(' ').Append(boss.HeroInfo.HeroIndex).Append(" | ").Append(end).Append(" t=").Append((time / 1000.0).ToString("0.0"))
			.Append(" | low ").Append(lowest).Append("@").Append(lowestAt / 1000).Append(" | hp ").Append(bossMax)
			.Append(" | party %/min ").Append((taken * 100.0 / 6.0 / System.Math.Max(1.0, time / 60000.0)).ToString("0")).Append(" worst 1s ").Append((worst * 100.0).ToString("0")).Append("% | dead ").Append(string.Join(",", dead.Values)).Append(" | spawns");
		foreach (KeyValuePair<int, long> spawn in spawned)
		{
			report.Append(' ').Append(spawn.Key).Append('=').Append((bossMax > 0 ? spawn.Value * 100.0 / bossMax : 0.0).ToString("0.###")).Append('%');
		}
		report.Append(" | armour x").Append((toughSum / System.Math.Max(1, hits - blocked)).ToString("0.0")).Append(" max x").Append(toughest.ToString("0.0"))
			.Append(" | zero hits ").Append(blocked).Append('/').Append(hits);
		foreach (KeyValuePair<string, int> reason in reasons)
		{
			report.Append(' ').Append(reason.Key).Append('=').Append(reason.Value);
		}
		report.Append(" | healed ").Append((healed * 100.0 / System.Math.Max(1L, bossMax)).ToString("0.0")).Append('%');
		return report.Append(" | wall ").Append(clock.ElapsedMilliseconds).ToString();
	}

	private static string DumpWindow(GameObject target)
	{
		StringBuilder text = new StringBuilder();
		Dump(target.transform, 0, text);
		string path = System.IO.Path.Combine(Application.persistentDataPath, target.name + "-dump.txt");
		System.IO.File.WriteAllText(path, text.ToString());
		return "PASS: dumped " + path + " lines=" + text.ToString().Split('\n').Length;
	}

	private static void Dump(Transform t, int depth, StringBuilder text)
	{
		UIWidget w = t.GetComponent<UIWidget>();
		UIPanel p = t.GetComponent<UIPanel>();
		text.Append(new string(' ', depth)).Append(t.name).Append(t.gameObject.activeSelf ? "" : " [off]").Append(" @").Append(t.localPosition.x.ToString("0")).Append(',').Append(t.localPosition.y.ToString("0"));
		if (w != null)
		{
			text.Append(" ").Append(w.GetType().Name).Append(' ').Append(w.width).Append('x').Append(w.height).Append(" d").Append(w.depth);
			UISprite sprite = w as UISprite;
			UILabel label = w as UILabel;
			if (sprite != null) text.Append(" spr=").Append(sprite.spriteName);
			if (label != null) text.Append(" txt='").Append(label.text.Replace("\n", " ")).Append('\'');
		}
		if (p != null)
		{
			text.Append(" PANEL d").Append(p.depth).Append(p.clipping != UIDrawCall.Clipping.None ? " clip=" + p.finalClipRegion : "");
		}
		foreach (Component c in t.GetComponents<MonoBehaviour>())
		{
			if (c != null && !(c is UIWidget) && !(c is UIPanel))
			{
				text.Append(" <").Append(c.GetType().Name).Append('>');
			}
		}
		text.Append('\n');
		for (int i = 0; i < t.childCount; i++)
		{
			Dump(t.GetChild(i), depth + 1, text);
		}
	}

	private static void Load()
	{
		if (_loaded)
		{
			return;
		}
		TableRoot.Instance.SetPatchDownLoadComplete(isComplete: true);
		GameRoot.Instance.SetJsonLoader(new JsonAssetAsyncLoader());
		GameRoot.Instance.SetAiScriptLoader(new TextAssetSyncLoader());
		GameRoot.Instance.InitForClient();
		GameRoot.Instance.OnDataContainerLoaded(editorVerify: false);
		NVespa.SingletonAuto<NClientData.LocalizationLoader>.instance.SetEnableLoadFromPatch(enableLoad: true);
		NVespa.SingletonAuto<NClientData.LocalizationLoader>.instance.ChangeLanguage(SystemLanguage.Vietnamese);
		NVespa.NUtil.FontSelector.instance.SetLanguage(SystemLanguage.Vietnamese);
		Define.PatchDownloaded = true;
		_loaded = true;
	}

	private static string Status()
	{
		if (_book == null)
		{
			throw new InvalidOperationException("book not open");
		}
		StringBuilder text = new StringBuilder();
		text.Append("name=").Append(_book.LabelMonsterName.text).Append(" prefix=").Append(_book.LabelNamePrefix.text);
		text.Append(" portraitTex=").Append(_book.PortraitBundleTex != null && _book.PortraitBundleTex.GetComponent<UITexture>() != null && _book.PortraitBundleTex.GetComponent<UITexture>().mainTexture != null);
		text.Append(" portraitGray=").Append(_book.PortraitWidget.isGrayscale);
		text.Append(" previewTex=").Append(_book.MonsterPreviewTexture != null && _book.MonsterPreviewTexture.mainTexture != null);
		foreach (BossMonsterInfoBook.TabInfo tab in _book.TabInfoList)
		{
			UILabel label = tab.Toggle != null ? tab.Toggle.GetComponentInChildren<UILabel>(true) : null;
			text.Append(" tab[").Append(tab.EToggleType).Append(" active=").Append(tab.Toggle != null && tab.Toggle.gameObject.activeInHierarchy)
				.Append(" on=").Append(tab.Toggle != null && tab.Toggle.value).Append(" label=").Append(label != null ? label.text : "-").Append("]");
		}
		foreach (UIButton button in _book.GetComponentsInChildren<UIButton>(true))
		{
			foreach (EventDelegate item in button.onClick)
			{
				if (item != null && item.methodName != null && item.methodName.StartsWith("OnClick"))
				{
					text.Append(" btn[").Append(button.name).Append(":").Append(item.methodName).Append(" active=").Append(button.gameObject.activeInHierarchy).Append("]");
				}
			}
		}
		text.Append(" profile=").Append(_book.WidgetProfile.gameObject.activeSelf).Append(" story='").Append(Shorten(_book.Label_ArchiveStory.text)).Append("'");
		text.Append(" skill=").Append(_book.WidgetSkill.gameObject.activeSelf).Append(" skills=").Append(_book.SkillList.TableSkillList.transform.childCount);
		text.Append(" stat=").Append(_book.WidgetStat.gameObject.activeSelf);
		text.Append(" HP=").Append(_book.Label_Hp.text).Append(" ATK=").Append(_book.Label_Attack.text).Append(" PDEF=").Append(_book.Label_PDefense.text)
			.Append(" MDEF=").Append(_book.Label_MDefense.text).Append(" type=").Append(_book.Label_Type.text);
		BattleCreatureCreateInfo battle = BattleCreatureCreateInfo.Create(_info.HeroInfo.HeroIndex, _info.HeroInfo.Star, _info.HeroInfo.Level, 0, _info.Tier, _info.Grade, 5);
		text.Append(" | battle HP=").Append(battle.StatData.GetStat(StatType.MaxHp)).Append(" PATK=").Append(battle.StatData.GetStat(StatType.PhysicalAttack))
			.Append(" MATK=").Append(battle.StatData.GetStat(StatType.MagicalAttack)).Append(" PDEF=").Append(battle.StatData.GetStat(StatType.PhysicalDefense))
			.Append(" MDEF=").Append(battle.StatData.GetStat(StatType.MagicalDefense));
		return "PASS: " + text;
	}

	private static string All()
	{
		StringBuilder report = new StringBuilder();
		if (FindFrame() == null)
		{
			ShowWindow();
		}
		for (int floor = 81; floor <= 150; floor++)
		{
			MonsterHeroInfo boss = NGame2.NUI.UIHelper.GetMonsterInfoFromDungeon(5001, floor, DungeonDifficultyType.Easy, isScenario: false, showDuplicated: true)[0];
			if (!BossMonsterInfoBook.OpenTower(boss))
			{
				throw new InvalidOperationException("open failed " + floor);
			}
			BossMonsterInfoBook book = BossMonsterInfoBook.TowerBook;
			report.Append(floor).Append(' ').Append(book.LabelMonsterName.text).Append(" |");
			foreach (BossMonsterInfoBook.TabInfo tab in book.TabInfoList)
			{
				report.Append(' ').Append(tab.EToggleType).Append(tab.Toggle.gameObject.activeInHierarchy ? (tab.Toggle.value ? "*" : "+") : "-");
			}
			string story = book.Label_ArchiveStory.text;
			report.Append(" lore=").Append(story.Length > 0 && !story.Contains("도감") ? story.Length.ToString() : "none");
			CreatureData creature = GameRoot.Instance.CreatureDataContainer.GetData(boss.HeroInfo.HeroIndex);
			report.Append(" tribe=").Append(creature.Tribe);
			List<int> skills = new List<int>();
			for (int slot = 1; creature.GetSkillIndexBySlot(slot) != 0; slot++)
			{
				skills.Add(creature.GetSkillIndexBySlot(slot));
			}
			if (creature.ShowInfoSkill != null)
			{
				skills.AddRange(creature.ShowInfoSkill);
			}
			StatData statData = GameRoot.Instance.CreatureStatDataContainer.GetStatData(boss.HeroInfo.HeroIndex, boss.HeroInfo.Star, boss.HeroInfo.Level, 0);
			foreach (int index in skills)
			{
				SkillData skill = GameRoot.Instance.SkillDataContainer.GetData(index);
				if (skill == null)
				{
					report.Append(" [no skill ").Append(index).Append(']');
					continue;
				}
				string name = NGame2.NUI.NDescription.SkillDescContainer.GetSkillName(skill);
				report.Append(" [").Append(index).Append(' ').Append(name).Append(skill.CoolTimeMs > 0 ? " cd=" + skill.CoolTimeMs / 1000 : " nocd");
				foreach (int level in new int[] { boss.HeroInfo.Level, 1, 10 })
				{
					string desc = SingletonAuto<NGame2.NUI.NDescription.SkillDescContainer>.instance.GetDesc(boss.HeroInfo.HeroIndex, boss.HeroInfo.Star, 0, 0, index, level, statData);
					report.Append(" L").Append(level).Append(desc.Contains("{") ? "{}" : (desc.StartsWith("Empty Desc") ? "EMPTY" : "ok"));
				}
				report.Append(']');
			}
			BattleCreatureCreateInfo battle = BattleCreatureCreateInfo.Create(boss.HeroInfo.HeroIndex, boss.HeroInfo.Star, boss.HeroInfo.Level, 0, boss.Tier, boss.Grade, 5);
			report.Append(" HP=").Append(battle.StatData.GetStat(StatType.MaxHp)).Append(" PDEF=").Append(battle.StatData.GetStat(StatType.PhysicalDefense)).Append('\n');
			BossMonsterInfoBook.CloseTower();
		}
		return "PASS:\n" + report;
	}

	private static string Tabs()
	{
		StringBuilder text = new StringBuilder();
		foreach (BossMonsterInfoBook.TabInfo tab in _book.TabInfoList)
		{
			text.Append(' ').Append(tab.EToggleType).Append("=live:").Append(tab.Toggle.gameObject.activeInHierarchy).Append("/on:").Append(tab.Toggle.value)
				.Append("/grey:").Append(tab.DisableTransform != null && tab.DisableTransform.gameObject.activeInHierarchy);
		}
		text.Append(" story='").Append(Shorten(_book.Label_ArchiveStory.text)).Append("' skills=").Append(_book.SkillList.TableSkillList.transform.childCount);
		return "PASS:" + text;
	}

	// Every skill the tower page lists for floors 81-150, as the game's data gives it.
	private static string SkillData()
	{
		StringBuilder report = new StringBuilder();
		for (int floor = 81; floor <= 150; floor++)
		{
			MonsterHeroInfo boss = NGame2.NUI.UIHelper.GetMonsterInfoFromDungeon(5001, floor, DungeonDifficultyType.Easy, isScenario: false, showDuplicated: true)[0];
			CreatureData creature = GameRoot.Instance.CreatureDataContainer.GetData(boss.HeroInfo.HeroIndex);
			report.Append(floor).Append(' ').Append(creature.Index).Append(' ').Append(creature.CodeName).Append(':');
			List<int> skills = new List<int>();
			for (int slot = 1; creature.GetSkillIndexBySlot(slot) != 0; slot++)
			{
				skills.Add(creature.GetSkillIndexBySlot(slot));
			}
			if (creature.ShowInfoSkill != null)
			{
				skills.AddRange(creature.ShowInfoSkill);
			}
			StatData statData = GameRoot.Instance.CreatureStatDataContainer.GetStatData(boss.HeroInfo.HeroIndex, boss.HeroInfo.Star, boss.HeroInfo.Level, 0);
			foreach (int index in skills)
			{
				SkillData skill = GameRoot.Instance.SkillDataContainer.GetData(index);
				if (skill == null)
				{
					report.Append(" [").Append(index).Append(" noData]");
					continue;
				}
				string name = NGame2.NUI.NDescription.SkillDescContainer.GetSkillName(skill);
				string desc = SingletonAuto<NGame2.NUI.NDescription.SkillDescContainer>.instance.GetDesc(boss.HeroInfo.HeroIndex, boss.HeroInfo.Star, 0, 0, index, boss.HeroInfo.Level, statData) ?? "";
				bool icon = NGame2.NUI.UIHelper.GetSkillIcon2(index, null) != null;
				bool nameOk = !string.IsNullOrWhiteSpace(name) && !name.StartsWith("SKILL_NAME_");
				bool descOk = !string.IsNullOrWhiteSpace(desc) && !desc.StartsWith("SKILL_DESC_") && !desc.StartsWith("Empty Desc(");
				report.Append(" [").Append(index).Append(nameOk ? " N" : " n").Append(descOk ? "D" : "d").Append(icon ? "I" : "i").Append(']');
			}
			report.Append('\n');
		}
		return "PASS:\n" + report;
	}

	// The skill rows of the open page as they are drawn.
	private static string SkillRows()
	{
		StringBuilder text = new StringBuilder();
		foreach (NGame2.NUI.NComponent2.RaidSkillComponent row in _book.SkillList.TableSkillList.GetComponentsInChildren<NGame2.NUI.NComponent2.RaidSkillComponent>(true))
		{
			text.Append(" [").Append(row.SprkSkillIndex).Append(" name='").Append(row.NameLabel.text).Append("' desc='").Append(Shorten(row.DescLabel.text))
				.Append("' tex=").Append(row.IconTexture.mainTexture != null ? row.IconTexture.mainTexture.name : "null").Append(']');
		}
		return "PASS:" + text;
	}

	// Live tower pages, the popup list and the opened-window stack (a destroyed window left there hides the lobby).
	private static string Health()
	{
		StringBuilder text = new StringBuilder();
		BossMonsterInfoBook[] books = Resources.FindObjectsOfTypeAll<BossMonsterInfoBook>();
		int live = 0, open = 0;
		foreach (BossMonsterInfoBook book in books)
		{
			if (book != null && book.gameObject.scene.IsValid())
			{
				live++;
				if (book.IsOpen()) open++;
			}
		}
		int nulls = 0;
		List<BaseWindow> stack = NVespa.NSingleton.GlobalAutoBehaviour<NGame2.NUI.NManager.GlobalManagement>.instance.OpenedWindowList;
		foreach (BaseWindow window in stack)
		{
			if (window == null) nulls++;
		}
		text.Append("books=").Append(live).Append(" open=").Append(open).Append(" towerBook=").Append(BossMonsterInfoBook.TowerBook != null)
			.Append(" stack=").Append(stack.Count).Append(" stackNull=").Append(nulls)
			.Append(" popups=").Append(NVespa.NSingleton.GlobalAutoBehaviour<NGame2.NUI.NManager.PopupManegement>.instance.AnyPopupExist());
		foreach (BaseWindow window in stack)
		{
			text.Append(' ').Append(window == null ? "<destroyed>" : window.GetType().Name);
		}
		return "PASS: " + text;
	}

	private static System.Collections.IEnumerator TabShots(int tab)
	{
		BossMonsterInfoBook.TabInfo info = _book.TabInfoList[tab];
		string dir = System.IO.Path.Combine(Application.persistentDataPath, "tabshot");
		System.IO.Directory.CreateDirectory(dir);
		ScreenCapture.CaptureScreenshot(System.IO.Path.Combine(dir, "tab" + tab + "-before.png"));
		yield return null;
		yield return new WaitForEndOfFrame();
		info.Toggle.value = true;
		for (int frame = 0; frame < 6; frame++)
		{
			ScreenCapture.CaptureScreenshot(System.IO.Path.Combine(dir, "tab" + tab + "-f" + frame + ".png"));
			yield return null;
		}
	}

	// Every floor 81-150: opens the page on its skill tab and checks each row as drawn.
	private static string SkillAll()
	{
		StringBuilder report = new StringBuilder();
		if (FindFrame() == null)
		{
			ShowWindow();
		}
		int bad = 0;
		for (int floor = 81; floor <= 150; floor++)
		{
			MonsterHeroInfo boss = NGame2.NUI.UIHelper.GetMonsterInfoFromDungeon(5001, floor, DungeonDifficultyType.Easy, isScenario: false, showDuplicated: true)[0];
			BossMonsterInfoBook.OpenTower(boss);
			BossMonsterInfoBook book = BossMonsterInfoBook.TowerBook;
			BossMonsterInfoBook.TabInfo skillTab = book.TabInfoList[1];
			report.Append(floor).Append(" skillTab=").Append(skillTab.Toggle.gameObject.activeInHierarchy ? "on" : "off");
			if (skillTab.Toggle.gameObject.activeInHierarchy)
			{
				skillTab.Toggle.value = true;
				foreach (NGame2.NUI.NComponent2.RaidSkillComponent row in book.SkillList.TableSkillList.GetComponentsInChildren<NGame2.NUI.NComponent2.RaidSkillComponent>(true))
				{
					string name = row.NameLabel.text;
					string desc = row.DescLabel.text;
					bool raw = name.Contains("SKILL_") || desc.Contains("SKILL_") || desc.Contains("{") || desc.Contains("Empty Desc") || string.IsNullOrWhiteSpace(desc);
					bool ownIcon = NGame2.NUI.UIHelper.GetSkillIcon2(row.SprkSkillIndex, null) != null;
					bad += raw ? 1 : 0;
					report.Append(" [").Append(row.SprkSkillIndex).Append(raw ? " RAW" : "").Append(ownIcon ? " icon" : " fallbackIcon")
						.Append(desc == "Chưa có mô tả" ? " noDesc" : "").Append(name.StartsWith("Kỹ năng ") ? " noName" : "").Append(desc.Contains("?") ? " ?val" : "").Append(']');
				}
			}
			report.Append('\n');
			BossMonsterInfoBook.CloseTower();
		}
		return (bad == 0 ? "PASS" : "FAIL raw=" + bad) + ":\n" + report;
	}

	private static string Shorten(string value)
	{
		value = (value ?? "").Replace("\n", " ");
		return value.Length > 60 ? value.Substring(0, 60) + "..." : value;
	}
}
