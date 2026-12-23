using System.Collections.Generic;
using NShared;

/// <summary>
/// The places SPRK adds to Orvel: "Nhà", on the paved road that climbs between the
/// Arena and the Stockade, and "Lễ đường", just above the round plaza over the Arena. They
/// are added in code because the phone's tables live outside the APK. Each is a leaf
/// linked to the game's own road nodes (Lễ đường over two more, so the avatar keeps
/// to the road), so the avatar runs to it like to any other building; SprkHome draws
/// its sign and the button at the bottom right that opens it.
/// </summary>
public static class SprkHomeNode
{
	public const int Chapter = 99;

	public const int Dungeon = 990;

	public const int WeddingDungeon = 991;

	private const int RoadToPlaza1 = 992;

	private const int RoadToPlaza2 = 993;

	/// <summary>Where the road to the Arena and the Stockade forks.</summary>
	private const int ArenaRoad = 109;

	/// <summary>On the road past the Hall of Heroes.</summary>
	private const int HallRoad = 137;

	private static List<CampaignNodeData> _nodes;

	private static IList<CampaignNodeData> _source;

	private static List<CampaignNodeData> _merged;

	private static List<CampaignNodeData> Nodes
	{
		get
		{
			if (_nodes == null)
			{
				_nodes = new List<CampaignNodeData>
				{
					Place(Dungeon, "SprkHome", 3340, 1303, ArenaRoad),
					Place(WeddingDungeon, "SprkWedding", 2785, 850, RoadToPlaza2),
					Road(RoadToPlaza1, 2470, 1253, HallRoad),
					Road(RoadToPlaza2, 2742, 1058, RoadToPlaza1)
				};
			}
			return _nodes;
		}
	}

	private static CampaignNodeData Place(int dungeon, string button, int x, int y, int road)
	{
		CampaignNodeData data = Road(dungeon, x, y, road);
		data.Function = NodeFunctionType.WebView;
		data.NodePrefab = "GuildHeadquart";
		data.FunctionButton = button;
		return data;
	}

	private static CampaignNodeData Road(int dungeon, int x, int y, int next)
	{
		return new CampaignNodeData
		{
			ChapterIndex = Chapter,
			DungeonIndex = dungeon,
			UiPositionX = x,
			UiPositionY = y,
			NextNodeIndex = new int[1] { next },
			Opened = true
		};
	}

	/// <summary>A place to open; the added road nodes are not.</summary>
	public static bool Is(int chapter, int dungeon)
	{
		return chapter == Chapter && (dungeon == Dungeon || dungeon == WeddingDungeon);
	}

	public static bool Is(CampaignNodeData data)
	{
		return data != null && Is(data.ChapterIndex, data.DungeonIndex);
	}

	public static string Name(int dungeon)
	{
		return dungeon == WeddingDungeon ? "Lễ đường" : "Nhà";
	}

	/// <summary>An added node, or null.</summary>
	public static CampaignNodeData Get(int chapter, int dungeon)
	{
		return chapter == Chapter && dungeon >= Dungeon ? Nodes.Find((CampaignNodeData node) => node.DungeonIndex == dungeon) : null;
	}

	/// <summary>The chapter's table nodes, with the added ones last in Orvel.</summary>
	public static IList<CampaignNodeData> Merge(int chapter, IList<CampaignNodeData> nodes)
	{
		if (chapter != Chapter || nodes == null || nodes.Count == 0)
		{
			return nodes;
		}
		if (_source != nodes || _merged == null)
		{
			_merged = new List<CampaignNodeData>(nodes);
			_merged.AddRange(Nodes);
			_source = nodes;
		}
		return _merged;
	}
}
