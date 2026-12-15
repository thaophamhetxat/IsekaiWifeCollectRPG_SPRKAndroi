using System;
using System.Linq;
using System.Text;
using NGame2.NUI;
using NGame2.NUI.NWindow;
using NVespa;
using NVespa.NNGUIExtension;
using UnityEngine;

/// <summary>
/// Giao diện chọn & kiểm tra đường dẫn Data Offline ngay trong màn hình Setting hiện có
/// (`GameOptionWindow`) của game trên Android (Stage H — Việc 3):
/// - Chỉ hiển thị trên Android (`Application.platform == RuntimePlatform.Android`), không ảnh hưởng PC.
/// - Ô nhập đường dẫn data mặc định: `Application.persistentDataPath + "/sprk-client/"`
///   (`/storage/emulated/0/Android/data/com.sprk.hybridprobe/files/sprk-client/`).
/// - Nút Kiểm tra: xác minh thư mục tồn tại, đếm số file bundle Android (`.unity3d`) và liệt kê tên file thiếu nếu có.
/// - Nút Lưu: lưu đường dẫn vào `PlayerPrefs` (`SprkOfflineDataPath`) dùng chung thống nhất với
///   Boot Script (`SprkOfflineBoot`) và AssetBundle Loader (`SprkAndroidDataPath`).
/// </summary>
public sealed class SprkOfflineDataSettings : MonoBehaviour
{
	private static readonly Color AccentColor = new Color(0.4f, 0.79f, 0.84f);

	private GameOptionWindow window;
	private UILabel fontTemplate;
	private GameObject modalRoot;
	private UIInput pathInput;
	private UILabel statusLabel;
	private UILabel defaultHintLabel;

	public static void Setup(GameOptionWindow view)
	{
		if (Application.platform != RuntimePlatform.Android || view == null)
		{
			return;
		}
		SprkOfflineDataSettings component = view.GetComponent<SprkOfflineDataSettings>();
		if (component == null)
		{
			component = view.gameObject.AddComponent<SprkOfflineDataSettings>();
		}
		component.window = view;
		component.fontTemplate = view.EtcInfo.Label_GameVersionNum;
		component.EnsureEntryButtons(view);
		DisableAccountButtons(view);
	}

	/// <summary>Nút tài khoản bị khóa trên APK Offline (Prompt Fix Cài đặt).</summary>
	public static readonly string[] LockedAccountButtons = new string[4] { "Button_Logout", "Button_DeleteAccount", "Button_SwitchAccount", "Button_ChangePassword" };

	private static readonly Color LockedLabelColor = new Color(0.78f, 0.78f, 0.78f);

	/// <summary>
	/// APK Offline chỉ có một tài khoản trên máy: Đăng xuất / Xóa tài khoản / Đổi tài khoản /
	/// Đổi mật khẩu bị khóa. Kiểu khóa của game: `UIHelper.EnableButton(..., grayscaleIfDisable)`
	/// (tắt collider → bấm không có tác dụng, trạng thái Disabled) và xám toàn bộ nút
	/// (nền + chữ). Gọi sau `ArrangeAccountButtons`, mỗi lần tab Khác được dựng lại.
	/// </summary>
	public static int DisableAccountButtons(GameOptionWindow view)
	{
		GameOptionWindow.GameOptionEtc etcInfo = view?.EtcInfo;
		if (etcInfo == null || etcInfo.Button_Logout == null)
		{
			return 0;
		}
		Transform parent = etcInfo.Button_Logout.parent;
		int locked = 0;
		foreach (string name in LockedAccountButtons)
		{
			Transform button = name == "Button_Logout" ? etcInfo.Button_Logout : parent.Find(name);
			if (button == null)
			{
				continue;
			}
			UIButton uiButton = button.GetComponent<UIButton>();
			UIHelper.EnableButton(uiButton, enable: false, grayscaleIfDisable: true);
			foreach (Collider c in button.GetComponentsInChildren<Collider>(includeInactive: true))
			{
				c.enabled = false;
			}
			foreach (UIWidget w in button.GetComponentsInChildren<UIWidget>(includeInactive: true))
			{
				w.SetGrayscaleRecursive(isGrayscale: true);
				if (w is UILabel label)
				{
					label.color = LockedLabelColor;
				}
			}
			locked++;
		}
		return locked;
	}

	/// <summary>Nút còn bấm được (collider bật, UIButton enabled).</summary>
	public static bool IsClickable(Transform button)
	{
		if (button == null || !button.gameObject.activeInHierarchy)
		{
			return false;
		}
		UIButton uiButton = button.GetComponent<UIButton>();
		return uiButton != null && uiButton.isEnabled;
	}

	private void EnsureEntryButtons(GameOptionWindow view)
	{
		if (Application.platform != RuntimePlatform.Android)
		{
			return;
		}
		GameOptionWindow.GameOptionEtc etcInfo = view.EtcInfo;
		if (etcInfo == null || etcInfo.Button_Coupon == null || etcInfo.Button_Logout == null)
		{
			return;
		}

		// Đặt nút "Đường dẫn Data" vào ô trống (-2 * bước cột) trên tab Khác (EtcOption),
		// luôn bật cả ở màn hình Title Login lẫn trong Sảnh (Lobby).
		Transform parent = etcInfo.Button_Logout.parent;
		Transform existing = parent.Find("Button_OfflineDataPath");
		if (existing == null)
		{
			GameObject btnObj = UnityEngine.Object.Instantiate(etcInfo.Button_Coupon.gameObject, parent, worldPositionStays: false);
			btnObj.name = "Button_OfflineDataPath";
			UIWidget couponWidget = etcInfo.Button_Coupon.GetComponent<UIWidget>();
			float step = ((couponWidget != null) ? couponWidget.width : 350) + 24;
			btnObj.transform.localPosition = etcInfo.Button_Logout.localPosition - new Vector3(step * 2f, 0f, 0f);
			StripLocalizers(btnObj);
			UILabel[] labels = btnObj.GetComponentsInChildren<UILabel>(includeInactive: true);
			for (int i = 0; i < labels.Length; i++)
			{
				labels[i].text = "Đường dẫn Data";
			}
			UIButton button = btnObj.GetComponent<UIButton>();
			if (button != null)
			{
				button.onClick.Clear();
				EventDelegate.Add(button.onClick, OpenModal);
			}
			existing = btnObj.transform;
		}
		existing.gameObject.SetActive(value: true);

		// Nút "Sao lưu dữ liệu" (Prompt Hero Info 2): ô trống hàng trên, ngay trên "Đường dẫn Data"
		// (hàng trên: Coupon -3, [trống] -2, Đổi mật khẩu -1, Xóa tài khoản 0).
		Transform backupButton = parent.Find("Button_OfflineBackup");
		if (backupButton == null)
		{
			GameObject btnObj = UnityEngine.Object.Instantiate(etcInfo.Button_Coupon.gameObject, parent, worldPositionStays: false);
			btnObj.name = "Button_OfflineBackup";
			btnObj.transform.localPosition = existing.localPosition + new Vector3(0f, 100f, 0f);
			StripLocalizers(btnObj);
			UILabel[] labels = btnObj.GetComponentsInChildren<UILabel>(includeInactive: true);
			for (int i = 0; i < labels.Length; i++)
			{
				labels[i].text = "Sao lưu dữ liệu";
			}
			UIButton button = btnObj.GetComponent<UIButton>();
			if (button != null)
			{
				button.onClick.Clear();
				EventDelegate.Add(button.onClick, () => SprkOfflineBackupWindow.Open(window, fontTemplate));
			}
			backupButton = btnObj.transform;
		}
		backupButton.gameObject.SetActive(value: true);
	}

	public void OpenModal()
	{
		if (Application.platform != RuntimePlatform.Android)
		{
			return;
		}
		if (modalRoot == null)
		{
			BuildModal();
		}
		if (modalRoot == null)
		{
			return;
		}
		modalRoot.SetActive(value: true);
		pathInput.value = SprkAndroidDataPath.GetConfiguredPath();
		defaultHintLabel.text = "Mặc định: " + SprkAndroidDataPath.GetDefaultPath();
		string resolved = SprkAndroidDataPath.ResolvePatchRoot(pathInput.value);
		SetStatus(
			"Đường dẫn đang dùng: " + pathInput.value + "\nThư mục Patch thực tế: " + resolved + "\nNhấn [Kiểm tra] để quét bundle Android hoặc [Lưu] để lưu vào PlayerPrefs.",
			new Color(0.76f, 0.86f, 0.94f));
	}

	private void OnClickVerify()
	{
		if (Application.platform != RuntimePlatform.Android || pathInput == null)
		{
			return;
		}
		string raw = pathInput.value;
		SprkAndroidDataPath.VerificationReport report = SprkAndroidDataPath.VerifyDirectory(raw);
		if (!report.FolderExists)
		{
			SetStatus(
				"KHÔNG TÌM THẤY THƯ MỤC:\n" + report.InputPath + "\nHãy kiểm tra lại đường dẫn hoặc copy dữ liệu vào thư mục này.",
				new Color(1f, 0.45f, 0.45f));
			return;
		}

		if (report.MissingFiles.Count == 0 && report.FoundBundleCount > 0)
		{
			string countInfo = (report.ExpectedBundleCount > 0)
				? $"{report.FoundBundleCount}/{report.ExpectedBundleCount}"
				: report.FoundBundleCount.ToString();
			SetStatus(
				$"HỢP LỆ — ĐỦ DỮ LIỆU!\nThư mục tồn tại: {report.ResolvedPatchRoot}\nSố bundle Android (.unity3d): {countInfo} file (0 file thiếu).",
				new Color(0.45f, 0.95f, 0.62f));
			return;
		}

		StringBuilder sb = new StringBuilder();
		string bundleSummary = (report.ExpectedBundleCount > 0)
			? $"{report.FoundBundleCount}/{report.ExpectedBundleCount}"
			: report.FoundBundleCount.ToString();
		sb.AppendLine($"Thư mục tồn tại ({report.ResolvedPatchRoot}), đếm được {bundleSummary} bundle (.unity3d).");
		if (report.MissingFiles.Count > 0)
		{
			sb.AppendLine($"Còn thiếu {report.MissingFiles.Count} file/thư mục:");
			int showCount = Mathf.Min(7, report.MissingFiles.Count);
			for (int i = 0; i < showCount; i++)
			{
				sb.AppendLine(" • " + report.MissingFiles[i]);
			}
			if (report.MissingFiles.Count > showCount)
			{
				sb.AppendLine($" ... và {report.MissingFiles.Count - showCount} file khác.");
			}
		}
		else if (report.FoundBundleCount == 0)
		{
			sb.AppendLine("Chưa có file bundle Android (.unity3d) nào trong Assetbundle/.");
		}
		SetStatus(sb.ToString().TrimEnd(), new Color(1f, 0.78f, 0.42f));
	}

	private void OnClickSave()
	{
		if (Application.platform != RuntimePlatform.Android || pathInput == null)
		{
			return;
		}
		string saved = SprkAndroidDataPath.SaveConfiguredPath(pathInput.value);
		pathInput.value = saved;
		string resolved = SprkAndroidDataPath.ResolvePatchRoot(saved);
		SetStatus(
			"ĐÃ LƯU VÀO PLAYERPREFS (" + SprkAndroidDataPath.PrefKey + "):\n" + saved + "\nThư mục Patch áp dụng: " + resolved,
			new Color(0.45f, 0.95f, 0.62f));
	}

	private void OnClickResetDefault()
	{
		if (pathInput != null)
		{
			pathInput.value = SprkAndroidDataPath.GetDefaultPath();
			SetStatus("Đã điền lại đường dẫn mặc định. Nhấn [Lưu] để lưu vào PlayerPrefs.", new Color(0.76f, 0.86f, 0.94f));
		}
	}

	private void OnClickClose()
	{
		if (modalRoot != null)
		{
			UICamera.selectedObject = null;
			modalRoot.SetActive(value: false);
		}
	}

	private void SetStatus(string text, Color color)
	{
		if (statusLabel != null)
		{
			statusLabel.text = text;
			statusLabel.color = color;
		}
	}

	private void BuildModal()
	{
		if (fontTemplate == null && window != null)
		{
			fontTemplate = window.GetComponentsInChildren<UILabel>(includeInactive: true).FirstOrDefault();
		}
		if (fontTemplate == null)
		{
			return;
		}

		modalRoot = CreateChild("OfflineDataPathModal", base.transform, 0f, 0f);
		Camera cam = NGUITools.FindCameraForLayer(base.gameObject.layer);
		if (cam != null)
		{
			Vector3 screenCenter = cam.WorldToScreenPoint(base.transform.position);
			screenCenter.x = (float)Screen.width * 0.5f;
			screenCenter.y = (float)Screen.height * 0.5f;
			modalRoot.transform.localPosition = base.transform.InverseTransformPoint(cam.ScreenToWorldPoint(screenCenter));
		}

		UIPanel panel = modalRoot.AddComponent<UIPanel>();
		panel.depth = 1050;

		GameObject shade = CreateChild("ModalShade", modalRoot.transform, 0f, 0f);
		AddSurface(shade, 4000, 4000, new Color(0f, 0f, 0f, 0.68f), -2);
		shade.AddComponent<BoxCollider>().size = new Vector3(4000f, 4000f, 1f);

		AddSurface(CreateChild("Border", modalRoot.transform, 0f, 0f), 966, 626, new Color(0.24f, 0.36f, 0.46f, 0.98f), -1);
		AddSurface(CreateChild("Background", modalRoot.transform, 0f, 0f), 960, 620, new Color(0.035f, 0.055f, 0.09f, 0.98f), 0);

		UILabel title = AddLabel("Title", modalRoot.transform, "Đường Dẫn Data Offline (Android)", 0f, 258f, 880, 48, 34);
		title.alignment = NGUIText.Alignment.Center;
		AddSurface(CreateChild("Accent", modalRoot.transform, 0f, 224f), 96, 4, AccentColor, 1);

		defaultHintLabel = AddLabel(
			"DefaultHint",
			modalRoot.transform,
			"Mặc định: " + SprkAndroidDataPath.GetDefaultPath(),
			0f,
			190f,
			880,
			30,
			20);
		defaultHintLabel.alignment = NGUIText.Alignment.Left;
		defaultHintLabel.color = new Color(0.63f, 0.75f, 0.85f);

		UILabel inputCaption = AddLabel("InputCaption", modalRoot.transform, "Thư mục chứa dữ liệu game (Assetbundle / TableData):", 0f, 152f, 880, 28, 21);
		inputCaption.alignment = NGUIText.Alignment.Left;
		inputCaption.color = new Color(0.82f, 0.89f, 0.95f);

		UITexture inputFrame = AddSurface(CreateChild("InputFrame", modalRoot.transform, 0f, 102f), 884, 68, new Color(0.22f, 0.32f, 0.42f), 8);
		GameObject inputBox = CreateChild("PathInput", modalRoot.transform, 0f, 102f);
		AddSurface(inputBox, 880, 64, new Color(0.07f, 0.1f, 0.16f), 9);
		inputBox.AddComponent<BoxCollider>().size = new Vector3(880f, 64f, 1f);

		UILabel inputLabel = AddLabel("Value", inputBox.transform, "", 0f, 0f, 852, 50, 23);
		inputLabel.alignment = NGUIText.Alignment.Left;

		pathInput = inputBox.AddComponent<UIInput>();
		pathInput.label = inputLabel;
		pathInput.characterLimit = 512;
		pathInput.inputType = UIInput.InputType.Standard;
		pathInput.onReturnKey = UIInput.OnReturnKey.Submit;
		pathInput.selectAllTextOnFocus = false;
		pathInput.validation = UIInput.Validation.None;
		pathInput.caretColor = AccentColor;
		pathInput.selectionColor = new Color(0.2f, 0.48f, 0.6f, 0.5f);
		pathInput.value = SprkAndroidDataPath.GetConfiguredPath();
		EventDelegate.Add(pathInput.onFocusIn, delegate { inputFrame.color = AccentColor; });
		EventDelegate.Add(pathInput.onFocusOut, delegate { inputFrame.color = new Color(0.22f, 0.32f, 0.42f); });

		AddButton("BtnVerify", "Kiểm tra", -300f, 22f, 260, 56, primary: false, OnClickVerify);
		AddButton("BtnSave", "Lưu", 0f, 22f, 260, 56, primary: true, OnClickSave);
		AddButton("BtnDefault", "Mặc định", 300f, 22f, 260, 56, primary: false, OnClickResetDefault);

		AddSurface(CreateChild("StatusBox", modalRoot.transform, 0f, -118f), 884, 184, new Color(0.055f, 0.085f, 0.13f, 1f), 5);
		statusLabel = AddLabel("StatusLabel", modalRoot.transform, "", 0f, -118f, 856, 168, 21);
		statusLabel.alignment = NGUIText.Alignment.Left;
		statusLabel.overflowMethod = UILabel.Overflow.ShrinkContent;

		AddButton("BtnClose", "Đóng", 0f, -252f, 280, 54, primary: false, OnClickClose);
	}

	private GameObject CreateChild(string objName, Transform parent, float x, float y)
	{
		GameObject go = new GameObject(objName);
		go.layer = base.gameObject.layer;
		go.transform.SetParent(parent, worldPositionStays: false);
		go.transform.localPosition = new Vector3(x, y, 0f);
		return go;
	}

	private UITexture AddSurface(GameObject go, int width, int height, Color color, int depth)
	{
		UITexture tex = go.AddComponent<UITexture>();
		tex.mainTexture = Texture2D.whiteTexture;
		tex.width = width;
		tex.height = height;
		tex.color = color;
		tex.depth = depth;
		return tex;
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
		label.text = text;
		label.color = Color.white;
		return label;
	}

	private UIButton AddButton(string objName, string caption, float x, float y, int width, int height, bool primary, EventDelegate.Callback onClick)
	{
		GameObject go = CreateChild(objName, modalRoot.transform, x, y);
		AddSurface(go, width, height, primary ? new Color(0.14f, 0.42f, 0.50f) : new Color(0.11f, 0.18f, 0.26f), 14);
		go.AddComponent<BoxCollider>().size = new Vector3(width, height, 1f);
		UIButton btn = go.AddComponent<UIButton>();
		btn.tweenTarget = go;
		btn.hover = primary ? new Color(0.20f, 0.55f, 0.62f) : new Color(0.18f, 0.28f, 0.38f);
		btn.pressed = primary ? new Color(0.09f, 0.28f, 0.35f) : new Color(0.07f, 0.12f, 0.18f);
		btn.disabledColor = new Color(0.08f, 0.12f, 0.17f);
		btn.duration = 0.12f;
		EventDelegate.Add(btn.onClick, onClick);
		UILabel label = AddLabel("Label", go.transform, caption, 0f, 0f, width - 20, height - 10, 24);
		label.depth = 18;
		return btn;
	}

	private static void StripLocalizers(GameObject root)
	{
		UILocalize[] locs = root.GetComponentsInChildren<UILocalize>(includeInactive: true);
		foreach (UILocalize l in locs)
		{
			l.enabled = false;
			UnityEngine.Object.Destroy(l);
		}
		UILocalizeEx[] locExs = root.GetComponentsInChildren<UILocalizeEx>(includeInactive: true);
		foreach (UILocalizeEx lx in locExs)
		{
			lx.enabled = false;
			UnityEngine.Object.Destroy(lx);
		}
	}
}
