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
		Check(solo.GetSiblingIndex() == practice.GetSiblingIndex() + 1, "Solo card must follow the Practice card");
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
		string dir = Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR");
		if (!string.IsNullOrEmpty(dir))
		{
			File.WriteAllText(Path.Combine(dir, "solo-labels.txt"), string.Join(" | ", labels.Select((UILabel l) => l.name + "=" + l.text).ToArray()) + "\n\n" + result);
		}
		// Leave it on screen, Practice and Solo in view.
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
		// Fixture only: hide the cards before Practice so Practice and Solo are in view.
		foreach (Transform t in view.Grid.transform.Cast<Transform>().ToList())
		{
			if (t.GetSiblingIndex() < practice.GetSiblingIndex())
			{
				t.gameObject.SetActive(value: false);
			}
		}
		view.Grid.Reposition();
		UIScrollView scroll = view.Grid.GetComponentInParent<UIScrollView>();
		if (scroll != null)
		{
			scroll.ResetPosition();
		}
		return "PASS: Solo card after Practice, Practice artwork, title/description/button, no duplicate, 4-hero parties unchanged, result text ok.";
	}

	private static void Check(bool ok, string message)
	{
		if (!ok)
		{
			throw new Exception("Solo: " + message);
		}
	}
}
