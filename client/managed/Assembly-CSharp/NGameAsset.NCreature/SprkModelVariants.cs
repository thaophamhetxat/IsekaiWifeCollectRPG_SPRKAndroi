using System;
using System.Collections.Generic;
using JsonBin;
using UnityEngine;

namespace NGameAsset.NCreature;

// Extra models served under another creature's catalog entry, selected by a costume's
// BodyPrefix/WeaponPrefix. A costume can change the star and prefixes but not the model code,
// so hero 103 Siegfried (model Monster.SiegFried.Corrupted) reaches his untainted NPC form
// (catalog Creature.NPC.Siegfried, costume 10306) only through models added to his own catalog.
// Nothing is repacked: the NPC bundles ship with the game on Windows and Android.
//
// Both rigs share the same 53 Bip001 bones (same paths). The NPC form keeps its own clips for
// standing, running, falling, getting up and the emotion motions (they animate its cape and
// armour skirt); attacks, skills, hits, death, stun and Advant use the raid clips, which do not
// move the cape. See docs/heroes/siegfried.md.
public static class SprkModelVariants
{
	private sealed class Variant
	{
		public string Catalog;

		public string SourceCatalog;

		public string Prefix;

		public string WeaponName;

		// Motion types taken from the source catalog's clips; every EmotiMotion is taken as well.
		public DefineCreature.EMotion[] SourceMotions;
	}

	public const string SiegfriedNpcPrefix = "NpcForm";

	private static readonly Variant[] Variants = new Variant[1]
	{
		new Variant
		{
			Catalog = "Creature.Monster.SiegFried.Corrupted",
			SourceCatalog = "Creature.NPC.Siegfried",
			Prefix = SiegfriedNpcPrefix,
			WeaponName = "Weapon1",
			SourceMotions = new DefineCreature.EMotion[4]
			{
				DefineCreature.EMotion.BattleIdle,
				DefineCreature.EMotion.Run,
				DefineCreature.EMotion.Down,
				DefineCreature.EMotion.Getup
			}
		}
	};

	// Called once per catalog when BuilderContainer builds it.
	public static void Extend(string catalog, Builder builder, JsonRead root)
	{
		if (builder == null)
		{
			return;
		}
		foreach (Variant variant in Variants)
		{
			if (!string.Equals(variant.Catalog, catalog, StringComparison.Ordinal))
			{
				continue;
			}
			try
			{
				Add(variant, builder, root);
			}
			catch (Exception ex)
			{
				Debug.LogError("[SPRK-MODEL] " + catalog + " + " + variant.SourceCatalog + " failed: " + ex.Message);
			}
		}
	}

	private static void Add(Variant variant, Builder builder, JsonRead root)
	{
		JsonRead json = root[variant.SourceCatalog];
		Builder source = new Builder();
		if (!json.IsObject() || !source.Open(variant.SourceCatalog, json) || source.ModelList.Count == 0)
		{
			Debug.LogError("[SPRK-MODEL] " + variant.SourceCatalog + " not found");
			return;
		}
		foreach (ModelData existing in builder.ModelList)
		{
			if (existing.Prefix == variant.Prefix)
			{
				return;
			}
		}
		ModelData model = source.ModelList[0];
		model.Prefix = variant.Prefix;
		// The model's own lists replace the catalog's: clips (merged) and facial meshes (the
		// source's, since the facial nodes are named after the source model).
		List<AnimationData> clips = new List<AnimationData>();
		foreach (AnimationData clip in source.AnimationList)
		{
			if (clip.Key.MotionType == DefineCreature.EMotion.EmotiMotion || Array.IndexOf(variant.SourceMotions, clip.Key.MotionType) >= 0)
			{
				clips.Add(clip);
			}
		}
		int own = clips.Count;
		foreach (AnimationData clip in builder.AnimationList)
		{
			if (!Contains(clips, clip.Key))
			{
				clips.Add(clip);
			}
		}
		model.SprkSetLists(clips, new List<FacialModelData>(source.FacialModelList));
		builder.ModelList.Add(model);
		string weapon = "no weapon";
		WeaponData target = FindWeapon(builder.WeaponList, variant.WeaponName);
		WeaponData sourceWeapon = FindWeapon(source.WeaponList, variant.WeaponName);
		if (target != null && sourceWeapon != null && sourceWeapon.ModelList.Count > 0)
		{
			ModelData weaponModel = sourceWeapon.ModelList[0];
			weaponModel.Prefix = variant.Prefix;
			target.ModelList.Add(weaponModel);
			weapon = "weapon star " + weaponModel.Star;
		}
		else
		{
			Debug.LogError("[SPRK-MODEL] " + variant.SourceCatalog + " has no " + variant.WeaponName);
		}
		NGame2.NNodeTree.SprkNodeTreeAliases.Report("[SPRK-MODEL] " + variant.Catalog + " + " + variant.Prefix + " <- " + variant.SourceCatalog + ": " + clips.Count + " clips (" + own + " own), " + source.FacialModelList.Count + " facial, " + weapon);
	}

	private static bool Contains(List<AnimationData> clips, AnimationKeyData key)
	{
		foreach (AnimationData clip in clips)
		{
			if (AnimationKeyData.Comparer.Default.Equals(clip.Key, key))
			{
				return true;
			}
		}
		return false;
	}

	private static WeaponData FindWeapon(List<WeaponData> weapons, string name)
	{
		foreach (WeaponData weapon in weapons)
		{
			if (weapon.Name == name)
			{
				return weapon;
			}
		}
		return null;
	}
}
