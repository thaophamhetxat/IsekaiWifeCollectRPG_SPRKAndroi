using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using LitJson;
using NGameAsset;
using UnityEngine;

namespace NGame2.NNodeTree;

// Node tree packs that SPRK borrows from another pack when a hero has none of its own.
// Siegfried (hero 103) is the Technomagic raid boss: his skill visuals live in the boss
// pack Raid/Tech/SiegFried. When NodeTree/Hero/Siegfried does not exist, PackLoad reads
// the boss pack under the hero's pack name and this table turns it into a hero pack:
//
// - only the listed trees are kept (whitelist); boss intro films, scene changes, the
//   unnamed phase-2 ChildRoot and the boss-only skills are dropped;
// - each kept tree gets the hero's tree name and SkillIndex (node tree handlers register by
//   the root node's SkillIndex, not by the tree name) and, for BeginOperation roots, the
//   hero's operation number;
// - node types in RemoveNodeTypes (boss growth and boss phase flags) are removed with
//   every link to them;
// - TimeScale multiplies the tree's constant DurationTime/DelayTime values (a shorter skill);
// - Replace applies exact compact-JSON replacements to a tree (direction fixes).
//
// A pack whose own file exists is never touched, so heroes with their own packs keep
// their behaviour. Deleting a row here returns the hero to "no node trees".
// See docs/heroes/siegfried.md.
public static class SprkNodeTreeAliases
{
	private sealed class TreeAlias
	{
		public string SourceTree;

		public string Tree;

		public int SourceSkill;

		public int Skill;

		// 0 for BeginFireSkill trees.
		public int SourceOperation;

		public int Operation;

		public double TimeScale = 1.0;

		public string[][] Replace = new string[0][];
	}

	// S3's share of the boss sequence's length (Prompt 2: 0.6). The skill's times in
	// client/tables/siegfried/30-skills.json and its sound (SprkSoundAliases) follow it.
	public const double SiegfriedS3TimeScale = 0.45;

	private sealed class PackAlias
	{
		public string Pack;

		public string SourcePack;

		public string[] RemoveNodeTypes;

		public TreeAlias[] Trees;
	}

	// Siegfried's kit from the boss pack; also used by his Room of Ordeals bosses (Prompt 3B2 fix:
	// creatures 9103/9104 load the packs Monster/Ordeal/DarkSiegfried and LightSiegfried).
	private static readonly TreeAlias[] SiegfriedTrees = new TreeAlias[9]
			{
				// Auto attack: Attack1 + Attack1.Casting.
				new TreeAlias { SourceTree = "BeginFireSkill_3591000", Tree = "BeginFireSkill_10300", SourceSkill = 3591000, Skill = 10300 },
				// S2 sweep (Prompt 3B2): the boss's phase-2 auto, Attack1 + the long Attack2.Casting slash.
				new TreeAlias { SourceTree = "BeginFireSkill_3591001", Tree = "BeginFireSkill_10301", SourceSkill = 3591001, Skill = 10301 },
				// S1 Divine Strike: Skill1 + Skill1.Casting, hit sound on operation 1.
				new TreeAlias { SourceTree = "BeginFireSkill_3591010", Tree = "BeginFireSkill_10310", SourceSkill = 3591010, Skill = 10310 },
				new TreeAlias { SourceTree = "BeginOperation_3591010_1", Tree = "BeginOperation_10310_1", SourceSkill = 3591010, Skill = 10310, SourceOperation = 1, Operation = 1 },
				// S2 Divine Power: Skill2 + Casting + weapon glow, the glow stays for the ATK buff (operation 1).
				new TreeAlias { SourceTree = "BeginFireSkill_3591031", Tree = "BeginFireSkill_10320", SourceSkill = 3591031, Skill = 10320 },
				new TreeAlias { SourceTree = "BeginOperation_3591031_3", Tree = "BeginOperation_10320_1", SourceSkill = 3591031, Skill = 10320, SourceOperation = 3, Operation = 1 },
				// S3 Divine Storm of Blades: the boss sequence (11.2 s) played at 0.45 x length = 5.04 s.
				new TreeAlias { SourceTree = "BeginFireSkill_3591020", Tree = "BeginFireSkill_10330", SourceSkill = 3591020, Skill = 10330, TimeScale = SiegfriedS3TimeScale },
				new TreeAlias { SourceTree = "BeginOperation_3591020_1", Tree = "BeginOperation_10330_1", SourceSkill = 3591020, Skill = 10330, SourceOperation = 1, Operation = 1 },
				// Soul weapon activation: the motion of S2.
				new TreeAlias { SourceTree = "BeginFireSkill_3591031", Tree = "BeginFireSkill_93010300", SourceSkill = 3591031, Skill = 93010300 }
			};

	private static readonly string[] SiegfriedRemovedNodes = new string[2] { "Effect/CreatureScale", "Execute/WriteToExternal" };

	private const string ArcdimScaleOne = "\"Scale\":{\"ValuePath\":\"Vector3/Constant\",\"Body\":{\"Derived\":{\"x\":1.0,\"y\":1.0,\"z\":1.0}";

	private const string ArcdimScaleSummon = "\"Scale\":{\"ValuePath\":\"Vector3/Constant\",\"Body\":{\"Derived\":{\"x\":0.5,\"y\":0.5,\"z\":0.5}";

	// The hit spark is not parented to the summon, so it does not shrink with it.
	private static readonly string[][] ArcdimHit = new string[1][] { new string[2] { ArcdimScaleOne, ArcdimScaleSummon } };

	private static readonly string[][] ArcdimFullSlash = new string[1][]
	{
		new string[2]
		{
			"{\"ValuePath\":\"Float/Variable\",\"Body\":{\"Name\":\"DurationTime\",\"ArgumentContainer\":null}}",
			"{\"ValuePath\":\"Float/Constant\",\"Body\":{\"Derived\":2.05,\"ArgumentContainer\":null}}"
		}
	};

	// The hit tree turned into the boss's death burst on the summon itself, without the hit sound.
	private static readonly string[][] ArcdimDissolve = new string[4][]
	{
		new string[2] { ArcdimScaleOne, ArcdimScaleSummon },
		new string[2] { "\"Name\":\"Target\"", "\"Name\":\"Myself\"" },
		new string[2] { "Skill.Boss.PredatorMK-X.Warrior.Attack1.Hit", "Skill.Boss.PredatorMK-X.Magician.Dead" },
		new string[2] { ",{\"NodeId\":105,\"LinkName\":\"ChainCallCalleeStart\"}", string.Empty }
	};

	// ARCDIM Cross Zeta, Siegfried's soul weapon summon (creature 25103, SprkArcdimSummon): the skill
	// trees of ARCDIM X Delta, whose motions it borrows (SprkModelVariants "SprkDelta").
	private static readonly TreeAlias[] ArcdimSummonTrees = new TreeAlias[10]
	{
		// Two slashes: the boss's Attack1 at twice its speed.
		new TreeAlias { SourceTree = "BeginFireSkill_3593000", Tree = "BeginFireSkill_2510300", SourceSkill = 3593000, Skill = 2510300 },
		new TreeAlias { SourceTree = "BeginOperation_3593000_1", Tree = "BeginOperation_2510300_1", SourceSkill = 3593000, Skill = 2510300, SourceOperation = 1, Operation = 1, Replace = ArcdimHit },
		// One slash: the same motion, cut after its first hit by the spin.
		new TreeAlias { SourceTree = "BeginFireSkill_3593000", Tree = "BeginFireSkill_2510305", SourceSkill = 3593000, Skill = 2510305, Replace = ArcdimFullSlash },
		new TreeAlias { SourceTree = "BeginOperation_3593000_1", Tree = "BeginOperation_2510305_1", SourceSkill = 3593000, Skill = 2510305, SourceOperation = 1, Operation = 1, Replace = ArcdimHit },
		// Blade spin: the boss's Skill1 at twice its speed.
		new TreeAlias { SourceTree = "BeginFireSkill_3593010", Tree = "BeginFireSkill_2510306", SourceSkill = 3593010, Skill = 2510306 },
		new TreeAlias { SourceTree = "BeginOperation_3593010_1", Tree = "BeginOperation_2510306_1", SourceSkill = 3593010, Skill = 2510306, SourceOperation = 1, Operation = 1 },
		// Last two slashes.
		new TreeAlias { SourceTree = "BeginFireSkill_3593000", Tree = "BeginFireSkill_2510307", SourceSkill = 3593000, Skill = 2510307 },
		new TreeAlias { SourceTree = "BeginOperation_3593000_1", Tree = "BeginOperation_2510307_1", SourceSkill = 3593000, Skill = 2510307, SourceOperation = 1, Operation = 1, Replace = ArcdimHit },
		// Dissolve, with the Die of the lifetime skills (operation 2).
		new TreeAlias { SourceTree = "BeginOperation_3593000_1", Tree = "BeginOperation_2510302_2", SourceSkill = 3593000, Skill = 2510302, SourceOperation = 1, Operation = 2, Replace = ArcdimDissolve },
		new TreeAlias { SourceTree = "BeginOperation_3593000_1", Tree = "BeginOperation_2510304_2", SourceSkill = 3593000, Skill = 2510304, SourceOperation = 1, Operation = 2, Replace = ArcdimDissolve }
	};

	private static readonly PackAlias[] Aliases = new PackAlias[4]
	{
		new PackAlias { Pack = "Summon/Siegfried/ArcdimCross", SourcePack = "Boss/PredatorMK-X_Warrior", RemoveNodeTypes = new string[0], Trees = ArcdimSummonTrees },
		new PackAlias { Pack = "Hero/Siegfried", SourcePack = "Raid/Tech/SiegFried", RemoveNodeTypes = SiegfriedRemovedNodes, Trees = SiegfriedTrees },
		new PackAlias { Pack = "Monster/Ordeal/DarkSiegfried", SourcePack = "Raid/Tech/SiegFried", RemoveNodeTypes = SiegfriedRemovedNodes, Trees = SiegfriedTrees },
		new PackAlias { Pack = "Monster/Ordeal/LightSiegfried", SourcePack = "Raid/Tech/SiegFried", RemoveNodeTypes = SiegfriedRemovedNodes, Trees = SiegfriedTrees }
	};

	// Environment variable naming a folder: every pack PackLoad builds is written there as
	// <pack>.json after aliases and fallbacks (for before/after comparisons), and each load is logged.
	private const string DumpVariable = "SPRK_NODETREE_DUMP";

	private static string _dumpFolder;

	private static bool _dumpFolderRead;

	private static string DumpFolder
	{
		get
		{
			if (!_dumpFolderRead)
			{
				_dumpFolderRead = true;
				try
				{
					string value = Environment.GetEnvironmentVariable(DumpVariable);
					_dumpFolder = string.IsNullOrEmpty(value) ? null : value;
				}
				catch (Exception)
				{
					_dumpFolder = null;
				}
			}
			return _dumpFolder;
		}
	}

	private static string NodeTreePath(string pathName)
	{
		return String_Extension_Method.CombinePath("NodeTree/", pathName);
	}

	private static string Normalize(string pathName)
	{
		return (pathName ?? string.Empty).Replace('.', '/').Replace('\\', '/').Trim('/');
	}

	private static PackAlias Find(string pathName)
	{
		string pack = Normalize(pathName);
		foreach (PackAlias alias in Aliases)
		{
			if (string.Equals(alias.Pack, pack, StringComparison.OrdinalIgnoreCase))
			{
				return alias;
			}
		}
		return null;
	}

	// The pack file PackLoad should read for pathName: its own when it exists, otherwise the
	// alias source when that exists, otherwise pathName (which then fails as before).
	public static string ResolveFile(string pathName)
	{
		PackAlias alias = Find(pathName);
		if (alias == null || PlainAssetJson.IsExist(NodeTreePath(pathName)) || !PlainAssetJson.IsExist(NodeTreePath(alias.SourcePack)))
		{
			return pathName;
		}
		return alias.SourcePack;
	}

	public static bool IsExists(string pathName)
	{
		PackAlias alias = Find(pathName);
		return alias != null && PlainAssetJson.IsExist(NodeTreePath(alias.SourcePack));
	}

	// Turns a loaded source pack into the hero's pack. filePathName is the pack that was read.
	public static void Apply(string pathName, string filePathName, JsonData json)
	{
		PackAlias alias = Find(pathName);
		if (alias == null || string.Equals(Normalize(pathName), Normalize(filePathName), StringComparison.OrdinalIgnoreCase))
		{
			return;
		}
		try
		{
			JsonData trees = json?["TreeArray"];
			if (trees == null || !trees.IsArray())
			{
				Debug.LogError("[SPRK-NODETREE] " + filePathName + " has no TreeArray");
				return;
			}
			List<string> kept = new List<string>();
			int removedNodes = 0;
			foreach (TreeAlias treeAlias in alias.Trees)
			{
				JsonData source = FindTree(trees, treeAlias.SourceTree);
				if (source == null)
				{
					Debug.LogError("[SPRK-NODETREE] " + filePathName + "/" + treeAlias.SourceTree + " not found");
					continue;
				}
				string text = source.ToJson();
				foreach (string[] pair in treeAlias.Replace)
				{
					if (text.IndexOf(pair[0], StringComparison.Ordinal) < 0)
					{
						Debug.LogError("[SPRK-NODETREE] " + treeAlias.SourceTree + " has no " + pair[0]);
					}
					text = text.Replace(pair[0], pair[1]);
				}
				JsonData copy = JsonMapper.ToObject(text);
				removedNodes += TransformTree(copy, treeAlias, alias.RemoveNodeTypes, out string treeText);
				kept.Add(treeText);
			}
			int sourceCount = trees.Count;
			// Rebuild the array from text: releasing the old values recycles their JsonData.
			trees.SetJsonValueArray();
			foreach (string treeText in kept)
			{
				trees.Add(JsonMapper.ToObject(treeText));
			}
			JsonData links = json["LinkList"];
			if (links != null && links.IsArray() && links.Count > 0)
			{
				links.SetJsonValueArray();
			}
			string result = json.ToJson();
			bool clean = true;
			foreach (string type in alias.RemoveNodeTypes)
			{
				clean &= result.IndexOf("\"type\":\"" + type + "\"", StringComparison.Ordinal) < 0;
			}
			foreach (TreeAlias treeAlias in alias.Trees)
			{
				clean &= result.IndexOf("\"SkillIndex\":" + treeAlias.SourceSkill.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal) < 0;
			}
			Report("[SPRK-NODETREE] alias " + Normalize(pathName) + " <- " + Normalize(filePathName) + ": kept " + kept.Count + "/" + sourceCount + " trees, removed " + removedNodes + " nodes" + (clean ? string.Empty : ", SOURCE DATA LEFT"));
		}
		catch (Exception ex)
		{
			Debug.LogError("[SPRK-NODETREE] alias " + pathName + " failed: " + ex.Message);
		}
	}

	private static int TransformTree(JsonData tree, TreeAlias treeAlias, string[] removeNodeTypes, out string treeText)
	{
		JsonData body = tree["Body"];
		body["Code"]?.SetString(treeAlias.Tree);
		JsonData nodes = body["NodeArray"];
		List<string> keptNodes = new List<string>();
		HashSet<long> removed = new HashSet<long>();
		for (int i = 0; nodes != null && i < nodes.Count; i++)
		{
			JsonData node = nodes.GetFromArray(i);
			JsonData contents = node?["Contents"];
			string type = null;
			contents?["type"]?.TryGetString(out type);
			if (type != null && Array.IndexOf(removeNodeTypes, type) >= 0)
			{
				node["NodeId"].TryGetLong(out long nodeId);
				removed.Add(nodeId);
				continue;
			}
			if (contents != null)
			{
				if (type == "Root/BeginFireSkill" || type == "Root/BeginOperation")
				{
					contents["SkillIndex"]?.SetLong(treeAlias.Skill);
					if (type == "Root/BeginOperation")
					{
						contents["OperationNo"]?.SetLong(treeAlias.Operation);
					}
				}
				if (treeAlias.TimeScale != 1.0)
				{
					ScaleTimes(contents, treeAlias.TimeScale);
				}
			}
		}
		for (int i = 0; nodes != null && i < nodes.Count; i++)
		{
			JsonData node = nodes.GetFromArray(i);
			node["NodeId"].TryGetLong(out long nodeId);
			if (!removed.Contains(nodeId))
			{
				if (removed.Count > 0)
				{
					RemoveLinks(node, removed);
				}
				keptNodes.Add(node.ToJson());
			}
		}
		if (removed.Count > 0)
		{
			nodes.SetJsonValueArray();
			foreach (string nodeText in keptNodes)
			{
				nodes.Add(JsonMapper.ToObject(nodeText));
			}
		}
		treeText = tree.ToJson();
		return removed.Count;
	}

	// Multiplies constant DurationTime / DelayTime values (seconds) anywhere in a node.
	private static void ScaleTimes(JsonData json, double scale)
	{
		if (json == null)
		{
			return;
		}
		if (json.IsArray())
		{
			for (int i = 0; i < json.Count; i++)
			{
				ScaleTimes(json.GetFromArray(i), scale);
			}
		}
		else if (json.IsObject())
		{
			foreach (KeyValuePair<string, JsonData> field in json.ToDictionary())
			{
				if ((field.Key == "DurationTime" || field.Key == "DelayTime") && field.Value.IsObject() && field.Value["ValuePath"] != null && field.Value["ValuePath"].TryGetString(out string valuePath) && valuePath == "Float/Constant")
				{
					JsonData derived = field.Value["Body"]?["Derived"];
					if (derived != null && derived.TryGetDouble(out double seconds))
					{
						derived.SetDouble(Math.Round(seconds * scale, 4));
					}
				}
				else
				{
					ScaleTimes(field.Value, scale);
				}
			}
		}
	}

	// Drops link targets that point at removed nodes ("LinkTargetArray": [{"NodeId": n, ...}]).
	internal static void RemoveLinks(JsonData json, HashSet<long> removed)
	{
		if (json == null)
		{
			return;
		}
		if (json.IsArray())
		{
			for (int i = 0; i < json.Count; i++)
			{
				RemoveLinks(json.GetFromArray(i), removed);
			}
		}
		else if (json.IsObject())
		{
			foreach (KeyValuePair<string, JsonData> field in json.ToDictionary())
			{
				if (field.Key == "LinkTargetArray" && field.Value.IsArray())
				{
					List<string> keep = new List<string>();
					bool changed = false;
					for (int i = 0; i < field.Value.Count; i++)
					{
						JsonData link = field.Value.GetFromArray(i);
						if (link?["NodeId"] != null && link["NodeId"].TryGetLong(out long target) && removed.Contains(target))
						{
							changed = true;
						}
						else
						{
							keep.Add(link.ToJson());
						}
					}
					if (changed)
					{
						field.Value.SetJsonValueArray();
						foreach (string linkText in keep)
						{
							field.Value.Add(JsonMapper.ToObject(linkText));
						}
					}
				}
				else
				{
					RemoveLinks(field.Value, removed);
				}
			}
		}
	}

	private static JsonData FindTree(JsonData trees, string code)
	{
		for (int i = 0; trees != null && i < trees.Count; i++)
		{
			JsonData tree = trees.GetFromArray(i);
			if (tree?["Body"]?["Code"] != null && tree["Body"]["Code"].TryGetString(out var value) && value == code)
			{
				return tree;
			}
		}
		return null;
	}

	private static readonly object ReportLock = new object();

	// The game's logger keeps only errors, so with SPRK_NODETREE_DUMP set lines also go to
	// nodetree.log in that folder.
	public static void Report(string line)
	{
		Debug.Log(line);
		string folder = DumpFolder;
		if (folder == null)
		{
			return;
		}
		try
		{
			lock (ReportLock)
			{
				Directory.CreateDirectory(folder);
				File.AppendAllText(Path.Combine(folder, "nodetree.log"), DateTime.Now.ToString("HH:mm:ss.fff", CultureInfo.InvariantCulture) + " " + line + Environment.NewLine);
			}
		}
		catch (Exception)
		{
		}
	}

	// With SPRK_NODETREE_DUMP set: logs the load and writes the final pack JSON.
	public static void Dump(string pathName, string filePathName, JsonData json)
	{
		string folder = DumpFolder;
		if (folder == null)
		{
			return;
		}
		try
		{
			string name = Normalize(pathName).Replace('/', '_');
			Directory.CreateDirectory(folder);
			File.WriteAllText(Path.Combine(folder, name + ".json"), json.ToJson());
			Report("[SPRK-NODETREE] load " + Normalize(pathName) + " from " + Normalize(filePathName) + " -> " + name + ".json");
		}
		catch (Exception ex)
		{
			Debug.LogError("[SPRK-NODETREE] dump " + pathName + " failed: " + ex.Message);
		}
	}
}
