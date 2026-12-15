using System;

namespace NShared.NOperationRuntime;

/// <summary>
/// SPRK Prompt 7: the wedding ring's third PvE line. Damage the wearer takes from the ring's
/// own wife fighting on the enemy side (her hero, a costume of her, a boss/story/event form,
/// or a summon of hers) is cut by value 1 in per-mille. Value 0 is the wife's hero index.
/// Normal and critical hits, damage over time and reflected damage are cut; derived damage is
/// not, like ModAttackByRace. Who counts as the wife is SprkWeddingRing.IsEnemyWife. The
/// skill is dropped in PvP with the ring's other lines (SkillController).
/// </summary>
public class SprkModDamageFromWife : BaseOperationRuntime, IDamageModifier, IBaseDamageModifier, ISnapshotObject
{
	protected override void OnBegin()
	{
		base.OnBegin();
		base.OperationInfo.Creature.StatController.AddDamageModifier(this);
	}

	protected override void OnEnd()
	{
		base.OnEnd();
		base.OperationInfo.Creature.StatController.RemoveDamageModifier(this);
	}

	bool IDamageModifier.Modify(BattleCreature attacker, ref long amount, ref DamageFlag damageFlag)
	{
		if ((damageFlag & DamageFlag.DerivedDamage) != DamageFlag.None)
		{
			return false;
		}
		if (!SprkWeddingRing.IsEnemyWife(base.OperationInfo.Creature, attacker, base.OperationInfo.GetValueInt(0)))
		{
			return false;
		}
		int permille = base.OperationInfo.GetValueInt(1);
		if (permille <= 0)
		{
			return false;
		}
		amount = Math.Max(amount * (1000 - permille) / 1000, 0L);
		return true;
	}

	DamageModifiedType IDamageModifier.GetModifiedType()
	{
		return DamageModifiedType.Else;
	}

	DamagePipelinePosition IDamageModifier.GetPipelinePosition()
	{
		return DamagePipelinePosition.Final;
	}

	long IBaseDamageModifier.GetOperationUid()
	{
		return base.OperationInfo.Uid;
	}

	bool IBaseDamageModifier.IsValid()
	{
		return true;
	}
}
