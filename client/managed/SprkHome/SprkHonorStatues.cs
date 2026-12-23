using System.Collections;
using NGame2.NHonoraryChamber;
using NGame2.NUI.NWorldMap.NMapLayout;
using NShared;
using NVespa;
using UnityEngine;

/// <summary>
/// The statues of the best players before the Records of Honor in Orvel. The game
/// has the pedestals (WorldMapPropTable) and builds the statues itself
/// (HonorRenderFacadePropDecorator) from what the login says. This class brings
/// the best players again when the player is back in Orvel, at most once in ten
/// minutes, and lets the building's name and the statues be tapped.
/// </summary>
public static class SprkHonorStatues
{
	private const float RefreshSeconds = 600f;

	/// <summary>League of Honor, World Boss and Guild Conquest.</summary>
	private const int Boards = 3;

	/// <summary>The building's name and the pedestals, as WorldMapPropTable places them.</summary>
	private static readonly Vector2 NameAt = new Vector2(180f, 1011f);

	private static readonly Vector2[] StatuesAt = { new Vector2(-13f, 634f), new Vector2(180f, 646f), new Vector2(368f, 655f) };

	private static float nextRefresh;

	public static void OnLogin(RecordsOfHonorTopInfo[] infos)
	{
		SingletonAuto<HonoraryChamberManager>.instance.Replace(infos);
		// Without all three (the day's first matches of the bots may still be on
		// their way) the next visit asks again.
		nextRefresh = infos != null && infos.Length >= Boards ? Time.realtimeSinceStartup + RefreshSeconds : 0f;
	}

	/// <summary>PropManager.OnLoadMap: a map was entered.</summary>
	public static void OnLoadMap(PropManager props)
	{
		if (NGame2.NAccount.UserCampaignManager.ChapterIndex != SprkHomeNode.Chapter || Time.realtimeSinceStartup < nextRefresh)
		{
			return;
		}
		nextRefresh = Time.realtimeSinceStartup + RefreshSeconds;
		SprkHome.Post("honor/top", "SprkHonor", "", delegate(IDictionary reply)
		{
			SingletonAuto<HonoraryChamberManager>.instance.Replace(BaseJsonMarshaler.ParseArray(reply, "RecordsOfHonorTopInfos", JM_NShared_RecordsOfHonorTopInfo.Parse));
			props.RefreshHonorProps();
		}, delegate
		{
		});
	}

	/// <summary>The Records of Honor node is a small square far below its name: the
	/// name and the statues send their touches and drags to it.</summary>
	public static GameObject AddTouch(MapNode node)
	{
		GameObject root = NGUITools.AddChild(node.gameObject);
		root.name = "SprkHonorTouch";
		UIWidget sprite = node.GetComponentInChildren<UIWidget>(includeInactive: true);
		int depth = (sprite != null ? sprite.depth : 0) + 2;
		Area(node, root, depth, NameAt, 330, 110);
		foreach (Vector2 feet in StatuesAt)
		{
			Area(node, root, depth, feet + new Vector2(0f, 150f), 180, 340);
		}
		return root;
	}

	private static void Area(MapNode node, GameObject root, int depth, Vector2 at, int width, int height)
	{
		SprkHome.TouchArea(node, root, depth, width, height, node.transform.parent.TransformPoint(new Vector3(at.x, at.y, node.transform.localPosition.z)));
	}
}
