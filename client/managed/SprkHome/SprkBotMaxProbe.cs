using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using MiniJSON;
using NGame2.NBattleContext;
using NShared.NCampaign;
using NShared.NOperationRuntime;
using NGame2.N3D;
using NGame2.NRender;
using NGameAsset;
using NShared;
using NShared.NJit;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// Check of the maxed offline bots (client automation "home-probe", profile "home-*", Login
/// screen, no server). The input file holds Heroes exactly as the server registered them for
/// bot teams: {"Heroes":[{"Name","ArtifactSkill","TreasureSkill","Hero":{...}}]}.
/// "botmax-battle:&lt;file&gt;" runs headless battles with and without the artifact, the main
/// Unique Treasure, the perks and the Soul Weapon; "botmax-weapons:&lt;file&gt;" builds every
/// Hero's 3D model with its raised Soul Weapon, "botmax-weapons-status" reports them.
/// </summary>
public static class SprkBotMaxProbe
{
	private const long Me = 123456L;

	private static readonly List<KeyValuePair<string, RenderFacade>> Models = new List<KeyValuePair<string, RenderFacade>>();

	private static readonly StringBuilder Errors = new StringBuilder();

	private static bool _loaded;

	public static string Run(string mode)
	{
		Load();
		if (mode.StartsWith("botmax-battle:"))
		{
			return Battles(mode.Substring("botmax-battle:".Length));
		}
		if (mode.StartsWith("botmax-weapons:"))
		{
			return Weapons(mode.Substring("botmax-weapons:".Length));
		}
		if (mode == "botmax-weapons-status")
		{
			return Status();
		}
		throw new InvalidOperationException("unknown bot max probe " + mode);
	}

	private static void Load()
	{
		if (_loaded)
		{
			return;
		}
		// The tables, as the ring battle probe loads them on the Login screen.
		TableRoot.Instance.SetPatchDownLoadComplete(isComplete: true);
		GameRoot.Instance.SetJsonLoader(new JsonAssetAsyncLoader());
		GameRoot.Instance.SetAiScriptLoader(new TextAssetSyncLoader());
		GameRoot.Instance.InitForClient();
		GameRoot.Instance.OnDataContainerLoaded(editorVerify: false);
		GameRoot.Instance.BattleLogFactory.SetSerializer(JsonMarshaler.EncodeJsonString);
		GameRoot.Instance.BattleLogFactory.SetDeserializer(JsonMarshaler.Parse);
		_loaded = true;
	}

	private static List<IDictionary> Read(string path)
	{
		IDictionary root = (IDictionary)Json.Deserialize(File.ReadAllText(path));
		return ((IList)root["Heroes"]).Cast<IDictionary>().ToList();
	}

	private static CachedHeroInfo Parse(IDictionary entry)
	{
		return JM_NShared_CachedHeroInfo.Parse((IDictionary)entry["Hero"]);
	}

	private static string Battles(string path)
	{
		StringBuilder report = new StringBuilder();
		foreach (IDictionary entry in Read(path))
		{
			string name = (string)entry["Name"];
			int artifact = Convert.ToInt32(entry["ArtifactSkill"]);
			int treasure = Convert.ToInt32(entry["TreasureSkill"]);
			CachedHeroInfo full = Parse(entry);
			report.Append("\n" + name + ": skill Lv " + full.SkillLevel1 + "/" + full.SkillLevel2 + "/" + full.SkillLevel3 + "/" + full.SkillLevel4 + ", T" + full.Transcended + ", perks " + full.TranscendSkillPage1 + "\n");
			report.Append("  full        " + Fight(full, artifact, treasure) + "\n");
			CachedHeroInfo other = Parse(entry);
			other.EquipItemInfo5 = null;
			report.Append("  no artifact " + Fight(other, artifact, treasure) + "\n");
			other = Parse(entry);
			other.EquipItemInfo7 = null;
			report.Append("  no main UT  " + Fight(other, artifact, treasure) + "\n");
			other = Parse(entry);
			other.TranscendSkillPage1 = "[]";
			report.Append("  no perks    " + Fight(other, artifact, treasure) + "\n");
			other = Parse(entry);
			other.EquipItemInfo1.SoulWeaponInfo = null;
			report.Append("  no SW       " + Fight(other, artifact, treasure) + "\n");
		}
		string dir = Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR");
		if (!string.IsNullOrEmpty(dir))
		{
			File.WriteAllText(Path.Combine(dir, "botmax-battle.txt"), report.ToString());
		}
		return report.ToString();
	}

	/// <summary>The Hero alone against the same plain Hero three times, 40 seconds of battle.</summary>
	private static string Fight(CachedHeroInfo hero, int artifactSkill, int treasureSkill)
	{
		BattleCreatureCreateInfo create = BattleCreatureCreateInfo.CreateMyCreatureCreateInfo(hero, isLeader: true, isAi: false, null, null);
		create.IsAi = true;
		create.IsSmartAi = true;
		create.RandomSeed = 7;
		List<IBattleLogRuntime> players = new List<IBattleLogRuntime>
		{
			new PlayerEnterBattleLog
			{
				PlayerCreateInfo = new BattlePlayerCreateInfo
				{
					Id = Me,
					TeamType = TeamType.Left
				},
				CreatureCreateInfos = new BattleCreatureCreateInfo[1] { create }
			},
			new PlayerEnterBattleLog
			{
				PlayerCreateInfo = new BattlePlayerCreateInfo
				{
					Id = 0L,
					TeamType = TeamType.Right
				},
				CreatureCreateInfos = new int[3] { 1, 6, 15 }.Select((int e, int i) => Dummy(e, i == 0)).ToArray()
			}
		};
		BattleInstanceBuilder builder = new BattleInstanceBuilder();
		builder.SetCampaignDungeon(GameRoot.Instance.ConstantDataContainer.GetValueInt("HeroTryUseChapterIndex"), GameRoot.Instance.ConstantDataContainer.GetValueInt("HeroTryUseDungeonIndex"), 0);
		builder.SetEnterPlayerBattleLogList(players);
		CampaignUpdater updater = builder.BuildUpdater<BattleInstance>(7, 1);
		updater.StartBattle();
		BattleCreature me = null;
		long hp = 0L;
		long physical = 0L;
		long magical = 0L;
		bool artifactSeen = false;
		bool treasureSeen = false;
		for (int i = 0; i < 1200; i++)
		{
			updater.Update();
			updater.BattleInstance.UpdateTick(snapshotEnabled: false);
			if (me == null)
			{
				me = updater.BattleInstance.CreatureContainer.GetAllCreatures().FirstOrDefault((BattleCreature c) => c.PlayerId == Me);
			}
			if (me == null)
			{
				continue;
			}
			if (i == 10)
			{
				hp = me.StatController.GetMaxHp();
				physical = me.StatController.GetFinalStat(StatType.PhysicalAttack);
				magical = me.StatController.GetFinalStat(StatType.MagicalAttack);
			}
			artifactSeen |= Has(me, artifactSkill);
			treasureSeen |= Has(me, treasureSkill);
		}
		long dealt = updater.BattleInstance.Snapshot.StatisticsManager.TotalDamageMeter((int)me.Uid);
		string extra = create.AddExtraSkill == null ? string.Empty : string.Join(",", create.AddExtraSkill.Select((ExtraSkillInfo s) => s.SkillIndex.ToString()).ToArray());
		return "HP " + hp + " PATK " + physical + " MATK " + magical + " dealt " + dealt + " alive " + (me.StatController.Hp > 0) + " artifact " + artifactSeen + " UT " + treasureSeen + " [" + extra + "]";
	}

	private static bool Has(BattleCreature creature, int skillIndex)
	{
		if (creature.SkillController.PassiveSkillContainer.GetPassiveSkill(skillIndex) != null)
		{
			return true;
		}
		var operations = creature.OperationController.OperationDictionary;
		for (int i = 0; i < operations.Count; i++)
		{
			if (operations.GetValueByIndex(i).SkillIndex == skillIndex)
			{
				return true;
			}
		}
		return false;
	}

	private static BattleCreatureCreateInfo Dummy(int hero, bool leader)
	{
		CachedHeroInfo info = new CachedHeroInfo(new HeroInfo
		{
			HeroIndex = hero,
			Star = 5,
			Transcended = 5,
			Level = 100,
			SkillLevel1 = 91,
			SkillLevel2 = 91,
			SkillLevel3 = 91,
			SkillLevel4 = 91
		});
		BattleCreatureCreateInfo create = BattleCreatureCreateInfo.CreateMyCreatureCreateInfo(info, leader, isAi: false, null, null);
		create.IsAi = true;
		create.IsSmartAi = true;
		create.RandomSeed = 7;
		return create;
	}

	private static string Weapons(string path)
	{
		Errors.Length = 0;
		Models.Clear();
		Application.logMessageReceived -= OnLog;
		Application.logMessageReceived += OnLog;
		Transform parent = new GameObject("SprkBotMaxModels").transform;
		parent.position = new Vector3(0f, -1000f, 0f);
		foreach (IDictionary entry in Read(path))
		{
			string name = (string)entry["Name"];
			try
			{
				CachedHeroInfo hero = Parse(entry);
				if (!hero.EquipItemInfo1.IsSoulWeapon())
				{
					Errors.AppendLine(name + ": no Soul Weapon in the input");
				}
				RenderFacade model = new RenderFacadeBuilder(parent, TeamType.Left, hero).Build();
				Models.Add(new KeyValuePair<string, RenderFacade>(name, model));
			}
			catch (Exception ex)
			{
				Errors.AppendLine(name + ": " + ex.Message);
			}
		}
		return "building " + Models.Count;
	}

	private static void OnLog(string message, string stack, LogType type)
	{
		if (type == LogType.Error || type == LogType.Exception || type == LogType.Assert)
		{
			if (Errors.Length < 20000)
			{
				Errors.AppendLine(type + ": " + message);
			}
		}
	}

	private static string Status()
	{
		int ready = 0;
		StringBuilder missing = new StringBuilder();
		foreach (KeyValuePair<string, RenderFacade> model in Models)
		{
			int renderers = model.Value == null ? 0 : model.Value.GetComponentsInChildren<Renderer>(includeInactive: true).Length;
			if (renderers > 0)
			{
				ready++;
			}
			else
			{
				missing.Append(model.Key + "; ");
			}
		}
		string result = "models with renderers " + ready + "/" + Models.Count + "; without: " + missing + "\n" + Errors;
		string dir = Environment.GetEnvironmentVariable("SPRK_AUTOMATION_DIR");
		if (!string.IsNullOrEmpty(dir))
		{
			File.WriteAllText(Path.Combine(dir, "botmax-weapons.txt"), result);
		}
		return result;
	}
}
