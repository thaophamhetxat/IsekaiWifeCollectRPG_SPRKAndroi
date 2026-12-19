using NShared.NUtil;

namespace NShared;

// Siegfried's soul weapon (hero 103, Soul Sword of Serineu) summons ARCDIM Cross Zeta, the guardian
// of Serineu: creature 25103 (client/tables/siegfried/84-arcdim-creature.json) with the ARCDIM X
// Zeta raid model. It strikes once per activation (skill 2510300) and lives 12 sec, 16 sec from
// advancement 1 (skills 2510302/2510304: Untargetable + a delayed Die that survives wave ends).
// The rules that tables cannot express live here:
// - no summon in PvP (the soul weapon's buffs still apply);
// - the battle view draws it at 40% size, without HP bar (CreatureVisualTable "SprkArcdimSummon");
// - a new activation while it lives cancels the pending Die before the new lifetime is scheduled;
// - it dies with Siegfried.
// See docs/heroes/siegfried.md.
public static class SprkArcdimSummon
{
	public const int CreatureIndex = 25103;

	public const string VisualCode = "SprkArcdimSummon";

	public const int ScaleR = 400;

	internal const int StrikeSkill = 2510300;

	private const int StrikeDelayMs = 500;

	private const int StrikeClearanceMm = 300;

	private static readonly int[] LifetimeSkills = new int[2] { 2510302, 2510304 };

	public static bool IsSummon(int creatureIndex)
	{
		return creatureIndex == CreatureIndex;
	}

	// True when the summon must not appear in this battle.
	public static bool IsBlocked(BattleInstance battleInstance, int creatureIndex)
	{
		return IsSummon(creatureIndex) && (battleInstance == null || SprkWeddingRing.IsPvp(battleInstance.DungeonData));
	}

	public static void Decorate(BattleCreatureCreateInfo createInfo, int creatureIndex)
	{
		if (createInfo != null && IsSummon(creatureIndex))
		{
			createInfo.VisualInfo = VisualCode;
			createInfo.CreatureScaleR = ScaleR;
		}
	}

	// Called when the summoner's living summon is refreshed instead of spawned again: the lifetime
	// skill that follows in the same activation schedules a fresh Die, so the old one goes.
	public static void CancelLifetime(BattleCreature summon)
	{
		if (summon == null || !IsSummon(summon.CreatureIndex))
		{
			return;
		}
		OperationQueue queue = summon.SkillController?.OperationQueue;
		if (queue == null)
		{
			return;
		}
		foreach (int skillIndex in LifetimeSkills)
		{
			for (int guard = 0; guard < 8 && queue.CancelReserve(0, skillIndex); guard++)
			{
			}
		}
	}

	// Starts (or restarts) the summon's lifetime right when it is summoned or refreshed: Untargetable
	// and a Die that survives wave ends. Done here rather than by a delayed UseSommoneeSkill on the
	// soul weapon skill, because delayed operations are cancelled at wave end and skills cannot be
	// used between waves, which left a summon summoned at a wave change alive and targetable.
	// Advancement 1 (passive 93010301 on Siegfried) lengthens it from 12 to 16 sec.
	public static void StartLifetime(BattleCreature summon, BattleCreature summoner)
	{
		if (summon == null || !IsSummon(summon.CreatureIndex))
		{
			return;
		}
		bool advanced = summoner?.SkillController?.PassiveSkillContainer?.GetPassiveSkill(AdvancementPassive) != null;
		SkillData data = GameRoot.Instance.SkillDataContainer.GetData(advanced ? LifetimeSkills[1] : LifetimeSkills[0]);
		if (data != null)
		{
			summon.SkillController.UseSkill(data, new SkillUseOption(checkOnly: false, checkLevel: false, checkMp: false, isEventSkill: false, manualTarget: null, checkBattleEnabled: false, checkReqHpRatio: false, isIgnoreCoolTime: true, isIgnoreSoloTime: true), null);
		}
		long physicalAttack = (summoner ?? summon).StatController.GetFinalStat(StatType.PhysicalAttack);
		summon.ScheduleArcdimStrike(summon.BattleInstance.MainTimer.GetCurrentTimeMs() + StrikeDelayMs, physicalAttack);
	}

	// The summon owns the one-shot cast. A wave transition can temporarily close combat or
	// leave no target, so keep the cast pending until a live enemy can be selected.
	internal static bool TryStrike(BattleCreature summon)
	{
		if (summon.StatController.IsDead())
		{
			return true;
		}
		if (summon.BattleInstance.IsBattleClosingOrDisabled() || summon.BattleInstance.IsBattleEnded() || summon.IsResting)
		{
			return false;
		}
		SkillData data = GameRoot.Instance.SkillDataContainer.GetData(StrikeSkill);
		if (data == null)
		{
			NVespa.VespaDebug.LogError("ARCDIM strike skill " + StrikeSkill + " is missing.");
			return true;
		}
		SkillUseResult result = summon.SkillController.UseSkill(data,
			new SkillUseOption(checkLevel: false, checkMp: false, checkReqHpRatio: false), null, forcedLevel: 1);
		if (result == SkillUseResult.BattleDisabled || result == SkillUseResult.InvalidTarget || result == SkillUseResult.AlreadyUsing)
		{
			return false;
		}
		if (result != SkillUseResult.Success)
		{
			NVespa.VespaDebug.LogError("ARCDIM strike skill " + StrikeSkill + " failed: " + result);
		}
		return true;
	}

	internal static void RetryStrike(BattleCreature summon)
	{
		summon.RetryArcdimStrikeAt(summon.BattleInstance.MainTimer.GetCurrentTimeMs() + StrikeDelayMs);
	}

	internal static void ApproachStrikeTarget(BattleCreature summon, BattleCreature target)
	{
		TransformController transform = summon.TransformController;
		Vector3 targetPosition = target.TransformController.Position;
		Vector3 offset = transform.Position - targetPosition;
		offset.my = 0;
		long distance = offset.Magnitude;
		int targetRadius = target.CreatureData.SizeMm * System.Math.Max(1000, target.CreateInfo.CreatureScaleR) / 1000;
		int reach = targetRadius + summon.CreatureData.SizeMm * ScaleR / 1000 + StrikeClearanceMm;
		if (distance < reach - StrikeClearanceMm / 2 || distance > reach + StrikeClearanceMm)
		{
			Vector3 approach = distance == 0 ? -transform.Direction : offset.normalized;
			Vector3 flank = new Vector3(-approach.mz, 0L, approach.mx);
			Vector3 landingDirection = (approach + flank * 600L / 1000L).normalized;
			Vector3 landing = targetPosition + landingDirection * reach / 1000L;
			summon.BattleInstance.BattleArea.ValidateByGroupIndex(ref landing, target.CreateInfo.GroupIndex);
			transform.SetPosition(landing, raiseEvent: true, SetPosition.SetPositionMethodType.Warp);
			SprkDamageLog.Note("ARCDIM_WARP\t" + summon.Uid + "\t" + target.CreatureIndex + "\t" + distance + "\t" + (landing - targetPosition).Magnitude);
		}
		transform.ViewPosition(targetPosition);
	}

	private const int AdvancementPassive = 93010301;

	public static void OnSummonerDied(BattleCreature summoner)
	{
		if (summoner?.BattleInstance?.CreatureContainer == null)
		{
			return;
		}
		BattleCreatureList children = summoner.BattleInstance.CreatureContainer.GetChildCreatureList(summoner.Uid, aliveOnly: true);
		for (int i = 0; i < children.Count; i++)
		{
			BattleCreature child = children[i];
			if (child != null && IsSummon(child.CreatureIndex) && !child.StatController.IsDead())
			{
				child.Die(0, 0L);
			}
		}
	}
}
