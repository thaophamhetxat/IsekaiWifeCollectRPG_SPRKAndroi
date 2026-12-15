using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NComponent2.NEventCalendar;
using NGame2.NUI.NWindow.NEventCalendar;
using NGameAsset;
using NNguiExtension;
using NShared;
using NVespa;
using UnityEngine;

/// <summary>
/// Login-screen fixture for the event calendar (client automation "event-calendar-probe",
/// profile "settings-fix-*"). Shows `EventCalendarWindow` from its prefab, opens it with
/// fixture events (two date ranges this month) and reports what every day cell draws.
/// Modes: "dump" (report + calendar-cells.txt), "test" (assert digits/today/event marks),
/// "show" (leave it open for a screenshot), "next"/"prev" (move a month, then report).
/// </summary>
public static class SprkEventCalendarProbe
{
	private static GameObject shown;

	public static string Run(string mode)
	{
		EventCalendarWindow window = shown != null ? shown.GetComponent<EventCalendarWindow>() : null;
		if (mode == "atlas")
		{
			// Every loaded atlas sprite whose name looks like a calendar digit, mark or frame.
			StringBuilder sb = new StringBuilder();
			foreach (UIAtlas atlas in Resources.FindObjectsOfTypeAll<UIAtlas>())
			{
				List<string> names = new List<string>();
				for (int i = 0; i < atlas.GetSpriteCount(); i++)
				{
					UISpriteData s = atlas.GetSpriteByIndex(i);
					string n = s.name.ToLowerInvariant();
					if (n.Contains("calendar") || n.Contains("blank_white") || n.Contains("check") || n.StartsWith("num") || n.Contains("_num_"))
					{
						names.Add(s.name);
					}
				}
				sb.Append(atlas.name).Append('#').Append(atlas.GetInstanceID()).Append(" sprites=").Append(atlas.GetSpriteCount())
					.Append(" repl=").Append(atlas.replacement != null ? atlas.replacement.name : "-").Append(": ")
					.Append(string.Join(", ", names.ToArray())).Append('\n');
			}
			File.WriteAllText(System.IO.Path.Combine(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR") ?? ".", "calendar-atlases.txt"), sb.ToString());
			return sb.ToString().Replace("\n", " | ");
		}
		if (mode.StartsWith("frame:"))
		{
			// "frame:<sprite>[:simple]": try another frame on the selected day (after "show").
			Check(window != null, "run show first");
			string[] parts = mode.Split(':');
			UIAtlas atlas = SprkEventCalendar.AtlasWith(parts[1]);
			Check(atlas != null, "no loaded atlas has " + parts[1]);
			StringBuilder sb = new StringBuilder();
			foreach (EventCalendarDayComponent d in Days(window))
			{
				UISprite sel = d.SelectedRoot != null ? d.SelectedRoot.GetComponent<UISprite>() : null;
				if (sel == null)
				{
					continue;
				}
				sel.atlas = atlas;
				sel.spriteName = parts[1];
				sel.type = parts.Length > 2 && parts[2] == "simple" ? UIBasicSprite.Type.Simple : UIBasicSprite.Type.Sliced;
				sel.centerType = UIBasicSprite.AdvancedType.Invisible;
				sel.width = 189;
				sel.height = 180;
				if (d.SelectedRoot.gameObject.activeInHierarchy)
				{
					UISpriteData data = atlas.GetSprite(parts[1]);
					sb.Append(parts[1]).Append('@').Append(atlas.name).Append(" size=").Append(data.Width).Append('x').Append(data.Height).Append(" border=").Append(data.BorderLeft).Append(',').Append(data.BorderTop);
				}
			}
			return sb.ToString();
		}
		if (mode == "next" || mode == "prev")
		{
			Check(window != null, "run show first");
			if (mode == "next")
			{
				window.OnClickNextButton();
			}
			else
			{
				window.OnClickPrevButton();
			}
			return Report(window, write: false);
		}
		if (shown != null)
		{
			UnityEngine.Object.DestroyImmediate(shown);
			shown = null;
		}
		shown = Show(EventCalendarWindow.PrefabPath);
		window = shown.GetComponent<EventCalendarWindow>();
		Check(window != null, "EventCalendarWindow prefab");
		// Day cells are created by Open; in the lobby the patch is downloaded, so their
		// atlas assigners load atlases the same way here.
		bool downloaded = Define.PatchDownloaded;
		Define.PatchDownloaded = true;
		try
		{
			window.Open(Fixture(), null);
		}
		finally
		{
			Define.PatchDownloaded = downloaded;
		}
		foreach (UIPanel p in shown.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.alpha = 1f;
		}
		string report = Report(window, write: true);
		if (mode == "test")
		{
			report = Test(window) + " | " + report;
		}
		if (mode != "show")
		{
			UnityEngine.Object.DestroyImmediate(shown);
			shown = null;
		}
		return report;
	}

	private static List<EventCalendarData> Fixture()
	{
		DateTime now = DateTime.Now;
		DateTime first = new DateTime(now.Year, now.Month, 1);
		return new List<EventCalendarData>
		{
			Event(1000001, "FF3B3B", first.AddDays(12), first.AddMonths(1).AddDays(5), "Christmas"),
			Event(1100001, "3BA7FF", first.AddDays(-3), first.AddDays(9), "Protianus"),
		};
	}

	private static EventCalendarData Event(int id, string color, DateTime begin, DateTime end, string title)
	{
		return new EventCalendarData
		{
			Id = id,
			BonusType = EventBonusType.None,
			Regular = 0,
			Color = color,
			BeginYear = begin.Year,
			BeginMonth = begin.Month,
			BeginDay = begin.Day,
			EndYear = end.Year,
			EndMonth = end.Month,
			EndDay = end.Day,
			DayOfWeek = string.Empty,
			Show = 1,
			LocalInfo = new EventCalendarLocalInfo { Language = "en", Title = title, SimpleDescription = title, Description = title, Nametag = "Event", NoticeUrl = string.Empty },
		};
	}

	private static List<EventCalendarDayComponent> Days(EventCalendarWindow window)
	{
		FieldInfo f = typeof(EventCalendarWindow).GetField("_dayComponentList", BindingFlags.Instance | BindingFlags.NonPublic);
		return (List<EventCalendarDayComponent>)f.GetValue(window);
	}

	private static string Test(EventCalendarWindow window)
	{
		List<EventCalendarDayComponent> days = Days(window);
		Check(days.Count >= 28, "day cells " + days.Count);
		int digits = 0;
		int marked = 0;
		int expectedMarked = 0;
		foreach (EventCalendarDayComponent d in days)
		{
			if (SprkEventCalendar.DigitsVisible(d))
			{
				digits++;
			}
			bool inEvent = d._datas != null && d._datas.Count > 0;
			if (inEvent)
			{
				expectedMarked++;
			}
			if (SprkEventCalendar.MarkVisible(d))
			{
				Check(inEvent, "mark on a day without events " + d.Year + "-" + d.Month + "-" + d.Day);
				marked++;
			}
		}
		Check(digits == days.Count, "digits drawn on " + digits + "/" + days.Count + " cells");
		Check(marked == expectedMarked, "event marks " + marked + "/" + expectedMarked);
		EventCalendarDayComponent today = days.FirstOrDefault(d => SprkEventCalendar.IsToday(d) && d.Month == DateTime.Now.Month);
		Check(today != null && today.DayLabel.color == SprkEventCalendar.TodayColor, "today not highlighted");
		Check(today.SelectedRoot.gameObject.activeSelf && SprkEventCalendar.HasSprite(today.SelectedRoot.GetComponent<UISprite>()), "today's selection frame missing");
		UIScrollView view = SprkEventCalendar.ScrollViewOf(window.CalendarDayGrid);
		Check(SprkEventCalendar.FullyVisible(view.panel, today.GetComponent<UIWidget>()), "today scrolled out of view");
		return "PASS: cells=" + days.Count + " digits=" + digits + " marked=" + marked;
	}

	private static string Report(EventCalendarWindow window, bool write)
	{
		List<EventCalendarDayComponent> days = Days(window);
		StringBuilder sb = new StringBuilder();
		sb.Append("cells=").Append(days.Count);
		UIScrollView view = SprkEventCalendar.ScrollViewOf(window.CalendarDayGrid);
		EventCalendarDayComponent first = days.FirstOrDefault(d => d.Day == 1);
		EventCalendarDayComponent selected = days.FirstOrDefault(d => d.SelectedRoot != null && d.SelectedRoot.gameObject.activeSelf);
		if (view != null && first != null)
		{
			sb.Append(" firstWeekVisible=").Append(SprkEventCalendar.FullyVisible(view.panel, first.GetComponent<UIWidget>()))
				.Append(" selectedVisible=").Append(selected != null && SprkEventCalendar.FullyVisible(view.panel, selected.GetComponent<UIWidget>()))
				.Append(" selected=").Append(selected != null ? selected.Day.ToString() : "-");
			if (selected != null)
			{
				UISprite frame = selected.SelectedRoot.GetComponent<UISprite>();
				sb.Append(" frame=").Append(frame.spriteName).Append(" type=").Append(frame.type).Append(" size=").Append(frame.width).Append('x').Append(frame.height)
					.Append(" scale=").Append(frame.transform.localScale.ToString("F2")).Append(" rel=").Append((frame.transform.lossyScale.x / selected.transform.lossyScale.x).ToString("F2"))
					.Append(" px=").Append(frame.atlas != null ? frame.atlas.pixelSize.ToString("F2") : "-")
					.Append(" border=").Append(frame.border.ToString("F0"))
					.Append(" anchored=").Append(frame.isAnchored)
					.Append(" comps=").Append(string.Join(",", frame.GetComponents<Component>().Select(c => c.GetType().Name).ToArray()));
				Vector3[] wc = frame.worldCorners;
				Vector3[] cc = selected.GetComponent<UIWidget>().worldCorners;
				sb.Append(" wRatio=").Append(((wc[2].x - wc[0].x) / (cc[2].x - cc[0].x)).ToString("F2"));
			}
		}
		sb.Append('\n');
		for (int i = 0; i < days.Count; i++)
		{
			EventCalendarDayComponent d = days[i];
			sb.Append("== ").Append(d.Year).Append('-').Append(d.Month).Append('-').Append(d.Day)
				.Append(" events=").Append(d._datas?.Count ?? 0)
				.Append(" selected=").Append(d.SelectedRoot != null && d.SelectedRoot.gameObject.activeInHierarchy)
				.Append('\n');
			if (i > 8 && i < days.Count - 2 && !write)
			{
				continue;
			}
			foreach (UIWidget w in d.GetComponentsInChildren<UIWidget>(includeInactive: true))
			{
				sb.Append("  ").Append(Path(d.transform, w.transform)).Append(w.gameObject.activeInHierarchy ? "" : " [off]")
					.Append(" en=").Append(w.enabled).Append(" a=").Append(w.finalAlpha.ToString("0.00"))
					.Append(" d=").Append(w.depth).Append(" size=").Append(w.width).Append('x').Append(w.height)
					.Append(" col=").Append(ColorUtility.ToHtmlStringRGBA(w.color));
				if (w is UISprite sp)
				{
					sb.Append(" sprite=").Append(sp.spriteName).Append('@').Append(sp.atlas != null ? sp.atlas.name : "-")
						.Append(" has=").Append(sp.atlas != null && sp.atlas.GetSprite(sp.spriteName) != null);
				}
				if (w is UILabel l)
				{
					sb.Append(" text=\"").Append(l.text).Append('"');
				}
				if (w is UITexture tx)
				{
					sb.Append(" tex=").Append(tx.mainTexture != null ? tx.mainTexture.name : "-");
				}
				sb.Append('\n');
			}
			foreach (UISpriteSelector sel in d.GetComponentsInChildren<UISpriteSelector>(includeInactive: true))
			{
				sb.Append("  selector ").Append(Path(d.transform, sel.transform)).Append(" list=").Append(sel.SelectList?.Count ?? -1);
				if (sel.SelectList != null)
				{
					foreach (UISpriteSelector.SelectData s in sel.SelectList.Take(3))
					{
						sb.Append(" [").Append(s.Name).Append(':').Append(s.SpriteName).Append('@').Append(s.Atlas != null ? s.Atlas.name : "-").Append(' ').Append(s.Width).Append('x').Append(s.Height).Append(']');
					}
				}
				sb.Append('\n');
			}
			foreach (UISpriteSelectorAtlasAssigner a in d.GetComponentsInChildren<UISpriteSelectorAtlasAssigner>(includeInactive: true))
			{
				sb.Append("  assigner ").Append(Path(d.transform, a.transform)).Append(" save=").Append(a.SelectList?.Count ?? -1)
					.Append(" first=").Append(a.SelectList != null && a.SelectList.Count > 0 ? a.SelectList[0].AtlasName + ":" + a.SelectList[0].SpriteName : "-").Append('\n');
			}
			foreach (AtlasAssignerBase a in d.GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
			{
				if (a is UISpriteSelectorAtlasAssigner)
				{
					continue;
				}
				sb.Append("  assigner ").Append(a.GetType().Name).Append(' ').Append(Path(d.transform, a.transform));
				UISpriteAtlasAssigner sa = a as UISpriteAtlasAssigner;
				if (sa != null)
				{
					sb.Append(" atlas=").Append(sa.AtlasName);
				}
				sb.Append('\n');
			}
		}
		string text = sb.ToString();
		if (write)
		{
			File.WriteAllText(System.IO.Path.Combine(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR") ?? ".", "calendar-cells.txt"), text);
		}
		int cut = text.IndexOf("== ", text.IndexOf("== ") + 3);
		return text.Length > 6000 ? text.Substring(0, 6000).Replace("\n", " | ") : text.Replace("\n", " | ");
	}

	private static string Path(Transform root, Transform t)
	{
		List<string> parts = new List<string>();
		while (t != null && t != root)
		{
			parts.Add(t.name);
			t = t.parent;
		}
		parts.Reverse();
		return parts.Count == 0 ? "." : string.Join("/", parts.ToArray());
	}

	private static GameObject Show(string path)
	{
		UIRoot root = UnityEngine.Object.FindObjectOfType<UIRoot>();
		GameObject go = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>(path), root.transform, worldPositionStays: false);
		go.SetActive(true);
		foreach (UIPanel p in go.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.depth += 500;
			p.alpha = 1f;
		}
		bool downloaded = Define.PatchDownloaded;
		Define.PatchDownloaded = true;
		try
		{
			foreach (AtlasAssignerBase a in go.GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
			{
				a.Assign();
			}
		}
		finally
		{
			Define.PatchDownloaded = downloaded;
		}
		return go;
	}

	private static void Check(bool value, string message)
	{
		if (!value)
		{
			throw new Exception("EventCalendar: " + message);
		}
	}
}
