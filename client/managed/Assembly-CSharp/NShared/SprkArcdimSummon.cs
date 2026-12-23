using NShared.NUtil;

namespace NShared;

// Siegfried's soul weapon (hero 103, Soul Sword of Serineu) summons ARCDIM Cross Zeta, the guardian
// of Serineu: creature 25103 (client/tables/siegfried/84-arcdim-creature.json), the ARCDIM X Zeta
// raid model playing ARCDIM X Delta's run, slash and blade spin (SprkModelVariants "SprkDelta").
// It appears at Siegfried, runs to the boss and plays a fixed 12 sec sequence:
//
//   run 1.0 | slash 2 hits 2.05 | slash 2 hits 2.05 | slash 1 hit 1.0 | spin 8 hits 2.9 |
//   slash 2 hits 2.05 (from 9.0) | dies at 11.2 and dissolves for 0.8 (NBattleView.Creature)
//
// The hits are 5 x 30%, 8 x 12.5% and 2 x 25% = 300% of Siegfried's ATK at the summon. Advancement 1
// (16 sec) plays the same sequence at 3/4 speed: the lifetime skills 2510302/2510304 fix its attack
// speed at 1000/750, which the skills and their animations both follow.
// The rules that tables cannot express live here:
// - no summon in PvP (the soul weapon's buffs still apply);
// - it inherits a share (operation value, 500 per mille) of every stat of Siegfried, buffs included,
//   except the two speeds (SpawnCreature);
// - the battle view draws it at 40% size, without HP bar (CreatureVisualTable "SprkArcdimSummon");
// - a new activation while it lives cancels the pending Die and restarts the sequence;
// - it dies with Siegfried.
// See docs/heroes/siegfried.md.
public static class SprkArcdimSummon
{
	public const int CreatureIndex = 25103;

	public const string VisualCode = "SprkArcdimSummon";

	public const int ScaleR = 400;

	// Length of the fade after its death (NBattleView.Creature).
	public const float DissolveSeconds = 0.8f;

	// The sequence, one skill per step (85-arcdim-skills.json).
	private static readonly int[] StepSkills = new int[5] { 2510300, 2510300, 2510305, 2510306, 2510307 };

	private static readonly int[] StepMs = new int[5] { 2050, 2050, 1000, 2900, 2050 };

	private const int SpinStep = 3;

	private const int FinaleStep = 4;

	// Latest start of the last slashes: their second hit (1.25) still lands before the Die (11.2).
	private const int LatestFinaleMs = 9900;

	private const int RunMs = 1000;

	private const int LifeMs = 12000;

	private const int FinaleMs = 3000;

	private const int MinRunSpeedMms = 3000;

	// After the opening run: a boss that keeps moving is caught up with at a sprint.
	private const int ChaseMs = 400;

	private const int MinChaseSpeedMms = 8000;

	// 10 m to the next wave's boss still reads as a run, not as a warp.
	private const int MaxChaseSpeedMms = 12000;

	// Time kept free before the spin for one more chase.
	private const int ChaseReserveMs = 500;

	private const int StrikeClearanceMm = 300;

	private static readonly int[] LifetimeSkills = new int[2] { 2510302, 2510304 };

	private const int AdvancementPassive = 93010301;

	public static bool IsStrike(int skillIndex)
	{
		return skillIndex == 2510300 || (skillIndex >= 2510305 && skillIndex <= 2510307);
	}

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
	// Advancement 1 (passive 93010301 on Siegfried) lengthens it from 12 to 16 sec. The last 0.8 of
	// those is the dissolve, so the Die comes at 11.2 (14.933).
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
		summon.StartArcdimSequence(summon.BattleInstance.MainTimer.GetCurrentTimeMs(), physicalAttack, advanced);
		SprkDamageLog.Note("ARCDIM_SPAWN\t" + summon.Uid + "\tatk=" + physicalAttack + "\tadv=" + advanced + "\t" + Compare(summoner, summon));
	}

	// "stat=summoner/summon" for the damage log.
	private static string Compare(BattleCreature summoner, BattleCreature summon)
	{
		string text = string.Empty;
		foreach (StatType stat in new StatType[] { StatType.MaxHp, StatType.PhysicalAttack, StatType.PhysicalDefense, StatType.MagicalDefense, StatType.PhysicalCriticalChance, StatType.PhysicalCriticalPower, StatType.AttackSpeed })
		{
			text += stat + "=" + (summoner?.StatController.GetFinalStat(stat) ?? 0L) + "/" + summon.StatController.GetFinalStat(stat) + " ";
		}
		return text;
	}

	// 16 sec instead of 12: every length of the sequence is 4/3 as long.
	private static long Scale(BattleCreature summon, long ms)
	{
		return summon.ArcdimAdvanced ? ms * 4 / 3 : ms;
	}

	// Plays the next step of the sequence once the previous one is over: runs to the target when it
	// is out of reach, then strikes. The last slashes wait for the last 3 sec.
	internal static void Update(BattleCreature summon)
	{
		int step = summon.ArcdimStep;
		if (step < 0 || step >= StepSkills.Length || summon.StatController.IsDead() || summon.SkillController.UsingSkillInfo != null)
		{
			return;
		}
		BattleInstance battle = summon.BattleInstance;
		if (battle.IsBattleClosingOrDisabled() || battle.IsBattleEnded() || summon.IsResting)
		{
			return;
		}
		long elapsedMs = battle.MainTimer.GetCurrentTimeMs() - summon.ArcdimStartedAtMs;
		bool finaleTime = elapsedMs >= Scale(summon, LifeMs - FinaleMs);
		// Behind schedule (a wave change, a far target): leave out the slashes that no
		// longer fit, so that the spin and the last slashes are not cut off.
		while (step < FinaleStep && !FitsBeforeFinale(summon, step, elapsedMs))
		{
			step++;
		}
		if (step == FinaleStep && !finaleTime)
		{
			return;
		}
		SkillData data = GameRoot.Instance.SkillDataContainer.GetData(StepSkills[step]);
		if (data == null)
		{
			NVespa.VespaDebug.LogError("ARCDIM strike skill " + StepSkills[step] + " is missing.");
			summon.SetArcdimStep(StepSkills.Length);
			return;
		}
		BattleCreatureList targets = battle.CreatureContainer.FindSkillTargetCreature(summon, data, checkOnly: true, null);
		BattleCreature target = (targets != null && targets.Count > 0) ? targets[0] : null;
		if (target == null || target.StatController.IsDead() || !Approach(summon, target))
		{
			return;
		}
		SkillUseResult result = summon.SkillController.UseSkill(data,
			new SkillUseOption(checkLevel: false, checkMp: false, manualTarget: target, checkReqHpRatio: false, isIgnoreCoolTime: true, isIgnoreSoloTime: true), null, forcedLevel: 1);
		if (result == SkillUseResult.Success)
		{
			SprkDamageLog.Note("ARCDIM_STEP\t" + summon.Uid + "\t" + step + "\t" + data.Index + "\t" + elapsedMs);
			summon.SetArcdimStep(step + 1);
		}
		else if (result != SkillUseResult.BattleDisabled && result != SkillUseResult.InvalidTarget && result != SkillUseResult.AlreadyUsing)
		{
			NVespa.VespaDebug.LogError("ARCDIM strike skill " + data.Index + " failed: " + result);
			summon.SetArcdimStep(step + 1);
		}
	}

	private static bool FitsBeforeFinale(BattleCreature summon, int step, long elapsedMs)
	{
		// A slash is worth playing only when the spin (100%) still fits after it.
		int leftMs = StepMs[step];
		if (step < SpinStep)
		{
			leftMs += StepMs[SpinStep] + ChaseReserveMs;
		}
		return elapsedMs + Scale(summon, leftMs) <= Scale(summon, LatestFinaleMs);
	}

	private static int Reach(BattleCreature summon, BattleCreature target)
	{
		int targetRadius = target.CreatureData.SizeMm * System.Math.Max(1000, target.CreateInfo.CreatureScaleR) / 1000;
		return targetRadius + summon.CreatureData.SizeMm * ScaleR / 1000 + StrikeClearanceMm;
	}

	private static long Distance(BattleCreature summon, BattleCreature target)
	{
		Vector3 offset = summon.TransformController.Position - target.TransformController.Position;
		offset.my = 0;
		return offset.Magnitude;
	}

	// True when it stands within reach of the target, facing it; otherwise it runs there, taking
	// about RunMs whatever the distance (ChaseMs once the opening run is over).
	private static bool Approach(BattleCreature summon, BattleCreature target)
	{
		TransformController transform = summon.TransformController;
		Vector3 targetPosition = target.TransformController.Position;
		int reach = Reach(summon, target);
		long distance = Distance(summon, target);
		MoveHandle move = transform.CurrentMoveHandle;
		if (distance <= reach + StrikeClearanceMm)
		{
			if (move != null)
			{
				transform.StopMove(raiseEvent: true);
			}
			transform.ViewPosition(targetPosition);
			return true;
		}
		Vector3 offset = transform.Position - targetPosition;
		offset.my = 0;
		Vector3 landing = targetPosition + offset.normalized * reach / 1000L;
		summon.BattleInstance.BattleArea.ValidateByGroupIndex(ref landing, target.CreateInfo.GroupIndex);
		Vector3 left = landing - transform.Position;
		left.my = 0;
		if (left.Magnitude <= StrikeClearanceMm)
		{
			// The battle area ends short of the target: this is as near as it gets.
			transform.ViewPosition(targetPosition);
			return true;
		}
		if (move != null)
		{
			Vector3 drift = move.TargetPosition - landing;
			drift.my = 0;
			if (drift.Magnitude < 2 * StrikeClearanceMm)
			{
				return false;
			}
		}
		bool chase = summon.ArcdimStep > 0 || summon.BattleInstance.MainTimer.GetCurrentTimeMs() - summon.ArcdimStartedAtMs >= Scale(summon, RunMs);
		int speedMms = (int)(chase
			? System.Math.Min(System.Math.Max(left.Magnitude * 1000 / ChaseMs, MinChaseSpeedMms), MaxChaseSpeedMms)
			: System.Math.Max(left.Magnitude * 1000 / Scale(summon, RunMs), MinRunSpeedMms));
		SprkDamageLog.Note("ARCDIM_RUN\t" + summon.Uid + "\t" + target.CreatureIndex + "\t" + distance + "\t" + reach + "\t" + speedMms);
		transform.MoveToPosition(landing, 0, speedMms, 0L, isManualMove: false);
		return false;
	}

	// A hit lands only where the animation is: on the target it struck at, or on another one that
	// took its place within reach.
	internal static bool CanHit(BattleCreature summon, BattleCreature[] targets, BattleCreature aimedAt)
	{
		if (summon.BattleInstance.IsBattleClosingOrDisabled() || targets == null || targets.Length == 0 || targets[0] == null || targets[0].StatController.IsDead())
		{
			return false;
		}
		return targets[0] == aimedAt || Distance(summon, targets[0]) <= 2 * Reach(summon, targets[0]);
	}

	// Called when a strike is cut off before its first hit (wave end): it is played again.
	internal static void OnStrikeCancelled(BattleCreature summon)
	{
		if (summon.ArcdimStep > 0)
		{
			summon.SetArcdimStep(summon.ArcdimStep - 1);
		}
	}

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
