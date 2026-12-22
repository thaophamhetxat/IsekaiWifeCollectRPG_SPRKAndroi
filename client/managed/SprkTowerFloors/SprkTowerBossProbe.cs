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
			for (int floor = 81; floor <= 100; floor++)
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
		throw new InvalidOperationException("unknown tower boss probe " + mode);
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
		for (int floor = 81; floor <= 100; floor++)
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

	// Every skill the tower page lists for floors 81-100, as the game's data gives it.
	private static string SkillData()
	{
		StringBuilder report = new StringBuilder();
		for (int floor = 81; floor <= 100; floor++)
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

	// Every floor 81-100: opens the page on its skill tab and checks each row as drawn.
	private static string SkillAll()
	{
		StringBuilder report = new StringBuilder();
		if (FindFrame() == null)
		{
			ShowWindow();
		}
		int bad = 0;
		for (int floor = 81; floor <= 100; floor++)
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
