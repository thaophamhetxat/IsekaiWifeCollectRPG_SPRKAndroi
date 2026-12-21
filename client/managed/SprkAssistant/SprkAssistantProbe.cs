using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using MiniJSON;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWindow.NEventCalendar;
using NGameAsset;
using NShared;
using NVespa;
using UnityEngine;

/// <summary>
/// Login-screen fixture for the Trợ lý button and window (client automation
/// "assistant-probe", profile "assistant-*"). Shows the Etc menu and a copy of
/// the Calendar window from their prefabs, adds the button, opens the window
/// with fixture data and checks the layout. Mode "show" leaves it open.
/// </summary>
public static class SprkAssistantProbe
{
	private static readonly List<GameObject> shown = new List<GameObject>();

	private const string Fixture = "{\"Result\":\"Success\",\"SprkAssistant\":1,\"LastRunDay\":\"2026-12-12\",\"LastRunTime\":\"2026-12-12 08:15:00\",\"Tasks\":[" +
		"{\"Key\":\"attendance\",\"Name\":\"Điểm danh\",\"Description\":\"Nhận quà điểm danh hôm nay và bù các ngày vắng (tối đa 7 ngày), chuỗi không đứt.\",\"Available\":true,\"Checked\":true,\"LastDay\":\"2026-12-12\"}," +
		"{\"Key\":\"mail\",\"Name\":\"Nhận thư\",\"Description\":\"Nhận toàn bộ quà trong hộp thư.\",\"Available\":true,\"Checked\":true}," +
		"{\"Key\":\"daily\",\"Name\":\"Nhiệm vụ hằng ngày\",\"Description\":\"Nhận thưởng các nhiệm vụ ngày đã hoàn thành.\",\"Available\":true,\"Checked\":false}," +
		"{\"Key\":\"weekly\",\"Name\":\"Nhiệm vụ tuần\",\"Description\":\"Nhận thưởng các nhiệm vụ tuần đã hoàn thành.\",\"Available\":true,\"Checked\":false}," +
		"{\"Key\":\"dispatch\",\"Name\":\"Dispatch\",\"Description\":\"Nhận các đợt Dispatch đã xong và gửi lại đúng đợt đó.\",\"Available\":true,\"Checked\":true}," +
		"{\"Key\":\"guild\",\"Name\":\"Check-in guild\",\"Description\":\"Điểm danh guild hôm nay.\",\"Available\":true,\"Checked\":false}," +
		"{\"Key\":\"guild_gold\",\"Name\":\"Đóng góp guild bằng vàng\",\"Description\":\"\",\"Available\":false,\"Reason\":\"Server chỉ có đóng góp bằng ruby — trợ lý không chi ruby.\",\"Checked\":false}," +
		"{\"Key\":\"shop\",\"Name\":\"Shop giá vàng\",\"Description\":\"Mua vật phẩm ở shop vàng, tối đa 300.000 vàng/ngày.\",\"Available\":true,\"Checked\":true}]," +
		"\"Summary\":{\"Day\":\"2026-12-12\",\"Time\":\"2026-12-12 08:15:00\",\"AbsentDays\":2,\"Gold\":120000,\"GoldSpent\":45000,\"Gem\":0,\"Stamina\":60,\"StaminaSpent\":40,\"Equipment\":0," +
		"\"Items\":[{\"ItemIndex\":40001,\"Count\":3}],\"Currencies\":{}," +
		"\"Tasks\":[{\"Key\":\"attendance\",\"Name\":\"Điểm danh\",\"Status\":\"done\",\"Detail\":\"Nhận 3 lượt điểm danh (2 ngày bù + hôm nay).\"}," +
		"{\"Key\":\"mail\",\"Name\":\"Nhận thư\",\"Status\":\"done\",\"Detail\":\"Nhận 4 thư.\"}," +
		"{\"Key\":\"dispatch\",\"Name\":\"Dispatch\",\"Status\":\"done\",\"Detail\":\"Nhận 3 đợt xong, gửi lại 3 đợt.\"}," +
		"{\"Key\":\"shop\",\"Name\":\"Shop giá vàng\",\"Status\":\"done\",\"Detail\":\"Mua 2 món, tốn 45000 vàng.\"}]}}";

	public static string Run(string mode)
	{
		if (mode == "tree")
		{
			GameObject cal = Show(EventCalendarWindow.PrefabPath, active: true);
			StringBuilder sb = new StringBuilder();
			Tree(cal.transform, cal.transform, 0, sb);
			File.WriteAllText(Path.Combine(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR") ?? ".", "calendar-tree.txt"), sb.ToString());
			UnityEngine.Object.DestroyImmediate(cal);
			shown.Clear();
			return "tree written";
		}
		if (mode.StartsWith("popup-"))
		{
			return Popup(mode.Substring("popup-".Length));
		}
		foreach (GameObject go in shown)
		{
			if (go != null)
			{
				UnityEngine.Object.DestroyImmediate(go);
			}
		}
		shown.Clear();
		if (SprkAssistantWindow.Current != null)
		{
			UnityEngine.Object.DestroyImmediate(SprkAssistantWindow.Current.gameObject);
		}
		EtcMenuWindow menu = Show(EtcMenuWindow.PrefabPath, active: true).GetComponent<EtcMenuWindow>();
		Check(menu != null, "EtcMenuWindow prefab");
		SprkAssistantMenuButton.Ensure(menu);
		Transform button = menu.GetComponentsInChildren<Transform>(includeInactive: true).FirstOrDefault((Transform t) => t.name == SprkAssistantMenuButton.CellName);
		Check(button != null, "no Trợ lý button in the Etc menu");
		string caption = string.Join("|", button.GetComponentsInChildren<UILabel>(includeInactive: true).Select((UILabel l) => l.text).Distinct().ToArray());
		Check(caption == "Trợ lý", "button caption " + caption);
		SprkAssistantMenuButton.Ensure(menu);
		int copies = menu.GetComponentsInChildren<Transform>(includeInactive: true).Count((Transform t) => t.name == SprkAssistantMenuButton.CellName);
		Check(copies == 1, "button added " + copies + " times");
		Bounds buttonBounds = NGUIMath.CalculateRelativeWidgetBounds(menu.transform, button);
		GameObject calendar = Show(EventCalendarWindow.PrefabPath, active: false);
		SprkAssistantWindow.ProbeSource = calendar.GetComponent<EventCalendarWindow>();
		try
		{
			SprkAssistantWindow.Open(menu);
		}
		finally
		{
			SprkAssistantWindow.ProbeSource = calendar.GetComponent<EventCalendarWindow>();
		}
		SprkAssistantWindow window = SprkAssistantWindow.Current;
		Check(window != null, "window not built");
		foreach (UIPanel p in window.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.alpha = 1f;
		}
		window.ShowFixture(Json.Deserialize(Fixture) as IDictionary);
		Check(window.TitleShown == "Trợ lý", "title " + window.TitleShown);
		Check(window.RowCount == 8, "rows " + window.RowCount);
		Check(window.CheckedCount == 4, "checked " + window.CheckedCount);
		Check(window.SummaryShown.Contains("vắng 2 ngày"), "summary " + window.SummaryShown);
		Check(!window.LeftArea.Overlaps(window.TopArea) && !window.LeftArea.Overlaps(window.BottomArea), "areas overlap " + window.LeftArea + " " + window.TopArea + " " + window.BottomArea);
		bool calendarFrame = window.GetComponent<UIPanel>() != null && window.transform.Find("SprkAssistantContent") != null;
		string result = "PASS: button=" + buttonBounds.center + " size=" + buttonBounds.size + " frame=" + (calendarFrame ? "calendar" : "plain") +
			" left=" + window.LeftArea + " top=" + window.TopArea + " bottom=" + window.BottomArea + " rows=" + window.RowCount;
		if (mode != "show")
		{
			UnityEngine.Object.DestroyImmediate(window.gameObject);
			foreach (GameObject go in shown)
			{
				UnityEngine.Object.DestroyImmediate(go);
			}
			shown.Clear();
		}
		SprkAssistantWindow.ProbeSource = null;
		return result;
	}

	/// <summary>The run popup with fixture data: "sample" (the 2026-12-21 totals),
	/// "long" (7 days away, long lines, 40 item kinds), "none" (nothing received),
	/// "before" (the previous plain popup). Needs the item tables except for "before".</summary>
	private static string Popup(string kind)
	{
		if (kind == "scroll")
		{
			// The drag area must be above every collider of the popup under it (the PC
			// player has no 3D raycast, so compare NGUI's depths), then show the end.
			UIScrollView list = SprkAssistantPopup.Content.GetComponentInChildren<UIScrollView>();
			UIDragScrollView drag = SprkAssistantPopup.Content.GetComponentInChildren<UIDragScrollView>();
			int mine = NGUITools.CalculateRaycastDepth(drag.gameObject);
			int under = SprkAssistantPopup.Content.transform.parent.parent.GetComponentsInChildren<BoxCollider>()
				.Where((BoxCollider c) => c.gameObject != drag.gameObject && !c.name.StartsWith("Button") && c.name != "Close")
				.Max((BoxCollider c) => NGUITools.CalculateRaycastDepth(c.gameObject));
			Check(mine > under, "drag area under the popup: " + mine + " <= " + under);
			list.SetDragAmount(0f, 1f, updateScrollbars: false);
			return "drag depth=" + mine + " popup=" + under + " canDrag=" + list.shouldMoveVertically;
		}
		bool many = kind == "long";
		bool none = kind == "none";
		int[] ids = GameRoot.Instance.ItemDataContainer.GetAllData()
			.Where((NShared.ItemData d) => d.Type != NShared.ItemType.Equip && d.Index >= 40001).Select((NShared.ItemData d) => d.Index)
			.OrderBy((int i) => i).Take(many ? 40 : 6).ToArray();
		int[] counts = new int[6] { 50, 30, 10, 8, 5, 2 };
		List<object> items = new List<object>();
		for (int i = 0; !none && i < ids.Length; i++)
		{
			items.Add(new Dictionary<string, object> { { "ItemIndex", ids[i] }, { "Count", many ? i + 1 : counts[i] } });
		}
		List<object> tasks = new List<object>();
		string[] names = new string[7] { "Điểm danh", "Dispatch", "Check-in guild", "Shop giá vàng", "Nhiệm vụ hằng ngày", "Nhiệm vụ tuần", "Nhận thư" };
		foreach (string name in names)
		{
			tasks.Add(new Dictionary<string, object> { { "Name", name }, { "Status", "done" }, { "Detail", many
				? "Nhận 8 đợt xong, gửi lại 8 đợt. Ngày vắng không có tiến độ nhiệm vụ nên không bù, còn 3 mục chưa nhận được (túi đầy?)."
				: "Đã nhận xong." } });
		}
		Dictionary<string, object> s = new Dictionary<string, object>
		{
			{ "Time", "2026-12-21 08:15:00" }, { "AbsentDays", many ? 7 : 0 }, { "Tasks", tasks },
			{ "Gold", none ? 0 : 275000 }, { "Gem", none ? 0 : 3020 }, { "Stamina", none ? 0 : 698 },
			{ "GoldSpent", 2000 }, { "Items", items },
			{ "Currencies", none ? new Dictionary<string, object>() : new Dictionary<string, object> { { "PvpCoin", 3300 } } },
		};
		IDictionary summary = Json.Deserialize(Json.Serialize(s)) as IDictionary;
		if (kind == "before")
		{
			MessagePopup.OpenInform("Trợ lý đã chạy lúc 2026-12-21 08:15:00 (giờ server).\n" + SprkAssistant.SummaryText(summary));
			return "before";
		}
		SprkAssistantPopup.Show(summary);
		UIPanel view = SprkAssistantPopup.Content.GetComponentInChildren<UIPanel>();
		Bounds b = NGUIMath.CalculateRelativeWidgetBounds(view.transform, view.transform);
		return kind + ": items=" + items.Count + " list=" + b.size.x + "x" + b.size.y + " view=" + view.width + "x" + view.height + " rewards=" + (SprkAssistantPopup.Rewards(summary) != null);
	}

	private static void Tree(Transform root, Transform t, int level, StringBuilder sb)
	{
		Bounds b = NGUIMath.CalculateRelativeWidgetBounds(root, t, considerInactive: true);
		UIWidget w = t.GetComponent<UIWidget>();
		string kind = string.Join(",", t.GetComponents<Component>().Select((Component c) => c.GetType().Name).Where((string n) => n != "Transform").ToArray());
		sb.Append(new string(' ', level * 2)).Append(t.name).Append(t.gameObject.activeSelf ? "" : " [off]")
			.Append(" pos=").Append(t.localPosition.ToString("F0")).Append(" bounds=").Append(b.center.ToString("F0")).Append("/").Append(b.size.ToString("F0"))
			.Append(" {").Append(kind).Append("}");
		if (w is UILabel l)
		{
			sb.Append(" text=\"").Append(l.text).Append("\"");
		}
		if (w is UISprite s)
		{
			sb.Append(" sprite=").Append(s.spriteName).Append(" ").Append(s.width).Append("x").Append(s.height);
		}
		UIButton btn = t.GetComponent<UIButton>();
		if (btn != null)
		{
			sb.Append(" onClick=").Append(string.Join(",", btn.onClick.Select((EventDelegate d) => d.methodName).ToArray()));
		}
		sb.AppendLine();
		if (level < 7)
		{
			foreach (Transform c in t)
			{
				Tree(root, c, level + 1, sb);
			}
		}
	}

	private static GameObject Show(string path, bool active)
	{
		UIRoot root = UnityEngine.Object.FindObjectOfType<UIRoot>();
		GameObject go = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>(path), root.transform, worldPositionStays: false);
		go.SetActive(active);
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
		shown.Add(go);
		return go;
	}

	private static void Check(bool value, string message)
	{
		if (!value)
		{
			throw new Exception("Assistant: " + message);
		}
	}
}
