using System;
using System.Collections.Generic;
using System.Reflection;
using System.Text;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NWindow;
using NShared;
using UnityEngine;

// Login-screen fixture for the Hero information layout (client automation
// "hero-info-layout-probe"): shows the HeroList prefab, applies the layout and
// measures it. Modes: "test", "show" (leave it open for a screenshot),
// "resize:<width>x<height>" (windowed resolution, then run "test" again).
public static class SprkHeroInfoLayoutProbe
{
	private static readonly string[] Row = new string[5] { "WidgetHeroProfile", "WidgetEquipStorage", "WidgetHeroPresetStorage", "WidgetCostumeShortCut", "WidgetCharacterView" };

	private static readonly string[] Buttons = new string[5] { "HeroProfileInfoButton_OFF", "EquipStorageButton_OFF", "HeroEquioStorageButton", "CostumeButton", "CharacterViewButton_OFF" };

	public static string Run(string mode)
	{
		if (mode != null && mode.StartsWith("resize:"))
		{
			string[] size = mode.Substring(7).Split('x');
			Screen.SetResolution(int.Parse(size[0]), int.Parse(size[1]), false);
			return "resized to " + mode.Substring(7);
		}
		if (mode != null && mode.StartsWith("ring-look:"))
		{
			// "ring-look:<fill>,<r>,<g>,<b>,<a>" (0..1): tries an empty ring look live.
			string[] v = mode.Substring(10).Split(',');
			SprkHeroInfoLayout.EmptyIconFill = float.Parse(v[0], System.Globalization.CultureInfo.InvariantCulture);
			if (v.Length >= 5)
			{
				SprkHeroInfoLayout.EmptyIconColor = new Color(float.Parse(v[1], System.Globalization.CultureInfo.InvariantCulture), float.Parse(v[2], System.Globalization.CultureInfo.InvariantCulture), float.Parse(v[3], System.Globalization.CultureInfo.InvariantCulture), float.Parse(v[4], System.Globalization.CultureInfo.InvariantCulture));
			}
			HeroList lookList = UnityEngine.Object.FindObjectOfType<HeroList>();
			Check(lookList != null, "run show first");
			SprkHeroInfoLayout.RefreshRing(lookList.Hero3DViewPanel);
			return "ring look fill=" + SprkHeroInfoLayout.EmptyIconFill + " color=" + SprkHeroInfoLayout.EmptyIconColor;
		}
		if (mode == "slots" || mode == "slots-report")
		{
			// An empty Helmet slot exactly as Hero3DViewEquipImpl opens one, next to
			// the ring slot: every widget's size, sprite and colour, to compare them.
			HeroList shownList = UnityEngine.Object.FindObjectOfType<HeroList>();
			Check(shownList != null, "run show first");
			Transform group = shownList.Hero3DViewPanel.transform.Find("Panel/Root/EquipSlotGroup");
			Transform helmet = group.Find("EquipIcon_SubGear");
			if (mode == "slots")
			{
				ItemIconComponent probe = ItemIconComponent.PrefabAuto.Factory.Create(helmet);
				probe.name = "SprkProbeEmptyHelmet";
				probe.transform.localPosition = Vector3.zero;
				probe.transform.localRotation = Quaternion.identity;
				probe.transform.localScale = Vector3.one;
				probe.Open(null, EquipPartType.SecondGear, null);
				return "helmet opened";
			}
			// The silhouette sprite's atlas is not loaded on the Login screen: load it
			// (a frame after "slots", once the parts-type sub-component exists).
			StringBuilder sb = new StringBuilder();
			sb.Append(LoadSelectorAtlases(group.gameObject)).Append(" ringFrame=").Append(SprkHeroInfoLayout.FrameSource ?? "-").Append('\n');
			foreach (string slot in new string[2] { "EquipIcon_SubGear", SprkHeroInfoLayout.RingSlotName })
			{
				sb.Append("== ").Append(slot).Append(' ').Append(Fmt(Box(group.Find(slot)))).Append('\n');
				foreach (UIWidget w in group.Find(slot).GetComponentsInChildren<UIWidget>(false))
				{
					if (!w.enabled || w.alpha <= 0f)
					{
						continue;
					}
					Vector3[] wc = w.worldCorners;
					Vector3[] sc = group.Find(slot).GetComponent<UIWidget>().worldCorners;
					float ratio = (wc[2].x - wc[0].x) / (sc[2].x - sc[0].x);
					float dx = ((wc[0].x + wc[2].x) - (sc[0].x + sc[2].x)) / 2f / (sc[2].x - sc[0].x);
					float dy = ((wc[0].y + wc[2].y) - (sc[0].y + sc[2].y)) / 2f / (sc[2].y - sc[0].y);
					sb.Append("  ").Append(w.name).Append(" ratio=").Append(ratio.ToString("0.000")).Append(" off=").Append(dx.ToString("0.000")).Append(',').Append(dy.ToString("0.000")).Append(" d=").Append(w.depth)
						.Append(" col=").Append(ColorUtility.ToHtmlStringRGBA(w.color)).Append(" a=").Append(w.finalAlpha.ToString("0.00"));
					if (w is UISprite sp)
					{
						sb.Append(" sprite=").Append(sp.spriteName).Append('@').Append(sp.atlas != null ? sp.atlas.name + "#" + sp.atlas.GetInstanceID() + " px=" + sp.atlas.pixelSize : "-")
							.Append(" type=").Append(sp.type).Append(" fill=").Append(sp.centerType).Append(" size=").Append(sp.width).Append('x').Append(sp.height).Append(" scale=").Append(sp.transform.lossyScale.x.ToString("0.0000"));
					}
					if (w is UITexture tx)
					{
						sb.Append(" tex=").Append(tx.mainTexture != null ? tx.mainTexture.width + "x" + tx.mainTexture.height : "-");
					}
					sb.Append('\n');
				}
			}
			System.IO.File.WriteAllText(System.IO.Path.Combine(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR") ?? ".", "slots.txt"), sb.ToString());
			return sb.ToString().Replace("\n", " | ");
		}
		if (mode == "other-screens")
		{
			// HeroBook, ban/pick, purify and dispatch host their own Hero3DViewPanel
			// outside HeroList: an instance of the prefab there must stay untouched.
			GameObject host = new GameObject("SprkHeroInfoLayoutProbe_OtherScreen");
			try
			{
				// A fresh, unpatched HeroList; its panel cloned outside HeroList.
				Assembly.Load("SprkTicketSearch").GetType("SprkTicketSearchProbe").GetMethod("Run").Invoke(null, new object[1] { "show:HeroList" });
				HeroList fresh = UnityEngine.Object.FindObjectOfType<HeroList>();
				Check(fresh != null && fresh.Hero3DViewPanel.GetComponent<SprkHeroInfoLayout>() == null, "fresh HeroList");
				Hero3DViewPanel other = UnityEngine.Object.Instantiate(fresh.Hero3DViewPanel.gameObject, host.transform, false).GetComponent<Hero3DViewPanel>();
				Check(other != null, "Hero3DViewPanel prefab instantiated");
				SprkHeroInfoLayout.Apply(other);
				Check(other.GetComponent<SprkHeroInfoLayout>() == null, "panel outside HeroList keeps the original layout");
				Transform otherRoot = other.transform.Find("Panel/Root");
				Check(otherRoot.Find("EquipSlotGroup/" + SprkHeroInfoLayout.RingSlotName) == null, "no ring slot outside HeroList");
				Check(otherRoot.Find("WidgetHeroProfile").GetComponent<UIWidget>().leftAnchor.relative == 0f, "profile icon stays in the left column");
				Check(Mathf.Abs(otherRoot.Find("WidgetCostumeShortCut/CostumeButton").localPosition.y - 36f) < 0.01f, "costume button keeps +36");
				HeroBook book = null;
				foreach (HeroBook candidate in Resources.FindObjectsOfTypeAll<HeroBook>())
				{
					book = candidate;
				}
				return "PASS: Hero3DViewPanel outside HeroList untouched; HeroBook prefab panel field " + ((book == null) ? "n/a" : ((book.Hero3DViewPanel == null) ? "empty" : "set"));
			}
			finally
			{
				UnityEngine.Object.DestroyImmediate(host);
			}
		}
		HeroList list = UnityEngine.Object.FindObjectOfType<HeroList>();
		if (list == null)
		{
			string shown = (string)Assembly.Load("SprkTicketSearch").GetType("SprkTicketSearchProbe").GetMethod("Run").Invoke(null, new object[1] { "show:HeroList" });
			list = UnityEngine.Object.FindObjectOfType<HeroList>();
			Check(list != null, "HeroList shown (" + shown + ")");
		}
		foreach (UIPanel p in list.GetComponentsInChildren<UIPanel>(true))
		{
			p.alpha = 1f;
		}
		Hero3DViewPanel panel = list.Hero3DViewPanel;
		Check(panel != null, "HeroList has Hero3DViewPanel");
		panel.gameObject.SetActive(true);
		Transform rootT = panel.transform.Find("Panel/Root");
		UIWidget root = rootT.GetComponent<UIWidget>();
		root.ResetAndUpdateAnchors();
		SprkHeroInfoLayout.Apply(panel);
		SprkHeroInfoLayout.Apply(panel);
		SprkHeroInfoLayout layout = panel.GetComponent<SprkHeroInfoLayout>();
		Check(layout != null, "layout attached");
		foreach (UIWidget w in rootT.GetComponentsInChildren<UIWidget>(true))
		{
			w.ResetAndUpdateAnchors();
		}
		List<string> report = new List<string>();
		float s = layout.RowScaleNow;
		report.Add("screen=" + Screen.width + "x" + Screen.height + " root.width=" + root.width + " s=" + s.ToString("0.000"));
		Rect expRect = Union(Box(rootT, "WidgetHeroExp"), Box(rootT, "MainFrame/HeroLevel"));
		Rect maxLevel = Box(rootT, "MainFrame/HeroLevel/Label_MaxHeroLevel");
		if (maxLevel.width > 0f)
		{
			expRect = Union(expRect, maxLevel);
		}
		expRect = Union(expRect, Box(rootT, "WidgetFlask"));
		Rect rune = Box(rootT, "EquipSlotGroup/EquipIcon_Rune");
		report.Add("expCluster x<=" + expRect.xMax.ToString("0") + " rune=" + Fmt(rune));
		Rect prev = default(Rect);
		for (int i = 0; i < Row.Length; i++)
		{
			Transform btn = FindDeep(rootT.Find(Row[i]), Buttons[i]);
			Check(btn != null, Buttons[i] + " exists");
			Rect r = Box(btn);
			report.Add(Row[i] + "=" + Fmt(r));
			Check(r.xMin > expRect.xMax, Row[i] + " clears the EXP cluster (" + r.xMin.ToString("0") + " > " + expRect.xMax.ToString("0") + ")");
			Check(!r.Overlaps(rune), Row[i] + " clears the rune slot");
			Check(r.width >= 40f, Row[i] + " stays tappable (" + r.width.ToString("0") + ")");
			if (i > 0)
			{
				Check(r.xMin >= prev.xMax - 0.5f, Row[i] + " is right of " + Row[i - 1]);
				Check(Mathf.Abs(r.center.y - prev.center.y) < 1f, Row[i] + " is on one row");
			}
			prev = r;
		}
		Rect zoom = Box(FindDeep(rootT.Find("WidgetCharacterView"), "CharacterViewButton_OFF"));
		if (s >= 0.999f)
		{
			Check(Mathf.Abs(zoom.xMax - (root.width - 28f)) < 1.5f && Mathf.Abs(zoom.yMax - (root.height - 11f)) < 1.5f, "zoom button keeps its original place " + Fmt(zoom));
			UIWidget profile = rootT.Find("WidgetHeroProfile").GetComponent<UIWidget>();
			Check(profile.width == 100 && Mathf.Abs(profile.transform.localScale.x - 1f) < 0.001f, "20:9 keeps the standard size");
		}
		Transform costume = rootT.Find("WidgetCostumeShortCut/CostumeButton");
		Check(Mathf.Abs(costume.localPosition.y) < 0.01f, "CostumeButton no longer raised");
		UIWidget storage = rootT.Find("WidgetEquipStorage").GetComponent<UIWidget>();
		Check(storage.bottomAnchor.relative == 1f && storage.topAnchor.relative == 1f && storage.leftAnchor.relative == 1f && storage.rightAnchor.relative == 1f, "WidgetEquipStorage no longer stretched");
		Transform ringT = rootT.Find("EquipSlotGroup/" + SprkHeroInfoLayout.RingSlotName);
		Check(ringT != null, "ring slot created");
		int count = 0;
		foreach (Transform t in rootT.Find("EquipSlotGroup"))
		{
			if (t.name == SprkHeroInfoLayout.RingSlotName)
			{
				count++;
			}
		}
		Check(count == 1, "one ring slot after repeated Apply (" + count + ")");
		Rect ring = Box(ringT);
		Rect treasure = Box(rootT, "EquipSlotGroup/EquipIcon_Tresure");
		Rect armor = Box(rootT, "EquipSlotGroup/EquipIcon_Armor");
		Rect weapon = Box(rootT, "EquipSlotGroup/EquipIcon_Weapon");
		report.Add("ring=" + Fmt(ring) + " treasure=" + Fmt(treasure) + " armor=" + Fmt(armor) + " weapon=" + Fmt(weapon));
		Check(Mathf.Abs(ring.center.x - armor.center.x) < 1f, "ring in the armor column");
		List<UIWidget> column = SprkHeroInfoLayout.Column(panel, rootT.Find("EquipSlotGroup"));
		Check(column != null && column.Count == 4, "column has Weapon, Armor, Helmet, Ring");
		Check(column[0].name == "EquipIcon_Weapon" && column[1].name == "EquipIcon_Armor" && column[3].name == SprkHeroInfoLayout.RingSlotName, "column order " + column[0].name + "," + column[1].name + "," + column[2].name + "," + column[3].name);
		List<Rect> boxes = new List<Rect>();
		foreach (UIWidget w in column)
		{
			boxes.Add(Box(w.transform));
		}
		report.Add("column=" + Fmt(boxes[0]) + " " + Fmt(boxes[1]) + " " + Fmt(boxes[2]) + " " + Fmt(boxes[3]) + " helmet=" + column[2].name);
		List<UIWidget> right = SprkHeroInfoLayout.RightColumn(panel, rootT.Find("EquipSlotGroup"));
		Check(right != null && right.Count >= 4, "right column has 4 rows (" + ((right == null) ? 0 : right.Count) + ")");
		Check(right[0].name == "EquipIcon_Tresure", "right column starts with Treasure: " + right[0].name);
		float gap = boxes[0].center.y - boxes[1].center.y;
		List<string> rows = new List<string>();
		for (int i = 0; i < 4; i++)
		{
			Rect r = Box(right[i].transform);
			rows.Add(column[i].name + "~" + right[i].name + " " + boxes[i].center.y.ToString("0.0") + "/" + r.center.y.ToString("0.0"));
			Check(Mathf.Abs(boxes[i].center.y - r.center.y) < 1.5f, column[i].name + " level with " + right[i].name + " (" + boxes[i].center.y.ToString("0.0") + " vs " + r.center.y.ToString("0.0") + ")");
			Check(Mathf.Abs(boxes[i].center.x - boxes[0].center.x) < 1f, column[i].name + " in the column");
			if (i > 0)
			{
				Check(boxes[i - 1].yMin > boxes[i].yMax, column[i - 1].name + " above " + column[i].name);
			}
		}
		report.Add("rows=" + string.Join("; ", rows.ToArray()));
		Check(boxes[3].yMin >= 0f, "ring on screen at the bottom");
		report.Add("sizes=" + boxes[0].width.ToString("0") + "," + boxes[1].width.ToString("0") + "," + boxes[2].width.ToString("0") + "," + boxes[3].width.ToString("0") + " gap=" + gap.ToString("0.0"));
		Check(ring.xMin >= 0f && ring.yMax <= root.height, "ring on screen");
		Check(!ring.Overlaps(expRect), "ring clears the EXP cluster");
		ItemIconComponent icon = layout.RingIcon;
		// The fixture loads patched atlases only when the window is shown; the
		// ring icon's sub-components appear later, so load theirs too.
		MethodInfo loadAtlases = Assembly.Load("SprkTicketSearch").GetType("SprkTicketSearchProbe").GetMethod("LoadSpecAtlases", BindingFlags.Static | BindingFlags.NonPublic);
		if (loadAtlases != null)
		{
			loadAtlases.Invoke(null, new object[1] { ringT.gameObject });
		}
		if (mode == "dump")
		{
			List<string> lines = new List<string>();
			foreach (Transform t in ringT.GetComponentsInChildren<Transform>(true))
			{
				UIWidget w = t.GetComponent<UIWidget>();
				UISprite sp = w as UISprite;
				lines.Add(t.name + " active=" + t.gameObject.activeInHierarchy + ((w != null) ? (" " + w.GetType().Name + " depth=" + w.depth + " size=" + w.width + "x" + w.height + " alpha=" + w.alpha.ToString("0.00") + " color=" + w.color) : "") + ((sp != null) ? (" sprite=" + sp.spriteName + " atlas=" + ((sp.atlas != null) ? sp.atlas.name : "null")) : ""));
			}
			return string.Join("\n", lines.ToArray());
		}
		Check(icon != null && icon.transform.parent == ringT, "ring icon under the slot");
		Check(icon.ItemData == null && icon.EquipItemInfo == null, "ring icon holds no item");
		Check(panel.GetHeroPartEquipSlotIndex(icon) == 0, "ring is not an equip slot");
		foreach (Hero3DViewEquipImpl.EquipIconRootInfo info in panel.EquipImpl.EquipIconParents)
		{
			Check(info == null || info.Root != ringT, "ring not in EquipIconParents");
		}
		Check(icon.GetComponent<Collider>() != null || icon.GetComponentInChildren<Collider>(true) != null, "ring icon is clickable");
		return "PASS: " + string.Join("; ", report.ToArray());
	}

	private static Transform FindDeep(Transform parent, string name)
	{
		if (parent == null)
		{
			return null;
		}
		foreach (Transform t in parent.GetComponentsInChildren<Transform>(true))
		{
			if (t.name == name)
			{
				return t;
			}
		}
		return null;
	}

	private static Rect Box(Transform root, string path)
	{
		Transform t = root.Find(path);
		return (t != null) ? Box(t) : default(Rect);
	}

	// Rect of a widget in Root coordinates measured from Root's bottom-left corner.
	private static Rect Box(Transform t)
	{
		UIWidget w = t.GetComponent<UIWidget>();
		UIWidget root = FindRoot(t);
		if (w == null || root == null)
		{
			return default(Rect);
		}
		Vector3[] corners = w.worldCorners;
		Vector3[] rc = root.localCorners;
		Vector3 a = root.transform.InverseTransformPoint(corners[0]) - rc[0];
		Vector3 b = root.transform.InverseTransformPoint(corners[2]) - rc[0];
		return Rect.MinMaxRect(Mathf.Min(a.x, b.x), Mathf.Min(a.y, b.y), Mathf.Max(a.x, b.x), Mathf.Max(a.y, b.y));
	}

	/// <summary>Loads the atlases the sprite selectors under root name (as the game's
	/// atlas assigners do after login) and gives their sprites the selected atlas.</summary>
	private static string LoadSelectorAtlases(GameObject root)
	{
		StringBuilder log = new StringBuilder("atlases:");
		foreach (NGame2.NUI.NAtlasAssignComponent.UISpriteSelectorAtlasAssigner assigner in root.GetComponentsInChildren<NGame2.NUI.NAtlasAssignComponent.UISpriteSelectorAtlasAssigner>(true))
		{
			NNguiExtension.UISpriteSelector selector = assigner.Target;
			if (selector == null)
			{
				continue;
			}
			// Entries without a name share the selector's named atlas (HearGear).
			string shared = null;
			foreach (NGame2.NUI.NAtlasAssignComponent.UISpriteSelectorAtlasAssigner.AtlasSaveData save in assigner.SelectList)
			{
				if (!string.IsNullOrEmpty(save.AtlasName))
				{
					shared = save.AtlasName;
				}
			}
			for (int i = 0; i < assigner.SelectList.Count && i < selector.SelectList.Count; i++)
			{
				string atlasName = string.IsNullOrEmpty(assigner.SelectList[i].AtlasName) ? shared : assigner.SelectList[i].AtlasName;
				log.Append(' ').Append(assigner.SelectList[i].SpriteName).Append('@').Append(atlasName).Append(selector.SelectList[i].Atlas != null ? "(set)" : "");
				if (selector.SelectList[i].Atlas == null && !string.IsNullOrEmpty(atlasName))
				{
					selector.SelectList[i].Atlas = LoadAtlas(atlasName, assigner.SelectList[i].SpriteName);
				}
			}
			UISprite sprite = selector.GetTargetSprite();
			if (sprite != null && sprite.atlas == null && !string.IsNullOrEmpty(sprite.spriteName))
			{
				string name = sprite.spriteName;
				foreach (NNguiExtension.UISpriteSelector.SelectData data in selector.SelectList)
				{
					if (data.SpriteName == name && data.Atlas != null)
					{
						sprite.atlas = data.Atlas;
						sprite.spriteName = name;
						break;
					}
				}
			}
			log.Append(" -> ").Append(sprite != null ? sprite.spriteName + "@" + (sprite.atlas != null ? sprite.atlas.name : "-") : "no sprite");
		}
		return log.ToString();
	}

	private static readonly Dictionary<string, UIAtlas> loadedAtlases = new Dictionary<string, UIAtlas>();

	private static UIAtlas LoadAtlas(string atlasName, string spriteName)
	{
		if (loadedAtlases.TryGetValue(atlasName, out UIAtlas cached))
		{
			return cached;
		}
		UIAtlas found = null;
		foreach (UIAtlas a in Resources.FindObjectsOfTypeAll<UIAtlas>())
		{
			if (a != null && a.name == atlasName)
			{
				found = a;
			}
		}
		if (found == null)
		{
			string path = System.IO.Path.Combine(Application.dataPath, "Documents/Patch/StandaloneWindows/Assetbundle/HighAndMidSpec/NguiAtlas_UI_Prefab_" + atlasName + ".unity3d");
			AssetBundle bundle = System.IO.File.Exists(path) ? AssetBundle.LoadFromFile(path) : null;
			if (bundle != null)
			{
				foreach (GameObject go in bundle.LoadAllAssets<GameObject>())
				{
					UIAtlas a = go.GetComponent<UIAtlas>();
					if (a != null && (found == null || a.GetSprite(spriteName) != null))
					{
						found = a;
					}
				}
			}
		}
		loadedAtlases[atlasName] = found;
		return found;
	}

	private static UIWidget FindRoot(Transform t)
	{
		while (t != null && t.name != "Root")
		{
			t = t.parent;
		}
		return (t != null) ? t.GetComponent<UIWidget>() : null;
	}

	private static Rect Union(Rect a, Rect b)
	{
		if (a.width <= 0f)
		{
			return b;
		}
		if (b.width <= 0f)
		{
			return a;
		}
		return Rect.MinMaxRect(Mathf.Min(a.xMin, b.xMin), Mathf.Min(a.yMin, b.yMin), Mathf.Max(a.xMax, b.xMax), Mathf.Max(a.yMax, b.yMax));
	}

	private static string Fmt(Rect r)
	{
		return "[" + r.xMin.ToString("0") + ".." + r.xMax.ToString("0") + " x " + r.yMin.ToString("0") + ".." + r.yMax.ToString("0") + "]";
	}

	private static void Check(bool condition, string message)
	{
		if (!condition)
		{
			throw new InvalidOperationException("FAIL: " + message);
		}
	}
}
