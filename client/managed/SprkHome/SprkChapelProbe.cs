using System;
using System.Reflection;
using System.Text;
using NGame2;
using NGame2.N3D;
using NGame2.NRender;
using NGame2.NRender.NRenderFacade;
using NGame2.NUI;
using NGame2.NUI.NWindow;
using NGame2.NUI.NManager;
using NVespa.NSingleton;
using NGameAsset;
using NGameAsset.NCreature;
using NShared;
using NShared.NJit;
using UnityEngine;

/// <summary>
/// Login-screen fixtures for Lễ đường (client automation "home-probe"):
/// "chapel-card" opens a wife's card (the game's item popup) and
/// "chapel-card-check" reads it back; "chapel-priest" stands the priest as in
/// Orvel (Victory as his idle), "chapel-bless" plays the wedding's blessing
/// (Skill1) and "chapel-priest-check" reports the model, the motion and how
/// long the blessing took to give way to the idle again.
/// </summary>
public static class SprkChapelProbe
{
	private sealed class Driver : MonoBehaviour
	{
		public RenderFacade Model;

		public float BlessStart;

		public float BlessEnd;

		public string Seen = "";

		private void LateUpdate()
		{
			if (Model == null)
			{
				return;
			}
			Model.ChainUpdate();
			string name = Model.Action.CurrentMotionStock?.AnimationKey.PlayName ?? "";
			if (BlessStart > 0f && BlessEnd == 0f && name != "Skill1" && Model.Action.IsIdle())
			{
				BlessEnd = Time.unscaledTime;
			}
			if (!Seen.EndsWith(name))
			{
				Seen += (Seen.Length > 0 ? ">" : "") + name;
			}
		}

		private void OnDestroy()
		{
			RenderFacadeBuilder.ReleaseRenderFacade(Model);
		}
	}

	private static Driver driver;

	/// <summary>A real wedding in the lobby: "chapel-wed-open", "chapel-wed-propose:&lt;hero&gt;",
	/// "chapel-wed-marry", "chapel-wed-state", "chapel-wed-tap".</summary>
	private static string Wed(string mode)
	{
		if (mode == "chapel-wed-open")
		{
			SprkWedding.OpenHall();
			return "opening";
		}
		SprkWeddingWindow window = SceneAutoBehaviour<SprkHomeManagement>.instance.Window<SprkWeddingWindow>();
		if (mode.StartsWith("chapel-wed-propose:"))
		{
			window.AutomationWed("propose", int.Parse(mode.Substring(19)));
			return "proposing";
		}
		if (mode == "chapel-wed-marry")
		{
			window.AutomationWed("marry", 0);
			return "marrying";
		}
		if (mode == "chapel-wed-uw")
		{
			// The game's own new-unique-weapon popup, to compare with.
			ItemData weapon = GameRoot.Instance.ItemDataContainer.GetDataByCode("WEAPON_UNIQUE_KASEL_1");
			Item3dModelPopup.PreLoadGlobal(weapon, weapon.Item3dModelNodeTree).OpenPopup(null);
			return "uw opening";
		}
		Item3dModelPopup popup = null;
		foreach (Item3dModelPopup found in Resources.FindObjectsOfTypeAll<Item3dModelPopup>())
		{
			if (found.IsOpen())
			{
				popup = found;
			}
		}
		if (mode == "chapel-wed-tap")
		{
			Check(popup != null, "no effect popup to tap");
			popup.OnClickClose();
			return "tapped";
		}
		string text = "hall open=" + window.IsOpen() + " blessing=" + window.Blessing + " reward=" + window.RewardOpen + " effect=" + (popup != null);
		if (popup != null)
		{
			foreach (UILabel label in popup.GetComponentsInChildren<UILabel>())
			{
				text += " | " + label.name + ": " + label.text;
			}
		}
		foreach (NGame2.NUI.NWindow.NBattle.BaseRewardPopup plain in Resources.FindObjectsOfTypeAll<NGame2.NUI.NWindow.NBattle.BaseRewardPopup>())
		{
			if (plain.IsOpen())
			{
				text += " | PLAIN reward popup open";
			}
		}
		return text;
	}

	public static string Run(string mode)
	{
		if (mode.StartsWith("chapel-wed"))
		{
			return Wed(mode);
		}
		if (mode == "chapel-card")
		{
			Setup();
			SprkSpouseCard.Open(SprkWeddingRing.First + 55, "Seria", "Tình trạng hôn nhân: Đã kết hôn\nNgày kết hôn: 13/12/2026\nThời gian đã kết hôn: 1 ngày\nBuff hôn nhân: ATK +1.000 / HP +10.000 / DEF +500");
			return "card opened";
		}
		if (mode == "chapel-card-artemia")
		{
			// Prompt 7: a wife with her own ring icon (SPRK_RING_64).
			Setup();
			SprkSpouseCard.Open(SprkWeddingRing.First + 64, "Artemia", "Tình trạng hôn nhân: Đã kết hôn\nNgày kết hôn: 15/12/2026\nThời gian đã kết hôn: 0 ngày\nBuff hôn nhân: ATK +1.000 / HP +10.000 / DEF +500");
			return "card opened icon=" + SprkWeddingRing.IconPathOf(SprkWeddingRing.First + 64) + " name=" + SprkWeddingRing.Name(SprkWeddingRing.First + 64);
		}
		if (mode == "chapel-reward" || mode == "chapel-reward-seria")
		{
			// Prompt 7: the game's reward popup for a new ring (Artemia's own icon, or
			// Seria's on the shared one), as SprkWeddingWindow opens it after a wedding.
			Setup();
			int wife = mode == "chapel-reward" ? 64 : 55;
			NGame2.NUI.NWindow.NBattle.BaseRewardPopup popup = NGame2.NUI.NWindow.NBattle.BaseRewardPopup.OpenPopup(new NGame2.NUI.NWindow.NBattle.BaseRewardPopup.PopupOpenData().SetTitle(SprkWeddingRing.Name(SprkWeddingRing.First + wife)).SetEquipResultInfos(new EquipItemInfo[1]
			{
				new EquipItemInfo
				{
					SlotIndex = 990000 + wife,
					ItemIndex = SprkWeddingRing.First + wife,
					Level = 1,
					EnchantOptionIndex1 = SprkWeddingRing.MainAtk,
					EnchantOptionStep1 = 900,
					EnchantOptionIndex2 = 1,
					EnchantOptionStep2 = 90
				}
			}), isGlobal: true);
			Check(popup != null, "reward popup did not open");
			foreach (UIPanel p in popup.GetComponentsInChildren<UIPanel>(includeInactive: true))
			{
				p.alpha = 1f;
			}
			return "reward popup opened icon=" + SprkWeddingRing.IconPathOf(SprkWeddingRing.First + wife) + " name=" + SprkWeddingRing.Name(SprkWeddingRing.First + wife);
		}
		if (mode == "chapel-card-check")
		{
			SprkSpouseCard card = SprkSpouseCard.Shown;
			Check(card != null && card.IsShown, "card shown");
			// The Login screen does not finish the window's opening animation.
			foreach (UIPanel p in card.GetComponentsInChildren<UIPanel>(includeInactive: true))
			{
				p.alpha = 1f;
			}
			Check(card.Title.Contains("Seria"), "title is her name: " + card.Title);
			Check(card.Text.StartsWith("Tình trạng hôn nhân: Đã kết hôn"), "text is the marriage: " + card.Text);
			return "PASS title=" + card.Title + " | text=" + card.Text.Replace("\n", " / ");
		}
		if (mode == "chapel-priest")
		{
			Setup();
			if (driver != null)
			{
				UnityEngine.Object.DestroyImmediate(driver.gameObject);
			}
			Transform camera = GameUIRoot.instance.GetLayerInfo(GameUIRoot.ELayerType.Bottom3D).Camera.transform;
			GameObject root = new GameObject("SprkChapelProbePriest");
			root.layer = camera.gameObject.layer;
			root.transform.SetParent(camera, worldPositionStays: false);
			root.transform.localPosition = new Vector3(0f, -150f, 600f);
			root.transform.localScale = Vector3.one * 140f;
			root.transform.localRotation = Quaternion.Euler(0f, 160f, 0f);
			HeroInfo priest = SprkWeddingWindow.Priest();
			RenderFacadeBuilder builder = new RenderFacadeBuilder(root.transform, TeamType.Left, priest)
			{
				LoadLevel = CreatureStock.ELoadLevel.IncludeFacial
			};
			RenderFacade model = builder.Build().DISABLEGROUNDCLIP();
			model.Action.SetBattleMode(false, blendMotion: false);
			model.Action.SetCustomIdle(SprkWeddingWindow.PriestVictory);
			driver = root.AddComponent<Driver>();
			driver.Model = model;
			return "priest hero=" + priest.HeroIndex + " star=" + priest.Star + " stock star=" + builder.GetStock().Star + " code=" + builder.GetStock().Code;
		}
		if (mode == "chapel-bless")
		{
			Check(driver != null, "priest stands");
			driver.BlessStart = Time.unscaledTime;
			driver.BlessEnd = 0f;
			driver.Seen = "";
			driver.Model.Action.Motion(new NGame2.NRender.NRenderFacade.AnimationData.StockData
			{
				State = NGame2.NRender.NRenderFacade.AnimationData.EState.Action,
				AnimationKey = new AnimationKeyData(DefineCreature.EMotion.NamedAction, "Skill1"),
				MotionEnd = DefineCreature.EMotionEnd.End
			}, blendMotion: true, null);
			return "blessing";
		}
		if (mode == "chapel-priest-check")
		{
			Check(driver != null, "priest stands");
			StringBuilder models = new StringBuilder();
			foreach (Transform t in driver.GetComponentsInChildren<Transform>(includeInactive: true))
			{
				if (t.name.Contains("Vari") || t.name.Contains("Body"))
				{
					models.Append(t.name).Append(' ');
				}
			}
			string motion = driver.Model.Action.CurrentMotionStock?.AnimationKey.PlayName ?? "";
			string bless = driver.BlessStart > 0f ? (driver.BlessEnd > 0f ? (driver.BlessEnd - driver.BlessStart).ToString("0.00") + "s" : "running") : "-";
			return "motion=" + motion + " seen=" + driver.Seen + " blessing=" + bless + " models=" + models;
		}
		throw new Exception("Unknown chapel mode " + mode);
	}

	/// <summary>The tables and a fixture account, as the ring probes have them.</summary>
	private static void Setup()
	{
		TableRoot.Instance.SetPatchDownLoadComplete(isComplete: true);
		GameRoot.Instance.SetJsonLoader(new JsonAssetAsyncLoader());
		GameRoot.Instance.SetAiScriptLoader(new TextAssetSyncLoader());
		GameRoot.Instance.InitForClient();
		GameRoot.Instance.OnDataContainerLoaded(editorVerify: false);
		Assembly.Load("SprkTicketSearch").GetType("SprkTicketSearchProbe").GetMethod("EnsureAccount", BindingFlags.Static | BindingFlags.NonPublic).Invoke(null, null);
	}

	private static void Check(bool condition, string message)
	{
		if (!condition)
		{
			throw new InvalidOperationException(message);
		}
	}
}
