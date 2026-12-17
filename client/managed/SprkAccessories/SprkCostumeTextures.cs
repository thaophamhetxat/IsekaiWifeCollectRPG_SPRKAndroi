using System;
using System.Collections.Generic;
using System.IO;
using UnityEngine;

// Recoloured copies of a model, selected by the costume's BodyPrefix (SprkModelVariants adds the
// model under that prefix). Each creature instance gets materials that show textures SPRK ships as
// PNGs embedded in this assembly (SprkCostumeTex.<name>.png); the bundle and its materials are
// never changed, so the original costumes keep their look, even in the same battle. No bundle is
// repacked and no asset version is published.
//
// Hero 103 Siegfried (Monster.SiegFried.Corrupted, docs/heroes/siegfried.md):
// - BlackKing (costume 10307, 4 stars) "Hắc Vương": black steel armour with red, black cape with
//   dark red patterns, red gems; hair and the cracked face unchanged.
// - EmeraldKing (costume 10308, 5 stars) "Ngọc Vương": silver armour, deep gold, emerald gems,
//   the white cape unchanged, the face without the fallen cracks (the NPC form's face; both faces
//   share one UV layout) and the NPC form's eyes.
// The textures are made by client/tools/SiegfriedArt/recolor_siegfried.py.
public static class SprkCostumeTextures
{
	private sealed class Variant
	{
		public string Prefix;

		// Texture asset name in the bundle -> embedded PNG name.
		public Dictionary<string, string> Swaps;
	}

	private sealed class Entry
	{
		public Material Source;

		// Null when the source material shows none of the variant's textures.
		public Material Copy;
	}

	public const string SiegfriedBlackKing = "BlackKing";

	public const string SiegfriedEmeraldKing = "EmeraldKing";

	private const string SiegfriedBody = "Monster_Siegfried_Corrupted_Body_D";

	private const string SiegfriedWeapon = "Monster_Siegfried_Corrupted_Weapon_D";

	private const string SiegfriedEye = "Monster_Siegfried_Corrupted_Eye_D";

	private static readonly Variant[] Variants = new Variant[2]
	{
		new Variant
		{
			Prefix = SiegfriedBlackKing,
			Swaps = new Dictionary<string, string>(StringComparer.Ordinal)
			{
				{ SiegfriedBody, "Siegfried_BlackKing_Body" },
				{ SiegfriedWeapon, "Siegfried_BlackKing_Weapon" }
			}
		},
		new Variant
		{
			Prefix = SiegfriedEmeraldKing,
			Swaps = new Dictionary<string, string>(StringComparer.Ordinal)
			{
				{ SiegfriedBody, "Siegfried_EmeraldKing_Body" },
				{ SiegfriedWeapon, "Siegfried_EmeraldKing_Weapon" },
				{ SiegfriedEye, "Siegfried_EmeraldKing_Eye" }
			}
		}
	};

	private static readonly Dictionary<string, Texture2D> textures = new Dictionary<string, Texture2D>(StringComparer.Ordinal);

	private static readonly HashSet<string> failed = new HashSet<string>(StringComparer.Ordinal);

	// Per source material (instance ID) and prefix.
	private static readonly Dictionary<string, Entry> materials = new Dictionary<string, Entry>(StringComparer.Ordinal);

	private static readonly List<string> stale = new List<string>();

	private static readonly List<Material> buffer = new List<Material>();

	public static bool IsVariant(string prefix)
	{
		return Find(prefix) != null;
	}

	// Called right after CreatureInstance instantiates its model.
	public static void Apply(string prefix, GameObject model)
	{
		Variant variant = Find(prefix);
		if (variant == null || model == null)
		{
			return;
		}
		try
		{
			Purge();
			int swapped = 0;
			foreach (Renderer renderer in model.GetComponentsInChildren<Renderer>(includeInactive: true))
			{
				if (renderer == null)
				{
					continue;
				}
				buffer.Clear();
				renderer.GetSharedMaterials(buffer);
				bool changed = false;
				for (int i = 0; i < buffer.Count; i++)
				{
					Material copy = Copy(variant, buffer[i]);
					if (copy != null)
					{
						buffer[i] = copy;
						changed = true;
						swapped++;
					}
				}
				if (changed)
				{
					renderer.sharedMaterials = buffer.ToArray();
				}
			}
			buffer.Clear();
			if (swapped == 0)
			{
				Debug.LogError("[SPRK-COSTUME] " + prefix + ": no material of " + model.name + " shows a recoloured texture");
			}
		}
		catch (Exception ex)
		{
			Debug.LogError("[SPRK-COSTUME] " + prefix + " textures failed: " + ex);
		}
	}

	private static Variant Find(string prefix)
	{
		if (string.IsNullOrEmpty(prefix))
		{
			return null;
		}
		foreach (Variant variant in Variants)
		{
			if (string.Equals(variant.Prefix, prefix, StringComparison.Ordinal))
			{
				return variant;
			}
		}
		return null;
	}

	private static Material Copy(Variant variant, Material source)
	{
		if (source == null)
		{
			return null;
		}
		string key = source.GetInstanceID() + "/" + variant.Prefix;
		if (materials.TryGetValue(key, out Entry entry) && entry.Source == source)
		{
			return entry.Copy;
		}
		entry = new Entry
		{
			Source = source
		};
		materials[key] = entry;
		if (!source.HasProperty("_MainTex"))
		{
			return null;
		}
		Texture main = source.GetTexture("_MainTex");
		if (main == null || !variant.Swaps.TryGetValue(main.name, out string resource))
		{
			return null;
		}
		Texture2D texture = Load(resource);
		if (texture == null)
		{
			return null;
		}
		entry.Copy = new Material(source)
		{
			name = source.name + " (SPRK " + variant.Prefix + ")",
			hideFlags = HideFlags.HideAndDontSave
		};
		entry.Copy.SetTexture("_MainTex", texture);
		return entry.Copy;
	}

	private static Texture2D Load(string name)
	{
		if (textures.TryGetValue(name, out Texture2D texture) && texture != null)
		{
			return texture;
		}
		if (failed.Contains(name))
		{
			return null;
		}
		try
		{
			byte[] data = SprkEmbeddedResources.Read(typeof(SprkCostumeTextures).Assembly, "SprkCostumeTex." + name + ".png") ?? throw new FileNotFoundException(name);
			texture = new Texture2D(2, 2, TextureFormat.RGBA32, mipChain: true);
			if (!texture.LoadImage(data, markNonReadable: true))
			{
				throw new InvalidDataException(name);
			}
			texture.name = "SPRK " + name;
			texture.wrapMode = TextureWrapMode.Clamp;
			texture.filterMode = FilterMode.Bilinear;
			texture.hideFlags = HideFlags.HideAndDontSave;
			textures[name] = texture;
			return texture;
		}
		catch (Exception ex)
		{
			failed.Add(name);
			Debug.LogError("[SPRK-COSTUME] texture " + name + " failed to load: " + ex.Message);
			return null;
		}
	}

	// Drops copies whose source material was unloaded with its bundle.
	private static void Purge()
	{
		stale.Clear();
		foreach (KeyValuePair<string, Entry> pair in materials)
		{
			if (pair.Value.Source == null)
			{
				stale.Add(pair.Key);
			}
		}
		foreach (string key in stale)
		{
			if (materials.TryGetValue(key, out Entry entry) && entry.Copy != null)
			{
				UnityEngine.Object.Destroy(entry.Copy);
			}
			materials.Remove(key);
		}
		stale.Clear();
	}
}
