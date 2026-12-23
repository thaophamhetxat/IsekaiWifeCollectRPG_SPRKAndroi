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
// move the cape (SprkCapeKeeper keeps it behind the back). See docs/heroes/siegfried.md.
//
// The star costumes 10307 (BlackKing) and 10308 (EmeraldKing) are the raid model and its sword
// under a new prefix (BodyPrefix and WeaponPrefix), recoloured per instance by
// SprkCostumeTextures, with the NPC's Calm clip added for the hero screen's idle (Hero3DViewPanel).
public static class SprkModelVariants
{
	private sealed class Variant
	{
		public string Catalog;

		// Catalog whose first model is added under Prefix (the catalog itself for a recoloured copy).
		public string ModelCatalog;

		// Catalog whose clips come first in the model's list.
		public string ClipCatalog;

		public string Prefix;

		// Weapon list that gets ModelCatalog's weapon model under Prefix; null keeps the catalog's.
		public string WeaponName;

		// Motion types taken from ClipCatalog.
		public DefineCreature.EMotion[] ClipMotions;

		// NamedAction names taken from ClipCatalog; null takes none.
		public string[] ClipActions;

		// EmotiMotion names taken from ClipCatalog; null takes every EmotiMotion.
		public string[] ClipEmotions;
	}

	public const string SiegfriedNpcPrefix = "NpcForm";

	// ModelPrefix of creature 25103 and of its visual (client/tables/siegfried/84, 86).
	public const string ArcdimSummonPrefix = "SprkDelta";

	private const string ArcdimZeta = "Creature.Boss.PredatorMK-X.Magician";

	private const string ArcdimDelta = "Creature.Boss.PredatorMK-X.Warrior";

	private const string SiegfriedRaid = "Creature.Monster.SiegFried.Corrupted";

	private const string SiegfriedNpc = "Creature.NPC.Siegfried";

	private static readonly Variant[] Variants = new Variant[4]
	{
		new Variant
		{
			Catalog = SiegfriedRaid,
			ModelCatalog = SiegfriedNpc,
			ClipCatalog = SiegfriedNpc,
			Prefix = SiegfriedNpcPrefix,
			WeaponName = "Weapon1",
			ClipMotions = new DefineCreature.EMotion[4]
			{
				DefineCreature.EMotion.BattleIdle,
				DefineCreature.EMotion.Run,
				DefineCreature.EMotion.Down,
				DefineCreature.EMotion.Getup
			},
			ClipEmotions = null
		},
		new Variant
		{
			Catalog = SiegfriedRaid,
			ModelCatalog = SiegfriedRaid,
			ClipCatalog = SiegfriedNpc,
			Prefix = SprkCostumeTextures.SiegfriedBlackKing,
			WeaponName = "Weapon1",
			ClipMotions = new DefineCreature.EMotion[0],
			ClipEmotions = new string[1] { "Calm" }
		},
		new Variant
		{
			Catalog = SiegfriedRaid,
			ModelCatalog = SiegfriedRaid,
			ClipCatalog = SiegfriedNpc,
			Prefix = SprkCostumeTextures.SiegfriedEmeraldKing,
			WeaponName = "Weapon1",
			ClipMotions = new DefineCreature.EMotion[0],
			ClipEmotions = new string[1] { "Calm" }
		},
		// Siegfried's soul weapon summon: ARCDIM X Zeta, a caster without a run or a melee clip, with
		// ARCDIM X Delta's run, slash and blade spin (both rigs share the same 85 bones and paths).
		new Variant
		{
			Catalog = ArcdimZeta,
			ModelCatalog = ArcdimZeta,
			ClipCatalog = ArcdimDelta,
			Prefix = ArcdimSummonPrefix,
			WeaponName = null,
			ClipMotions = new DefineCreature.EMotion[1] { DefineCreature.EMotion.Run },
			ClipActions = new string[2] { "Attack1", "Skill1" },
			ClipEmotions = new string[0]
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
				Debug.LogError("[SPRK-MODEL] " + catalog + " + " + variant.Prefix + " failed: " + ex.Message);
			}
		}
	}

	private static void Add(Variant variant, Builder builder, JsonRead root)
	{
		foreach (ModelData existing in builder.ModelList)
		{
			if (existing.Prefix == variant.Prefix)
			{
				return;
			}
		}
		Builder source = Open(variant.ModelCatalog, root);
		Builder clipSource = (variant.ClipCatalog == variant.ModelCatalog) ? source : Open(variant.ClipCatalog, root);
		if (source == null || clipSource == null)
		{
			return;
		}
		ModelData model = source.ModelList[0];
		model.Prefix = variant.Prefix;
		// The model's own lists replace the catalog's: clips (merged) and facial meshes (the
		// model catalog's, since the facial nodes are named after its model).
		List<AnimationData> clips = new List<AnimationData>();
		foreach (AnimationData clip in clipSource.AnimationList)
		{
			if (Takes(variant, clip.Key))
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
		string weapon = "catalog weapon";
		if (variant.WeaponName != null)
		{
			weapon = "no weapon";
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
				Debug.LogError("[SPRK-MODEL] " + variant.ModelCatalog + " has no " + variant.WeaponName);
			}
		}
		NGame2.NNodeTree.SprkNodeTreeAliases.Report("[SPRK-MODEL] " + variant.Catalog + " + " + variant.Prefix + " <- " + variant.ModelCatalog + ": " + clips.Count + " clips (" + own + " from " + variant.ClipCatalog + "), " + source.FacialModelList.Count + " facial, " + weapon);
	}

	// A fresh copy of a catalog entry, so the added model is not one the catalog already lists.
	private static Builder Open(string catalog, JsonRead root)
	{
		JsonRead json = root[catalog];
		Builder builder = new Builder();
		if (!json.IsObject() || !builder.Open(catalog, json) || builder.ModelList.Count == 0)
		{
			Debug.LogError("[SPRK-MODEL] " + catalog + " not found");
			return null;
		}
		return builder;
	}

	private static bool Takes(Variant variant, AnimationKeyData key)
	{
		if (key.MotionType == DefineCreature.EMotion.EmotiMotion)
		{
			return variant.ClipEmotions == null || Array.IndexOf(variant.ClipEmotions, key.Name) >= 0;
		}
		if (key.MotionType == DefineCreature.EMotion.NamedAction)
		{
			return variant.ClipActions != null && Array.IndexOf(variant.ClipActions, key.Name) >= 0;
		}
		return Array.IndexOf(variant.ClipMotions, key.MotionType) >= 0;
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
