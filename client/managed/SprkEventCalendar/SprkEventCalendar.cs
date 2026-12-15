using System;
using System.Collections.Generic;
using NGame2.NAccount;
using NGame2.NUI.NComponent2.NEventCalendar;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Event calendar (Lịch sự kiện) day cells. The last atlas version of the game dropped the
/// sprites the day prefab still names: the digits `calendar_num_0..9`, the selection box
/// `calendar_choicedaybox` and `calendar_num_underline`, and `MainLobby1` no longer holds
/// `blank_white2` (the coloured event mark). The grid therefore drew empty cells.
///
/// Repair with the game's own pieces only:
/// - day number: the prefab's own `Label_Day` (its grey-out is already handled by the game);
/// - event mark: the original coloured `OftenEventIcon`, its sprite taken from the atlas that
///   still has it (`Common`);
/// - selected day: `Common_Select_Frame` (the game's selection frame) instead of the missing box;
/// - today: accent colour on the number and the `calendar_underline` bar under it.
/// Cells whose sprites exist are left as the game draws them.
/// </summary>
public static class SprkEventCalendar
{
	/// <summary>
	/// Frames for the selected day, first loaded one wins: the game's soft gold selection glow,
	/// else its plain selection frame (always in `Common`).
	/// </summary>
	public static readonly string[] SelectFrameSprites = new string[2] { "Common_Select_Glow", "Common_Select_Frame" };

	/// <summary>The glow has transparent padding: draw it this much larger than the cell.</summary>
	public static Vector2 SelectFramePadding = new Vector2(30f, 30f);
	public const string UnderlineSprite = "calendar_underline";

	internal static readonly Color TodayColor = new Color(0.84f, 0.2f, 0.12f);

	/// <summary>`Label_Day`'s own prefab colour (#B29980).</summary>
	internal static readonly Color DayColor = new Color(0.698f, 0.6f, 0.502f);

	private static readonly Dictionary<string, UIAtlas> atlasBySprite = new Dictionary<string, UIAtlas>();

	/// <summary>Called at the end of <see cref="EventCalendarDayComponent.Open"/>.</summary>
	public static void AfterOpen(EventCalendarDayComponent day)
	{
		try
		{
			RepairSprites(day.transform);
			ShowNumber(day);
			ApplyMarks(day, day.SelectedRoot != null && day.SelectedRoot.gameObject.activeSelf);
		}
		catch (Exception e)
		{
			Debug.LogWarning("SPRK calendar: day repair failed: " + e.Message);
		}
	}

	/// <summary>
	/// Called at the end of `EventCalendarWindow.SetupCalendar`. The game scrolls the selected day
	/// to the top, which leaves the first week cut in half (day numbers sit at the top of a cell).
	/// Show the month from its first week when the selected day still fits; otherwise keep the
	/// game's scroll.
	/// </summary>
	public static void AfterSetupCalendar(Component grid, EventCalendarDayComponent selected)
	{
		try
		{
			UIScrollView view = ScrollViewOf(grid);
			if (view == null || view.panel == null)
			{
				return;
			}
			view.ResetPosition(UIWidget.Pivot.TopLeft);
			if (selected == null)
			{
				return;
			}
			UIWidget cell = selected.GetComponent<UIWidget>();
			if (cell == null || !FullyVisible(view.panel, cell))
			{
				((NVespa.NNGUIExtension.UIBaseGrid)grid).ScrollTo(selected, 0f, 0f);
			}
		}
		catch (Exception e)
		{
			Debug.LogWarning("SPRK calendar: scroll failed: " + e.Message);
		}
	}

	/// <summary>The scroll view of a game grid (`UIScrollGrid` and its siblings hold it in a field).</summary>
	internal static UIScrollView ScrollViewOf(Component grid)
	{
		if (grid == null)
		{
			return null;
		}
		System.Reflection.FieldInfo field = grid.GetType().GetField("ScrollView", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.Public);
		UIScrollView view = field != null ? field.GetValue(grid) as UIScrollView : null;
		return view != null ? view : NGUITools.FindInParents<UIScrollView>(grid.gameObject);
	}

	internal static bool FullyVisible(UIPanel panel, UIWidget w)
	{
		Vector3[] clip = panel.worldCorners;
		Vector3[] c = w.worldCorners;
		const float slack = 0.001f;
		return c[0].y >= clip[0].y - slack && c[1].y <= clip[1].y + slack;
	}

	/// <summary>Called at the end of <see cref="EventCalendarDayComponent.SetSelected"/>.</summary>
	public static void AfterSelected(EventCalendarDayComponent day, bool selected)
	{
		try
		{
			ApplyMarks(day, selected);
		}
		catch (Exception e)
		{
			Debug.LogWarning("SPRK calendar: selection failed: " + e.Message);
		}
	}

	public static bool IsToday(EventCalendarDayComponent day)
	{
		DateTime now = GlobalAutoBehaviour<AccountManager>.isValidInstance
			? GlobalAutoBehaviour<AccountManager>.instance.GetCurrentServerLocalTime()
			: DateTime.Now;
		return day.Year == now.Year && day.Month == now.Month && day.Day == now.Day;
	}

	/// <summary>The cell shows its number (game digits or the repaired label).</summary>
	public static bool DigitsVisible(EventCalendarDayComponent day)
	{
		if (day == null)
		{
			return false;
		}
		if (day.DayLabel != null && day.DayLabel.gameObject.activeInHierarchy && day.DayLabel.text == day.Day.ToString())
		{
			return true;
		}
		UISprite digit = day.DaySelector1 != null ? day.DaySelector1.GetTargetSprite() : null;
		return digit != null && digit.gameObject.activeInHierarchy && HasSprite(digit);
	}

	/// <summary>The cell draws at least one event mark with an existing sprite.</summary>
	public static bool MarkVisible(EventCalendarDayComponent day)
	{
		if (day == null || day.OftenEventIconGrid == null)
		{
			return false;
		}
		foreach (OftenEventIconComponent icon in day.OftenEventIconGrid.GetComponentsInChildren<OftenEventIconComponent>(includeInactive: false))
		{
			foreach (UISprite s in icon.GetComponentsInChildren<UISprite>(includeInactive: false))
			{
				if (HasSprite(s))
				{
					return true;
				}
			}
		}
		return false;
	}

	internal static bool HasSprite(UISprite s)
	{
		return s != null && s.atlas != null && !string.IsNullOrEmpty(s.spriteName) && s.atlas.GetSprite(s.spriteName) != null;
	}

	private static void ShowNumber(EventCalendarDayComponent day)
	{
		UISprite digit = day.DaySelector1 != null ? day.DaySelector1.GetTargetSprite() : null;
		if (digit == null || HasSprite(digit) || day.DayLabel == null)
		{
			return; // the game's digits draw (or there is nothing to repair with)
		}
		UISprite second = day.DaySelector2 != null ? day.DaySelector2.GetTargetSprite() : null;
		digit.gameObject.SetActive(false);
		if (second != null)
		{
			second.gameObject.SetActive(false);
		}
		UILabel label = day.DayLabel;
		Transform anchor = digit.transform.parent ?? day.transform;
		label.transform.position = anchor.position;
		label.pivot = UIWidget.Pivot.Center;
		label.overflowMethod = UILabel.Overflow.ResizeFreely;
		label.text = day.Day.ToString();
		label.gameObject.SetActive(true);
	}

	private static void ApplyMarks(EventCalendarDayComponent day, bool selected)
	{
		bool today = IsToday(day);
		UILabel label = day.DayLabel;
		bool labelShown = label != null && label.gameObject.activeSelf;
		bool outside = day.WidgetGrayBackground != null && day.WidgetGrayBackground.gameObject.activeSelf;
		today = today && !outside;
		if (labelShown)
		{
			// Cells are pooled: always set both looks.
			label.color = today ? TodayColor : DayColor;
			label.fontStyle = today ? FontStyle.Bold : FontStyle.Normal;
		}
		// Underline: the game draws it under the selected day; today keeps it too.
		Transform[] bars = new Transform[2] { day.SpriteDayUnderbar1, day.SpriteDayUnderbar2 };
		for (int i = 0; i < bars.Length; i++)
		{
			Transform bar = bars[i];
			if (bar == null)
			{
				continue;
			}
			UISprite sprite = bar.GetComponent<UISprite>();
			if (!labelShown)
			{
				continue; // game digits: the game set its own bars
			}
			bool show = i == 0 && (selected || today);
			bar.gameObject.SetActive(show && HasSprite(sprite));
			if (show && sprite != null)
			{
				if (sprite.isAnchored)
				{
					sprite.SetAnchor((GameObject)null); // sized and placed from the label below
				}
				bar.position = label.transform.position;
				bar.localPosition = new Vector3(bar.localPosition.x, bar.localPosition.y - label.height * 0.5f - 3f, bar.localPosition.z);
				sprite.width = Mathf.Max(18, Mathf.RoundToInt(label.printedSize.x) + 6);
				sprite.color = today ? TodayColor : Color.white;
			}
		}
	}

	/// <summary>Points every sprite whose atlas lost it at an atlas that still has it.</summary>
	private static void RepairSprites(Transform root)
	{
		foreach (UISprite sprite in root.GetComponentsInChildren<UISprite>(includeInactive: true))
		{
			if (sprite.atlas == null || string.IsNullOrEmpty(sprite.spriteName) || HasSprite(sprite))
			{
				continue;
			}
			string name = sprite.spriteName;
			if (name == "calendar_num_underline")
			{
				name = UnderlineSprite;
			}
			bool frame = name == "calendar_choicedaybox";
			UIAtlas other = null;
			if (frame)
			{
				foreach (string candidate in SelectFrameSprites)
				{
					other = AtlasWith(candidate);
					if (other != null)
					{
						name = candidate;
						break;
					}
				}
			}
			else
			{
				other = AtlasWith(name);
			}
			if (other == null)
			{
				continue;
			}
			sprite.atlas = other;
			sprite.spriteName = name;
			if (frame)
			{
				sprite.type = UIBasicSprite.Type.Sliced;
				sprite.centerType = UIBasicSprite.AdvancedType.Invisible;
				// The box is anchored to the cell: set the anchors, never the size (setting the size
				// of an anchored, inactive, pooled widget shifts its anchors a bit more every time).
				bool glow = name == SelectFrameSprites[0];
				int px = glow ? Mathf.RoundToInt(SelectFramePadding.x * 0.5f) : 0;
				int py = glow ? Mathf.RoundToInt(SelectFramePadding.y * 0.5f) : 0;
				UIWidget cell = root.GetComponent<UIWidget>();
				if (cell != null)
				{
					sprite.SetAnchor(cell.gameObject, -px, -py, px, py);
				}
			}
		}
	}

	internal static UIAtlas AtlasWith(string spriteName)
	{
		if (atlasBySprite.TryGetValue(spriteName, out UIAtlas cached) && cached != null && cached.GetSprite(spriteName) != null)
		{
			return cached;
		}
		UIAtlas found = null;
		foreach (UIAtlas atlas in Resources.FindObjectsOfTypeAll<UIAtlas>())
		{
			if (atlas != null && atlas.replacement == null && atlas.GetSprite(spriteName) != null)
			{
				found = atlas;
				if (atlas.name == "Common")
				{
					break;
				}
			}
		}
		atlasBySprite[spriteName] = found;
		return found;
	}
}
