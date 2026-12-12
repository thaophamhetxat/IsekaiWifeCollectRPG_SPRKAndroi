using System.Collections.Generic;
using NGame2.NUI.NWindow;
using NVespa.NNGUIExtension;
using UnityEngine;

/// <summary>
/// The "Trợ lý" entry of the Etc menu: a copy of the Calendar button's cell,
/// placed right after it, with its own caption, icon and click.
/// </summary>
internal static class SprkAssistantMenuButton
{
	public const string CellName = "Sprk_AssistantButton";

	/// <summary>Icons tried in order from the Calendar icon's atlas.</summary>
	private static readonly string[] IconHints = new string[] { "mission", "quest", "auto", "helper", "assist", "daily", "achieve", "guide" };

	public static void Ensure(EtcMenuWindow menu)
	{
		if (menu == null)
		{
			return;
		}
		UIButton calendar = FindButton(menu, "OnClickCalendar");
		if (calendar == null)
		{
			return;
		}
		Transform container = (menu.grid != null) ? menu.grid.transform : calendar.transform.parent;
		Transform cell = calendar.transform;
		while (cell.parent != null && cell.parent != container)
		{
			cell = cell.parent;
		}
		if (cell.parent != container)
		{
			cell = calendar.transform;
			container = cell.parent;
		}
		Transform existing = container.Find(CellName);
		if (existing == null)
		{
			GameObject copy = Object.Instantiate(cell.gameObject, container, worldPositionStays: false);
			copy.name = CellName;
			copy.transform.SetSiblingIndex(cell.GetSiblingIndex() + 1);
			Strip(copy);
			foreach (UILabel label in copy.GetComponentsInChildren<UILabel>(includeInactive: true))
			{
				label.text = "Trợ lý";
			}
			if (menu.Calendar_Alert != null)
			{
				foreach (Transform t in copy.GetComponentsInChildren<Transform>(includeInactive: true))
				{
					if (t.name == menu.Calendar_Alert.name)
					{
						t.gameObject.SetActive(value: false);
					}
				}
			}
			foreach (UIButton button in copy.GetComponentsInChildren<UIButton>(includeInactive: true))
			{
				button.onClick.Clear();
				EventDelegate.Add(button.onClick, delegate
				{
					SprkAssistant.Open(menu);
				});
			}
			SetIcon(copy, cell.gameObject);
			existing = copy.transform;
		}
		existing.gameObject.SetActive(value: true);
		menu.RepositionGrid();
	}

	private static UIButton FindButton(EtcMenuWindow menu, string method)
	{
		foreach (UIButton button in menu.GetComponentsInChildren<UIButton>(includeInactive: true))
		{
			if (button.transform.name == CellName || IsInsideCopy(button.transform))
			{
				continue;
			}
			foreach (EventDelegate d in button.onClick)
			{
				if (d != null && d.methodName == method)
				{
					return button;
				}
			}
		}
		return null;
	}

	private static bool IsInsideCopy(Transform t)
	{
		for (; t != null; t = t.parent)
		{
			if (t.name == CellName)
			{
				return true;
			}
		}
		return false;
	}

	/// <summary>Replace the Calendar icon (the sprite whose name mentions the
	/// calendar) with a fitting icon of the same atlas, when one exists.</summary>
	private static void SetIcon(GameObject copy, GameObject source)
	{
		foreach (UISprite sprite in copy.GetComponentsInChildren<UISprite>(includeInactive: true))
		{
			string name = (sprite.spriteName ?? "").ToLowerInvariant();
			if (sprite.atlas == null || !(name.Contains("calendar") || name.Contains("calender") || name.Contains("schedule")))
			{
				continue;
			}
			BetterList<string> all = sprite.atlas.GetListOfSprites();
			List<string> names = new List<string>();
			for (int i = 0; i < all.size; i++)
			{
				names.Add(all[i]);
			}
			foreach (string hint in IconHints)
			{
				string found = names.Find((string n) => n.ToLowerInvariant().Contains(hint) && n.ToLowerInvariant().Contains("icon"))
					?? names.Find((string n) => n.ToLowerInvariant().Contains(hint));
				if (found != null)
				{
					Debug.Log("SPRK assistant: menu icon " + sprite.spriteName + " -> " + found);
					sprite.spriteName = found;
					return;
				}
			}
			Debug.Log("SPRK assistant: no assistant icon in atlas; keeping " + sprite.spriteName);
		}
	}

	internal static void Strip(GameObject root)
	{
		foreach (UILocalize l in root.GetComponentsInChildren<UILocalize>(includeInactive: true))
		{
			l.enabled = false;
			Object.Destroy(l);
		}
		foreach (UILocalizeEx l in root.GetComponentsInChildren<UILocalizeEx>(includeInactive: true))
		{
			l.enabled = false;
			Object.Destroy(l);
		}
	}
}
