using System;
using System.Collections;
using System.Collections.Generic;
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
using NVespa.NPrefab2;
using NVespa.NSingleton;
using NVespa.NUtil;
using NVespa.NWeb;
using UnityEngine;
using UnityEngine.Networking;

/// <summary>
/// Nhà: the player's own room. This class holds what the lobby calls (the sign and
/// button of Orvel's Nhà and Lễ đường nodes, opening them) and the saved Hero
/// (server /sprk/home/*). <see cref="SprkHomeWindow"/> is the room itself;
/// <see cref="SprkWedding"/> is Lễ đường.
/// </summary>
public static class SprkHome
{
	private static readonly Color GoldTop = new Color32(0xFF, 0xEE, 0x78, 0xFF);

	private static readonly Color GoldBottom = new Color32(0xFF, 0xA8, 0x00, 0xFF);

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

	/// <summary>Where each sign hangs, in the map's node coordinates.</summary>
	private static readonly Vector2 HomeSignAt = new Vector2(3555f, 875f);

	private static readonly Vector2 WeddingSignAt = new Vector2(2710f, 520f);

	/// <summary>Where the priest of Lễ đường stands (his feet).</summary>
	private static readonly Vector2 PriestAt = new Vector2(2905f, 800f);

	private sealed class Sign
	{
		public DecoratorName Name;

		public GameObject Touch;

		public GameObject Priest;
	}

	private static readonly Dictionary<MapNode, Sign> signs = new Dictionary<MapNode, Sign>();

	/// <summary>MapNode.Open: the Nhà and Lễ đường nodes get the game's own building
	/// name sign, hung apart from the node; Lễ đường also gets its priest.</summary>
	public static void AddSign(MapNode node)
	{
		RemoveSign(node);
		if (node.Function == NodeFunctionType.HonoraryChamber)
		{
			signs[node] = new Sign { Touch = SprkHonorStatues.AddTouch(node) };
			return;
		}
		if (!SprkHomeNode.Is(node.NodeData) || node.VisitableObject == null)
		{
			return;
		}
		DecoratorName name = DecoratorName.PrefabAuto.Factory.Create(node.transform);
		if (name == null)
		{
			return;
		}
		Vespa_Unity_Transform_Extension_Method.ResetLocalTM(name.transform);
		UIHelper.SetLabelText(name.LabelName, SprkHomeNode.Name(node.NodeData.DungeonIndex));
		bool wedding = node.NodeData.DungeonIndex == SprkHomeNode.WeddingDungeon;
		Sign sign = new Sign { Name = name };
		signs[node] = sign;

		UISprite scroll = name.LabelName.transform.parent.GetComponentInChildren<UISprite>(includeInactive: true);
		Vector2 at = wedding ? WeddingSignAt : HomeSignAt;
		Vector3 offset = new Vector3(at.x - node.NodeData.UiPositionX, node.NodeData.UiPositionY - at.y, 0f);
		Vector3 wanted = node.transform.parent.TransformPoint(node.transform.localPosition + offset);
		name.transform.position += wanted - scroll.worldCenter;
		sign.Touch = TouchArea(node, node.gameObject, scroll.depth + 2, scroll.width, scroll.height, wanted);

		if (wedding)
		{
			sign.Priest = SprkLobbyPriest.Stand(node, PriestAt);
		}
	}

	/// <summary>The sign hangs away from the node's collider: touches and drags on it
	/// go to the node.</summary>
	internal static GameObject TouchArea(MapNode node, GameObject parent, int depth, int width, int height, Vector3 position)
	{
		UIWidget area = NGUITools.AddChild<UIWidget>(parent);
		area.name = "SprkHomeSignTouch";
		area.depth = depth;
		area.width = width;
		area.height = height;
		area.transform.position = position;
		area.gameObject.AddComponent<BoxCollider>().size = new Vector3(area.width, area.height, 1f);
		UIEventListener listener = UIEventListener.Get(area.gameObject);
		listener.onClick = (GameObject go) => node.OnClick();
		listener.onDragStart = (GameObject go) => node.OnDragStart();
		listener.onDrag = (GameObject go, Vector2 delta) => node.OnDrag(delta);
		listener.onDragEnd = (GameObject go) => node.OnDragEnd();
		return area.gameObject;
	}

	public static void RemoveSign(MapNode node)
	{
		if (!signs.TryGetValue(node, out Sign sign))
		{
			return;
		}
		signs.Remove(node);
		if (sign.Name != null)
		{
			FactoryBase.SafeReleaseComponent(ref sign.Name);
		}
		if (sign.Touch != null)
		{
			UnityEngine.Object.DestroyImmediate(sign.Touch);
		}
		if (sign.Priest != null)
		{
			UnityEngine.Object.Destroy(sign.Priest);
		}
	}

	/// <summary>LobbyNodeFunctionMenu: the round button shown while standing at Nhà or
	/// Lễ đường, a copy of the guild house's one.</summary>
	public static LobbyNodeFunctionMenu.DungeonButton MainButton(LobbyNodeFunctionMenu menu, CampaignNodeData node)
	{
		LobbyNodeFunctionMenu.DungeonButton template = null;
		foreach (LobbyNodeFunctionMenu.DungeonButton button in menu.DungeonButtons)
		{
			if (button.ButtonName == node.FunctionButton)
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
		go.name = "Button_" + node.FunctionButton;
		go.SetActive(value: false);
		Caption(go.GetComponentInChildren<UILabel>(includeInactive: true), SprkHomeNode.Name(node.DungeonIndex));
		LobbyNodeFunctionMenu.DungeonButton home = new LobbyNodeFunctionMenu.DungeonButton
		{
			ButtonName = node.FunctionButton,
			Type = NodeFunctionType.WebView,
			ButtonGo = go,
			ButtonWidget = go.GetComponent<UIWidget>()
		};
		menu.DungeonButtons.Add(home);
		return home;
	}

	/// <summary>LobbyRightMenu: in Vietnamese the Portal button reads "Bản đồ". Only its
	/// own label changes; other windows share the text (COMMON_PORTAL).</summary>
	public static void NameMapButton(LobbyRightMenu menu)
	{
		if (SingletonAuto<LocalizationManager>.instance.Language != SystemLanguage.Vietnamese)
		{
			return;
		}
		foreach (LobbyRightMenu.ButtonInfo info in menu.ButtonInfos)
		{
			UILocalizeEx localize = info.ButtonType == ERightMenuButton.Portal && info.Button != null ? info.Button.GetComponentInChildren<UILocalizeEx>(includeInactive: true) : null;
			if (localize != null)
			{
				UILabel label = localize.GetComponent<UILabel>();
				UnityEngine.Object.DestroyImmediate(localize);
				label.text = "Bản đồ";
			}
		}
	}

	/// <summary>Opens the place at this node of Orvel.</summary>
	public static void Open(int dungeon)
	{
		if (dungeon == SprkHomeNode.WeddingDungeon)
		{
			SprkWedding.OpenHall();
			return;
		}
		if (opening || SceneAutoBehaviour<SprkHomeManagement>.instance.IsOpenedAny())
		{
			return;
		}
		opening = true;
		Call("get", "", delegate(SprkHomeState state)
		{
			opening = false;
			SprkHomeWindow window = SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkHomeWindow>();
			if (window != null)
			{
				window.Enter(state);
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

	/// <summary>POST /sprk/home/{action}.</summary>
	internal static void Call(string action, string fields, Action<SprkHomeState> onSuccess, Action<string> onFail)
	{
		Post("home/" + action, "SprkHome", fields, delegate(IDictionary reply)
		{
			onSuccess(new SprkHomeState(reply));
		}, delegate(bool loggedIn)
		{
			onFail(!loggedIn ? "Chưa đăng nhập."
				: action == "save" ? "Chưa lưu được hero ở nhà, thử lại nhé."
				: action == "get" ? "Chưa mở được phòng Nhà, thử lại nhé."
				: "Chưa thực hiện được, thử lại nhé.");
		});
	}

	/// <summary>POST /sprk/{path}. <paramref name="marker"/> is in every reply of these
	/// routes and tells them from the server's generic fallback.
	/// <paramref name="onFail"/> gets whether the account is logged in.</summary>
	internal static void Post(string path, string marker, string fields, Action<IDictionary> onSuccess, Action<bool> onFail)
	{
		WebServiceRequester requester = SingletonUpdater<WebServiceManager>.isValidInstance ? SingletonUpdater<WebServiceManager>.instance.Requester : null;
		if (requester == null || string.IsNullOrEmpty(requester.SessionKey) || string.IsNullOrEmpty(requester.Host))
		{
			onFail(false);
			return;
		}
		VespaCoroutine.Start(Send(requester.Host, requester.SessionKey, path, marker, fields, onSuccess, onFail));
	}

	private static IEnumerator Send(string host, string key, string path, string marker, string fields, Action<IDictionary> onSuccess, Action<bool> onFail)
	{
		using UnityWebRequest web = new UnityWebRequest(host.TrimEnd('/') + "/sprk/" + path, "POST");
		web.uploadHandler = new UploadHandlerRaw(Encoding.UTF8.GetBytes("SessionKey=" + UnityWebRequest.EscapeURL(key) + fields));
		web.downloadHandler = new DownloadHandlerBuffer();
		web.timeout = 20;
		web.SetRequestHeader("Content-Type", "application/x-www-form-urlencoded");
		yield return web.SendWebRequest();
		if (web.result == UnityWebRequest.Result.Success && Json.Deserialize(web.downloadHandler.text) is IDictionary reply && reply[marker] != null && reply["Result"] as string == "Success")
		{
			onSuccess(reply);
		}
		else
		{
			Debug.LogWarning("SPRK: " + path + " failed: " + web.responseCode + " " + web.error);
			onFail(true);
		}
	}
}
