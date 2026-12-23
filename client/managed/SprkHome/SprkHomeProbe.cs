using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using NGame2.NUI.NAtlasAssignComponent;
using NGameAsset;
using NVespa;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Login-screen fixture of the Nhà room (client automation "home-probe",
/// profile "home-*"). "tree:&lt;prefab path&gt;" writes a prefab's hierarchy.
/// </summary>
public static class SprkHomeProbe
{
	public static string Run(string mode)
	{
		if (mode.StartsWith("tree:"))
		{
			string path = mode.Substring(5);
			GameObject go = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>(path), UnityEngine.Object.FindObjectOfType<UIRoot>().transform, worldPositionStays: false);
			Assign(go);
			StringBuilder sb = new StringBuilder();
			Tree(go.transform, go.transform, 0, sb);
			File.WriteAllText(Output("tree-" + Path.GetFileName(path) + ".txt"), sb.ToString());
			UnityEngine.Object.DestroyImmediate(go);
			return "tree written";
		}
		if (mode.StartsWith("live:"))
		{
			// "live:<name part>": hierarchy of every live object with that name.
			StringBuilder sb = new StringBuilder();
			foreach (Transform t in Resources.FindObjectsOfTypeAll<Transform>())
			{
				if (t.gameObject.scene.IsValid() && t.name.Contains(mode.Substring(5)))
				{
					sb.Append("== ").AppendLine(t.parent != null ? t.parent.name : "");
					Tree(t, t, 0, sb);
				}
			}
			File.WriteAllText(Output("live.txt"), sb.ToString());
			return "live written";
		}
		if (mode.StartsWith("botmax-"))
		{
			return SprkBotMaxProbe.Run(mode);
		}
		if (mode == "ring-battle")
		{
			return SprkRingBattleProbe.Run();
		}
		if (mode == "ring-awaken" || mode == "ring-awaken-show" || mode == "ring-popup-show" || mode == "ring-forge-show")
		{
			return SprkRingAwakenProbe.Run(mode);
		}
		if (mode == "menu" || mode == "menu-off")
		{
			return SprkHomeMenuProbe.Run(mode);
		}
		if (mode.StartsWith("node-"))
		{
			return SprkNodeProbe.Run(mode);
		}
		if (mode.StartsWith("honor-"))
		{
			return SprkHonorStatuesProbe.Run(mode);
		}
		if (mode.StartsWith("chapel-"))
		{
			return SprkChapelProbe.Run(mode);
		}
		if (mode == "vietnamese")
		{
			// The phone's language and font (Tahoma) on a client running in another one.
			SingletonAuto<NVespa.NGlobal.LocalizationManager>.instance.Language = SystemLanguage.Vietnamese;
			NVespa.NUtil.FontSelector.instance.SetLanguage(SystemLanguage.Vietnamese);
			return "vietnamese font";
		}
		if (mode.StartsWith("hour:"))
		{
			// "hour:<0-23>" stands in for the device's clock; -1 returns to it.
			SprkHomeBackground.TestHour = int.Parse(mode.Substring(5));
			SprkHomeBackground shown = SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkHomeWindow>().Background;
			shown.CheckClockNow();
			shown.Update();
			return shown.Shown ?? "closed";
		}
		if (mode == "touch")
		{
			// What UICamera sends when the Hero is tapped, and what she answers.
			SprkHomeWindow window = SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkHomeWindow>();
			UICamera.Notify(window.transform.GetComponentInChildren<UIEventTrigger>().gameObject, UICamera.ENotifyType.OnClick, null);
			return window.HeroChatLabel.text;
		}
		if (mode == "back")
		{
			SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkHomeWindow>().OnSystemBackButton();
			return "back";
		}
		if (mode.StartsWith("clock:"))
		{
			// Like "hour:", but the room has to notice it by itself at the next minute.
			SprkHomeBackground.TestHour = int.Parse(mode.Substring(6));
			return SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkHomeWindow>().Background.Shown ?? "closed";
		}
		if (mode.StartsWith("wedding-hour:"))
		{
			// "hour:" for the hall and the ceremony room.
			SprkHomeBackground.TestHour = int.Parse(mode.Substring(13));
			SprkHomeBackground shown = SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkWeddingWindow>().Background;
			shown.CheckClockNow();
			shown.Update();
			return shown.Shown ?? "closed";
		}
		if (mode.StartsWith("cameras:"))
		{
			// "cameras:<name part>": every camera's range, then the layer and place of the matching renderers.
			StringBuilder sb = new StringBuilder();
			foreach (Camera camera in Resources.FindObjectsOfTypeAll<Camera>())
			{
				sb.AppendLine(camera.name + " on=" + camera.isActiveAndEnabled + " depth=" + camera.depth + " near=" + camera.nearClipPlane + " far=" + camera.farClipPlane + " size=" + camera.orthographicSize + " mask=" + camera.cullingMask + " z=" + camera.transform.position.z);
			}
			foreach (Renderer renderer in Resources.FindObjectsOfTypeAll<Renderer>())
			{
				if (renderer.gameObject.scene.IsValid() && renderer.name.Contains(mode.Substring(8)))
				{
					sb.AppendLine(renderer.name + " layer=" + renderer.gameObject.layer + " " + renderer.bounds + " queue=" + renderer.sharedMaterial?.renderQueue + " visible=" + renderer.isVisible);
				}
			}
			File.WriteAllText(Output("live.txt"), sb.ToString());
			return "cameras written";
		}
		if (mode.StartsWith("stats:"))
		{
			// "stats:<hero>": an owned Hero's finished stats, now and as if not married.
			NShared.CachedHeroInfo hero = GlobalAutoBehaviour<NGame2.NAccount.AccountManager>.instance.GetHeroInfo(int.Parse(mode.Substring(6)));
			int married = hero.SprkMarried;
			string now = Stats(hero);
			hero.SprkMarried = 0;
			string single = Stats(hero);
			hero.SprkMarried = married;
			return "married=" + married + " now: " + now + " | single: " + single;
		}
		if (mode.StartsWith("wedding-priest:"))
		{
			// Another Hero as the priest, from the next visit on.
			SprkWeddingWindow.PriestHero = int.Parse(mode.Substring(15));
			return "priest";
		}
		if (mode == "wedding-next")
		{
			// What UICamera sends when the dialogue box is tapped; "speaker: line".
			SprkWeddingWindow window = SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkWeddingWindow>();
			UICamera.Notify(window.HeroChatLabel.transform.parent.GetComponentInChildren<UIEventTrigger>().gameObject, UICamera.ENotifyType.OnClick, null);
			return window.Talk;
		}
		if (mode == "wedding-back")
		{
			SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkWeddingWindow>().OnSystemBackButton();
			return "back";
		}
		if (mode == "open")
		{
			// The room, as its node's button opens it (from the lobby).
			SprkHome.Open(SprkHomeNode.Dungeon);
			return "opening";
		}
		if (mode.StartsWith("item:"))
		{
			// "item:<index>": the bag's popup of an item, and its two descriptions.
			return SprkItemPopupProbe.Show(int.Parse(mode.Substring(5)));
		}
		if (mode.StartsWith("atlas:"))
		{
			return Atlas(mode.Substring(6));
		}
		throw new Exception("Unknown mode " + mode);
	}

	private static string Stats(NShared.CachedHeroInfo hero)
	{
		NShared.StatData stats = NShared.StatCalculator.GetEquippedHeroStat(hero);
		return string.Join(" ", new NShared.StatType[5] { NShared.StatType.PhysicalAttack, NShared.StatType.MagicalAttack, NShared.StatType.MaxHp, NShared.StatType.PhysicalDefense, NShared.StatType.MagicalDefense }.Select((NShared.StatType type) => type + "=" + stats.GetStat(type)).ToArray());
	}

	private static string Output(string name)
	{
		return Path.Combine(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR") ?? ".", name);
	}

	/// <summary>A loaded atlas: its picture and "name x y width height" lines.</summary>
	private static string Atlas(string name)
	{
		foreach (UIAtlas atlas in Resources.FindObjectsOfTypeAll<UIAtlas>())
		{
			if (atlas.name != name || atlas.texture == null)
			{
				continue;
			}
			Texture source = atlas.texture;
			RenderTexture target = RenderTexture.GetTemporary(source.width, source.height, 0, RenderTextureFormat.ARGB32);
			RenderTexture previous = RenderTexture.active;
			Graphics.Blit(source, target);
			RenderTexture.active = target;
			Texture2D copy = new Texture2D(source.width, source.height, TextureFormat.RGBA32, mipChain: false);
			copy.ReadPixels(new Rect(0f, 0f, source.width, source.height), 0, 0);
			RenderTexture.active = previous;
			RenderTexture.ReleaseTemporary(target);
			File.WriteAllBytes(Output("atlas-" + name + ".png"), copy.EncodeToPNG());
			UnityEngine.Object.Destroy(copy);
			File.WriteAllLines(Output("atlas-" + name + ".txt"), Enumerable.Range(0, atlas.GetSpriteCount()).Select((int i) => atlas.GetSpriteByIndex(i)).Select((UISpriteData s) => s.name + " " + s.X + " " + s.Y + " " + s.Width + " " + s.Height).ToArray());
			return "atlas written";
		}
		return "atlas not loaded: " + string.Join(",", Resources.FindObjectsOfTypeAll<UIAtlas>().Select((UIAtlas a) => a.name).Distinct().ToArray());
	}

	private static void Assign(GameObject go)
	{
		bool downloaded = Define.PatchDownloaded;
		Define.PatchDownloaded = true;
		try
		{
			foreach (AtlasAssignerBase a in go.GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
			{
				try { a.Assign(); } catch (Exception) { }
			}
		}
		finally
		{
			Define.PatchDownloaded = downloaded;
		}
	}

	private static void Tree(Transform root, Transform t, int level, StringBuilder sb)
	{
		Bounds b = NGUIMath.CalculateRelativeWidgetBounds(root, t, considerInactive: true);
		sb.Append(new string(' ', level * 2)).Append(t.name).Append(t.gameObject.activeSelf ? "" : " [off]")
			.Append(" pos=").Append(t.localPosition.ToString("F0")).Append(" scale=").Append(t.localScale.x.ToString("F2"))
			.Append(" b=").Append(b.center.ToString("F0")).Append("/").Append(b.size.ToString("F0"))
			.Append(" {").Append(string.Join(",", t.GetComponents<Component>().Where((Component c) => c != null && !(c is Transform)).Select((Component c) => c.GetType().Name).ToArray())).Append("}");
		UIWidget w = t.GetComponent<UIWidget>();
		if (w != null)
		{
			sb.Append(" ").Append(w.width).Append("x").Append(w.height).Append(" d=").Append(w.depth).Append(" piv=").Append(w.pivot).Append(" col=").Append(ColorUtility.ToHtmlStringRGBA(w.color)).Append(w.isAnchored ? " ANCHORED" : "");
		}
		if (w is UILabel l)
		{
			sb.Append(" text=\"").Append(l.text).Append("\" fs=").Append(l.fontSize).Append(" eff=").Append(l.effectStyle).Append("/").Append(ColorUtility.ToHtmlStringRGBA(l.effectColor))
				.Append(" grad=").Append(l.applyGradient).Append(" ").Append(ColorUtility.ToHtmlStringRGB(l.gradientTop)).Append(">").Append(ColorUtility.ToHtmlStringRGB(l.gradientBottom)).Append(" font=").Append(l.bitmapFont != null ? l.bitmapFont.name : "-");
		}
		if (w is UISprite s)
		{
			sb.Append(" sprite=").Append(s.spriteName).Append("@").Append(s.atlas != null ? s.atlas.name : "null").Append(" ").Append(s.type);
		}
		if (w is UITexture x)
		{
			sb.Append(" tex=").Append(x.mainTexture != null ? x.mainTexture.name + " " + x.mainTexture.width + "x" + x.mainTexture.height : "null");
		}
		UIPanel p = t.GetComponent<UIPanel>();
		if (p != null)
		{
			sb.Append(" PANEL d=").Append(p.depth).Append(" clip=").Append(p.clipping);
		}
		foreach (UIButton btn in t.GetComponents<UIButton>())
		{
			sb.Append(" onClick=").Append(string.Join(",", btn.onClick.Select((EventDelegate d) => d.methodName).ToArray())).Append(" norm=").Append(btn.normalSprite).Append(" dis=").Append(btn.disabledSprite);
		}
		foreach (MonoBehaviour m in t.GetComponents<MonoBehaviour>())
		{
			if (m == null || m is UIWidget || m is UIButton || m is UIPanel)
			{
				continue;
			}
			foreach (System.Reflection.FieldInfo f in m.GetType().GetFields(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Instance))
			{
				object v = f.FieldType == typeof(string) || f.FieldType.IsEnum ? f.GetValue(m) : null;
				if (v != null && v.ToString() != "")
				{
					sb.Append(" ").Append(m.GetType().Name).Append(".").Append(f.Name).Append("=").Append(v);
				}
			}
		}
		sb.AppendLine();
		foreach (Transform c in t)
		{
			Tree(root, c, level + 1, sb);
		}
	}
}
