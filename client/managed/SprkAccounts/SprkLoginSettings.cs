using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using NClientData;
using NGame2.NLogin;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NManager;
using NGame2.NUI.NManager.NLobby;
using NGame2.NUI.NWindow;
using NGameAsset;
using NShared;
using NShared.NJit;
using NVespa;
using NVespa.NNGUIExtension;
using NVespa.NSingleton;
using UnityEngine;

public sealed class SprkLoginSettings : MonoBehaviour, GameOptionWindow.Listener, GameOptionWindow.IDataProvider
{
	public sealed class LoginContext : MonoBehaviour
	{
		public readonly Dictionary<GameObject, bool> Hidden = new Dictionary<GameObject, bool>();

		public void Hide(GameObject go)
		{
			if (!(go == null))
			{
				if (!Hidden.ContainsKey(go))
				{
					Hidden.Add(go, go.activeSelf);
				}
				go.SetActive(value: false);
			}
		}

		public void Restore()
		{
			foreach (KeyValuePair<GameObject, bool> item in Hidden)
			{
				if (item.Key != null)
				{
					item.Key.SetActive(item.Value);
				}
			}
			Hidden.Clear();
		}
	}

	private LoginAccountInfo login;

	private GameOptionWindow settings;

	private static readonly Dictionary<string, UIAtlas> loginAtlases = new Dictionary<string, UIAtlas>();

	private static bool probeStarted;

	private static bool AtLogin
	{
		get
		{
			if (SceneAutoBehaviour<LoginManagement>.isValidInstance)
			{
				return !SceneAutoBehaviour<LobbyManagement>.isValidInstance;
			}
			return false;
		}
	}

	public static void Configure(LoginAccountInfo view)
	{
		if (view == null)
		{
			return;
		}
		if (view.PatchValidationRoot != null)
		{
			view.PatchValidationRoot.SetActive(value: false);
		}
		if (view.VoiceButtonRoot != null)
		{
			view.VoiceButtonRoot.SetActive(value: false);
		}
		if (view.LanguageButtonRoot == null)
		{
			return;
		}
		SprkLoginSettings sprkLoginSettings = view.GetComponent<SprkLoginSettings>();
		if (sprkLoginSettings == null)
		{
			sprkLoginSettings = view.gameObject.AddComponent<SprkLoginSettings>();
		}
		sprkLoginSettings.login = view;
		UILocalize[] componentsInChildren = view.LanguageButtonRoot.GetComponentsInChildren<UILocalize>(includeInactive: true);
		for (int i = 0; i < componentsInChildren.Length; i++)
		{
			componentsInChildren[i].enabled = false;
		}
		UILocalizeEx[] componentsInChildren2 = view.LanguageButtonRoot.GetComponentsInChildren<UILocalizeEx>(includeInactive: true);
		for (int i = 0; i < componentsInChildren2.Length; i++)
		{
			componentsInChildren2[i].enabled = false;
		}
		UILabel[] componentsInChildren3 = view.LanguageButtonRoot.GetComponentsInChildren<UILabel>(includeInactive: true);
		for (int i = 0; i < componentsInChildren3.Length; i++)
		{
			componentsInChildren3[i].text = SprkText.Get("Settings");
		}
		UIButton componentInChildren = view.LanguageButtonRoot.GetComponentInChildren<UIButton>(includeInactive: true);
		if (componentInChildren != null)
		{
			componentInChildren.onClick.Clear();
			EventDelegate.Add(componentInChildren.onClick, sprkLoginSettings.OpenSettings);
		}
		if (view.LoginButtonRoot != null)
		{
			view.LoginButtonRoot.SetActive(value: false);
		}
		// Landing Loading: one offline account, so the landing has no Log Out button
		// (@OPTION_MEMBER_LOGOUT) and no "Social Login — Guest" line; both are gone, not renamed.
		if (view.LogoutButtonRoot != null)
		{
			view.LogoutButtonRoot.SetActive(value: false);
		}
		if (view.LoginTypeRoot != null)
		{
			view.LoginTypeRoot.SetActive(value: false);
		}
		if (view.AccountInfoGrid != null)
		{
			view.AccountInfoGrid.hideInactive = true;
			view.AccountInfoGrid.Reposition();
		}
		Transform transform = ((view.Label_ServerName != null) ? view.Label_ServerName.transform.parent : null);
		if (transform != null && transform.name == "ServerInfo")
		{
			transform.gameObject.SetActive(value: false);
			if (view.AccountInfoGrid != null)
			{
				view.AccountInfoGrid.Reposition();
			}
		}
		GameObject gameIntroduceButtonRoot = view.GameIntroduceButtonRoot;
		if (gameIntroduceButtonRoot != null && view.ButtonGrid != null)
		{
			componentsInChildren = gameIntroduceButtonRoot.GetComponentsInChildren<UILocalize>(includeInactive: true);
			for (int i = 0; i < componentsInChildren.Length; i++)
			{
				componentsInChildren[i].enabled = false;
			}
			componentsInChildren2 = gameIntroduceButtonRoot.GetComponentsInChildren<UILocalizeEx>(includeInactive: true);
			for (int i = 0; i < componentsInChildren2.Length; i++)
			{
				componentsInChildren2[i].enabled = false;
			}
			componentsInChildren3 = gameIntroduceButtonRoot.GetComponentsInChildren<UILabel>(includeInactive: true);
			for (int i = 0; i < componentsInChildren3.Length; i++)
			{
				componentsInChildren3[i].text = SprkText.Get("Introduction");
			}
			if (gameIntroduceButtonRoot.transform.parent == view.ButtonGrid.transform)
			{
				gameIntroduceButtonRoot.transform.SetParent(view.ButtonGrid.transform.parent, worldPositionStays: false);
			}
		}
		if (view.ButtonGrid != null)
		{
			view.ButtonGrid.hideInactive = true;
			view.ButtonGrid.Reposition();
		}
		sprkLoginSettings.PlaceIntroduction();
	}

	public static void ConfigureTouch(LoginTouchWait view)
	{
		if (view != null && view.GetComponent<SprkTapToPlay>() == null)
		{
			view.gameObject.AddComponent<SprkTapToPlay>();
		}
	}

	private void LateUpdate()
	{
		KeepSettingsRow();
		PlaceIntroduction();
	}

	private float settingsRowY = float.NaN;

	// Landing Loading: with Log Out gone the button grid drops Settings into Log Out's bottom slot, and
	// Introduction (mirrored from Settings) would sit on the Nickname line. While Nickname shows, keep
	// Settings one cell up, where it stood above Log Out, so Introduction and Settings share the row above
	// Nickname. Re-applied whenever the grid repositions it.
	private void KeepSettingsRow()
	{
		if (login == null || login.LanguageButtonRoot == null || login.ButtonGrid == null || login.NickNameRoot == null)
		{
			return;
		}
		Transform settings = login.LanguageButtonRoot.transform;
		if (!login.NickNameRoot.activeInHierarchy || (login.LogoutButtonRoot != null && login.LogoutButtonRoot.activeSelf))
		{
			settingsRowY = float.NaN;
			return;
		}
		Vector3 position = settings.localPosition;
		if (!float.IsNaN(settingsRowY) && Mathf.Abs(position.y - settingsRowY) < 0.01f)
		{
			return;
		}
		position.y += login.ButtonGrid.cellHeight;
		settings.localPosition = position;
		settingsRowY = position.y;
	}

	private void PlaceIntroduction()
	{
		if (!(login == null) && !(login.GameIntroduceButtonRoot == null) && !(login.LanguageButtonRoot == null) && !(login.ButtonGrid == null))
		{
			Transform transform = login.GameIntroduceButtonRoot.transform;
			Transform transform2 = login.transform.Find("Panel/Root");
			if (!(transform.parent != login.ButtonGrid.transform.parent) && !(transform2 == null))
			{
				Vector3 vector = transform2.InverseTransformPoint(login.LanguageButtonRoot.transform.position);
				transform.position = transform2.TransformPoint(new Vector3(0f - vector.x, vector.y, vector.z));
			}
		}
	}

	private static void PrepareOptions()
	{
		IDictionary dictionary = (IDictionary)typeof(TableRoot).GetField("_dic", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(TableRoot.Instance);
		lock (dictionary)
		{
			if (!dictionary.Contains(typeof(GameOptionDataContainer)))
			{
				GameOptionDataContainer gameOptionDataContainer = new GameOptionDataContainer();
				gameOptionDataContainer.Load();
				if (!gameOptionDataContainer.IsLoaded)
				{
					throw new InvalidOperationException("The installed settings table could not be loaded.");
				}
				dictionary.Add(typeof(GameOptionDataContainer), gameOptionDataContainer);
			}
		}
	}

	// On a fresh install the texture spec is Undefine. The texture row then shows its UI default
	// (High) without storing it, so tapping High changes nothing, and the patch downloader later
	// falls back to the device's recommended spec (usually Mid). Store that same recommendation
	// before the row is built, so the row shows what will really be downloaded and any choice sticks.
	private static void ResolveUndefinedSpec()
	{
		if (SystemOptionData.Spec != ESpecType.Undefine || !GameRoot.isValidInstance)
		{
			return;
		}
		PatchDownloadSpecData recommended = NGame2.NPatch.PatchDownloadHelper.GetRecommandSpecData();
		if (recommended == null)
		{
			return;
		}
		ESpecType spec = recommended.StandardSpec switch
		{
			PatchSpecType.Low => ESpecType.Low,
			PatchSpecType.Mid => ESpecType.Mid,
			PatchSpecType.High => ESpecType.Original,
			_ => ESpecType.Undefine,
		};
		if (spec != ESpecType.Undefine)
		{
			SystemOptionData.Spec = spec;
		}
	}

	public void OpenSettings()
	{
		// Landing Loading: Settings reaches the backup API, registered once the database step is done.
		if (!SprkBootProgress.DatabaseReady)
		{
			return;
		}
		PrepareOptions();
		ResolveUndefinedSpec();
		SingletonAuto<LocalizationLoader>.instance.SetEnableLoadFromPatch(enableLoad: true);
		LoginManagement instance = SceneAutoBehaviour<LoginManagement>.instance;
		settings = instance.GetInstance<GameOptionWindow>();
		if (settings == null)
		{
			instance.AddInstance<GameOptionWindow>("Resources/Prefab2/Window/GameOption/GameOptionWindow");
			settings = instance.GetInstance<GameOptionWindow>();
		}
		settings.Open(this, this, GameOptionTab.Game);
	}

	public static void PrepareSettings(GameOptionWindow view, GameOptionWindow.IDataProvider provider)
	{
		LoginContext component = view.GetComponent<LoginContext>();
		if (component != null)
		{
			component.Restore();
		}
		if (provider is SprkLoginSettings)
		{
			if (component == null)
			{
				view.gameObject.AddComponent<LoginContext>();
			}
		}
		else if (component != null)
		{
			UnityEngine.Object.DestroyImmediate(component);
		}
	}

	public static void CleanSettings(GameOptionWindow view)
	{
		LoginContext component = view.GetComponent<LoginContext>();
		if (component == null || !AtLogin)
		{
			return;
		}
		GameOptionWindow.GameOptionEtc etcInfo = view.EtcInfo;
		Transform[] array = new Transform[3] { etcInfo.Button_Coupon, etcInfo.Button_Logout, etcInfo.Button_MemberLeave };
		foreach (Transform transform in array)
		{
			if (transform != null)
			{
				component.Hide(transform.gameObject);
			}
		}
		string[] array2 = new string[3] { "Button_SwitchAccount", "Button_ChangePassword", "Button_DeleteAccount" };
		foreach (string text in array2)
		{
			array = view.GetComponentsInChildren<Transform>(includeInactive: true);
			foreach (Transform transform2 in array)
			{
				if (transform2.name == text)
				{
					component.Hide(transform2.gameObject);
				}
			}
		}
		GameOptionBaseComponent[] componentsInChildren = view.GetComponentsInChildren<GameOptionBaseComponent>(includeInactive: true);
		foreach (GameOptionBaseComponent gameOptionBaseComponent in componentsInChildren)
		{
			if (gameOptionBaseComponent.gameOptionData != null && (gameOptionBaseComponent.gameOptionData.PostProcessFunction == "OpenSkipRubyCountPopup" || gameOptionBaseComponent.gameOptionData.PostProcessFunction == "ManageBlockedUser"))
			{
				component.Hide(gameOptionBaseComponent.gameObject);
			}
		}
	}

	public static UIAtlas TryLoginAtlas(string name)
	{
		if ((name != "GameOption" && name != "PayShop") || !AtLogin)
		{
			return null;
		}
		return LoadLoginAtlas(name);
	}

	private static UIAtlas LoadLoginAtlas(string name)
	{
		string text = ((SystemOptionData.Spec == ESpecType.Low) ? "LowLargeSpec" : "HighAndMidSpec");
		string key = text + "/" + name;
		if (loginAtlases.TryGetValue(key, out var value) && value != null)
		{
			return value;
		}
		string file = Path.Combine(NVespa.UnityCache.GetDownloadedAssetPath("Assetbundle"), text, "NguiAtlas_UI_Prefab_" + name + ".unity3d");
		if (Application.platform == RuntimePlatform.Android && !File.Exists(file))
		{
			// Before the first asset download: the copy built into the APK (SprkAndroidBuild).
			file = Path.Combine(Application.streamingAssetsPath, "sprk", "login", text, "NguiAtlas_UI_Prefab_" + name + ".unity3d");
		}
		AssetBundle assetBundle = AssetBundle.LoadFromFile(file);
		if (assetBundle == null)
		{
			throw new InvalidOperationException("The installed settings artwork could not be loaded.");
		}
		value = assetBundle.mainAsset as UIAtlas;
		if (value == null)
		{
			throw new InvalidOperationException("The installed settings artwork has no atlas.");
		}
		Shader shader = Shader.Find("Unlit/Transparent Colored");
		if (shader == null)
		{
			throw new InvalidOperationException("The login UI shader is unavailable.");
		}
		Material material = new Material(shader)
		{
			mainTexture = value.texture
		};
		if (material.mainTexture == null)
		{
			throw new InvalidOperationException("The installed settings artwork has no texture.");
		}
		value.spriteMaterial = material;
		assetBundle.Unload(unloadAllLoadedObjects: false);
		loginAtlases[key] = value;
		return value;
	}

	public static bool SetTextureQuality(GameOptionBaseComponent row, object value)
	{
		if (!AtLogin)
		{
			return false;
		}
		SystemOptionData.Spec = (ESpecType)Enum.Parse(typeof(ESpecType), value.ToString());
		SprkTestPrefs.Save();
		return true;
	}

	public static bool SetPlayBGM(GameOptionBaseComponent row, object value)
	{
		if (!AtLogin)
		{
			return false;
		}
		SprkLoginPresentation.RefreshMusic();
		return true;
	}

	public LoginMethodType GetLastLoginMethod()
	{
		return LoginData.LastLoginMethod;
	}

	public CountryData GetCountryData()
	{
		return null;
	}

	public CountryServerData GetCountryServerData()
	{
		return null;
	}

	public void OnChangeLanguage()
	{
		login.OnClickChangeLanguage();
	}

	public void OnLogout()
	{
		login.OnClickLogout();
	}

	public void OnReset()
	{
	}

	public void OnUseCoupon()
	{
	}

	public void OnLeaveParty()
	{
	}

	public void ChangeLoginMethod(LoginMethodType type)
	{
	}

	public void OnCsMailPopup()
	{
	}

	public void OnOqupieWebView()
	{
	}

	public static void EnsureProbe()
	{
		SprkLoginPresentation.EnsureProbe();
		if (!probeStarted && !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("SPRK_LOGIN_SETTINGS_TEST")) && !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR")) && !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_PROFILE")))
		{
			probeStarted = true;
			GameObject obj = new GameObject("LoginSettingsProbe");
			UnityEngine.Object.DontDestroyOnLoad(obj);
			obj.AddComponent<SprkLoginSettingsProbe>();
		}
	}
}
