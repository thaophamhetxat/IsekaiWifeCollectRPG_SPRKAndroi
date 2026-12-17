using System;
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

	private static readonly Alias[] Aliases = new Alias[13]
	{
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("Victory"), Source = AnimationKeyData.CreateNamedAction("Advant") },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("Lose"), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Down) },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Looting), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.BattleIdle) },
		new Alias { ModelCode = "Monster.SiegFried.Corrupted", Motion = AnimationKeyData.CreateNamedAction("Dash"), Source = AnimationKeyData.CreateMotionType(DefineCreature.EMotion.Run) },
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

	public static bool TryGetSource(string modelCode, AnimationKeyData motion, out AnimationKeyData source)
	{
		if (!String_Extension_Method.IsNullOrEmpty(modelCode))
		{
			foreach (Alias alias in Aliases)
			{
				if (IsModel(alias, modelCode) && AnimationKeyData.Comparer.Default.Equals(alias.Motion, motion))
				{
					source = alias.Source;
					return true;
				}
			}
		}
		source = default(AnimationKeyData);
		return false;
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
