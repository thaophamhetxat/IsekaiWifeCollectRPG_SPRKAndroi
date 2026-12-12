using System;
using System.Collections;
using System.Collections.Generic;
using System.Text;
using MiniJSON;
using NGame2.NAccount;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NManager.NLobby;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWindow.NEventCalendar;
using NVespa.NSingleton;
using UnityEngine;
using UnityEngine.Networking;

/// <summary>
/// The Trợ lý window. It is a copy of the Calendar window's frame (title, X,
/// server time, left list area, two right panels): the copy's Calendar
/// behaviour, grids and day/event texts are removed and the assistant's list,
/// "Lần chạy cuối" and "Tổng kết gần nhất" go in their place. When the
/// Calendar prefab cannot be loaded, the same layout is drawn plainly.
/// </summary>
internal sealed class SprkAssistantWindow : MonoBehaviour
{
	private sealed class Row
	{
		public SprkAssistant.Task Task;
		public UITexture Fill;
		public UITexture Box;
		public UILabel Name;
		public UILabel Description;
	}

	private static readonly Color Ink = new Color(0.26f, 0.2f, 0.12f);
	private static readonly Color SoftInk = new Color(0.42f, 0.36f, 0.27f);
	private static readonly Color Green = new Color(0.2f, 0.6f, 0.3f);
	private static readonly Color Line = new Color(0.55f, 0.47f, 0.34f, 0.35f);

	private static SprkAssistantWindow current;

	/// <summary>Probe only: the Calendar window to copy outside the lobby.</summary>
	internal static EventCalendarWindow ProbeSource;

	private EtcMenuWindow menu;
	private UILabel font;
	private Transform content;
	private int depth;
	private Rect left;
	private Rect rightTop;
	private Rect rightBottom;

	/// <summary>Text on the right panels: light on the Calendar's dark boxes.</summary>
	private Color panelText = Ink;
	private UILabel title;
	private UILabel serverTime;
	private UILabel lastRun;
	private UILabel summary;
	private UILabel status;
	private UILabel runCaption;
	private readonly List<Row> rows = new List<Row>();
	private List<SprkAssistant.Task> tasks = new List<SprkAssistant.Task>();
	private bool busy;
	private float nextClock;

	public static void Open(EtcMenuWindow menu)
	{
		if (current == null)
		{
			current = Build(menu);
		}
		if (current == null)
		{
			return;
		}
		current.menu = menu;
		current.gameObject.SetActive(value: true);
		current.AssignAtlases();
		current.Refresh();
	}

	internal static SprkAssistantWindow Current => current;

	private bool atlasesAssigned;

	/// <summary>Sprites of the copied frame get their atlases like an opened window's.</summary>
	private void AssignAtlases()
	{
		if (atlasesAssigned)
		{
			return;
		}
		atlasesAssigned = true;
		foreach (AtlasAssignerBase assigner in GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
		{
			try
			{
				assigner.Assign();
			}
			catch (Exception ex)
			{
				Debug.LogWarning("SPRK assistant: atlas " + assigner.name + ": " + ex.Message);
			}
		}
	}

	/// <summary>Probe only: show fixture data without the server.</summary>
	internal void ShowFixture(IDictionary reply)
	{
		busy = false;
		Render(reply);
		SetStatus("Fixture");
	}

	internal Rect LeftArea => left;
	internal Rect TopArea => rightTop;
	internal Rect BottomArea => rightBottom;
	internal int RowCount => rows.Count;
	internal int CheckedCount => rows.FindAll((Row r) => r.Fill.enabled).Count;
	internal string SummaryShown => summary != null ? summary.text : "";
	internal string TitleShown => title != null ? title.text : "";

	private static SprkAssistantWindow Build(EtcMenuWindow menu)
	{
		UILabel template = null;
		foreach (UILabel l in menu.GetComponentsInChildren<UILabel>(includeInactive: true))
		{
			if (l.trueTypeFont != null || l.bitmapFont != null)
			{
				template = l;
				if (l.gameObject.activeInHierarchy)
				{
					break;
				}
			}
		}
		if (template == null)
		{
			return null;
		}
		int top = 0;
		foreach (UIPanel p in menu.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			top = Mathf.Max(top, p.depth);
		}
		SprkAssistantWindow window = null;
		try
		{
			window = FromCalendar(menu, template, top + 20);
		}
		catch (Exception ex)
		{
			Debug.LogWarning("SPRK assistant: calendar frame unavailable: " + ex.Message);
		}
		if (window == null)
		{
			window = Plain(menu, template, top + 20);
		}
		window.BuildContent();
		return window;
	}

	/// <summary>Copy of the Calendar window's frame; its behaviour never runs.</summary>
	private static SprkAssistantWindow FromCalendar(EtcMenuWindow menu, UILabel template, int depth)
	{
		LobbyManagement lobby = SceneAutoBehaviour<LobbyManagement>.isValidInstance ? SceneAutoBehaviour<LobbyManagement>.instance : null;
		// The managed (hidden) instance has its atlases assigned; the raw prefab may not.
		EventCalendarWindow source = ProbeSource ?? lobby?.GetInstance<EventCalendarWindow>() ?? lobby?.GetPrefab<EventCalendarWindow>();
		if (source == null)
		{
			return null;
		}
		Transform parent = menu.transform.parent;
		// Instantiated under an inactive holder: no Awake/OnEnable of the copy runs
		// until the Calendar behaviour is gone.
		GameObject holder = new GameObject("SprkAssistantHolder");
		holder.SetActive(value: false);
		holder.transform.SetParent(parent, worldPositionStays: false);
		GameObject root = UnityEngine.Object.Instantiate(source.gameObject, holder.transform, worldPositionStays: false);
		root.name = "SprkAssistantWindow";
		EventCalendarWindow calendar = root.GetComponent<EventCalendarWindow>();
		UILabel title = calendar.LabelTitle;
		UILabel regular = calendar.LabelRegularTitle;
		UILabel often = calendar.LabelOftenTitle;
		UILabel time = calendar.Lable_ServerTime;
		Transform dayGrid = calendar.CalendarDayGrid ? calendar.CalendarDayGrid.transform : null;
		Transform regularGrid = calendar.EventRegularGrid ? calendar.EventRegularGrid.transform : null;
		Transform oftenGrid = calendar.EventOftenGrid ? calendar.EventOftenGrid.transform : null;
		List<UIButton> arrows = new List<UIButton> { calendar.Button_Prev, calendar.Button_Next };
		// Buttons of the window itself (X, background) close the assistant.
		List<UIButton> closers = new List<UIButton>();
		foreach (UIButton b in root.GetComponentsInChildren<UIButton>(includeInactive: true))
		{
			if (arrows.Contains(b))
			{
				continue;
			}
			foreach (EventDelegate d in b.onClick)
			{
				if (d != null && (d.target == calendar || (d.methodName ?? "").Contains("Close") || (d.methodName ?? "").Contains("Exit")))
				{
					closers.Add(b);
					break;
				}
			}
		}
		foreach (UITweener tween in root.GetComponentsInChildren<UITweener>(includeInactive: true))
		{
			tween.enabled = false;
		}
		UnityEngine.Object.DestroyImmediate(calendar);
		SprkAssistantMenuButton.Strip(root);
		foreach (UIButton a in arrows)
		{
			if (a != null)
			{
				a.gameObject.SetActive(value: false);
			}
		}
		Rect leftRect = Area(root.transform, dayGrid);
		Rect topRect = Area(root.transform, regularGrid);
		Rect bottomRect = Area(root.transform, oftenGrid);
		foreach (Transform grid in new Transform[] { dayGrid, regularGrid, oftenGrid })
		{
			if (grid == null)
			{
				continue;
			}
			// Keep the panel frames; drop the calendar's scroll lists and day dividers.
			foreach (MonoBehaviour m in grid.GetComponents<MonoBehaviour>())
			{
				if (!(m is UIWidget))
				{
					m.enabled = false;
				}
			}
			foreach (Transform child in grid.GetComponentsInChildren<Transform>(includeInactive: true))
			{
				string n = child.name;
				if (n == "ClippingPanel" || n == "DragScrollView" || n.StartsWith("Sprite_division") || n == "Sprite_DayOfWeek1")
				{
					child.gameObject.SetActive(value: false);
				}
			}
		}
		// Only the frame's own titles stay; calendar texts (weekdays, events) go.
		HashSet<UILabel> keep = new HashSet<UILabel> { title, regular, often, time };
		foreach (UIButton c in closers)
		{
			foreach (UILabel l in c.GetComponentsInChildren<UILabel>(includeInactive: true))
			{
				keep.Add(l);
			}
		}
		foreach (UILabel l in root.GetComponentsInChildren<UILabel>(includeInactive: true))
		{
			if (!keep.Contains(l))
			{
				l.gameObject.SetActive(value: false);
			}
		}
		root.transform.SetParent(parent, worldPositionStays: false);
		root.transform.localScale = Vector3.one;
		UnityEngine.Object.Destroy(holder);
		int low = int.MaxValue;
		UIPanel[] panels = root.GetComponentsInChildren<UIPanel>(includeInactive: true);
		foreach (UIPanel p in panels)
		{
			low = Mathf.Min(low, p.depth);
		}
		int high = depth;
		foreach (UIPanel p in panels)
		{
			p.depth = depth + (p.depth - low);
			p.alpha = 1f;
			high = Mathf.Max(high, p.depth);
		}
		SprkAssistantWindow window = root.AddComponent<SprkAssistantWindow>();
		window.font = template;
		window.depth = high + 1;
		window.title = title;
		window.serverTime = time;
		foreach (UIButton c in closers)
		{
			c.onClick.Clear();
			EventDelegate.Add(c.onClick, window.Close);
		}
		window.SetRegions(root.transform, leftRect, topRect, bottomRect);
		// The right panels carry their title bar at the top.
		window.rightTop.height -= 70f;
		window.rightBottom.height -= 70f;
		window.panelText = new Color(0.95f, 0.92f, 0.84f);
		Caption(title, template, "Trợ lý");
		Caption(regular, template, "Lần chạy cuối");
		Caption(often, template, "Tổng kết gần nhất");
		if (time != null)
		{
			time.trueTypeFont = template.trueTypeFont;
			time.bitmapFont = template.bitmapFont;
		}
		Debug.Log("SPRK assistant: calendar frame left=" + window.left + " top=" + window.rightTop + " bottom=" + window.rightBottom + " closers=" + closers.Count);
		return window;
	}

	private static void Caption(UILabel label, UILabel template, string text)
	{
		if (label == null)
		{
			return;
		}
		label.trueTypeFont = template.trueTypeFont;
		label.bitmapFont = template.bitmapFont;
		label.text = text;
		label.gameObject.SetActive(value: true);
	}

	/// <summary>The panel a grid sits in, in the window's space (its parent's
	/// widgets when the grid itself is still empty).</summary>
	private static Rect Area(Transform root, Transform grid)
	{
		if (grid == null)
		{
			return Rect.zero;
		}
		for (Transform t = grid; t != null && t != root; t = t.parent)
		{
			Bounds b = NGUIMath.CalculateRelativeWidgetBounds(root, t, considerInactive: true);
			if (b.size.x >= 240f && b.size.y >= 160f)
			{
				return new Rect(b.min.x, b.min.y, b.size.x, b.size.y);
			}
		}
		return Rect.zero;
	}

	private void SetRegions(Transform root, Rect l, Rect t, Rect b)
	{
		Bounds all = NGUIMath.CalculateRelativeWidgetBounds(root, root, considerInactive: false);
		Rect frame = new Rect(all.min.x, all.min.y, all.size.x, all.size.y);
		// The Calendar's frames share a border: pull the list in from the right panels.
		float right = Mathf.Min(t.width >= 240f ? t.xMin : float.MaxValue, b.width >= 240f ? b.xMin : float.MaxValue);
		if (l.width >= 240f && right < l.xMax && right > l.center.x)
		{
			l.xMax = right - 12f;
		}
		if (t.width >= 240f && b.width >= 240f && b.yMax > t.yMin && b.yMax < t.center.y)
		{
			b.yMax = t.yMin - 8f;
		}
		if (frame.width < 600f || frame.height < 400f)
		{
			frame = new Rect(-620f, -340f, 1240f, 680f);
		}
		// Anything missing is cut from the frame like the Calendar: list left, two panels right.
		float split = frame.xMin + frame.width * 0.58f;
		float body = frame.yMax - 110f;
		if (l.width < 240f)
		{
			l = new Rect(frame.xMin + 30f, frame.yMin + 30f, split - frame.xMin - 45f, body - frame.yMin - 30f);
		}
		if (t.width < 240f || t.Overlaps(l))
		{
			t = new Rect(split, frame.yMin + 30f + (body - frame.yMin - 30f) * 0.5f, frame.xMax - split - 30f, (body - frame.yMin - 30f) * 0.5f);
		}
		if (b.width < 240f || b.Overlaps(l) || b.Overlaps(t))
		{
			b = new Rect(t.xMin, frame.yMin + 30f, t.width, t.yMin - frame.yMin - 40f);
		}
		left = l;
		rightTop = t;
		rightBottom = b;
	}

	/// <summary>Same layout without the Calendar prefab.</summary>
	private static SprkAssistantWindow Plain(EtcMenuWindow menu, UILabel template, int depth)
	{
		GameObject root = new GameObject("SprkAssistantWindow");
		root.layer = menu.gameObject.layer;
		root.transform.SetParent(menu.transform.parent, worldPositionStays: false);
		UIPanel panel = root.AddComponent<UIPanel>();
		panel.depth = depth;
		SprkAssistantWindow window = root.AddComponent<SprkAssistantWindow>();
		window.font = template;
		window.depth = depth + 1;
		window.content = root.transform;
		GameObject shade = window.Child("Shade", root.transform, 0f, 0f);
		Surface(shade, 4000, 4000, new Color(0f, 0f, 0f, 0.6f), 0);
		shade.AddComponent<BoxCollider>().size = new Vector3(4000f, 4000f, 1f);
		Surface(window.Child("Border", root.transform, 0f, 0f), 1252, 732, new Color(0.17f, 0.45f, 0.28f), 1);
		Surface(window.Child("Frame", root.transform, 0f, 0f), 1240, 720, new Color(0.97f, 0.93f, 0.83f), 2);
		Surface(window.Child("Header", root.transform, 0f, 318f), 1240, 84, new Color(0.17f, 0.5f, 0.32f), 3);
		window.title = window.Label("Title", root.transform, "Trợ lý", 0f, 318f, 600, 64, 40, Color.white, NGUIText.Alignment.Center);
		window.Button("Close", "X", 568f, 318f, 64, 64, new Color(0.8f, 0.25f, 0.2f), window.Close);
		Rect l = new Rect(-600f, -340f, 690f, 600f);
		Rect t = new Rect(110f, -40f, 490f, 300f);
		Rect b = new Rect(110f, -340f, 490f, 290f);
		foreach (Rect r in new Rect[] { l, t, b })
		{
			Surface(window.Child("Panel", root.transform, r.center.x, r.center.y), (int)r.width, (int)r.height, new Color(1f, 0.98f, 0.92f), 3);
		}
		window.serverTime = window.Label("ServerTime", root.transform, "", t.center.x, t.yMax + 16f, (int)t.width, 30, 22, SoftInk, NGUIText.Alignment.Right);
		window.left = l;
		window.rightTop = t;
		window.rightBottom = b;
		window.Label("TopTitle", root.transform, "Lần chạy cuối", t.xMin + 20f + 200f, t.yMax - 30f, 400, 40, 28, Green, NGUIText.Alignment.Left);
		window.Label("BottomTitle", root.transform, "Tổng kết gần nhất", b.xMin + 20f + 200f, b.yMax - 30f, 400, 40, 28, Green, NGUIText.Alignment.Left);
		window.rightTop.height -= 50f;
		window.rightBottom.height -= 50f;
		return window;
	}

	private void BuildContent()
	{
		if (content == null)
		{
			GameObject go = Child("SprkAssistantContent", transform, 0f, 0f);
			UIPanel panel = go.AddComponent<UIPanel>();
			panel.depth = depth;
			content = go.transform;
		}
		Rect l = left;
		Label("ListTitle", content, "Danh sách nhiệm vụ trợ lý", l.xMin + 24f + (l.width - 48f) / 2f, l.yMax - 34f, (int)l.width - 48, 44, 30, Green, NGUIText.Alignment.Left);
		status = Label("Status", content, "", l.center.x, l.yMin + 40f, (int)l.width - 40, 32, 20, SoftInk, NGUIText.Alignment.Left);
		Rect t = rightTop;
		lastRun = Label("LastRun", content, "", t.center.x, t.center.y, (int)t.width - 64, (int)t.height - 40, 21, panelText, NGUIText.Alignment.Left);
		lastRun.pivot = UIWidget.Pivot.Center;
		Rect b = rightBottom;
		summary = Label("Summary", content, "", b.center.x, b.center.y + 40f, (int)b.width - 64, (int)b.height - 110, 19, panelText, NGUIText.Alignment.Left);
		runCaption = Button("Run", "Chạy trợ lý ngay", b.center.x, b.yMin + 40f, (int)Mathf.Min(b.width - 40f, 380f), 60, Green, OnRun);
	}

	private void Render(IDictionary reply)
	{
		SprkAssistant.Last = reply;
		tasks = SprkAssistant.Tasks(reply);
		foreach (Row r in rows)
		{
			if (r.Box != null)
			{
				Destroy(r.Box.transform.parent.gameObject);
			}
		}
		rows.Clear();
		Rect l = left;
		float topY = l.yMax - 80f;
		float rowH = Mathf.Clamp((l.height - 130f) / Mathf.Max(1, tasks.Count), 56f, 92f);
		for (int i = 0; i < tasks.Count; i++)
		{
			SprkAssistant.Task task = tasks[i];
			float y = topY - rowH * (i + 0.5f);
			GameObject row = Child("Task_" + task.Key, content, l.center.x, y);
			Row r = new Row { Task = task };
			r.Box = Surface(Child("Box", row.transform, -l.width / 2f + 52f, 0f), 40, 40, task.Available ? Ink : SoftInk, depth + 2);
			Surface(Child("BoxInner", row.transform, -l.width / 2f + 52f, 0f), 34, 34, new Color(1f, 0.98f, 0.92f), depth + 3);
			r.Fill = Surface(Child("Check", row.transform, -l.width / 2f + 52f, 0f), 24, 24, Green, depth + 4);
			float textX = -l.width / 2f + 92f;
			float textW = l.width - 130f;
			r.Name = Label("Name", row.transform, task.Name, textX + textW / 2f, rowH * 0.18f, (int)textW, (int)(rowH * 0.42f), 26, task.Available ? Ink : SoftInk, NGUIText.Alignment.Left);
			string desc = task.Available ? task.Description : ("Chưa làm được: " + task.Reason);
			if (task.Available && !string.IsNullOrEmpty(task.LastDay))
			{
				desc = desc + " (lần cuối " + task.LastDay + ")";
			}
			r.Description = Label("Desc", row.transform, desc, textX + textW / 2f, -rowH * 0.2f, (int)textW, (int)(rowH * 0.42f), 17, SoftInk, NGUIText.Alignment.Left);
			Surface(Child("Line", row.transform, 0f, -rowH / 2f + 1f), (int)l.width - 40, 2, Line, depth + 1);
			row.AddComponent<BoxCollider>().size = new Vector3(l.width - 30f, rowH - 4f, 1f);
			UIButton button = row.AddComponent<UIButton>();
			button.tweenTarget = null;
			EventDelegate.Add(button.onClick, delegate
			{
				OnToggle(r);
			});
			r.Fill.enabled = task.Checked;
			rows.Add(r);
		}
		string last = SprkAssistant.Text(reply, "LastRunDay");
		StringBuilder sb = new StringBuilder();
		if (string.IsNullOrEmpty(last))
		{
			sb.AppendLine("Chưa chạy lần nào.");
		}
		else
		{
			sb.AppendLine(SprkAssistant.Text(reply, "LastRunTime") + " (giờ server)");
			IDictionary s = reply["Summary"] as IDictionary;
			int done = 0;
			int total = 0;
			if (s?["Tasks"] is IList list)
			{
				foreach (object o in list)
				{
					total++;
					string state = SprkAssistant.Text(o as IDictionary, "Status");
					if (state == "done" || state == "already")
					{
						done++;
					}
				}
			}
			sb.AppendLine("• Hoàn thành " + done + "/" + total + " nhiệm vụ có thưởng");
		}
		sb.Append("Trợ lý tự chạy khi Sư Huynh vào game; vắng tối đa 7 ngày được chạy bù.");
		lastRun.text = sb.ToString();
		summary.text = SprkAssistant.SummaryText(reply["Summary"] as IDictionary, forPopup: false);
	}

	private void Refresh()
	{
		if (ProbeSource != null)
		{
			return;
		}
		SetStatus("Đang tải...");
		busy = true;
		SprkAssistant.Call("get", "", delegate(IDictionary reply)
		{
			busy = false;
			Render(reply);
			SetStatus("Chạm vào một dòng để bật/tắt. Lựa chọn được lưu ngay.");
		}, delegate(string error)
		{
			busy = false;
			SetStatus(error);
		});
	}

	private void OnToggle(Row row)
	{
		if (busy)
		{
			return;
		}
		if (!row.Task.Available)
		{
			SetStatus(row.Task.Reason);
			return;
		}
		row.Task.Checked = !row.Task.Checked;
		row.Fill.enabled = row.Task.Checked;
		Dictionary<string, object> chosen = new Dictionary<string, object>();
		foreach (SprkAssistant.Task t in tasks)
		{
			chosen[t.Key] = t.Checked;
		}
		busy = true;
		SetStatus("Đang lưu...");
		SprkAssistant.Call("save", "&Tasks=" + UnityWebRequest.EscapeURL(Json.Serialize(chosen)), delegate(IDictionary reply)
		{
			busy = false;
			Render(reply);
			SetStatus("Đã lưu lựa chọn: " + row.Task.Name + (row.Task.Checked ? " — bật." : " — tắt."));
		}, delegate(string error)
		{
			busy = false;
			row.Task.Checked = !row.Task.Checked;
			row.Fill.enabled = row.Task.Checked;
			SetStatus("Không lưu được: " + error);
		});
	}

	private void OnRun()
	{
		if (busy)
		{
			return;
		}
		busy = true;
		SetStatus("Trợ lý đang chạy...");
		if (runCaption != null)
		{
			runCaption.text = "Đang chạy...";
		}
		SprkAssistant.Call("run", "", delegate(IDictionary reply)
		{
			busy = false;
			runCaption.text = "Chạy trợ lý ngay";
			Render(reply);
			IDictionary run = reply["RunSummary"] as IDictionary;
			int count = (run?["Tasks"] as IList)?.Count ?? 0;
			if (count == 0)
			{
				SetStatus("Chưa chọn nhiệm vụ nào.");
				return;
			}
			summary.text = SprkAssistant.SummaryText(run, forPopup: false);
			SprkAssistant.ApplyBalances(run);
			SprkAssistant.ApplyMissions(reply);
			string time = SprkAssistant.Text(run, "Time");
			PlayerPrefs.SetString("SprkAssistantShownSummary_" + AccountId(), time);
			PlayerPrefs.Save();
			SetStatus("Đã chạy xong, nhiệm vụ đã cập nhật. Túi đồ cập nhật đầy đủ khi vào lại game.");
		}, delegate(string error)
		{
			busy = false;
			runCaption.text = "Chạy trợ lý ngay";
			SetStatus(error);
		});
	}

	private static string AccountId()
	{
		return GlobalAutoBehaviour<AccountManager>.isValidInstance ? (GlobalAutoBehaviour<AccountManager>.instance.UserManager?.Id ?? 0L).ToString() : "0";
	}

	private void Close()
	{
		UICamera.selectedObject = null;
		gameObject.SetActive(value: false);
	}

	private void Update()
	{
		if (serverTime == null || Time.unscaledTime < nextClock)
		{
			return;
		}
		nextClock = Time.unscaledTime + 1f;
		try
		{
			DateTime now = GlobalAutoBehaviour<AccountManager>.instance.GetCurrentServerLocalTime();
			serverTime.text = "Thời gian server: " + now.ToString("dd/MM/yyyy HH:mm:ss");
		}
		catch
		{
		}
		if (Input.GetKeyDown(KeyCode.Escape))
		{
			Close();
		}
	}

	private void SetStatus(string text)
	{
		if (status != null)
		{
			status.text = text ?? "";
		}
	}

	private GameObject Child(string name, Transform parent, float x, float y)
	{
		GameObject go = new GameObject(name);
		go.layer = gameObject.layer;
		go.transform.SetParent(parent, worldPositionStays: false);
		go.transform.localPosition = new Vector3(x, y, 0f);
		return go;
	}

	private static UITexture Surface(GameObject go, int width, int height, Color color, int depth)
	{
		UITexture tex = go.AddComponent<UITexture>();
		tex.mainTexture = Texture2D.whiteTexture;
		tex.width = width;
		tex.height = height;
		tex.color = color;
		tex.depth = depth;
		return tex;
	}

	private UILabel Label(string name, Transform parent, string text, float x, float y, int width, int height, int size, Color color, NGUIText.Alignment align)
	{
		UILabel label = Child(name, parent, x, y).AddComponent<UILabel>();
		label.bitmapFont = font.bitmapFont;
		label.trueTypeFont = font.trueTypeFont;
		label.fontSize = size;
		label.width = Mathf.Max(width, 10);
		label.height = Mathf.Max(height, 10);
		label.depth = depth + 10;
		label.supportEncoding = false;
		label.overflowMethod = UILabel.Overflow.ShrinkContent;
		label.alignment = align;
		label.effectStyle = UILabel.Effect.None;
		label.color = color;
		label.text = text;
		return label;
	}

	private UILabel Button(string name, string caption, float x, float y, int width, int height, Color color, EventDelegate.Callback onClick)
	{
		Transform parent = content != null ? content : transform;
		GameObject go = Child(name, parent, x, y);
		Surface(go, width, height, color, depth + 5);
		go.AddComponent<BoxCollider>().size = new Vector3(width, height, 1f);
		UIButton button = go.AddComponent<UIButton>();
		button.tweenTarget = go;
		button.hover = color * 1.12f;
		button.pressed = color * 0.8f;
		button.duration = 0.1f;
		EventDelegate.Add(button.onClick, onClick);
		UILabel label = Label("Label", go.transform, caption, 0f, 0f, width - 20, height - 10, 28, Color.white, NGUIText.Alignment.Center);
		label.depth = depth + 12;
		return label;
	}
}
