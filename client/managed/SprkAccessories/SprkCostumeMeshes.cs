using System;
using System.Collections.Generic;
using NGameAsset;
using UnityEngine;

// Costumes SPRK adds as a copy of an original costume whose body mesh loses some triangles at
// runtime. 9900207 "Frey bãi biển (bản mới)" shares the bundle model of 207 Cos17Summer and drops
// the wrap skirt (2 Fabric islands, 344 triangles) and the leaf cluster/knot on the left hip
// (13 Fabric islands, 328 triangles). The swimsuit bottom, the Metal submesh (gold chain) and every
// other part stay. The model asset is never changed: each creature instance is a fresh Instantiate
// that is destroyed on close (CreatureInstance), so only that instance's renderer gets the cleaned
// mesh, and 207 keeps the original one, even in the same battle.
public static class SprkCostumeMeshes
{
	private sealed class Entry
	{
		public Mesh Source;

		public Mesh Clean;
	}

	private struct PositionKey : IEquatable<PositionKey>
	{
		private readonly long x;

		private readonly long y;

		private readonly long z;

		public PositionKey(Vector3 v)
		{
			x = (long)Math.Round(v.x * 100000.0);
			y = (long)Math.Round(v.y * 100000.0);
			z = (long)Math.Round(v.z * 100000.0);
		}

		public bool Equals(PositionKey other)
		{
			return x == other.x && y == other.y && z == other.z;
		}

		public override bool Equals(object obj)
		{
			return obj is PositionKey other && Equals(other);
		}

		public override int GetHashCode()
		{
			return (int)(x * 73856093L ^ y * 19349663L ^ z * 83492791L);
		}
	}

	public const int FreyBeachNew = 9900207;

	private const string FreyCode = "Hero.Frey";

	private const string FreyPrefix = "Cos17Summer";

	private const string FreyBodyMesh = "Hero_Frey_Cos17Summer_Body";

	private const int FreyVertexCount = 3924;

	private const int FabricSubmesh = 1;

	private const int SkirtTriangles = 344;

	private const int SkirtIslands = 2;

	private const int LeafTriangles = 328;

	private const int LeafIslands = 13;

	// Cleaned mesh per source mesh (by instance ID); Clean is null when the source failed the checks.
	private static readonly Dictionary<int, Entry> cache = new Dictionary<int, Entry>();

	private static readonly List<int> stale = new List<int>();

	private static bool warnedStock;

	public static bool IsReworked(int costumeIndex)
	{
		return costumeIndex == FreyBeachNew;
	}

	// CreatureStock.IsEquals ignores CostumeIndex; previews must reload when exactly one side is reworked.
	public static bool Differs(int lhsCostumeIndex, int rhsCostumeIndex)
	{
		return IsReworked(lhsCostumeIndex) != IsReworked(rhsCostumeIndex);
	}

	// Called right after CreatureInstance instantiates its model, before hair, renderers and facial
	// parts are set up.
	public static void Apply(CreatureStock stock, GameObject model)
	{
		if (stock.CostumeIndex != FreyBeachNew || model == null)
		{
			return;
		}
		try
		{
			if (stock.Code != FreyCode || stock.BodyPrefix != FreyPrefix)
			{
				if (!warnedStock)
				{
					warnedStock = true;
					Debug.LogWarning("[SPRK-COSTUME] " + FreyBeachNew + " on Code=" + stock.Code + " BodyPrefix=" + stock.BodyPrefix + ": not patched");
				}
				return;
			}
			SkinnedMeshRenderer[] renderers = model.GetComponentsInChildren<SkinnedMeshRenderer>(includeInactive: true);
			foreach (SkinnedMeshRenderer renderer in renderers)
			{
				if (renderer != null && renderer.sharedMesh != null && renderer.sharedMesh.name == FreyBodyMesh)
				{
					Mesh mesh = Clean(renderer.sharedMesh);
					if (mesh != null)
					{
						renderer.sharedMesh = mesh;
					}
				}
			}
		}
		catch (Exception ex)
		{
			Debug.LogError("[SPRK-COSTUME] " + FreyBeachNew + " failed: " + ex);
		}
	}

	private static Mesh Clean(Mesh source)
	{
		Purge();
		int id = source.GetInstanceID();
		if (cache.TryGetValue(id, out var entry))
		{
			return entry.Clean;
		}
		entry = new Entry
		{
			Source = source
		};
		cache[id] = entry;
		entry.Clean = Build(source);
		return entry.Clean;
	}

	// Drops clones whose source mesh was destroyed (its bundle unloaded).
	private static void Purge()
	{
		foreach (KeyValuePair<int, Entry> item in cache)
		{
			if (item.Value.Source == null)
			{
				stale.Add(item.Key);
			}
		}
		foreach (int key in stale)
		{
			Mesh clean = cache[key].Clean;
			if (clean != null)
			{
				UnityEngine.Object.Destroy(clean);
			}
			cache.Remove(key);
		}
		stale.Clear();
	}

	private static Mesh Build(Mesh source)
	{
		if (!source.isReadable || source.vertexCount != FreyVertexCount || source.subMeshCount != 3 || source.GetTopology(FabricSubmesh) != MeshTopology.Triangles)
		{
			Debug.LogWarning("[SPRK-COSTUME] " + source.name + ": unexpected mesh (readable=" + source.isReadable + " vertices=" + source.vertexCount + " submeshes=" + source.subMeshCount + "), not patched");
			return null;
		}
		Vector3[] vertices = source.vertices;
		int[] triangles = source.GetTriangles(FabricSubmesh);
		int[] parent = new int[vertices.Length];
		for (int i = 0; i < parent.Length; i++)
		{
			parent[i] = i;
		}
		// Islands: triangles joined by shared vertices, welding vertices split at UV seams.
		Dictionary<PositionKey, int> welded = new Dictionary<PositionKey, int>();
		for (int i = 0; i < triangles.Length; i++)
		{
			int v = triangles[i];
			PositionKey key = new PositionKey(vertices[v]);
			if (welded.TryGetValue(key, out var other))
			{
				Union(parent, v, other);
			}
			else
			{
				welded.Add(key, v);
			}
			if (i % 3 != 0)
			{
				Union(parent, v, triangles[i - 1]);
			}
		}
		Dictionary<int, List<int>> islands = new Dictionary<int, List<int>>();
		for (int t = 0; t < triangles.Length / 3; t++)
		{
			int root = Find(parent, triangles[t * 3]);
			if (!islands.TryGetValue(root, out var list))
			{
				list = new List<int>();
				islands.Add(root, list);
			}
			list.Add(t);
		}
		bool[] remove = new bool[triangles.Length / 3];
		int skirtTriangles = 0;
		int skirtIslands = 0;
		int leafTriangles = 0;
		int leafIslands = 0;
		HashSet<int> unique = new HashSet<int>();
		foreach (List<int> island in islands.Values)
		{
			unique.Clear();
			foreach (int t in island)
			{
				unique.Add(triangles[t * 3]);
				unique.Add(triangles[t * 3 + 1]);
				unique.Add(triangles[t * 3 + 2]);
			}
			float minZ = float.MaxValue;
			float maxZ = float.MinValue;
			float maxX = float.MinValue;
			float sumX = 0f;
			float sumZ = 0f;
			foreach (int v in unique)
			{
				Vector3 p = vertices[v];
				minZ = Mathf.Min(minZ, p.z);
				maxZ = Mathf.Max(maxZ, p.z);
				maxX = Mathf.Max(maxX, p.x);
				sumX += p.x;
				sumZ += p.z;
			}
			float cx = sumX / unique.Count;
			float cz = sumZ / unique.Count;
			bool skirt = minZ < 0.80f && maxZ > 1.0f && unique.Count > 60;
			bool leaf = !skirt && cx > -0.30f && cx < -0.10f && cz > 0.95f && cz < 1.15f && maxX < -0.10f;
			if (skirt)
			{
				skirtTriangles += island.Count;
				skirtIslands++;
			}
			else if (leaf)
			{
				leafTriangles += island.Count;
				leafIslands++;
			}
			if (skirt || leaf)
			{
				foreach (int t in island)
				{
					remove[t] = true;
				}
			}
		}
		if (skirtTriangles != SkirtTriangles || skirtIslands != SkirtIslands || leafTriangles != LeafTriangles || leafIslands != LeafIslands)
		{
			Debug.LogWarning("[SPRK-COSTUME] " + source.name + ": skirt " + skirtTriangles + "/" + skirtIslands + " leaves " + leafTriangles + "/" + leafIslands + " (expected " + SkirtTriangles + "/" + SkirtIslands + ", " + LeafTriangles + "/" + LeafIslands + "), not patched");
			return null;
		}
		int[] kept = new int[triangles.Length - (skirtTriangles + leafTriangles) * 3];
		int n = 0;
		for (int t = 0; t < remove.Length; t++)
		{
			if (!remove[t])
			{
				kept[n++] = triangles[t * 3];
				kept[n++] = triangles[t * 3 + 1];
				kept[n++] = triangles[t * 3 + 2];
			}
		}
		Mesh clean = UnityEngine.Object.Instantiate(source);
		clean.name = source.name + " SPRK " + FreyBeachNew;
		clean.hideFlags = HideFlags.DontSave;
		clean.SetTriangles(kept, FabricSubmesh, calculateBounds: false);
		Debug.Log("[SPRK-COSTUME] " + source.name + ": removed skirt " + skirtTriangles + " + leaves " + leafTriangles + " triangles for " + FreyBeachNew);
		return clean;
	}

	private static int Find(int[] parent, int a)
	{
		while (parent[a] != a)
		{
			parent[a] = parent[parent[a]];
			a = parent[a];
		}
		return a;
	}

	private static void Union(int[] parent, int a, int b)
	{
		int ra = Find(parent, a);
		int rb = Find(parent, b);
		if (ra != rb)
		{
			parent[ra] = rb;
		}
	}
}
