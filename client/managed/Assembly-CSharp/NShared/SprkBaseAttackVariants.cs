using System.Collections.Generic;

namespace NShared;

// Auto attacks that SPRK heroes swap in for their base attack (OnAuto passives, fired by
// SkillController.FireAutoSkill). The game fires OnAuto passives as skills, not base attacks, so
// they would lose Mana per attack (MpOnAttack) and OnBaseAttack triggers. A listed skill is fired
// as a base attack, exactly like the hero's BaseSkillIndex.
//
// 10301: Siegfried's S2 sweep (Prompt Siegfried 3B2), the raid boss's 3591001 pattern: Divine
// Power enables it for the buff, his auto attack then hits a 6.5 m circle. Raid bosses keep the
// game's behaviour. See docs/heroes/siegfried.md.
public static class SprkBaseAttackVariants
{
	private static readonly HashSet<int> Skills = new HashSet<int> { 10301 };

	public static bool IsBaseAttack(int skillIndex)
	{
		return Skills.Contains(skillIndex);
	}
}
