using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using NGame2.NUI.NWindow;
using NVespa;
using NVespa.NNGUIExtension;
using NVespa.NUtil;
using UnityEngine;

/// <summary>
/// Cửa sổ "Sao lưu dữ liệu" của APK Offline (Prompt Hero Info 2), mở từ nút cạnh "Đường dẫn Data"
/// trong tab Khác của `GameOptionWindow`.
///
/// - Dựng bằng kit UI của game: khung/ô dùng sprite có sẵn của `GameOptionWindow`, nút nhân bản từ
///   `Button_Coupon`, tiêu đề `FontSelector.ReferenceBoldFont` vàng gradient viền `Outline8`,
///   xác nhận bằng `MessagePopup` của game.
/// - Không mở DB trực tiếp: mọi thao tác đi qua bridge `AppDomain` "SPRK_OFFLINE_BACKUP_API" do
///   bootstrap APK cung cấp (sao lưu tay = `VACUUM INTO` trên pool ghi của server Rust).
/// - Khôi phục chỉ đặt lịch; dữ liệu được thay ở lần mở game sau, sau khi tự sao lưu bản hiện tại.
/// </summary>
public sealed class SprkOfflineBackupWindow : MonoBehaviour
{
	private const string ApiDomainKey = "SPRK_OFFLINE_BACKUP_API";
	private const string Title = "Sao lưu dữ liệu";
	private const int RowsPerPage = 6;

	private static readonly Color GoldTop = new Color(1f, 0.933f, 0.471f);     // #FFEE78
	private static readonly Color GoldBottom = new Color(1f, 0.659f, 0f);      // #FFA800
	private static readonly Color BodyColor = new Color(0.93f, 0.9f, 0.82f);
	private static readonly Color DimColor = new Color(0.72f, 0.7f, 0.64f);

	private sealed class BackupInfo
	{
		public string FileName;
		public string Kind;
		public DateTime Time;
		public long Size;
		public string ApkVersion;
		public string Migration;
	}

	private GameOptionWindow window;
	private UILabel fontTemplate;
	private GameObject modalRoot;
	private UILabel statusLabel;
	private UILabel pendingLabel;
	private UILabel pageLabel;
	private GameObject cancelPendingButton;
	private readonly List<GameObject> rows = new List<GameObject>();
	private List<BackupInfo> backups = new List<BackupInfo>();
	private int page;
	private bool closedByUser;
	private bool busy;

	public static void Open(GameOptionWindow view, UILabel fontTemplate)
	{
		if (view == null)
		{
			return;
		}
		SprkOfflineBackupWindow component = view.GetComponent<SprkOfflineBackupWindow>();
		if (component == null)
		{
			component = view.gameObject.AddComponent<SprkOfflineBackupWindow>();
		}
		component.window = view;
		component.fontTemplate = fontTemplate ?? view.EtcInfo?.Label_GameVersionNum;
		component.Show();
	}

	private static string Call(string command, string arg = null)
	{
		Func<string, string, string> api = AppDomain.CurrentDomain.GetData(ApiDomainKey) as Func<string, string, string>;
		if (api == null)
		{
			return "ERR|Bản APK này chưa hỗ trợ sao lưu";
		}
		try
		{
			return api(command, arg) ?? string.Empty;
		}
		catch (Exception e)
		{
			return "ERR|" + e.Message;
		}
	}

	private void Show()
	{
		if (modalRoot == null)
		{
			Build();
		}
		if (modalRoot == null)
		{
			return;
		}
		closedByUser = false;
		modalRoot.SetActive(value: true);
		Refresh(resetPage: true);
		string lastEvent = Call("event");
		SetStatus(string.IsNullOrEmpty(lastEvent) || lastEvent.StartsWith("ERR|") ? "Chọn [Sao lưu ngay] để tạo bản sao lưu tay." : lastEvent);
	}

	// ------------------------------------------------------------------
	// Dữ liệu
	// ------------------------------------------------------------------

	private void Refresh(bool resetPage)
	{
		backups = ParseList(Call("list"));
		int pages = Mathf.Max(1, (backups.Count + RowsPerPage - 1) / RowsPerPage);
		page = resetPage ? 0 : Mathf.Clamp(page, 0, pages - 1);
		for (int i = 0; i < rows.Count; i++)
		{
			int index = page * RowsPerPage + i;
			FillRow(rows[i], index < backups.Count ? backups[index] : null);
		}
		pageLabel.text = backups.Count == 0 ? "Chưa có bản sao lưu" : $"Trang {page + 1}/{pages} · {backups.Count} bản";

		string pending = Call("pending");
		bool hasPending = !string.IsNullOrEmpty(pending) && !pending.StartsWith("ERR|");
		BackupInfo pendingInfo = hasPending ? backups.FirstOrDefault(b => b.FileName == pending) : null;
		pendingLabel.text = hasPending
			? "Đã hẹn khôi phục bản " + (pendingInfo != null ? Describe(pendingInfo) : pending) + ". Thoát hẳn game rồi mở lại để áp dụng."
			: string.Empty;
		cancelPendingButton.SetActive(hasPending);
	}

	private static List<BackupInfo> ParseList(string raw)
	{
		var list = new List<BackupInfo>();
		if (string.IsNullOrEmpty(raw) || raw.StartsWith("ERR|"))
		{
			return list;
		}
		foreach (string line in raw.Split('\n'))
		{
			string[] p = line.Split('|');
			if (p.Length < 6 || !DateTime.TryParseExact(p[2], "yyyyMMddHHmmss", CultureInfo.InvariantCulture, DateTimeStyles.None, out DateTime time))
			{
				continue;
			}
			long.TryParse(p[3], NumberStyles.Integer, CultureInfo.InvariantCulture, out long size);
			list.Add(new BackupInfo { FileName = p[0], Kind = p[1], Time = time, Size = size, ApkVersion = p[4], Migration = p[5] });
		}
		return list;
	}

	private static string KindText(string kind)
	{
		switch (kind)
		{
			case "auto": return "Tự động";
			case "manual": return "Tay";
			case "prerestore": return "Trước khôi phục";
			default: return kind;
		}
	}

	private static string SizeText(long bytes)
	{
		return (bytes / 1048576.0).ToString("0.0", CultureInfo.InvariantCulture).Replace('.', ',') + " MB";
	}

	private static string Describe(BackupInfo b)
	{
		return b.Time.ToString("HH:mm:ss dd/MM/yyyy", CultureInfo.InvariantCulture) + " (" + KindText(b.Kind) + ")";
	}

	// ------------------------------------------------------------------
	// Hành động
	// ------------------------------------------------------------------

	private void OnClickBackup()
	{
		if (busy)
		{
			return;
		}
		StartCoroutine(BackupRoutine());
	}

	private IEnumerator BackupRoutine()
	{
		busy = true;
		SetStatus("Đang sao lưu dữ liệu…");
		yield return null;
		yield return null;
		string result = Call("backup");
		busy = false;
		string[] p = result.Split('|');
		if (p.Length >= 4 && p[0] == "OK")
		{
			long.TryParse(p[2], NumberStyles.Integer, CultureInfo.InvariantCulture, out long size);
			DateTime.TryParseExact(p[3], "yyyyMMddHHmmss", CultureInfo.InvariantCulture, DateTimeStyles.None, out DateTime time);
			string message = "Đã sao lưu dữ liệu lúc " + time.ToString("HH:mm:ss dd/MM/yyyy", CultureInfo.InvariantCulture) + "\nDung lượng: " + SizeText(size);
			Refresh(resetPage: true);
			SetStatus(message.Replace('\n', ' '));
			ShowPopup(message, null);
		}
		else
		{
			string reason = p.Length >= 2 ? p[1] : result;
			SetStatus("Sao lưu thất bại: " + reason);
			ShowPopup("Sao lưu thất bại.\n" + reason, null);
		}
	}

	private void OnClickRestore(BackupInfo backup)
	{
		if (busy || backup == null)
		{
			return;
		}
		string message = "Thay toàn bộ dữ liệu hiện tại bằng bản sao lưu lúc " + Describe(backup) + "?\n"
			+ "Dữ liệu hiện tại sẽ được tự sao lưu (Trước khôi phục) trước khi ghi đè.\n"
			+ "Việc khôi phục chỉ thực hiện khi mở lại game.";
		ShowPopup(message, () => StageRestore(backup), confirm: true);
	}

	private void StageRestore(BackupInfo backup)
	{
		string result = Call("restore", backup.FileName);
		if (result != "OK")
		{
			string reason = result.StartsWith("ERR|") ? result.Substring(4) : result;
			SetStatus("Không hẹn được khôi phục: " + reason);
			ShowPopup("Không hẹn được khôi phục.\n" + reason, null);
			return;
		}
		Refresh(resetPage: false);
		SetStatus("Đã hẹn khôi phục bản " + Describe(backup) + ".");
		// Không chạy tiếp trên DB sắp thay: yêu cầu thoát hẳn game.
		ShowPopup(
			"Đã hẹn khôi phục bản " + Describe(backup) + ".\nCần thoát hẳn game và mở lại để khôi phục.\nChọn Đồng ý để thoát game ngay.",
			QuitGame,
			confirm: true);
	}

	private void OnClickCancelPending()
	{
		Call("cancel");
		Refresh(resetPage: false);
		SetStatus("Đã hủy lịch khôi phục. Dữ liệu hiện tại giữ nguyên.");
	}

	private static void QuitGame()
	{
		// `OnApplicationQuit` → `stop_server` dừng server, checkpoint WAL và đóng DB.
		Application.Quit();
	}

	private void OnClickPrev()
	{
		if (page > 0)
		{
			page--;
			Refresh(resetPage: false);
		}
	}

	private void OnClickNext()
	{
		if ((page + 1) * RowsPerPage < backups.Count)
		{
			page++;
			Refresh(resetPage: false);
		}
	}

	private void OnClickClose()
	{
		closedByUser = true;
		UICamera.selectedObject = null;
		if (modalRoot != null)
		{
			modalRoot.SetActive(value: false);
		}
	}

	/// <summary>Ẩn cửa sổ trong lúc `MessagePopup` của game mở (tránh panel che popup), hiện lại khi popup đóng.</summary>
	private void ShowPopup(string message, Action onYes, bool confirm = false)
	{
		modalRoot.SetActive(value: false);
		if (confirm)
		{
			MessagePopup.Open(Title, message, () => onYes?.Invoke(), () => { });
		}
		else
		{
			MessagePopup.Open(Title, message, () => onYes?.Invoke());
		}
		StartCoroutine(ReshowAfterPopup());
	}

	private IEnumerator ReshowAfterPopup()
	{
		float waited = 0f;
		while (!PopupOpen() && waited < 2f)
		{
			waited += Time.unscaledDeltaTime;
			yield return null;
		}
		while (PopupOpen())
		{
			yield return null;
		}
		yield return null;
		if (!closedByUser && modalRoot != null && window != null && window.gameObject.activeInHierarchy)
		{
			modalRoot.SetActive(value: true);
			Refresh(resetPage: false);
		}
	}

	private static bool PopupOpen()
	{
		MessagePopup popup = UnityEngine.Object.FindObjectOfType<MessagePopup>();
		return popup != null && popup.gameObject.activeInHierarchy;
	}

	private void SetStatus(string text)
	{
		if (statusLabel != null)
		{
			statusLabel.text = text ?? string.Empty;
		}
	}

	// ------------------------------------------------------------------
	// Dựng giao diện bằng kit của game
	// ------------------------------------------------------------------

	private UISprite frameKit;
	private UISprite rowKit;

	private void Build()
	{
		if (fontTemplate == null && window != null)
		{
			fontTemplate = window.GetComponentsInChildren<UILabel>(includeInactive: true).FirstOrDefault();
		}
		if (fontTemplate == null || window.EtcInfo?.Button_Coupon == null)
		{
			return;
		}
		FindKitSprites();

		modalRoot = CreateChild("OfflineBackupModal", base.transform, 0f, 0f);
		Camera cam = NGUITools.FindCameraForLayer(base.gameObject.layer);
		if (cam != null)
		{
			Vector3 screenCenter = new Vector3(Screen.width * 0.5f, Screen.height * 0.5f, cam.WorldToScreenPoint(base.transform.position).z);
			modalRoot.transform.localPosition = base.transform.InverseTransformPoint(cam.ScreenToWorldPoint(screenCenter));
		}
		UIPanel panel = modalRoot.AddComponent<UIPanel>();
		panel.depth = 1060;

		GameObject shade = CreateChild("Shade", modalRoot.transform, 0f, 0f);
		UITexture shadeTex = shade.AddComponent<UITexture>();
		shadeTex.mainTexture = Texture2D.whiteTexture;
		shadeTex.width = 4000;
		shadeTex.height = 4000;
		shadeTex.color = new Color(0f, 0f, 0f, 0.7f);
		shadeTex.depth = -2;
		shade.AddComponent<BoxCollider>().size = new Vector3(4000f, 4000f, 1f);

		AddKitSprite("Frame", modalRoot.transform, frameKit, 0f, 0f, 1180, 760, 0);

		UILabel title = AddLabel("Title", modalRoot.transform, Title.ToUpperInvariant(), 0f, 330f, 1000, 56, 40);
		StyleGold(title);

		statusLabel = AddLabel("Status", modalRoot.transform, string.Empty, 0f, 272f, 1080, 52, 22);
		statusLabel.color = DimColor;
		statusLabel.overflowMethod = UILabel.Overflow.ShrinkContent;

		for (int i = 0; i < RowsPerPage; i++)
		{
			rows.Add(BuildRow(i, 196f - i * 78f));
		}

		AddGameButton("BtnPrev", "◀", -470f, -262f, 0.42f, OnClickPrev);
		pageLabel = AddLabel("Page", modalRoot.transform, string.Empty, -300f, -262f, 260, 40, 22);
		pageLabel.color = DimColor;
		AddGameButton("BtnNext", "▶", -130f, -262f, 0.42f, OnClickNext);

		pendingLabel = AddLabel("Pending", modalRoot.transform, string.Empty, 170f, -262f, 560, 56, 20);
		pendingLabel.color = GoldTop;
		pendingLabel.alignment = NGUIText.Alignment.Left;
		pendingLabel.overflowMethod = UILabel.Overflow.ShrinkContent;

		AddGameButton("BtnBackupNow", "Sao lưu ngay", -200f, -334f, 0.8f, OnClickBackup);
		cancelPendingButton = AddGameButton("BtnCancelPending", "Hủy hẹn khôi phục", 120f, -334f, 0.8f, OnClickCancelPending).gameObject;
		AddGameButton("BtnClose", "Đóng", 420f, -334f, 0.6f, OnClickClose);
	}

	private GameObject BuildRow(int index, float y)
	{
		GameObject row = CreateChild("Row" + index, modalRoot.transform, 0f, y);
		AddKitSprite("Back", row.transform, rowKit ?? frameKit, 0f, 0f, 1080, 70, 2);
		UILabel time = AddLabel("Time", row.transform, string.Empty, -330f, 12f, 380, 34, 24);
		time.alignment = NGUIText.Alignment.Left;
		UILabel meta = AddLabel("Meta", row.transform, string.Empty, -330f, -18f, 380, 26, 18);
		meta.alignment = NGUIText.Alignment.Left;
		meta.color = DimColor;
		UILabel kind = AddLabel("Kind", row.transform, string.Empty, 60f, 0f, 220, 34, 22);
		UILabel size = AddLabel("Size", row.transform, string.Empty, 250f, 0f, 150, 34, 22);
		AddGameButton("BtnRestore", "Khôi phục", 430f, 0f, 0.5f, null, row.transform);
		return row;
	}

	private void FillRow(GameObject row, BackupInfo b)
	{
		row.SetActive(b != null);
		if (b == null)
		{
			return;
		}
		Transform t = row.transform;
		t.Find("Time").GetComponent<UILabel>().text = b.Time.ToString("HH:mm:ss  dd/MM/yyyy", CultureInfo.InvariantCulture);
		t.Find("Meta").GetComponent<UILabel>().text = "APK " + b.ApkVersion + " · DB m" + b.Migration;
		UILabel kind = t.Find("Kind").GetComponent<UILabel>();
		kind.text = KindText(b.Kind);
		kind.color = b.Kind == "manual" ? GoldTop : BodyColor;
		t.Find("Size").GetComponent<UILabel>().text = SizeText(b.Size);
		UIButton restore = t.Find("BtnRestore").GetComponent<UIButton>();
		restore.onClick.Clear();
		EventDelegate.Add(restore.onClick, () => OnClickRestore(b));
	}

	/// <summary>Lấy sprite khung từ chính `GameOptionWindow` (kit của game), không tự vẽ kit mới.</summary>
	private void FindKitSprites()
	{
		List<UISprite> sliced = window.GetComponentsInChildren<UISprite>(includeInactive: true)
			.Where(s => s != null && s.atlas != null && !string.IsNullOrEmpty(s.spriteName) && s.type == UIBasicSprite.Type.Sliced)
			.ToList();
		frameKit = sliced.OrderByDescending(s => (long)s.width * s.height).FirstOrDefault();
		rowKit = sliced
			.Where(s => frameKit == null || s.spriteName != frameKit.spriteName)
			.Where(s => s.width >= 300 && s.height >= 40 && s.height <= 220)
			.OrderByDescending(s => s.width)
			.FirstOrDefault();
	}

	private void AddKitSprite(string objName, Transform parent, UISprite kit, float x, float y, int width, int height, int depth)
	{
		GameObject go = CreateChild(objName, parent, x, y);
		if (kit != null)
		{
			UISprite sprite = go.AddComponent<UISprite>();
			sprite.atlas = kit.atlas;
			sprite.spriteName = kit.spriteName;
			sprite.type = UIBasicSprite.Type.Sliced;
			sprite.color = kit.color;
			sprite.width = width;
			sprite.height = height;
			sprite.depth = depth;
			return;
		}
		UITexture tex = go.AddComponent<UITexture>();
		tex.mainTexture = Texture2D.whiteTexture;
		tex.color = new Color(0.08f, 0.07f, 0.06f, 0.96f);
		tex.width = width;
		tex.height = height;
		tex.depth = depth;
	}

	/// <summary>Nút của game: nhân bản `Button_Coupon` (sprite, hiệu ứng bấm, collider sẵn có).</summary>
	private UIButton AddGameButton(string objName, string caption, float x, float y, float scale, EventDelegate.Callback onClick, Transform parent = null)
	{
		Transform template = window.EtcInfo.Button_Coupon;
		GameObject go = UnityEngine.Object.Instantiate(template.gameObject, parent ?? modalRoot.transform, worldPositionStays: false);
		go.name = objName;
		go.SetActive(value: true);
		go.transform.localPosition = new Vector3(x, y, 0f);
		go.transform.localScale = new Vector3(scale, scale, 1f);
		StripLocalizers(go);
		foreach (UIWidget w in go.GetComponentsInChildren<UIWidget>(includeInactive: true))
		{
			w.depth += 20;
		}
		UILabel[] labels = go.GetComponentsInChildren<UILabel>(includeInactive: true);
		for (int i = 0; i < labels.Length; i++)
		{
			labels[i].text = caption;
		}
		UIButton button = go.GetComponent<UIButton>();
		if (button != null)
		{
			button.onClick.Clear();
			if (onClick != null)
			{
				EventDelegate.Add(button.onClick, onClick);
			}
		}
		return button;
	}

	private GameObject CreateChild(string objName, Transform parent, float x, float y)
	{
		GameObject go = new GameObject(objName);
		go.layer = base.gameObject.layer;
		go.transform.SetParent(parent, worldPositionStays: false);
		go.transform.localPosition = new Vector3(x, y, 0f);
		return go;
	}

	private UILabel AddLabel(string objName, Transform parent, string text, float x, float y, int width, int height, int fontSize)
	{
		UILabel label = CreateChild(objName, parent, x, y).AddComponent<UILabel>();
		label.bitmapFont = fontTemplate.bitmapFont;
		label.trueTypeFont = fontTemplate.trueTypeFont;
		label.fontSize = fontSize;
		label.width = width;
		label.height = height;
		label.depth = 15;
		label.supportEncoding = false;
		label.overflowMethod = UILabel.Overflow.ShrinkContent;
		label.alignment = NGUIText.Alignment.Center;
		label.color = BodyColor;
		label.text = text;
		return label;
	}

	private static void StyleGold(UILabel label)
	{
		FontSelector fonts = FontSelector.instance;
		if (fonts != null && fonts.ReferenceBoldFont != null)
		{
			label.bitmapFont = fonts.ReferenceBoldFont;
		}
		label.color = Color.white;
		label.applyGradient = true;
		label.gradientTop = GoldTop;
		label.gradientBottom = GoldBottom;
		label.effectStyle = UILabel.Effect.Outline8;
		label.effectColor = Color.black;
	}

	private static void StripLocalizers(GameObject root)
	{
		foreach (UILocalize l in root.GetComponentsInChildren<UILocalize>(includeInactive: true))
		{
			l.enabled = false;
			UnityEngine.Object.Destroy(l);
		}
		foreach (UILocalizeEx lx in root.GetComponentsInChildren<UILocalizeEx>(includeInactive: true))
		{
			lx.enabled = false;
			UnityEngine.Object.Destroy(lx);
		}
	}
}
