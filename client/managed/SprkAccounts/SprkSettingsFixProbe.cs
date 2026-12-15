using System;
using System.Linq;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NGameAsset;
using NShared;
using NVespa;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Login-screen fixture for the settings fixes on the offline APK (client automation
/// "settings-fix-probe", profile "settings-fix-*"):
/// - "buttons" / "buttons-show": the Etc tab of `GameOptionWindow` from its prefab, SPRK account
///   buttons added, then <see cref="SprkOfflineDataSettings.DisableAccountButtons"/>; checks the
///   four account buttons are greyed and not clickable and the others still work.
/// - "backup" / "backup-show": the backup window with a fake bridge listing 1 manual + 2 automatic backups.
/// - "open-settings", then "live-buttons" / "live-backup": the same on the real settings window
///   opened from the Login screen's Settings button (for screenshots).
/// </summary>
public static class SprkSettingsFixProbe
{
	private const string ApiDomainKey = "SPRK_OFFLINE_BACKUP_API";

	private static GameObject shown;

	public static string Run(string mode)
	{
		if (mode == "open-settings")
		{
			LoginManagement manager = SceneAutoBehaviour<LoginManagement>.instance;
			LoginAccountInfo info = manager.GetInstance<LoginAccountInfo>();
			UIButton settingsButton = info.LanguageButtonRoot.GetComponentInChildren<UIButton>(includeInactive: true);
			EventDelegate.Execute(settingsButton.onClick);
			return "settings clicked";
		}
		if (mode == "live-buttons" || mode == "live-backup")
		{
			GameOptionWindow live = SceneAutoBehaviour<LoginManagement>.instance.GetInstance<GameOptionWindow>();
			Check(live != null && live.IsOpen(), "run open-settings first");
			foreach (GameOptionWindow.TabUIInfo tab in live.MainTabs)
			{
				if (tab.GameOptionTab == GameOptionTab.Etc && tab.Toggle != null)
				{
					tab.Toggle.value = true;
				}
			}
			live.OnToggleMainTab();
			if (mode == "live-backup")
			{
				return Backup(live);
			}
			// The Login screen hides the lobby-only buttons: show them for the preview.
			SprkAccounts.CleanSettings(live);
			Transform row = live.EtcInfo.Button_Logout.parent;
			foreach (string name in SprkOfflineDataSettings.LockedAccountButtons.Concat(new string[2] { "Button_Coupon", "Button_ChangeLanguage" }))
			{
				Transform t = name == "Button_Logout" ? live.EtcInfo.Button_Logout : (name == "Button_Coupon" ? live.EtcInfo.Button_Coupon : row.Find(name));
				if (t != null)
				{
					t.gameObject.SetActive(true);
				}
			}
			return Buttons(live, rebuild: false);
		}
		if (shown != null)
		{
			UnityEngine.Object.DestroyImmediate(shown);
			shown = null;
		}
		GameOptionWindow view = ShowSettings();
		try
		{
			string result = mode != null && mode.StartsWith("backup") ? Backup(view) : Buttons(view);
			if (mode == null || !mode.EndsWith("-show"))
			{
				UnityEngine.Object.DestroyImmediate(shown);
				shown = null;
			}
			return result;
		}
		catch
		{
			UnityEngine.Object.DestroyImmediate(shown);
			shown = null;
			throw;
		}
	}

	private static string Buttons(GameOptionWindow view, bool rebuild = true)
	{
		if (rebuild)
		{
			SprkAccounts.CleanSettings(view);
		}
		Transform parent = view.EtcInfo.Button_Logout.parent;
		int locked = SprkOfflineDataSettings.DisableAccountButtons(view);
		Check(locked == 4, "locked " + locked + " account buttons");
		// The tab is rebuilt on every open: lock again, nothing duplicated.
		if (rebuild)
		{
			SprkAccounts.CleanSettings(view);
		}
		locked = SprkOfflineDataSettings.DisableAccountButtons(view);
		Check(locked == 4, "locked after rebuild " + locked);
		foreach (string name in SprkOfflineDataSettings.LockedAccountButtons)
		{
			Check(parent.Cast<Transform>().Count(t => t.name == name) == 1, name + " exists once");
			Transform button = parent.Find(name);
			Check(!SprkOfflineDataSettings.IsClickable(button), name + " still clickable");
			Check(button.GetComponentsInChildren<Collider>(includeInactive: true).All(c => !c.enabled), name + " collider on");
			Check(button.GetComponentsInChildren<UIWidget>(includeInactive: true).All(w => w.isGrayscale), name + " not grey");
		}
		Check(SprkOfflineDataSettings.IsClickable(view.EtcInfo.Button_Coupon), "coupon button locked");
		Transform language = parent.Find("Button_ChangeLanguage");
		Check(language == null || SprkOfflineDataSettings.IsClickable(language), "language button locked");
		return "PASS: 4 account buttons greyed and not clickable; coupon/language still clickable";
	}

	private static string Backup(GameOptionWindow view)
	{
		DateTime now = DateTime.Now;
		string Line(string kind, DateTime t, long size) => "kr-" + kind + "-" + t.ToString("yyyyMMdd-HHmmss") + "-v2026.12.15-m5.db|" + kind + "|" + t.ToString("yyyyMMddHHmmss") + "|" + size + "|2026.12.15|5";
		string list = string.Join("\n", new string[3]
		{
			Line("manual", now.AddMinutes(-5), 53057536),
			Line("auto", now.AddMinutes(-7), 53477376),
			Line("prerestore", now.AddHours(-2), 53477376),
		});
		object previous = AppDomain.CurrentDomain.GetData(ApiDomainKey);
		AppDomain.CurrentDomain.SetData(ApiDomainKey, new Func<string, string, string>((command, arg) =>
		{
			switch (command)
			{
				case "list": return list;
				case "event": return "Đã sao lưu tay lúc " + now.AddMinutes(-5).ToString("HH:mm:ss dd/MM/yyyy");
				case "pending": return string.Empty;
				default: return "ERR|probe";
			}
		}));
		try
		{
			SprkOfflineBackupWindow.Open(view, view.EtcInfo.Label_GameVersionNum);
			Transform modal = view.transform.Find("OfflineBackupModal");
			Check(modal != null && modal.gameObject.activeSelf, "backup window open");
			foreach (UIPanel p in modal.GetComponentsInChildren<UIPanel>(includeInactive: true))
			{
				p.alpha = 1f;
			}
			int rows = Enumerable.Range(0, 10).Count(i => modal.Find("Row" + i) != null);
			int visible = Enumerable.Range(0, 10).Count(i => modal.Find("Row" + i) != null && modal.Find("Row" + i).gameObject.activeSelf);
			Check(rows == 3 && visible == 3, "rows " + visible + "/" + rows);
			Check(modal.Find("BtnPrev") == null && modal.Find("BtnNext") == null, "paging buttons still there");
			string kinds = string.Join(",", Enumerable.Range(0, 3).Select(i => modal.Find("Row" + i + "/Kind").GetComponent<UILabel>().text).ToArray());
			Check(kinds == "Tay,Tự động,Tự động", "kinds " + kinds);
			return "PASS: backup window rows=" + visible + " kinds=" + kinds;
		}
		finally
		{
			AppDomain.CurrentDomain.SetData(ApiDomainKey, previous);
		}
	}

	private static GameOptionWindow ShowSettings()
	{
		UIRoot root = UnityEngine.Object.FindObjectOfType<UIRoot>();
		shown = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>(GameOptionWindow.PrefabPath), root.transform, worldPositionStays: false);
		shown.SetActive(true);
		foreach (UIPanel p in shown.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.depth += 500;
			p.alpha = 1f;
		}
		bool downloaded = Define.PatchDownloaded;
		Define.PatchDownloaded = true;
		try
		{
			foreach (AtlasAssignerBase a in shown.GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
			{
				a.Assign();
			}
		}
		finally
		{
			Define.PatchDownloaded = downloaded;
		}
		GameOptionWindow view = shown.GetComponent<GameOptionWindow>();
		Check(view != null, "GameOptionWindow prefab");
		foreach (GameOptionWindow.TabUIInfo tab in view.MainTabs)
		{
			if (tab.WidgetRoot != null)
			{
				tab.WidgetRoot.gameObject.SetActive(tab.GameOptionTab == GameOptionTab.Etc);
			}
		}
		return view;
	}

	private static void Check(bool value, string message)
	{
		if (!value)
		{
			throw new Exception("SettingsFix: " + message);
		}
	}
}
