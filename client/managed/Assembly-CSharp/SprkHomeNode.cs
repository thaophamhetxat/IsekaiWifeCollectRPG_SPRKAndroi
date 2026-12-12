using System.Collections.Generic;
using NShared;

/// <summary>
/// The "Nhà" node of Orvel, on the paved road that climbs between the Arena and
/// the Stockade. It is added in code because the phone's tables live outside the
/// APK. It is a leaf linked to the road node the Arena and the Stockade share, so
/// the avatar runs to it like to any other building; SprkHome draws its sign and opens the room.
/// </summary>
public static class SprkHomeNode
{
	public const int Chapter = 99;

	public const int Dungeon = 990;

	public const string Name = "Nhà";

	private const int RoadNode = 109;

	private static CampaignNodeData _data;

	private static IList<CampaignNodeData> _source;

	private static List<CampaignNodeData> _merged;

	public static CampaignNodeData Data
	{
		get
		{
			if (_data == null)
			{
				_data = new CampaignNodeData
				{
					ChapterIndex = Chapter,
					DungeonIndex = Dungeon,
					Function = NodeFunctionType.WebView,
					NodePrefab = "GuildHeadquart",
					FunctionButton = "SprkHome",
					UiPositionX = 3340,
					UiPositionY = 1303,
					NextNodeIndex = new int[1] { RoadNode },
					Opened = true
				};
			}
			return _data;
		}
	}

	public static bool Is(int chapter, int dungeon)
	{
		return chapter == Chapter && dungeon == Dungeon;
	}

	public static bool Is(CampaignNodeData data)
	{
		return data != null && Is(data.ChapterIndex, data.DungeonIndex);
	}

	/// <summary>The chapter's table nodes, with the Nhà node last in Orvel.</summary>
	public static IList<CampaignNodeData> Merge(int chapter, IList<CampaignNodeData> nodes)
	{
		if (chapter != Chapter || nodes == null || nodes.Count == 0)
		{
			return nodes;
		}
		if (_source != nodes || _merged == null)
		{
			_merged = new List<CampaignNodeData>(nodes) { Data };
			_source = nodes;
		}
		return _merged;
	}
}
