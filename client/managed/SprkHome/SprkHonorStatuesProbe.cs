using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using NGame2.NHonoraryChamber;
using NGame2.NUI;
using NGame2.NUI.NManager;
using NGame2.NUI.NManager.NLobby;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWorldMap;
using NGame2.NUI.NWorldMap.NMapLayout;
using NShared;
using NVespa;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Orvel fixtures for the statues (client automation "home-probe"):
/// "honor-state" reports the best players, the statues, their signs and the touch
/// areas; "honor-set:&lt;avatar&gt;,&lt;avatar&gt;,&lt;avatar&gt;" replaces the best players
/// (League of Honor, World Boss, Guild Conquest; 0 for none); "honor-look:&lt;size&gt;"
/// moves the view to the statues; "honor-tap:&lt;0-3&gt;" taps the building's name or a
/// statue; "honor-window" reports the Records of Honor.
/// </summary>
public static class SprkHonorStatuesProbe
{
	private static readonly RecordsOfHonorContentType[] Types = { RecordsOfHonorContentType.BanPick, RecordsOfHonorContentType.WorldBoss, RecordsOfHonorContentType.GuildSuppress };

	private static MapLayout Map => SceneAutoBehaviour<WorldMapManagement>.instance.GetInstance<MapLayout>();

	public static string Run(string mode)
	{
		if (mode == "honor-state")
		{
			return State();
		}
		if (mode.StartsWith("honor-set:"))
		{
			int[] avatars = mode.Substring(10).Split(',').Select(int.Parse).ToArray();
			List<RecordsOfHonorTopInfo> infos = new List<RecordsOfHonorTopInfo>();
			for (int i = 0; i < Types.Length; i++)
			{
				if (avatars[i] != 0)
				{
					infos.Add(new RecordsOfHonorTopInfo { ContentType = Types[i], CountryCode = "", Name = i == 0 ? "Sư Huynh" : "Người chơi " + avatars[i], AvatarHeroIndex = avatars[i], Score = 1234567L * (i * 900 + 1) });
				}
			}
			SingletonAuto<HonoraryChamberManager>.instance.Replace(infos.ToArray());
			Map.PropManager.RefreshHonorProps();
			return State();
		}
		if (mode.StartsWith("honor-look:"))
		{
			Map.MapViewer.FocusPositionMode(float.Parse(mode.Substring(11)), new Vector2(180f, 800f), 0.3f, null);
			return "looking";
		}
		if (mode == "honor-look-end")
		{
			Map.MapViewer.ReleaseFocusNode(null);
			return "released";
		}
		if (mode.StartsWith("honor-tap:"))
		{
			GameObject root = Touch();
			UICamera.Notify(root.transform.GetChild(int.Parse(mode.Substring(10))).gameObject, UICamera.ENotifyType.OnClick, null);
			return "tapped at node " + NGame2.NAccount.UserCampaignManager.DungeonIndex;
		}
		if (mode == "honor-window")
		{
			HonoraryChamber window = SceneAutoBehaviour<LobbyManagement>.instance.GetInstance<HonoraryChamber>();
			return "node=" + NGame2.NAccount.UserCampaignManager.DungeonIndex + " open=" + (window != null && window.IsOpen());
		}
		throw new Exception("Unknown honor mode " + mode);
	}

	private static GameObject Touch()
	{
		GameObject root = GameObject.Find("SprkHonorTouch");
		if (root == null)
		{
			throw new InvalidOperationException("no touch areas");
		}
		return root;
	}

	private static string State()
	{
		StringBuilder sb = new StringBuilder();
		foreach (RecordsOfHonorContentType type in Types)
		{
			RecordsOfHonorTopInfo info = SingletonAuto<HonoraryChamberManager>.instance.Get(type);
			sb.Append(type).Append('=').Append(info == null ? "none" : info.Name + "/" + info.AvatarHeroIndex + "/" + info.Score).Append("; ");
		}
		foreach (PropComponent prop in Map.GetComponentsInChildren<PropComponent>(includeInactive: true))
		{
			UILabel name = prop.GetComponentsInChildren<UILabel>(includeInactive: true).FirstOrDefault((UILabel label) => label.name == "UserlName");
			if (name == null)
			{
				continue;
			}
			UILabel title = prop.GetComponentsInChildren<UILabel>(includeInactive: true).First((UILabel label) => label.name == "RankingTitle");
			Bounds t = NGUIMath.CalculateRelativeWidgetBounds(prop.transform, title.transform, considerInactive: true);
			Bounds n = NGUIMath.CalculateRelativeWidgetBounds(prop.transform, name.transform, considerInactive: true);
			Transform facade = prop.transform.Find("FacadeGo");
			sb.Append("\nstatue at ").Append(prop.transform.localPosition).Append(" sign=").Append(name.gameObject.activeInHierarchy).Append(" [").Append(title.text).Append("] x ").Append(t.min.x).Append("..").Append(t.max.x)
				.Append(" [").Append(name.text).Append("] x ").Append(n.min.x).Append("..").Append(n.max.x).Append(" models=");
			foreach (Transform child in facade)
			{
				sb.Append(child.name).Append('(').Append(child.GetComponentsInChildren<Renderer>().Length).Append(") ");
			}
		}
		foreach (Transform area in Touch().transform)
		{
			sb.Append("\ntouch ").Append(Map.transform.InverseTransformPoint(area.position)).Append(' ').Append(area.GetComponent<BoxCollider>().size);
		}
		return sb.ToString();
	}
}
