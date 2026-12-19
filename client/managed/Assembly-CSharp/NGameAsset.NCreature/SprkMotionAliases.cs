using System;
using System.Collections.Generic;
using NVespa;

namespace NGameAsset.NCreature;

// Motions that a model lacks, played with another motion of the same model. The raid model
// Monster.SiegFried.Corrupted (hero 103 Siegfried) has no Victory, Lose, Looting, Dash or Idle
// clips; without an alias the battle result and loot screens leave him frozen. The recruit and
// transcendence scenes (SprkNodeTreeFallbacks) play the emotion motions Get and Transcendence,
// which he lacks too: both use his Advant entrance. Aliases only
// apply when the model has no clip for the motion and never borrow another model's clips.
// See docs/heroes/siegfried.md.
public static class SprkMotionAliases
{
	private sealed class Alias
	{
		public string ModelCode;

		public AnimationKeyData Motion;

		public AnimationKeyData Source;
	}

	private static readonly Alias[] Aliases = new Alias[15]
	{
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("Victory"), Source = AnimationKeyData.CreateNamedAction("Advant") },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("Lose"), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Down) },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Looting), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.BattleIdle) },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("Dash"), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Run) },
		// Idle is the idle outside battle (Action.MotionIdle: battles play BattleIdle): hero screens,
		// lobbies, shops, the battle result. He stands upright there, as on the hero info screen
		// (Hero3DViewPanel): the NPC form and the star costumes with the NPC's Calm, the raid form
		// with Stop. The first source the model has wins; the battle stance is the last resort.
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Idle), Source = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "Calm") },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Idle), Source = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "Stop") },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Idle), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.BattleIdle) },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "Get"), Source = AnimationKeyData.CreateNamedAction("Advant") },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "Transcendence"), Source = AnimationKeyData.CreateNamedAction("Advant") },
		// Prompt Siegfried SW: the soul weapon liberation scene (SoulWeaponGet, then its loop) and the
		// soul weapon's use in battle (SoulWeaponSkill1); without them he stands in his bind pose.
		// Both key kinds are listed because the scene and the skill ask for them differently.
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("SoulWeaponGet"), Source = AnimationKeyData.CreateNamedAction("Advant") },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "SoulWeaponGet"), Source = AnimationKeyData.CreateNamedAction("Advant") },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("SoulWeaponGetLoop"), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.BattleIdle) },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "SoulWeaponGetLoop"), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.BattleIdle) },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("SoulWeaponSkill1"), Source = AnimationKeyData.CreateNamedAction("Skill2") },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, "SoulWeaponSkill1"), Source = AnimationKeyData.CreateNamedAction("Skill2") }
	};

	// Builder codes carry a "Creature." prefix; creature stocks use the bare model code.
	private static bool IsModel(Alias alias, string modelCode)
	{
		if (modelCode.StartsWith("Creature.", StringComparison.Ordinal))
		{
			modelCode = modelCode.Substring("Creature.".Length);
		}
		return string.Equals(alias.ModelCode, modelCode, StringComparison.Ordinal);
	}

	// The motions a model's motion may play instead, in order of preference.
	public static List<AnimationKeyData> Sources(string modelCode, AnimationKeyData motion)
	{
		List<AnimationKeyData> sources = new List<AnimationKeyData>();
		if (!String_Extension_Method.IsNullOrEmpty(modelCode))
		{
			foreach (Alias alias in Aliases)
			{
				if (IsModel(alias, modelCode) && AnimationKeyData.Comparer.Default.Equals(alias.Motion, motion))
				{
					sources.Add(alias.Source);
				}
			}
		}
		return sources;
	}

	// Whether the key is an emotion clip some aliased motion of the model may play: those load
	// only at the IncludeFacial level and are not preloaded, so the loader asks for them here.
	public static bool IsEmotionSource(string modelCode, AnimationKeyData key)
	{
		if (key.MotionType != DefineCreature.EMotion.EmotiMotion || String_Extension_Method.IsNullOrEmpty(modelCode))
		{
			return false;
		}
		foreach (Alias alias in Aliases)
		{
			if (IsModel(alias, modelCode) && AnimationKeyData.Comparer.Default.Equals(alias.Source, key))
			{
				return true;
			}
		}
		return false;
	}

	// Adds to a load list the clip each aliased motion will play when the list has neither the
	// motion nor an earlier source: its first source the model has (all: every clip of the model).
	public static void AddSourceClips(string modelCode, List<AnimationData> all, List<AnimationData> list)
	{
		if (String_Extension_Method.IsNullOrEmpty(modelCode) || all == null || list == null)
		{
			return;
		}
		HashSet<AnimationKeyData> done = new HashSet<AnimationKeyData>(AnimationKeyData.Comparer.Default);
		foreach (Alias alias in Aliases)
		{
			if (!IsModel(alias, modelCode) || done.Contains(alias.Motion) || Find(list, alias.Motion) != null)
			{
				continue;
			}
			if (Find(list, alias.Source) != null)
			{
				done.Add(alias.Motion);
				continue;
			}
			AnimationData clip = Find(all, alias.Source);
			if (clip != null)
			{
				list.Add(clip);
				done.Add(alias.Motion);
			}
		}
	}

	private static AnimationData Find(List<AnimationData> clips, AnimationKeyData key)
	{
		foreach (AnimationData clip in clips)
		{
			if (clip != null && AnimationKeyData.Comparer.Default.Equals(clip.Key, key))
			{
				return clip;
			}
		}
		return null;
	}

	// Adds each missing aliased motion to a creature's loaded motions, pointing at the source
	// motion's data (so the source clip plays under the alias key).
	public static void AddTo(string modelCode, IncreaseDic<AnimationKeyData, IAnimationData> animations)
	{
		if (String_Extension_Method.IsNullOrEmpty(modelCode) || animations == null)
		{
			return;
		}
		foreach (Alias alias in Aliases)
		{
			if (IsModel(alias, modelCode) && !animations.ContainsKey(alias.Motion))
			{
				IAnimationData data = animations.GETVALUE(alias.Source, null);
				if (data != null)
				{
					animations.Add(alias.Motion, data);
					NGame2.NNodeTree.SprkNodeTreeAliases.Report("[SPRK-MOTION] " + modelCode + ": " + alias.Motion.PlayName + " -> " + data.GetKey().PlayName);
				}
			}
		}
	}
}
