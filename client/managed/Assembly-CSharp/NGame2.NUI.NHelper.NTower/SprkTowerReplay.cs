using System;
using NGame2.NAccount;
using NShared;
using NVespa;
using NVespa.NGlobal;
using NVespa.NSingleton;
using Math = System.Math;

namespace NGame2.NUI.NHelper.NTower;

/// <summary>
/// SPRK: Tower of Challenge floors 81-150 (tower 21) are monthly floors. A battle on a floor
/// already passed this period is a replay: it costs <see cref="ReplayRuby"/> Rubies instead of
/// the floor's one and pays the floor's RepeatRewardIndex (sure gold, two 5% rolls). "Passed"
/// is Floor &lt;= CompletedFloor or the floor's monthly big reward already claimed
/// (TowerInfo.SprkClaimedFloors), so a paid reset does not make replays cheap. The server
/// (dungeons::replay_cost, BattleRules TowerReplayCost) charges the same and is the authority.
/// </summary>
public static class SprkTowerReplay
{
	public const int Tower = 21;

	public const int FirstFloor = 81;

	public const int ReplayRuby = 100;

	public static bool IsMonthlyFloor(TowerFloorData floor)
	{
		return floor != null && floor.TowerIndex == Tower && floor.Floor >= FirstFloor;
	}

	public static TowerInfo Info()
	{
		return GlobalAutoBehaviour<AccountManager>.instance?.TowerManager?.Get(Tower);
	}

	public static bool IsClaimed(TowerInfo info, int floor)
	{
		return info?.SprkClaimedFloors != null && Array.IndexOf(info.SprkClaimedFloors, floor) >= 0;
	}

	public static bool IsPassed(TowerFloorData floor, TowerInfo info)
	{
		return IsMonthlyFloor(floor) && info != null && (floor.Floor <= info.CompletedFloor || IsClaimed(info, floor.Floor));
	}

	/// <summary>The Rubies a battle on <paramref name="floor"/> costs now.</summary>
	public static long Cost(TowerFloorData floor, long nativeCost)
	{
		return IsPassed(floor, Info()) ? ReplayRuby : nativeCost;
	}

	/// <summary>The reward row's drop rate sits under the icon, where the tower window's reward
	/// box clips it: move it up onto the icon, where an item's count goes.</summary>
	public static void RaiseRatioLabel(UnityEngine.Component icon)
	{
		foreach (UILabel label in icon.GetComponentsInChildren<UILabel>(true))
		{
			if (label.name == "Label_Ratio")
			{
				UnityEngine.Vector3 position = label.transform.localPosition;
				label.transform.localPosition = new UnityEngine.Vector3(position.x, RatioLabelY, position.z);
			}
		}
	}

	/// <summary>Local Y of Label_Ratio on the icon's bottom line, where a currency's amount sits
	/// (the native -110 is below the icon, outside the reward box).</summary>
	public const float RatioLabelY = -28f;

	private static string _rewardTitle;

	/// <summary>The window's "Reward" caption: "Replay reward" on a passed monthly floor,
	/// the game's own text otherwise.</summary>
	public static void SetRewardTitle(UnityEngine.Component window, TowerFloorData floor)
	{
		UnityEngine.Transform caption = window.transform.Find("Panel/Root/ChallengeTower/Sprite_RewardBg/Label");
		UILabel label = (caption != null) ? caption.GetComponent<UILabel>() : null;
		if (label == null)
		{
			return;
		}
		if (_rewardTitle == null || (label.text != ReplayTitle()))
		{
			_rewardTitle = label.text;
		}
		bool replay = IsPassed(floor, Info());
		// The caption's localizer would put the game's text back when the window shows.
		foreach (UnityEngine.MonoBehaviour behaviour in label.GetComponents<UnityEngine.MonoBehaviour>())
		{
			if (behaviour != null && behaviour.GetType().Name.Contains("Locali"))
			{
				behaviour.enabled = !replay;
			}
		}
		label.text = replay ? ReplayTitle() : _rewardTitle;
		// The icons' drop-rate parts are built a frame later: move their labels then.
		UnityEngine.MonoBehaviour host = window as UnityEngine.MonoBehaviour;
		if (host != null && host.isActiveAndEnabled)
		{
			host.StartCoroutine(RaiseRatioLabelsLater(window));
		}
	}

	private static System.Collections.IEnumerator RaiseRatioLabelsLater(UnityEngine.Component window)
	{
		for (int frame = 0; frame < 3; frame++)
		{
			yield return null;
			if (window == null)
			{
				yield break;
			}
			RaiseRatioLabel(window);
		}
	}

	private static string ReplayTitle()
	{
		return (SingletonAuto<NVespa.NGlobal.LocalizationManager>.instance.Language == UnityEngine.SystemLanguage.Vietnamese) ? "Thưởng đánh lại" : "Replay reward";
	}

	/// <summary>
	/// What a tower sweep of <paramref name="count"/> stages costs, stage by stage as the server
	/// runs it (dispatch::sweep_stages): floors CompletedFloor+1 upward, the last floor ever
	/// cleared repeated. Tower keys for floors 1-80, Rubies for 81+ (a floor becomes passed once
	/// its stage is cleared).
	/// </summary>
	public static void SweepCost(TowerInfo info, int bestFloor, long count, out long keys, out long rubies)
	{
		keys = 0L;
		rubies = 0L;
		int completed = info?.CompletedFloor ?? 0;
		int start = Math.Min(completed + 1, bestFloor);
		for (long stage = 0L; stage < count; stage++)
		{
			int target = (int)Math.Min(start + stage, bestFloor);
			TowerFloorData floor = GameRoot.Instance.TowerFloorDataContainer.GetData(Tower, target);
			if (floor == null)
			{
				continue;
			}
			if (!IsMonthlyFloor(floor))
			{
				CampaignDungeonData dungeon = GameRoot.Instance.CampaignDungeonDataContainer.GetData(floor.ChapterIndex, floor.DungeonIndex);
				keys += (dungeon != null) ? (dungeon.ReqStamina + dungeon.AdvancedReqStamina) : 1;
			}
			else
			{
				bool passed = target <= completed || IsClaimed(info, target);
				rubies += passed ? ReplayRuby : (floor.BattleStartCost + floor.BattleEndCost);
			}
			completed = Math.Max(completed, target);
		}
	}
}
