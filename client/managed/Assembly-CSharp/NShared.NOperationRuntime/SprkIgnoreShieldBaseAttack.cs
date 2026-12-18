namespace NShared.NOperationRuntime;

/// <summary>
/// SPRK Siegfried perk S4 Light: while this operation lives, the owner's basic-attack hits (crits
/// too) carry DamageFlag.IgnoreShield, so no shield of the target absorbs them. GiveDamage tags
/// basic attacks with DamageFlag.SprkBaseAttack before the attacker's flag modifiers run. Skills
/// are untouched.
/// </summary>
public class SprkIgnoreShieldBaseAttack : BaseOperationRuntime, IDamageFlagModifier, IBaseDamageModifier, ISnapshotObject
{
	protected override void OnBegin()
	{
		base.OnBegin();
		base.OperationInfo.Creature.StatController.AddFlagModifier(this);
	}

	protected override void OnEnd()
	{
		base.OnEnd();
		base.OperationInfo.Creature.StatController.RemoveFlagModifier(this);
	}

	bool IDamageFlagModifier.Modify(BattleCreature damaged, ref DamageFlag damageFlag)
	{
		if ((damageFlag & DamageFlag.SprkBaseAttack) == DamageFlag.None)
		{
			return false;
		}
		damageFlag |= DamageFlag.IgnoreShield;
		return true;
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
