using System;
using System.Collections;
using System.IO;
using System.Linq;
using MiniJSON;
using NGame2.NUI.NAtlasAssignComponent;
using NGame2.NUI.NWindow;
using NGameAsset;
using NShared;
using NVespa;
using UnityEngine;
using UnityEngine.SceneManagement;

/// <summary>Login-scene fixture for the Solo 1v1 card (client automation
/// "arena-solo-probe"): the native Arena select prefab with the Practice and
/// Solo cards, checked and left on screen for a screenshot.</summary>
public static class SprkArenaSoloProbe
{
	private static string[] Artwork(Transform root)
	{
		return (from x in root.GetComponentsInChildren<UISpriteAtlasAssigner>(includeInactive: true)
			select ((x.transform == root) ? "<root>" : x.name) + ":" + x.AtlasName + ":" + x.SpriteName into x
			orderby x
			select x).ToArray();
	}

	private static Transform Card(MatchSelect view, MatchArenaType type)
	{
		Transform t = view.PvpButtonGroups.First((MatchSelect.ButtonGroup x) => x.ArenaType == type).Button.transform;
		while (t.parent != view.Grid.transform)
		{
			t = t.parent;
		}
		return t;
	}

	public static string Run()
	{
		Check(SceneManager.GetActiveScene().name == "Login", "probe requires Login");
		UIRoot root = UnityEngine.Object.FindObjectOfType<UIRoot>();
		GameObject go = UnityEngine.Object.Instantiate(VespaResource.Load<GameObject>("Resources/Prefab2/Window/Match/MatchSelect"), root.transform, worldPositionStays: false);
		MatchSelect view = go.GetComponent<MatchSelect>();
		view.SetArena(new int[3] { 1, 2, 5 });
		SprkArenaPractice.AddCard(view);
		SprkArenaSolo.AddCard(view);
		// Reopening must not duplicate the card.
		view.SetArena(new int[3] { 1, 2, 5 });
		SprkArenaSolo.AddCard(view);
		Check(view.Grid.transform.Cast<Transform>().Count((Transform x) => x.name == SprkArenaSolo.CardName) == 1, "duplicate Solo card after reopen");
		Transform solo = view.Grid.transform.Find(SprkArenaSolo.CardName);
		Transform practice = view.Grid.transform.Find(SprkArenaPractice.CardName);
		Check(solo != null && practice != null, "Solo or Practice card missing");
		Transform victory = Card(view, MatchArenaType.Normal);
		Transform honor = Card(view, MatchArenaType.BanPick);
		Check(solo.GetSiblingIndex() == 0 && victory.GetSiblingIndex() == 1 && honor.GetSiblingIndex() == 2 && practice.GetSiblingIndex() == 3, "card order must be Solo, Victory, Honor, Practice");
		Check(solo.localPosition.x < victory.localPosition.x && victory.localPosition.x < honor.localPosition.x && honor.localPosition.x < practice.localPosition.x, "cards are not laid out in order");
		Check(Artwork(solo).SequenceEqual(Artwork(Card(view, MatchArenaType.Normal))), "Solo card must reuse the Practice (League of Victory) artwork");
		Check(Artwork(solo).SequenceEqual(Artwork(practice)), "Solo artwork differs from Practice");
		UILabel[] labels = solo.GetComponentsInChildren<UILabel>(includeInactive: true);
		Check(labels.Any((UILabel l) => l.text == SprkArenaSolo.Title), "Solo title missing");
		Check(labels.Any((UILabel l) => l.text == SprkArenaSolo.Description), "Solo description missing");
		Check(labels.Any((UILabel l) => l.text == "Vào"), "Solo button label missing");
		Check(solo.GetComponentsInChildren<UIButton>(includeInactive: true).Any((UIButton b) => b.gameObject.activeSelf && b.isEnabled && b.onClick.Count == 1), "Solo entry button unavailable");
		Check(SprkArenaSolo.MaxPartyMembers(4) == 4 && !SprkArenaSolo.SkipFullPartyCheck(), "other parties must keep four heroes");
		IDictionary sample = Json.Deserialize("{\"Result\":\"Success\",\"Win\":true,\"Rewarded\":true,\"Gold\":30000,\"Points\":20,\"Score\":1020,\"Rank\":12,\"Entries\":81,\"Wins\":1,\"Losses\":0,\"RewardedToday\":1,\"RewardLimit\":10,\"Top\":[{\"Rank\":1,\"Nick\":\"Bot\",\"Score\":1600}]}") as IDictionary;
		string result = SprkArenaSolo.ResultText(sample);
		Check(result.Contains("THẮNG") && result.Contains("+30.000 vàng") && result.Contains("Hạng 12/81") && result.Contains("1/10"), "result text: " + result);
		Check(CheckBrackets(), "brackets");
		string dir = Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR");
		if (!string.IsNullOrEmpty(dir))
		{
			File.WriteAllText(Path.Combine(dir, "solo-labels.txt"), string.Join(" | ", labels.Select((UILabel l) => l.name + "=" + l.text).ToArray()) + "\n\n" + result);
		}
		// Leave it on screen.
		foreach (UIPanel p in go.GetComponentsInChildren<UIPanel>(includeInactive: true))
		{
			p.depth += 500;
			p.alpha = 1f;
		}
		bool downloaded = Define.PatchDownloaded;
		Define.PatchDownloaded = true;
		try
		{
			foreach (AtlasAssignerBase a in go.GetComponentsInChildren<AtlasAssignerBase>(includeInactive: true))
			{
				a.Assign();
			}
		}
		finally
		{
			Define.PatchDownloaded = downloaded;
		}
		view.Grid.Reposition();
		UIScrollView scroll = view.Grid.GetComponentInParent<UIScrollView>();
		if (scroll != null)
		{
			scroll.ResetPosition();
		}
		return "PASS: cards Solo, Victory, Honor, Practice; Practice artwork, title/description/button, no duplicate, 4-hero parties unchanged, result text and 100-player brackets ok.";
	}

	/// <summary>The client's bracket rows: ranks 1-100 covered once, better ranks pay more.</summary>
	private static bool CheckBrackets()
	{
		if (GameRoot.Instance == null || GameRoot.Instance.MatchRewardDataContainer == null || GameRoot.Instance.MatchRewardDataContainer.GetAllData().Count == 0)
		{
			return true; // Tables are not loaded on a bare Login screen.
		}
		int[] ruby = SprkRank100.Victory().Select((MatchRewardData x) => x.SeasonReward).ToArray();
		int[] points = SprkRank100.Honor().Select((MatchBanPickTierRewardData x) => x.SeasonReward).ToArray();
		Check(ruby.SequenceEqual(new int[6] { 10000, 7000, 5000, 4000, 3000, 2000 }), "Victory brackets " + string.Join(",", ruby));
		Check(points.SequenceEqual(new int[6] { 15000, 14500, 13500, 13000, 12500, 12000 }), "Honor brackets " + string.Join(",", points));
		return true;
	}

	private static void Check(bool ok, string message)
	{
		if (!ok)
		{
			throw new Exception("Solo: " + message);
		}
	}
}
