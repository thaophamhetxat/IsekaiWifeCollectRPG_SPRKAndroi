using System;
using System.Collections;
using System.Text;
using MiniJSON;
using NGame2.NAccount;
using NGame2.NUI;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWorldMap.NMapLayout;
using NShared;
using NVespa.NGlobal;
using NVespa;
using NVespa.NNGUIExtension;
using NVespa.NSingleton;
using NVespa.NUtil;
using NVespa.NWeb;
using UnityEngine;
using UnityEngine.Networking;

/// <summary>
/// Nhà: the player's own room. This class holds what the lobby calls (the Nhà
/// node's sign and button on Orvel's map, opening the room) and the saved Hero
/// (server /sprk/home/*). <see cref="SprkHomeWindow"/> is the room itself.
/// </summary>
public static class SprkHome
{
	private static readonly Color GoldTop = new Color32(0xFF, 0xEE, 0x78, 0xFF);

	private static readonly Color GoldBottom = new Color32(0xFF, 0xA8, 0x00, 0xFF);

	private const string SignName = "SprkHomeSign";

	private static bool opening;

	/// <summary>The house style of the room's captions: Tahoma Bold (the client's bold
	/// reference font), yellow gradient, black outline.</summary>
	internal static void Caption(UILabel label, string text, int size = 0)
	{
		foreach (UILocalizeEx localize in label.GetComponents<UILocalizeEx>())
		{
			UnityEngine.Object.DestroyImmediate(localize);
		}
		FontSelector fonts = FontSelector.instance;
		if (fonts != null && fonts.ReferenceBoldFont != null)
		{
			label.bitmapFont = fonts.ReferenceBoldFont;
		}
		if (size > 0)
		{
			label.fontSize = size;
		}
		label.color = Color.white;
		label.applyGradient = true;
		label.gradientTop = GoldTop;
		label.gradientBottom = GoldBottom;
		label.effectStyle = UILabel.Effect.Outline8;
		label.effectColor = Color.black;
		label.text = text;
	}

	/// <summary>MapNode.Open: the Nhà node gets the name scroll of Orvel's buildings.</summary>
	public static void AddSign(MapNode node)
	{
		RemoveSign(node);
		if (!SprkHomeNode.Is(node.NodeData) || node.VisitableObject == null)
		{
			return;
		}
		UISprite icon = node.VisitableObject.GetComponentInChildren<UISprite>(includeInactive: true);
		if (icon == null)
		{
			return;
		}
		GameObject root = new GameObject(SignName);
		root.layer = node.gameObject.layer;
		root.transform.SetParent(node.transform, worldPositionStays: false);
		root.transform.localPosition = new Vector3(0f, 105f, 0f);
		UISprite scroll = NGUITools.AddChild<UISprite>(root);
		scroll.atlas = icon.atlas;
		scroll.spriteName = "Map_tag";
		scroll.type = UIBasicSprite.Type.Sliced;
		scroll.width = 330;
		scroll.height = 110;
		scroll.depth = icon.depth + 20;
		scroll.transform.localPosition = new Vector3(0f, -26f, 0f);
		UILabel label = NGUITools.AddChild<UILabel>(root);
		label.overflowMethod = UILabel.Overflow.ResizeFreely;
		label.depth = scroll.depth + 1;
		Caption(label, SprkHomeNode.Name, 36);
	}

	public static void RemoveSign(MapNode node)
	{
		Transform sign = node.transform.Find(SignName);
		if (sign != null)
		{
			UnityEngine.Object.DestroyImmediate(sign.gameObject);
		}
	}

	/// <summary>LobbyNodeFunctionMenu: the round button shown while standing at Nhà,
	/// a copy of the guild house's one.</summary>
	public static LobbyNodeFunctionMenu.DungeonButton MainButton(LobbyNodeFunctionMenu menu)
	{
		LobbyNodeFunctionMenu.DungeonButton template = null;
		foreach (LobbyNodeFunctionMenu.DungeonButton button in menu.DungeonButtons)
		{
			if (button.ButtonName == "SprkHome")
			{
				return button;
			}
			if (button.ButtonName == "GuildConstruction_Headquarters")
			{
				template = button;
			}
		}
		if (template == null || template.ButtonGo == null)
		{
			return null;
		}
		GameObject go = UnityEngine.Object.Instantiate(template.ButtonGo, template.ButtonGo.transform.parent, worldPositionStays: false);
		go.name = "Button_SprkHome";
		go.SetActive(value: false);
		Caption(go.GetComponentInChildren<UILabel>(includeInactive: true), SprkHomeNode.Name);
		LobbyNodeFunctionMenu.DungeonButton home = new LobbyNodeFunctionMenu.DungeonButton
		{
			ButtonName = "SprkHome",
			Type = NodeFunctionType.WebView,
			ButtonGo = go,
			ButtonWidget = go.GetComponent<UIWidget>()
		};
		menu.DungeonButtons.Add(home);
		return home;
	}

	/// <summary>Opens the room with the saved Hero (the lobby Hero when none is saved).</summary>
	public static void OpenRoom()
	{
		if (opening || SceneAutoBehaviour<SprkHomeManagement>.instance.IsOpenedAny())
		{
			return;
		}
		opening = true;
		Call("get", "", delegate(int hero)
		{
			opening = false;
			HeroInfo info = Owned(hero) ?? Owned(GlobalAutoBehaviour<AccountManager>.instance.UserManager.AvatarHeroIndex);
			if (info == null)
			{
				CachedHeroInfo[] heroes = GlobalAutoBehaviour<AccountManager>.instance.GetHeroInfos();
				info = heroes.Length > 0 ? heroes[0] : null;
			}
			SprkHomeWindow window = SceneAutoBehaviour<SprkHomeManagement>.instance.Window();
			if (info != null && window != null)
			{
				window.Enter(info);
			}
		}, delegate(string error)
		{
			opening = false;
			CenterMessage.Open(error);
		});
	}

	internal static HeroInfo Owned(int hero)
	{
		return hero > 0 ? GlobalAutoBehaviour<AccountManager>.instance.GetHeroInfo(hero) : null;
	}

	/// <summary>POST /sprk/home/{action}; the reply's HeroIndex (0: none saved).</summary>
	internal static void Call(string action, string fields, Action<int> onSuccess, Action<string> onFail)
	{
		WebServiceRequester requester = SingletonUpdater<WebServiceManager>.isValidInstance ? SingletonUpdater<WebServiceManager>.instance.Requester : null;
		if (requester == null || string.IsNullOrEmpty(requester.SessionKey) || string.IsNullOrEmpty(requester.Host))
		{
			onFail("Chưa đăng nhập.");
			return;
		}
		VespaCoroutine.Start(Send(requester.Host, requester.SessionKey, action, fields, onSuccess, onFail));
	}

	private static IEnumerator Send(string host, string key, string action, string fields, Action<int> onSuccess, Action<string> onFail)
	{
		using UnityWebRequest web = new UnityWebRequest(host.TrimEnd('/') + "/sprk/home/" + action, "POST");
		web.uploadHandler = new UploadHandlerRaw(Encoding.UTF8.GetBytes("SessionKey=" + UnityWebRequest.EscapeURL(key) + fields));
		web.downloadHandler = new DownloadHandlerBuffer();
		web.timeout = 20;
		web.SetRequestHeader("Content-Type", "application/x-www-form-urlencoded");
		yield return web.SendWebRequest();
		// The marker tells these routes from the server's generic fallback.
		if (web.result == UnityWebRequest.Result.Success && Json.Deserialize(web.downloadHandler.text) is IDictionary reply && reply["SprkHome"] != null && reply["Result"] as string == "Success")
		{
			onSuccess(Convert.ToInt32(reply["HeroIndex"]));
		}
		else
		{
			Debug.LogWarning("SPRK home: " + action + " failed: " + web.responseCode + " " + web.error);
			onFail(action == "save" ? "Chưa lưu được hero ở nhà, thử lại nhé." : "Chưa mở được phòng Nhà, thử lại nhé.");
		}
	}
}
