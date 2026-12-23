using System;
using System.Linq;
using System.Reflection;
using System.Text;
using NGame2.NUI.NManager;
using NGame2.NUI.NManager.NLobby;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWorldMap.NMapLayout;
using NVespa;
using UnityEngine;

/// <summary>
/// Orvel's buildings (client automation "home-probe", logged in): "node-tap:&lt;node&gt;"
/// taps a building as a finger does; "node-list" lists the buildings;
/// "node-state" reports where the avatar stands, the shown buttons there and the open windows.
/// </summary>
public static class SprkNodeProbe
{
	public static string Run(string mode)
	{
		if (mode.StartsWith("node-tap:"))
		{
			int index = int.Parse(mode.Substring(9));
			MapNode node = UnityEngine.Object.FindObjectsOfType<MapNode>().First((MapNode n) => n.DungeonIndex == index);
			node.OnClick();
			return "tapped " + node.name + "; " + State();
		}
		if (mode == "node-list")
		{
			return string.Join(" ", UnityEngine.Object.FindObjectsOfType<MapNode>().Where((MapNode n) => n.Function != NShared.NodeFunctionType.None).Select((MapNode n) => n.DungeonIndex + ":" + n.Function));
		}
		if (mode == "node-state")
		{
			return State();
		}
		throw new Exception("Unknown node mode " + mode);
	}

	private static LobbyNodeFunctionMenu Menu => UnityEngine.Object.FindObjectOfType<LobbyNodeFunctionMenu>();

	private static LobbyNodeFunctionMenu.DungeonButton Main()
	{
		return (LobbyNodeFunctionMenu.DungeonButton)typeof(LobbyNodeFunctionMenu).GetField("_mainButton", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(Menu);
	}

	private static string State()
	{
		StringBuilder text = new StringBuilder("node=" + NGame2.NAccount.UserCampaignManager.DungeonIndex);
		LobbyNodeFunctionMenu menu = Menu;
		LobbyNodeFunctionMenu.DungeonButton main = menu != null ? Main() : null;
		text.Append(" main=").Append(main == null ? "none" : main.ButtonName).Append(" shown=[");
		if (menu != null)
		{
			foreach (LobbyNodeFunctionMenu.DungeonButton button in menu.DungeonButtons)
			{
				if (button.ButtonGo != null && button.ButtonGo.activeInHierarchy)
				{
					UILabel label = button.ButtonGo.GetComponentInChildren<UILabel>();
					text.Append(button.ButtonGo.name).Append(" '").Append(label != null ? label.text : "").Append("' a=").Append(button.ButtonWidget != null ? button.ButtonWidget.finalAlpha.ToString("0.00") : "?").Append("; ");
				}
			}
		}
		text.Append("] windows=[");
		foreach (BaseWindow window in UnityEngine.Object.FindObjectsOfType<BaseWindow>())
		{
			if (window.IsOpen())
			{
				text.Append(window.GetType().Name).Append(' ');
			}
		}
		return text.Append(']').ToString();
	}
}
