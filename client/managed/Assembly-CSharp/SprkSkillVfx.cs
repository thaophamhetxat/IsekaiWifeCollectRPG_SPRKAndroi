using System.Collections.Generic;
using NGame2.NBattleView;
using NGame2.NNodeTree;
using NGame2.NNodeTree.NRuntime;
using UnityEngine;

/// <summary>
/// SPRK Siegfried perk S1 Dark: while Divine Power is active the perk's passive (60010312) keeps the
/// state "10320_7" on him and Divine Strike's hit area is 1.5x (table); this makes the effects of
/// Divine Strike 1.5x too. The battle thread tells the view about the state through ChangeState
/// (Creature.OnMessageFast); the node tree gives every effect the skill that started it
/// (BeginFireSkill adds "SprkSkillIndex"). Nothing else is scaled.
/// </summary>
public static class SprkSkillVfx
{
	public const string BoostState = "10320_7";

	public const int DivineStrike = 10310;

	public const float BoostScale = 1.5f;

	public static readonly StringKey SkillIndexKey = StringKey.Get("SprkSkillIndex");

	private static readonly HashSet<int> Boosted = new HashSet<int>();

	public static void OnState(int creatureUid, string stateType, bool added)
	{
		if (stateType != BoostState)
		{
			return;
		}
		if (added)
		{
			Boosted.Add(creatureUid);
		}
		else
		{
			Boosted.Remove(creatureUid);
		}
	}

	public static Vector3 Scale(Vector3 value, IVariable variable)
	{
		if (Boosted.Count == 0 || variable == null)
		{
			return value;
		}
		if (variable.GetValue<long>(SkillIndexKey) != DivineStrike)
		{
			return value;
		}
		long uid = variable.GetValue<long>(VariableKeyword.Myself);
		if (uid == 0 || !Boosted.Contains((int)uid))
		{
			return value;
		}
		return value * BoostScale;
	}
}
