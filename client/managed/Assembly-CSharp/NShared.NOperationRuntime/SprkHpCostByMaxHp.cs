using System;

namespace NShared.NOperationRuntime;

/// <summary>
/// SPRK Siegfried perk T5 Dark: the owner pays value 0 (in 1/10000 of its max HP, 2 = 0.02%)
/// straight from its HP, never below 1 HP. No damage event, defence, shield or trigger is
/// involved (like a skill's HP cost); the cost is only drawn over the owner (HealFlag.SprkHpCost).
/// </summary>
public class SprkHpCostByMaxHp : BaseOperationRuntime
{
	protected override void OnBegin()
	{
		base.OnBegin();
		BattleCreature creature = base.OperationInfo.Creature;
		if (creature == null || creature.StatController.IsDead() || creature.BattleInstance.IsBattleClosingOrDisabled())
		{
			return;
		}
		int tenThousandths = base.OperationInfo.GetValueInt(0);
		if (tenThousandths <= 0)
		{
			return;
		}
		StatController stat = creature.StatController;
		long cost = Math.Max(stat.GetMaxHp() * tenThousandths / 10000, 1L);
		long hp = stat.Hp;
		if (hp <= 1)
		{
			return;
		}
		stat.SetHp(Math.Max(hp - cost, 1L));
		creature.RaiseBattleEvent(new Heal
		{
			CreatureUid = creature.Uid,
			Amount = hp - stat.Hp,
			FinalHp = stat.Hp,
			HealFlag = HealFlag.SprkHpCost
		});
		SprkDamageLog.Note("HPCOST\t" + creature.Uid + "\t" + hp + "\t" + stat.Hp + "\t" + stat.GetMaxHp());
	}
}
