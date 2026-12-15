using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using NGame2.NBattleContext;
using NGameAsset;
using NShared;
using NShared.NCampaign;
using NShared.NJit;
using NShared.NOperationRuntime;
using NVespa.NSingleton;

/// <summary>
/// Hero Info 5B check of the wedding ring's battle lines (client automation "home-probe"
/// with text "ring-battle", profile "home-*", Login screen, no server): the 750 code skills,
/// the popup text against the battle values, the PvP block, and headless battles on the
/// native skill-preview dummy with and without a ring.
/// </summary>
public static class SprkRingBattleProbe
{
	private const long Me = 123456L;

	public static string Run()
	{
		// The tables, as the Arena Practice probe loads them on the Login screen.
		TableRoot.Instance.SetPatchDownLoadComplete(isComplete: true);
		GameRoot.Instance.SetJsonLoader(new JsonAssetAsyncLoader());
		GameRoot.Instance.SetAiScriptLoader(new TextAssetSyncLoader());
		GameRoot.Instance.InitForClient();
		GameRoot.Instance.OnDataContainerLoaded(editorVerify: false);
		StringBuilder report = new StringBuilder();
		Milestones(report);
		Skills(report);
		PvpTypes(report);
		PopupMatchesBattle(report);
		Catalog(report);
		Wives(report);
		Battles(report);
		WifeLine(report);
		return "PASS: " + report;
	}

	private static void Check(bool condition, string message)
	{
		if (!condition)
		{
			throw new InvalidOperationException(message);
		}
	}

	private static void Milestones(StringBuilder report)
	{
		int[] levels = new int[6] { 1, 10, 20, 30, 40, 50 };
		int[] expected = new int[6] { 10, 24, 39, 54, 69, 84 };
		for (int i = 0; i < levels.Length; i++)
		{
			Check(SprkWeddingRing.EffectPermille(10, levels[i]) == expected[i], "coefficient 1.0 at Lv" + levels[i] + " = " + SprkWeddingRing.EffectPermille(10, levels[i]));
		}
		Check(SprkWeddingRing.EffectPermille(5, 1) == 5 && SprkWeddingRing.EffectPermille(5, 50) == 42, "life steal Lv1/Lv50");
		Check(SprkWeddingRing.EffectPermille(15, 11) == 38 && SprkWeddingRing.PermilleText(38) == "3,8%", "1.5 at Lv11 = 3.75% must round to 38 per-mille, shown 3,8%");
		Check(SprkWeddingRing.PermilleText(84) == "8,4%" && SprkWeddingRing.PermilleText(10) == "1%", "per-mille text");
		report.Append("milestones 1%/2,4%/3,9%/5,4%/6,9%/8,4%, life steal 0,5%..4,2%; ");
	}

	private static void Skills(StringBuilder report)
	{
		SkillDataContainer container = GameRoot.Instance.SkillDataContainer;
		int count = 0;
		for (int line = 0; line < 15; line++)
		{
			for (int level = 1; level <= SprkWeddingRing.MaxLevel; level++)
			{
				int index = SprkWeddingRing.EffectSkillIndex(line, level);
				Check(container != null, "SkillDataContainer not loaded");
				SkillData skill;
				try
				{
					skill = container.GetData(index);
				}
				catch (Exception ex)
				{
					throw new InvalidOperationException("GetData(" + index + "): direct " + (SprkWeddingRing.EffectSkill(index) != null) + ": " + ex);
				}
				Check(skill != null && skill.Index == index && skill.TriggerType == SkillTriggerType.OnStart && skill.TriggerRatio == 1000, "ring skill " + index + " missing");
				Check(TableRoot.Instance.GetDataContainer<SkillDataContainer>().GetData(index) == skill, "ring skill " + index + " differs by lookup");
				OperationData first = skill.GetOperationData(1);
				Check(first != null && first.SkillIndex == index && first.OperationNo == 1 && first.DurationMs == 9999999, "ring operation " + index + " missing");
				if (first.Type == OperationType.ModAttackByRace)
				{
					string races = first.Values[0];
					Check(first.GetOperationValueEnums<CreatureRaceType>(0).Length == races.Split('|').Length, "race names of " + index + " do not all parse: " + races);
				}
				Check(OperationData.FromSnapshotData(OperationData.ToSnapshotData(first)) == first, "operation snapshot of " + index);
				count++;
			}
		}
		Check(container.GetData(SprkWeddingRing.EffectSkillFirst) == null && container.GetData(SprkWeddingRing.EffectSkillIndex(0, 1) + 50) == null && container.GetData(SprkWeddingRing.EffectSkillFirst + 1501) == null, "indices outside the 750 resolve");
		Check(container.GetData(80000570) != null && container.GetData(80000570).GetOperationData(1).Type == OperationType.ModCriticalChance, "table skills no longer resolve");
		Check(container.GetData(SprkWeddingRing.EffectSkillIndex(4, 50)).GetOperationData(1).Type == OperationType.ModHpStealPower, "Bất tử line is life steal");
		Check(container.GetData(SprkWeddingRing.EffectSkillIndex(2, 1)).GetOperationData(1).Values[0].Contains("Spirit"), "Ác quỷ line targets Spirit");
		Check(container.GetData(SprkWeddingRing.EffectSkillIndex(8, 1)).GetOperationData(1).Type == OperationType.ModToughness && container.GetData(SprkWeddingRing.EffectSkillIndex(8, 1)).GetOperationData(1).Values[0] == "10", "Hiệp sĩ line raises toughness");
		Check(container.GetData(SprkWeddingRing.EffectSkillIndex(14, 1)).GetOperationData(2).Type == OperationType.ModShieldPowerR, "Linh mục line has heal and shield");
		report.Append(count + " code skills resolve (" + SprkWeddingRing.EffectSkillIndex(0, 1) + ".." + SprkWeddingRing.EffectSkillIndex(14, 50) + "); ");
	}

	private static void PvpTypes(StringBuilder report)
	{
		BattleType[] pvp = new BattleType[5]
		{
			BattleType.Arena,
			BattleType.ArenaBanPick,
			BattleType.GuildArena,
			BattleType.OrdealArena,
			BattleType.LuckyArena
		};
		foreach (BattleType type in Enum.GetValues(typeof(BattleType)))
		{
			bool blocked = SprkWeddingRing.IsPvp(new CampaignDungeonData
			{
				ChapterIndex = 1,
				BattleType = type
			});
			Check(blocked == pvp.Contains(type), "battle type " + type + " blocked=" + blocked);
		}
		Check(SprkWeddingRing.IsPvp(null), "a battle without dungeon data is not trusted");
		List<string> arena = new List<string>();
		Dictionary<BattleType, int> kinds = new Dictionary<BattleType, int>();
		foreach (CampaignDungeonData dungeon in GameRoot.Instance.CampaignDungeonDataContainer.GetAllData())
		{
			kinds[dungeon.BattleType] = (kinds.TryGetValue(dungeon.BattleType, out int n) ? n : 0) + 1;
			if (dungeon.ChapterIndex == SprkWeddingRing.ArenaChapter)
			{
				arena.Add(dungeon.DungeonIndex + "=" + dungeon.BattleType);
				Check(SprkWeddingRing.IsPvp(dungeon), "arena dungeon " + dungeon.DungeonIndex + " not blocked");
			}
		}
		Check(arena.Count > 0, "no dungeons in chapter 1000");
		report.Append("PvP block exact on " + Enum.GetValues(typeof(BattleType)).Length + " battle types; chapter 1000: " + string.Join(",", arena.ToArray()) + "; PvP dungeons in table: " + string.Join(",", (from k in kinds where pvp.Contains(k.Key) select k.Key + "x" + k.Value).ToArray()) + "; ");
	}

	private static IEnumerable<int> Women()
	{
		HashSet<int> women = new HashSet<int>(SprkWeddingRing.Humans);
		for (int hero = 1; hero < 1000; hero++)
		{
			if (SprkWeddingRing.KinOf(hero) != SprkWeddingRing.Kin.Human)
			{
				women.Add(hero);
			}
		}
		return women.OrderBy((int h) => h);
	}

	private static EquipItemInfo Ring(int wife, int level)
	{
		return new EquipItemInfo
		{
			SlotIndex = 900000 + wife,
			ItemIndex = SprkWeddingRing.First + wife,
			Level = level,
			EnchantOptionIndex1 = SprkWeddingRing.MainAtk,
			EnchantOptionStep1 = 900,
			EnchantOptionIndex2 = 1,
			EnchantOptionStep2 = 90
		};
	}

	/// <summary>Every woman's two popup lines show exactly the per-mille her skills carry.</summary>
	private static void PopupMatchesBattle(StringBuilder report)
	{
		int women = 0;
		foreach (int wife in Women())
		{
			women++;
			foreach (int level in new int[4] { 1, 11, 37, 50 })
			{
				EquipItemInfo ring = Ring(wife, level);
				List<string> lines = SprkWeddingRing.EffectLines(ring, out string subject);
				ExtraSkillInfo[] skills = SprkWeddingRing.EffectSkills(ring);
				Check(lines.Count == 3 && skills.Length == 3, "hero " + wife + " Lv" + level + ": " + lines.Count + " lines, " + skills.Length + " skills (" + subject + ")");
				for (int i = 0; i < 3; i++)
				{
					OperationData op = GameRoot.Instance.SkillDataContainer.GetData(skills[i].SkillIndex).GetOperationData(1);
					int value = Math.Abs(int.Parse(op.Values[(op.Type == OperationType.ModAttackByRace || op.Type == OperationType.SprkModDamageFromWife) ? 1 : 0]));
					string text = SprkWeddingRing.PermilleText(value);
					Check(lines[i].EndsWith(" " + text) || lines[i].EndsWith("+" + text) || lines[i].Contains(" " + text + " "), "hero " + wife + " Lv" + level + " line '" + lines[i] + "' but battle " + value + " per-mille");
				}
			}
		}
		Check(women == 63, "women " + women);
		report.Append("popup text = battle per-mille for 63 wives x Lv1/11/37/50 (3 lines); ");
	}

	// ---- Prompt 7 ----

	/// <summary>SprkWeddingRings.csv: 42 wives, 32 own icons that decode at 124x124, the rest
	/// on the shared icon; names "Vật định tình &lt;tên&gt;".</summary>
	private static void Catalog(StringBuilder report)
	{
		Dictionary<int, SprkWeddingRing.CatalogRow> rows = SprkWeddingRing.Catalog;
		Check(rows.Count == 42, "catalog rows " + rows.Count);
		int own = 0;
		foreach (SprkWeddingRing.CatalogRow row in rows.Values)
		{
			int item = SprkWeddingRing.First + row.Hero;
			Check(SprkWeddingRing.Name(item) == "Vật định tình " + row.HeroName && row.RingName == SprkWeddingRing.Name(item), "name of " + row.Hero + ": " + SprkWeddingRing.Name(item));
			Check(NGame2.NUI.UIHelper.GetItemIconPath("SPRK_RING_" + row.Hero) == SprkWeddingRing.IconPathOf(item), "UIHelper icon path of " + row.Hero);
			byte[] png = SprkEmbeddedResources.Read(typeof(SprkImageRecovery).Assembly, SprkWeddingRing.IconResource(item));
			Check(png != null, "icon resource " + SprkWeddingRing.IconResource(item));
			UnityEngine.Texture2D texture = new UnityEngine.Texture2D(2, 2);
			Check(UnityEngine.ImageConversion.LoadImage(texture, png) && texture.width == 124 && texture.height == 124, "icon of " + row.Hero + " is " + texture.width + "x" + texture.height);
			UnityEngine.Object.Destroy(texture);
			if (row.Icon != string.Empty)
			{
				Check(SprkWeddingRing.IconPathOf(item) == "Icon/Item/SPRK_RING_" + row.Hero && SprkImageRecovery.TryIconTexture(SprkWeddingRing.IconPathOf(item), out UnityEngine.Texture2D atlas) && atlas != null, "own icon of " + row.Hero);
				own++;
			}
			else
			{
				Check(SprkWeddingRing.IconPathOf(item) == SprkWeddingRing.IconPath, "fallback icon of " + row.Hero);
			}
		}
		Check(own == 32, "own icons " + own);
		Check(SprkWeddingRing.IconPathOf(SprkWeddingRing.First + 55) == SprkWeddingRing.IconPath && SprkWeddingRing.Name(SprkWeddingRing.First + 55) == "Vật định tình Seria", "Seria keeps the shared icon");
		Check(SprkWeddingRing.IconPathOf(SprkWeddingRing.First + 64) == "Icon/Item/SPRK_RING_64" && SprkWeddingRing.Name(SprkWeddingRing.First + 64) == "Vật định tình Artemia", "Artemia's own ring");
		report.Append("catalog 42 wives, " + own + " own icons 124x124 + " + (rows.Count - own) + " on SPRK_WEDDING_RING; ");
	}

	/// <summary>Who counts as each wife among all CreatureTable rows.</summary>
	private static void Wives(StringBuilder report)
	{
		CreatureDataContainer creatures = GameRoot.Instance.CreatureDataContainer;
		int[][] cases = new int[][]
		{
			new int[2] { 64, 64 }, new int[2] { 564, 64 }, new int[2] { 40039, 64 },
			new int[2] { 502, 2 }, new int[2] { 6699, 85 }, new int[2] { 33039, 85 }, new int[2] { 835, 85 },
			new int[2] { 902, 11 }, new int[2] { 906, 11 }, new int[2] { 907, 45 }, new int[2] { 50067, 49 },
			new int[2] { 25504, 14 }, new int[2] { 37002, 51 },
			new int[2] { 50064, 0 }, new int[2] { 50065, 0 }, new int[2] { 50066, 0 }, new int[2] { 40095, 0 }, new int[2] { 1, 0 }, new int[2] { 3, 0 }, new int[2] { 911055, 0 }
		};
		foreach (int[] c in cases)
		{
			CreatureData data = creatures.GetData(c[0]);
			Check(data != null, "creature " + c[0] + " missing");
			Check(SprkWeddingRing.WifeOf(data) == c[1], "creature " + c[0] + " (" + data.CodeName + ", " + data.ModelCode + ") is wife " + SprkWeddingRing.WifeOf(data) + ", expected " + c[1]);
		}
		Dictionary<int, int> forms = new Dictionary<int, int>();
		foreach (CreatureData data in creatures.GetAllData())
		{
			int wife = SprkWeddingRing.WifeOf(data);
			if (wife != 0)
			{
				forms[wife] = (forms.TryGetValue(wife, out int n) ? n : 0) + 1;
			}
		}
		Check(forms.Count == 42 && forms.Values.All((int n) => n >= 2), "every wife has her hero and an enemy form: " + forms.Count);
		foreach (KeyValuePair<int, int> variant in SprkWeddingRing.Variants)
		{
			Check(creatures.GetData(variant.Key) != null, "variant creature " + variant.Key + " missing from CreatureTable");
		}
		report.Append("wife forms in CreatureTable: " + forms.Values.Sum() + " creatures for " + forms.Count + " wives (" + SprkWeddingRing.Variants.Count + " by hand); ");
	}

	/// <summary>The third line in a PvE battle: Kasel wears Artemia's ring against an enemy
	/// Artemia and an enemy Selene; 1,000,000 damage through the line's runtime.</summary>
	private static void WifeLine(StringBuilder report)
	{
		int chapter = GameRoot.Instance.ConstantDataContainer.GetValueInt("HeroTryUseChapterIndex");
		int dungeon = GameRoot.Instance.ConstantDataContainer.GetValueInt("HeroTryUseDungeonIndex");
		StringBuilder line = new StringBuilder();
		foreach (int level in new int[2] { 1, 50 })
		{
			List<BattleCreature> all = Duel(chapter, dungeon, 1, Ring(64, level), new int[2] { 64, 10 });
			BattleCreature wearer = all.First((BattleCreature c) => c.PlayerId == Me);
			BattleCreature artemia = all.First((BattleCreature c) => c.PlayerId != Me && c.CreatureData.Index == 64);
			BattleCreature selene = all.First((BattleCreature c) => c.PlayerId != Me && c.CreatureData.Index == 10);
			IDamageModifier cut = null;
			IndexableSnapshotDictionary<long, OperationInfo> ops = wearer.OperationController.OperationDictionary;
			for (int i = 0; i < ops.Count; i++)
			{
				OperationInfo op = ops.GetValueByIndex(i);
				if (SprkWeddingRing.IsWifeSkill(op.SkillIndex) && op.Runtime is SprkModDamageFromWife modifier)
				{
					cut = modifier;
				}
			}
			Check(cut != null, "Lv" + level + ": no wife line on the wearer");
			long expected = level == 1 ? 990000L : 916000L;
			Check(Apply(cut, artemia, DamageFlag.Physical) == expected && Apply(cut, artemia, DamageFlag.Magical | DamageFlag.Critical) == expected, "Lv" + level + " hit from enemy Artemia");
			Check(Apply(cut, artemia, DamageFlag.Dot) == expected && Apply(cut, artemia, DamageFlag.Reflected | DamageFlag.Physical) == expected, "Lv" + level + " DoT / reflect from enemy Artemia");
			Check(Apply(cut, artemia, DamageFlag.DerivedDamage) == 1000000L, "Lv" + level + " derived damage is not cut");
			Check(Apply(cut, selene, DamageFlag.Physical) == 1000000L, "Lv" + level + " another enemy wife is not cut");
			Check(Apply(cut, wearer, DamageFlag.Physical) == 1000000L && Apply(cut, null, DamageFlag.Physical) == 1000000L, "Lv" + level + " own side / no attacker is not cut");
			line.Append("Lv" + level + " Artemia " + Apply(cut, artemia, DamageFlag.Physical) + " / Selene " + Apply(cut, selene, DamageFlag.Physical) + ", ");
		}
		CampaignDungeonData arena = GameRoot.Instance.CampaignDungeonDataContainer.GetAllData().First((CampaignDungeonData d) => d.ChapterIndex == SprkWeddingRing.ArenaChapter);
		List<BattleCreature> pvp = Duel(arena.ChapterIndex, arena.DungeonIndex, 1, Ring(64, 50), new int[1] { 64 });
		BattleCreature pvpWearer = pvp.First((BattleCreature c) => c.PlayerId == Me);
		IndexableSnapshotDictionary<long, OperationInfo> pvpOps = pvpWearer.OperationController.OperationDictionary;
		for (int i = 0; i < pvpOps.Count; i++)
		{
			Check(!SprkWeddingRing.IsEffectSkill(pvpOps.GetValueByIndex(i).SkillIndex), "PvP wearer keeps ring skill " + pvpOps.GetValueByIndex(i).SkillIndex);
		}
		report.Append("wife line on 1.000.000 dmg (hit/crit/DoT/reflect cut, derived not): " + line + "PvP none; ");
	}

	private static long Apply(IDamageModifier modifier, BattleCreature attacker, DamageFlag flag)
	{
		long amount = 1000000L;
		modifier.Modify(attacker, ref amount, ref flag);
		return amount;
	}

	/// <summary>The wearer on the left, the given heroes on the right (no ring), a few ticks.</summary>
	private static List<BattleCreature> Duel(int chapter, int dungeon, int hero, EquipItemInfo ring, int[] enemies)
	{
		List<IBattleLogRuntime> players = new List<IBattleLogRuntime>
		{
			new PlayerEnterBattleLog
			{
				PlayerCreateInfo = new BattlePlayerCreateInfo
				{
					Id = Me,
					TeamType = TeamType.Left
				},
				CreatureCreateInfos = new BattleCreatureCreateInfo[1] { Creature(hero, ring, leader: true) }
			},
			new PlayerEnterBattleLog
			{
				PlayerCreateInfo = new BattlePlayerCreateInfo
				{
					Id = 0L,
					TeamType = TeamType.Right
				},
				CreatureCreateInfos = enemies.Select((int e, int i) => Creature(e, null, i == 0)).ToArray()
			}
		};
		BattleInstanceBuilder builder = new BattleInstanceBuilder();
		builder.SetCampaignDungeon(chapter, dungeon, 0);
		builder.SetEnterPlayerBattleLogList(players);
		CampaignUpdater updater = builder.BuildUpdater<BattleInstance>(7, 1);
		updater.StartBattle();
		for (int i = 0; i < 10; i++)
		{
			updater.Update();
			updater.BattleInstance.UpdateTick(snapshotEnabled: false);
		}
		return updater.BattleInstance.CreatureContainer.GetAllCreatures();
	}

	private static int Find(SprkWeddingRing.Kin kin, CreatureTagType tag)
	{
		foreach (int wife in Women())
		{
			CreatureData data = GameRoot.Instance.CreatureDataContainer.GetData(wife);
			if ((kin == (SprkWeddingRing.Kin)(-1) || SprkWeddingRing.KinOf(wife) == kin) && (tag == CreatureTagType.None || (data != null && data.TagType == tag)))
			{
				return wife;
			}
		}
		return 0;
	}

	private class Fight
	{
		public BattleCreature Wearer;

		public BattleCreatureCreateInfo Info;

		public long Damage;

		public BattleType Type;

		public List<int> RingSkills = new List<int>();

		public BattleCreature Dummy;

		/// <summary>1,000,000 damage from the wearer to the dummy through the ring's
		/// ModAttackByRace runtimes only, as the battle's attack pipeline applies them.</summary>
		public long RingAmplified()
		{
			long amount = 1000000L;
			IndexableSnapshotDictionary<long, OperationInfo> ops = Wearer.OperationController.OperationDictionary;
			for (int i = 0; i < ops.Count; i++)
			{
				OperationInfo op = ops.GetValueByIndex(i);
				if (SprkWeddingRing.IsEffectSkill(op.SkillIndex) && op.Runtime is IAttackModifier modifier)
				{
					DamageFlag flag = DamageFlag.None;
					modifier.Modify(Dummy, null, ref amount, ref flag);
				}
			}
			return amount;
		}
	}

	private static BattleCreatureCreateInfo Creature(int hero, EquipItemInfo ring, bool leader)
	{
		CachedHeroInfo info = new CachedHeroInfo(new HeroInfo
		{
			HeroIndex = hero,
			Star = 5,
			Level = 90,
			SkillLevel1 = 20,
			SkillLevel2 = 20,
			SkillLevel3 = 20,
			SkillLevel4 = 20
		});
		if (ring != null)
		{
			info.SetEquipItemInfo(SprkWeddingRing.Slot, ring);
		}
		BattleCreatureCreateInfo create = BattleCreatureCreateInfo.CreateMyCreatureCreateInfo(info, leader, isAi: false, null, null);
		create.IsAi = true;
		create.IsSmartAi = true;
		create.RandomSeed = 7;
		return create;
	}

	private static Fight Battle(int chapter, int dungeon, int hero, EquipItemInfo ring, int ticks, bool opponent)
	{
		BattleCreatureCreateInfo mine = Creature(hero, ring, leader: true);
		List<IBattleLogRuntime> players = new List<IBattleLogRuntime>
		{
			new PlayerEnterBattleLog
			{
				PlayerCreateInfo = new BattlePlayerCreateInfo
				{
					Id = Me,
					TeamType = TeamType.Left
				},
				CreatureCreateInfos = new BattleCreatureCreateInfo[1] { mine }
			},
			new PlayerEnterBattleLog
			{
				PlayerCreateInfo = new BattlePlayerCreateInfo
				{
					Id = 0L,
					TeamType = TeamType.Right
				},
				// A PvP opponent built from a snapshot that carries a ring as well.
				CreatureCreateInfos = opponent ? new BattleCreatureCreateInfo[1] { Creature(hero, ring, leader: true) } : null
			}
		};
		BattleInstanceBuilder builder = new BattleInstanceBuilder();
		builder.SetCampaignDungeon(chapter, dungeon, 0);
		builder.SetEnterPlayerBattleLogList(players);
		CampaignUpdater updater = builder.BuildUpdater<BattleInstance>(7, 1);
		updater.StartBattle();
		for (int i = 0; i < ticks; i++)
		{
			updater.Update();
			updater.BattleInstance.UpdateTick(snapshotEnabled: false);
		}
		Fight fight = new Fight
		{
			Info = mine,
			Type = updater.BattleInstance.DungeonData.BattleType
		};
		List<BattleCreature> all = updater.BattleInstance.CreatureContainer.GetAllCreatures();
		fight.Wearer = all.First((BattleCreature c) => c.PlayerId == Me);
		fight.Dummy = all.FirstOrDefault((BattleCreature c) => c.PlayerId != Me);
		foreach (BattleCreature creature in all)
		{
			IndexableSnapshotDictionary<long, OperationInfo> ops = creature.OperationController.OperationDictionary;
			for (int i = 0; i < ops.Count; i++)
			{
				int skill = ops.GetValueByIndex(i).SkillIndex;
				if (SprkWeddingRing.IsEffectSkill(skill))
				{
					fight.RingSkills.Add(skill);
				}
			}
			if (creature.PlayerId != Me)
			{
				fight.Damage += updater.BattleInstance.Snapshot.StatisticsManager.TotalDamagedMeter(creature.Uid);
			}
		}
		return fight;
	}

	private static void Battles(StringBuilder report)
	{
		GameRoot.Instance.BattleLogFactory.SetSerializer(JsonMarshaler.EncodeJsonString);
		GameRoot.Instance.BattleLogFactory.SetDeserializer(JsonMarshaler.Parse);
		int chapter = GameRoot.Instance.ConstantDataContainer.GetValueInt("HeroTryUseChapterIndex");
		int dungeon = GameRoot.Instance.ConstantDataContainer.GetValueInt("HeroTryUseDungeonIndex");
		CampaignDungeonData preview = GameRoot.Instance.CampaignDungeonDataContainer.GetData(chapter, dungeon);
		Check(preview != null && !SprkWeddingRing.IsPvp(preview), "preview dungeon missing or PvP");
		// The wearer: a physical non-Priest hero (Kasel when present).
		int wearer = 1;
		Check(GameRoot.Instance.CreatureDataContainer.GetData(wearer) != null, "wearer missing");

		// 1. Damage on the dummy, same seed: none twice (deterministic), then a Đặc biệt ring
		// whose class line does not touch damage dealt (Hiệp sĩ or Linh mục).
		int special = Find(SprkWeddingRing.Kin.Special, CreatureTagType.Knight);
		if (special == 0)
		{
			special = Find(SprkWeddingRing.Kin.Special, CreatureTagType.Priest);
		}
		Check(special != 0, "no Đặc biệt wife whose class line leaves damage dealt alone");
		Fight plain = Battle(chapter, dungeon, wearer, null, 300, opponent: false);
		Fight plain2 = Battle(chapter, dungeon, wearer, null, 300, opponent: false);
		Check(plain.Damage > 0, "no damage on the dummy");
		bool repeatable = plain.Damage == plain2.Damage;
		Check(plain.RingSkills.Count == 0, "ring skills without a ring");
		long sum1 = 0L;
		long sum50 = 0L;
		Fight ringed1 = null;
		Fight ringed = null;
		const int runs = 3;
		for (int run = 0; run < runs; run++)
		{
			ringed1 = Battle(chapter, dungeon, wearer, Ring(special, 1), 300, opponent: false);
			ringed = Battle(chapter, dungeon, wearer, Ring(special, 50), 300, opponent: false);
			sum1 += ringed1.Damage;
			sum50 += ringed.Damage;
		}
		Check(ringed.Dummy != null, "no dummy spawned");
		CreatureRaceType dummyRace = ringed.Dummy.CreatureData.Race;
		Check(ringed.RingSkills.Distinct().Count() == 3, "PvE wearer has " + ringed.RingSkills.Count + " ring skills");
		// Exact: the ring's own modifiers on 1,000,000 damage to the dummy.
		Check(ringed1.RingAmplified() == 1010000L && ringed.RingAmplified() == 1084000L, "Đặc biệt modifier on the dummy: Lv1 " + ringed1.RingAmplified() + ", Lv50 " + ringed.RingAmplified() + " (expected 1010000 / 1084000)");
		int dragon = Find(SprkWeddingRing.Kin.Dragon, CreatureTagType.None);
		Fight dragonFight = Battle(chapter, dungeon, wearer, Ring(dragon, 50), 60, opponent: false);
		bool dummyIsDragon = dummyRace == CreatureRaceType.Dragon || dummyRace == CreatureRaceType.Draconian || dummyRace == CreatureRaceType.Hydra;
		long dragonExpected = dummyIsDragon ? 1168000L : 1000000L;
		if (GameRoot.Instance.CreatureDataContainer.GetData(dragon).TagType == CreatureTagType.Wizard)
		{
			dragonExpected = dragonExpected * 1084L / 1000L;
		}
		Check(dragonFight.RingAmplified() == dragonExpected, "Rồng wife " + dragon + " on a " + dummyRace + " dummy: " + dragonFight.RingAmplified() + ", expected " + dragonExpected);
		// Measured: same ring stats at Lv1 and Lv50, only the line changes (1,0% -> 8,4%).
		double ratio = (double)sum50 / sum1;
		double expected = 1084.0 / 1010.0;
		if (repeatable)
		{
			Check(Math.Abs(ratio - expected) < 0.005, "Đặc biệt Lv1 -> Lv50 should deal x" + expected.ToString("0.0000") + ", got " + ratio.ToString("0.0000"));
		}
		report.Append("PvE preview (" + preview.BattleType + ", dummy race " + dummyRace + "): ring modifier on 1.000.000 dmg = " + ringed1.RingAmplified() + " (Lv1) / " + ringed.RingAmplified() + " (Lv50), Rồng line on this dummy " + dragonFight.RingAmplified() + "; 300-tick damage, " + (repeatable ? "repeatable" : "not repeatable (" + plain.Damage + " vs " + plain2.Damage + ")") + ": no ring " + plain.Damage + ", " + runs + " runs wife " + special + " Lv1 " + sum1 + " vs Lv50 " + sum50 + " = x" + ratio.ToString("0.0000") + " (expected x" + expected.ToString("0.0000") + "); ");

		// 2. Each stat line as a final stat difference on the wearer, Lv50 (84) / life steal 42.
		var stats = new[]
		{
			new { Kin = SprkWeddingRing.Kin.Undead, Tag = CreatureTagType.None, Stat = StatType.HpStealPower, Delta = 42L, Name = "Bất tử hút máu" },
			new { Kin = (SprkWeddingRing.Kin)(-1), Tag = CreatureTagType.Knight, Stat = StatType.PhysicalToughness, Delta = 84L, Name = "Hiệp sĩ" },
			new { Kin = (SprkWeddingRing.Kin)(-1), Tag = CreatureTagType.Knight, Stat = StatType.MagicalToughness, Delta = 84L, Name = "Hiệp sĩ (phép)" },
			new { Kin = (SprkWeddingRing.Kin)(-1), Tag = CreatureTagType.Assassin, Stat = StatType.PhysicalCriticalPower, Delta = 84L, Name = "Sát thủ" },
			new { Kin = (SprkWeddingRing.Kin)(-1), Tag = CreatureTagType.Archer, Stat = StatType.PhysicalCriticalChance, Delta = 84L, Name = "Cung thủ" },
			new { Kin = (SprkWeddingRing.Kin)(-1), Tag = CreatureTagType.Mechanic, Stat = StatType.AttackSpeed, Delta = 84L, Name = "Thợ máy" },
			new { Kin = (SprkWeddingRing.Kin)(-1), Tag = CreatureTagType.Priest, Stat = StatType.HealPower, Delta = 84L, Name = "Linh mục hồi máu" },
			new { Kin = (SprkWeddingRing.Kin)(-1), Tag = CreatureTagType.Priest, Stat = StatType.ShieldPowerR, Delta = 84L, Name = "Linh mục khiên" }
		};
		Fight start = Battle(chapter, dungeon, wearer, null, 60, opponent: false);
		foreach (var line in stats)
		{
			int wife = Find(line.Kin, line.Tag);
			Check(wife != 0, "no wife for " + line.Name);
			Fight fight = Battle(chapter, dungeon, wearer, Ring(wife, 50), 60, opponent: false);
			Check(fight.RingSkills.Distinct().Count() == 3, line.Name + " (wife " + wife + "): " + fight.RingSkills.Count + " ring skills after 60 ticks");
			long delta = fight.Wearer.StatController.GetAddedStat(line.Stat) - start.Wearer.StatController.GetAddedStat(line.Stat);
			Check(delta == line.Delta, line.Name + " (wife " + wife + "): " + line.Stat + " changed by " + delta + ", expected " + line.Delta);
		}
		// Chiến binh: ATK x1.084 on the wearer's multiplied attack.
		int warrior = Find((SprkWeddingRing.Kin)(-1), CreatureTagType.Warrior);
		Fight warriorFight = Battle(chapter, dungeon, wearer, Ring(warrior, 50), 60, opponent: false);
		Fight warriorBase = Battle(chapter, dungeon, wearer, Ring(warrior, 1), 60, opponent: false);
		long attack50 = warriorFight.Wearer.StatController.GetMultedStat(StatType.PhysicalAttack);
		long attack1 = warriorBase.Wearer.StatController.GetMultedStat(StatType.PhysicalAttack);
		Check(attack50 - attack1 == 84 - 10, "Chiến binh ATK multiplier Lv1 " + attack1 + " -> Lv50 " + attack50 + ", expected +74 per-mille");
		report.Append("stat lines exact at Lv50 (hút máu +42, toughness/chí mạng/tốc độ/hồi máu/khiên +84), Chiến binh ATK multiplier " + attack1 + " (Lv1) -> " + attack50 + " (Lv50) per-mille; ");

		// 3. PvP: League of Victory dungeon, both sides wear rings; Practice; the main stat stays.
		CampaignDungeonData arena = GameRoot.Instance.CampaignDungeonDataContainer.GetAllData().First((CampaignDungeonData d) => d.ChapterIndex == SprkWeddingRing.ArenaChapter);
		Fight pvp = Battle(arena.ChapterIndex, arena.DungeonIndex, wearer, Ring(special, 50), 60, opponent: true);
		Check(pvp.Type == BattleType.Arena || SprkWeddingRing.IsPvp(GameRoot.Instance.CampaignDungeonDataContainer.GetData(arena.ChapterIndex, arena.DungeonIndex)), "arena dungeon type " + pvp.Type);
		Check(pvp.RingSkills.Count == 0, "PvP battle has ring skills " + string.Join(",", pvp.RingSkills.Select((int s) => s.ToString()).ToArray()));
		Check(pvp.Info.AddExtraSkill.Count((ExtraSkillInfo e) => SprkWeddingRing.IsEffectSkill(e.SkillIndex)) == 3, "create info lost the ring skills before the battle dropped them");
		Fight practice;
		Type practiceType = Assembly.Load("SprkArenaPractice").GetType("SprkArenaPractice");
		practiceType.GetProperty("Active").GetSetMethod(nonPublic: true).Invoke(null, new object[1] { true });
		try
		{
			practice = Battle(chapter, dungeon, wearer, Ring(special, 50), 60, opponent: false);
		}
		finally
		{
			practiceType.GetMethod("Clear").Invoke(null, null);
		}
		Check(practice.Type == BattleType.Arena && practice.RingSkills.Count == 0, "Practice (" + practice.Type + ") has ring skills " + practice.RingSkills.Count);
		long atkNone = plain.Info.StatData.GetStat(StatType.PhysicalAttack);
		Check(pvp.Info.StatData.GetStat(StatType.PhysicalAttack) > atkNone && pvp.Info.StatData.GetStat(StatType.PhysicalAttack) == ringed.Info.StatData.GetStat(StatType.PhysicalAttack), "main stat ATK must stay in PvE and PvP: " + atkNone + " / " + ringed.Info.StatData.GetStat(StatType.PhysicalAttack) + " / " + pvp.Info.StatData.GetStat(StatType.PhysicalAttack));
		report.Append("PvP Arena " + arena.ChapterIndex + "/" + arena.DungeonIndex + " (" + pvp.Type + ", both sides ringed) and Practice (" + practice.Type + "): 0 ring skills, main ATK " + atkNone + " -> " + pvp.Info.StatData.GetStat(StatType.PhysicalAttack) + " kept; ");

		// 4. Replay: the create info's ring skills survive the battle log's JSON.
		BattleCreatureCreateInfo replay = JsonMarshaler.Parse<BattleCreatureCreateInfo>(JsonMarshaler.EncodeJsonString(ringed.Info));
		Check(replay.AddExtraSkill.Where((ExtraSkillInfo e) => SprkWeddingRing.IsEffectSkill(e.SkillIndex)).Select((ExtraSkillInfo e) => e.SkillIndex).SequenceEqual(ringed.Info.AddExtraSkill.Where((ExtraSkillInfo e) => SprkWeddingRing.IsEffectSkill(e.SkillIndex)).Select((ExtraSkillInfo e) => e.SkillIndex)), "replay JSON lost ring skills");
		report.Append("replay JSON keeps ring skills");
	}
}
