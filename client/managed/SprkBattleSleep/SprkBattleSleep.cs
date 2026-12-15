using System;
using System.Collections.Generic;
using NGame2.NBattleContext;
using NGame2.NBattleField;
using NGame2.NFunctionality;
using NGame2.NUI;
using NGame2.NUI.NManager.NBattle;
using NShared;
using NVespa;
using NVespa.NGlobal;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// "Screen sleep" button of the in-battle AUTO / x2 row (PvE only).
///
/// Pressing it turns AUTO on and puts the game into a fake sleep: a black camera
/// draws over everything, the Android window drops to its lowest brightness and keeps
/// the screen from timing out (so Unity, and the battle, keep running: a locked phone
/// would pause the game), and NGUI ignores every touch. Five taps, each within
/// 2 seconds of the previous one, wake it up and restore brightness, input and the
/// screen timeout. A battle that ends meanwhile stays dark until then.
///
/// The button is a runtime copy of a native button of the same row (x2, or Continue
/// in the FastContinue row), stripped of its handlers, sprite selector, effect and
/// SprkBattleSpeedButton, and drawn with btn_sprk_sleep_off/on of the battle atlas
/// (client/scripts/build/bake_battle_sleep_sprites.py).
/// </summary>
public static class SprkBattleSleep
{
	public const string ButtonName = "SprkSleep_Button";

	public const string SpriteOff = "btn_sprk_sleep_off";

	public const string SpriteOn = "btn_sprk_sleep_on";

	public const int TapsToWake = 5;

	public const float TapWindowSeconds = 2f;

	public const int SpriteWidth = 112;

	public const int SpriteHeight = 58;

	public const int ColliderWidth = 134;

	public const int ColliderHeight = 56;

	/// <summary>True while the screen is faked asleep (input and Back are blocked).</summary>
	public static bool Sleeping => SprkBattleSleepController.Instance != null && SprkBattleSleepController.Instance.IsSleeping;

	/// <summary>Last decision of <see cref="Attach"/>, for probes and logs.</summary>
	public static string LastAttach { get; private set; } = "";

	/// <summary>Local position one slot after <paramref name="current"/>, with the spacing from <paramref name="previous"/>.</summary>
	public static Vector3 After(Component previous, Component current)
	{
		Vector3 a = previous.transform.localPosition;
		Vector3 b = current.transform.localPosition;
		return new Vector3(b.x + (b.x - a.x), b.y, b.z);
	}

	/// <summary>SystemButtonAuto (campaign, towers, world boss, ...): AUTO, x2, sleep.</summary>
	public static void AttachAuto(MonoBehaviour window, UIButton auto, UIButton speed, bool autoPlayable, Func<bool> isAuto, Action toggleAuto)
	{
		if (auto == null || speed == null)
		{
			Hide(window, "row buttons missing");
			return;
		}
		Attach(window, speed.gameObject, After(auto, speed), autoPlayable, isAuto, toggleAuto);
	}

	/// <summary>SystemButtonAutoFastContinue (Eclipse): AUTO, speed, Continue, sleep.</summary>
	public static void AttachFastContinue(MonoBehaviour window, UIButton speed, UIButton continueButton, bool autoPlayable, Func<bool> isAuto, Action toggleAuto)
	{
		if (speed == null || continueButton == null)
		{
			Hide(window, "row buttons missing");
			return;
		}
		Attach(window, continueButton.gameObject, After(speed, continueButton), autoPlayable, isAuto, toggleAuto);
	}

	/// <summary>
	/// SystemButtonAutoSimple (raids, guild conquest, ...): only AUTO is shown, so the
	/// sleep button takes the prefab's hidden x1.5 slot right after it.
	/// </summary>
	public static void AttachSimple(MonoBehaviour window, UIButton auto, bool autoPlayable, Func<bool> isAuto, Action toggleAuto)
	{
		if (auto == null)
		{
			Hide(window, "row buttons missing");
			return;
		}
		Transform slot = auto.transform.parent != null ? auto.transform.parent.Find("1.5_Button") : null;
		if (slot != null)
		{
			Attach(window, slot.gameObject, slot.localPosition, autoPlayable, isAuto, toggleAuto);
			return;
		}
		Vector3 p = auto.transform.localPosition;
		Attach(window, auto.gameObject, new Vector3(p.x + 143f, p.y, p.z), autoPlayable, isAuto, toggleAuto);
	}

	private static void Hide(MonoBehaviour window, string reason)
	{
		LastAttach = reason;
		Debug.Log("[SprkBattleSleep] " + (window != null ? window.GetType().Name : "?") + ": " + reason);
		if (window == null)
		{
			return;
		}
		SprkBattleSleepButton existing = window.GetComponentInChildren<SprkBattleSleepButton>(includeInactive: true);
		if (existing != null)
		{
			existing.gameObject.SetActive(false);
		}
	}

	private static void Attach(MonoBehaviour window, GameObject source, Vector3 localPosition, bool autoPlayable, Func<bool> isAuto, Action toggleAuto)
	{
		try
		{
			string blocked = BlockedReason(autoPlayable);
			if (blocked != null)
			{
				Hide(window, "hidden: " + blocked);
				return;
			}
			SprkBattleSleepButton button = window.GetComponentInChildren<SprkBattleSleepButton>(includeInactive: true);
			if (button == null)
			{
				button = Create(source);
			}
			if (button == null)
			{
				LastAttach = "hidden: could not copy " + source.name;
				return;
			}
			button.transform.localPosition = localPosition;
			button.Bind(isAuto, toggleAuto);
			button.gameObject.SetActive(true);
			button.Paint(on: false);
			LastAttach = "shown at " + localPosition.x.ToString("0") + "," + localPosition.y.ToString("0") + " after " + source.name;
			Debug.Log("[SprkBattleSleep] " + window.GetType().Name + ": " + LastAttach);
		}
		catch (Exception ex)
		{
			LastAttach = "error: " + ex.Message;
			Debug.LogWarning("[SprkBattleSleep] " + ex);
		}
	}

	/// <summary>Why the button is not offered in this battle, or null.</summary>
	public static string BlockedReason(bool autoPlayable)
	{
		if (!autoPlayable)
		{
			return "auto not playable";
		}
		if (GlobalAutoBehaviour<FunctionalityManager>.isValidInstance && GlobalAutoBehaviour<FunctionalityManager>.instance.Check(FunctionalityType.DisableAutoBattle, value: true))
		{
			return "auto disabled";
		}
		if (SprkArenaPractice.Active)
		{
			return "arena practice";
		}
		if (SingletonAuto<BattleContext>.isValidInstance)
		{
			object provider = SingletonAuto<BattleContext>.instance.DataProvider;
			if (provider is ArenaContext || provider is OfflineArenaContext || provider is P2pPvpContext || provider is OrdealArenaContext)
			{
				return "pvp " + provider.GetType().Name;
			}
			if (provider is ArenaReplayContext || provider is CampaignReplayContext)
			{
				return "replay";
			}
		}
		if (SingletonAuto<BattleFacade>.isValidInstance)
		{
			BattleFacade.BattleCacheData cache = SingletonAuto<BattleFacade>.instance.GetBattleCache();
			if (cache != null && IsPvp(cache.BattleType))
			{
				return "pvp " + cache.BattleType;
			}
		}
		return null;
	}

	public static bool IsPvp(BattleType type)
	{
		switch (type)
		{
		case BattleType.Arena:
		case BattleType.ArenaBanPick:
		case BattleType.GuildArena:
		case BattleType.OrdealArena:
		case BattleType.LuckyArena:
			return true;
		default:
			return false;
		}
	}

	private static readonly HashSet<string> KeptTypes = new HashSet<string>(StringComparer.Ordinal)
	{
		"UIButton", "UIButtonScale", "UIButtonOffset", "UIPlaySound", "UIButtonRotation"
	};

	/// <summary>
	/// Copies <paramref name="source"/> under an inactive holder (so none of the copy's
	/// components wake up with the native handlers), strips everything but widgets,
	/// the button and its press feedback, then moves it next to the source.
	/// </summary>
	private static SprkBattleSleepButton Create(GameObject source)
	{
		GameObject holder = new GameObject("SprkSleepHolder");
		holder.SetActive(false);
		try
		{
			GameObject copy = UnityEngine.Object.Instantiate(source, holder.transform, worldPositionStays: false);
			copy.name = ButtonName;
			copy.SetActive(true);
			List<string> removed = new List<string>();
			// The glow effect of x2 / Continue is a widget too (UIGame3DWidget): drop its object.
			foreach (UIGame3DWidget effect in copy.GetComponentsInChildren<UIGame3DWidget>(includeInactive: true))
			{
				removed.Add(effect.name + ".UIGame3DWidget");
				UnityEngine.Object.DestroyImmediate(effect.gameObject == copy ? (UnityEngine.Object)effect : effect.gameObject);
			}
			UISprite sprite = null;
			foreach (Transform child in copy.GetComponentsInChildren<Transform>(includeInactive: true))
			{
				foreach (MonoBehaviour behaviour in child.GetComponents<MonoBehaviour>())
				{
					if (behaviour == null || behaviour is UIWidget)
					{
						continue;
					}
					string type = behaviour.GetType().Name;
					if (!KeptTypes.Contains(type))
					{
						removed.Add(child.name + "." + type);
						UnityEngine.Object.DestroyImmediate(behaviour);
					}
				}
				if (sprite == null && child != copy.transform)
				{
					sprite = child.GetComponent<UISprite>();
				}
			}
			// Children left without a widget (the x2 glow effect) go too.
			foreach (Transform child in copy.GetComponentsInChildren<Transform>(includeInactive: true))
			{
				if (child != null && child != copy.transform && child.GetComponentInChildren<UIWidget>(includeInactive: true) == null)
				{
					removed.Add(child.name);
					UnityEngine.Object.DestroyImmediate(child.gameObject);
				}
			}
			if (sprite == null)
			{
				sprite = copy.GetComponent<UISprite>();
			}
			if (sprite == null || sprite.atlas == null || sprite.atlas.GetSprite(SpriteOff) == null || sprite.atlas.GetSprite(SpriteOn) == null)
			{
				Debug.LogWarning("[SprkBattleSleep] battle atlas has no " + SpriteOff + "/" + SpriteOn + "; button not shown");
				UnityEngine.Object.Destroy(copy);
				return null;
			}
			sprite.spriteName = SpriteOff;
			sprite.width = SpriteWidth;
			sprite.height = SpriteHeight;
			UIButton button = copy.GetComponent<UIButton>();
			if (button == null)
			{
				button = copy.AddComponent<UIButton>();
				button.tweenTarget = sprite.gameObject;
			}
			button.onClick.Clear();
			button.hoverSprite = null;
			button.pressedSprite = null;
			button.disabledSprite = null;
			button.normalSprite = SpriteOff;
			UIWidget rootWidget = copy.GetComponent<UIWidget>();
			if (rootWidget != null && rootWidget != sprite)
			{
				rootWidget.width = ColliderWidth;
				rootWidget.height = ColliderHeight;
			}
			BoxCollider box = copy.GetComponent<BoxCollider>();
			if (box == null)
			{
				box = copy.AddComponent<BoxCollider>();
			}
			box.center = Vector3.zero;
			box.size = new Vector3(ColliderWidth, ColliderHeight, 0f);
			SprkBattleSleepButton result = copy.AddComponent<SprkBattleSleepButton>();
			result.Initialize(sprite, button);
			copy.transform.SetParent(source.transform.parent, worldPositionStays: false);
			copy.transform.localScale = source.transform.localScale;
			copy.transform.SetSiblingIndex(source.transform.GetSiblingIndex() + 1);
			NGUITools.MarkParentAsChanged(copy);
			Debug.Log("[SprkBattleSleep] button copied from " + source.name + "; removed " + string.Join(", ", removed));
			return result;
		}
		finally
		{
			UnityEngine.Object.Destroy(holder);
		}
	}

	/// <summary>Starts the fake sleep (the button's click; probes call it too).</summary>
	public static void Sleep(Func<bool> isAuto, Action toggleAuto, SprkBattleSleepButton button)
	{
		SprkBattleSleepController.Ensure().Sleep(isAuto, toggleAuto, button);
	}

	/// <summary>Ends the fake sleep at once (probes; the player wakes it with five taps).</summary>
	public static void Wake()
	{
		if (SprkBattleSleepController.Instance != null)
		{
			SprkBattleSleepController.Instance.Wake("api");
		}
	}

	/// <summary>Counts one tap toward waking (probes; the controller reads real touches).</summary>
	public static int Tap()
	{
		return SprkBattleSleepController.Instance != null ? SprkBattleSleepController.Instance.RegisterTap() : 0;
	}

	public static string Describe()
	{
		SprkBattleSleepController c = SprkBattleSleepController.Instance;
		return c == null ? "sleeping=False" : c.Describe();
	}
}

/// <summary>The sleep button of a battle row: its sprite and click.</summary>
public sealed class SprkBattleSleepButton : MonoBehaviour
{
	private UISprite sprite;

	private UIButton button;

	private Func<bool> isAuto;

	private Action toggleAuto;

	public UISprite Sprite => sprite;

	public void Initialize(UISprite target, UIButton uiButton)
	{
		sprite = target;
		button = uiButton;
		EventDelegate.Add(button.onClick, OnClick);
	}

	public void Bind(Func<bool> auto, Action toggle)
	{
		isAuto = auto;
		toggleAuto = toggle;
	}

	public void Paint(bool on)
	{
		string name = on ? SprkBattleSleep.SpriteOn : SprkBattleSleep.SpriteOff;
		if (sprite != null && sprite.spriteName != name)
		{
			sprite.spriteName = name;
		}
		if (button != null)
		{
			button.normalSprite = name;
		}
	}

	private void OnClick()
	{
		SprkBattleSleep.Sleep(isAuto, toggleAuto, this);
	}
}

/// <summary>
/// Owns the fake sleep: black overlay camera, window brightness, screen timeout,
/// NGUI input block and the five-tap wake. Lives across scene loads so a battle that
/// ends (or a repeat battle that starts) while asleep stays dark.
/// </summary>
public sealed class SprkBattleSleepController : MonoBehaviour
{
	private const float DarkDelaySeconds = 0.2f;

	public static SprkBattleSleepController Instance { get; private set; }

	private bool sleeping;

	private bool dark;

	private float darkAt;

	private int taps;

	private float lastTap = -100f;

	private int lastTapFrame = -1;

	private Camera overlay;

	private Texture2D black;

	private bool savedEventBlock;

	private int savedSleepTimeout = SleepTimeout.SystemSetting;

	private bool keepingScreenOn;

	private float savedBrightness = -1f;

	private bool brightnessSaved;

	private SprkBattleSleepButton button;

	private string lastWake = "";

	public bool IsSleeping => sleeping;

	public static SprkBattleSleepController Ensure()
	{
		if (Instance == null)
		{
			GameObject go = new GameObject("SprkBattleSleep");
			UnityEngine.Object.DontDestroyOnLoad(go);
			Instance = go.AddComponent<SprkBattleSleepController>();
		}
		return Instance;
	}

	public void Sleep(Func<bool> isAuto, Action toggleAuto, SprkBattleSleepButton sourceButton)
	{
		if (sleeping)
		{
			return;
		}
		button = sourceButton;
		try
		{
			if (isAuto != null && toggleAuto != null && !isAuto())
			{
				toggleAuto();
			}
		}
		catch (Exception ex)
		{
			Debug.LogWarning("[SprkBattleSleep] AUTO could not be turned on: " + ex.Message);
		}
		sleeping = true;
		dark = false;
		darkAt = Time.realtimeSinceStartup + DarkDelaySeconds;
		taps = 0;
		lastTap = -100f;
		lastTapFrame = Time.frameCount;
		savedEventBlock = UICamera.DisableEventHandler;
		UICamera.DisableEventHandler = true;
		if (button != null)
		{
			button.Paint(on: true);
		}
		Debug.Log("[SprkBattleSleep] sleep");
	}

	private void GoDark()
	{
		dark = true;
		if (overlay == null)
		{
			GameObject go = new GameObject("SprkBattleSleepCamera");
			go.transform.SetParent(base.transform, worldPositionStays: false);
			overlay = go.AddComponent<Camera>();
			overlay.clearFlags = CameraClearFlags.SolidColor;
			overlay.backgroundColor = Color.black;
			overlay.cullingMask = 0;
			overlay.useOcclusionCulling = false;
			overlay.allowHDR = false;
			overlay.allowMSAA = false;
		}
		overlay.enabled = true;
		RaiseOverlay();
		if (button != null)
		{
			button.Paint(on: false);
		}
		KeepScreenOn(InBattle());
		SetBrightness(0f);
	}

	public void Wake(string reason)
	{
		if (!sleeping)
		{
			return;
		}
		sleeping = false;
		dark = false;
		taps = 0;
		lastWake = reason;
		if (overlay != null)
		{
			overlay.enabled = false;
		}
		UICamera.DisableEventHandler = savedEventBlock;
		KeepScreenOn(on: false);
		RestoreBrightness();
		if (button != null)
		{
			button.Paint(on: false);
		}
		button = null;
		Debug.Log("[SprkBattleSleep] wake (" + reason + ")");
	}

	/// <summary>One tap toward waking; returns the taps counted so far (0 after waking).</summary>
	public int RegisterTap()
	{
		if (!sleeping)
		{
			return 0;
		}
		float now = Time.realtimeSinceStartup;
		if (now - lastTap > SprkBattleSleep.TapWindowSeconds)
		{
			taps = 0;
		}
		taps++;
		lastTap = now;
		if (taps >= SprkBattleSleep.TapsToWake)
		{
			Wake("taps");
			return 0;
		}
		return taps;
	}

	private void Update()
	{
		if (!sleeping)
		{
			return;
		}
		if (!dark && Time.realtimeSinceStartup >= darkAt)
		{
			GoDark();
		}
		// The tap that pressed the button must not count.
		if (Time.frameCount != lastTapFrame && TappedThisFrame())
		{
			lastTapFrame = Time.frameCount;
			RegisterTap();
		}
		if (sleeping && dark)
		{
			// Outside a battle (back in the lobby) the screen may time out again.
			KeepScreenOn(InBattle());
		}
	}

	private void LateUpdate()
	{
		if (sleeping && dark)
		{
			RaiseOverlay();
		}
	}

	private void OnGUI()
	{
		// Also covers anything drawn with IMGUI after the cameras.
		if (!sleeping || !dark || Event.current.type != EventType.Repaint)
		{
			return;
		}
		if (black == null)
		{
			black = new Texture2D(1, 1, TextureFormat.RGBA32, mipChain: false);
			black.SetPixel(0, 0, Color.black);
			black.Apply();
		}
		GUI.depth = -10000;
		GUI.DrawTexture(new Rect(0f, 0f, Screen.width, Screen.height), black);
	}

	private void OnApplicationPause(bool paused)
	{
		// Leaving the app (Home, lock) ends the fake sleep: brightness and the screen
		// timeout must not outlive the battle in the background.
		if (paused && sleeping)
		{
			Wake("pause");
		}
	}

	private void OnApplicationQuit()
	{
		Wake("quit");
	}

	private void OnDestroy()
	{
		Wake("destroy");
		if (Instance == this)
		{
			Instance = null;
		}
	}

	private static bool TappedThisFrame()
	{
		for (int i = 0; i < Input.touchCount; i++)
		{
			if (Input.GetTouch(i).phase == TouchPhase.Began)
			{
				return true;
			}
		}
		return Input.touchCount == 0 && Input.GetMouseButtonDown(0);
	}

	private static bool InBattle()
	{
		return SceneAutoBehaviour<BattleManagement>.isValidInstance;
	}

	private void RaiseOverlay()
	{
		if (overlay == null)
		{
			return;
		}
		float depth = 0f;
		foreach (Camera camera in Camera.allCameras)
		{
			if (camera != overlay && camera.depth > depth)
			{
				depth = camera.depth;
			}
		}
		if (overlay.depth <= depth)
		{
			overlay.depth = depth + 100f;
		}
	}

	private void KeepScreenOn(bool on)
	{
		if (on == keepingScreenOn)
		{
			return;
		}
		if (on)
		{
			savedSleepTimeout = Screen.sleepTimeout;
			Screen.sleepTimeout = SleepTimeout.NeverSleep;
		}
		else
		{
			Screen.sleepTimeout = savedSleepTimeout;
		}
		keepingScreenOn = on;
	}

	private void SetBrightness(float value)
	{
		if (Application.platform != RuntimePlatform.Android)
		{
			return;
		}
		RunOnUiThread(delegate(AndroidJavaObject window)
		{
			using AndroidJavaObject attributes = window.Call<AndroidJavaObject>("getAttributes", Array.Empty<object>());
			if (!brightnessSaved)
			{
				savedBrightness = attributes.Get<float>("screenBrightness");
				brightnessSaved = true;
			}
			attributes.Set("screenBrightness", value);
			window.Call("setAttributes", attributes);
		});
	}

	private void RestoreBrightness()
	{
		if (Application.platform != RuntimePlatform.Android || !brightnessSaved)
		{
			return;
		}
		float value = savedBrightness;
		brightnessSaved = false;
		RunOnUiThread(delegate(AndroidJavaObject window)
		{
			using AndroidJavaObject attributes = window.Call<AndroidJavaObject>("getAttributes", Array.Empty<object>());
			attributes.Set("screenBrightness", value);
			window.Call("setAttributes", attributes);
		});
	}

	private static void RunOnUiThread(Action<AndroidJavaObject> action)
	{
		try
		{
			using AndroidJavaClass player = new AndroidJavaClass("com.unity3d.player.UnityPlayer");
			AndroidJavaObject activity = player.GetStatic<AndroidJavaObject>("currentActivity");
			activity.Call("runOnUiThread", new AndroidJavaRunnable(delegate
			{
				try
				{
					using AndroidJavaObject window = activity.Call<AndroidJavaObject>("getWindow", Array.Empty<object>());
					action(window);
				}
				catch (Exception ex)
				{
					Debug.LogWarning("[SprkBattleSleep] window brightness: " + ex.Message);
				}
			}));
		}
		catch (Exception ex)
		{
			Debug.LogWarning("[SprkBattleSleep] window brightness: " + ex.Message);
		}
	}

	public string Describe()
	{
		return "sleeping=" + sleeping + " dark=" + dark + " taps=" + taps + " events-blocked=" + UICamera.DisableEventHandler
			+ " keep-screen-on=" + keepingScreenOn + " sleepTimeout=" + Screen.sleepTimeout
			+ " overlay=" + (overlay != null && overlay.enabled ? overlay.depth.ToString("0") : "off")
			+ " brightness-saved=" + (brightnessSaved ? savedBrightness.ToString("0.##") : "-")
			+ " last-wake=" + lastWake;
	}
}
