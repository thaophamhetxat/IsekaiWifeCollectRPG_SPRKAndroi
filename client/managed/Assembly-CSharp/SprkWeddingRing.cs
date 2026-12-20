using System.Collections.Generic;
using System.Globalization;
using NShared;

/// <summary>
/// "Vật định tình {Hero}": the ring a wedding gives, one item per Hero. Its item
/// data is made in code because the phone's tables live outside the APK; the
/// server has the same index and code (tables/wedding_rings.rs).
/// </summary>
public static class SprkWeddingRing
{
	public const int First = 9910000;

	public const string IconPath = "Icon/Item/SPRK_WEDDING_RING";

	private const string CodePrefix = "SPRK_RING_";

	public static bool Is(int item)
	{
		return item > First && item < First + 1000;
	}

	public static bool IsCode(string code, out int item)
	{
		item = 0;
		if (code == null || !code.StartsWith(CodePrefix, System.StringComparison.Ordinal) || !int.TryParse(code.Substring(CodePrefix.Length), out var hero))
		{
			return false;
		}
		item = First + hero;
		return Is(item);
	}

	public static ItemBaseData Item(int item)
	{
		if (!Is(item) || GameRoot.Instance.CreatureDataContainer.GetData(item - First) == null)
		{
			return null;
		}
		return new ItemBaseData
		{
			Index = item,
			Code = CodePrefix + (item - First),
			Type = ItemType.Equip,
			Grade = 90,
			NotForSale = true,
			ItemMaxCap = 1
		};
	}

	/// <summary>The hero position a ring goes in.</summary>
	public const int Slot = 11;

	/// <summary>Equipment data: tier 10, any Hero, no table stats, options or runes; its own
	/// stats are added by StatCalculator from the ring's enchant columns (see below).</summary>
	public static EquipItemData EquipData(int item)
	{
		List<CreatureTagType> tags = new List<CreatureTagType>();
		for (CreatureTagType tag = CreatureTagType.Warrior; tag < CreatureTagType.End; tag++)
		{
			tags.Add(tag);
		}
		return new EquipItemData
		{
			EquipCode = CodePrefix + (item - First),
			PartType = EquipPartType.Ring,
			// The default sub type is SpecialWeapon, which opens the unique weapon sheet.
			SubType = EquipItemSubType.Ring,
			TagType = tags.ToArray(),
			Tier = 10,
			ReqLevel = 1
		};
	}

	public static bool IsRingCode(string code)
	{
		return code != null && code.StartsWith(CodePrefix, System.StringComparison.Ordinal);
	}

	public static string Name(int item)
	{
		CatalogRow row = Row(item - First);
		return row != null && row.RingName != string.Empty ? row.RingName : "Vật định tình " + HeroName(item);
	}

	// ---- Prompt 7: each wife's own ring, from SprkWeddingRings.csv ----

	/// <summary>One row of SprkWeddingRings.csv (embedded in SprkImageRecovery). A new ring
	/// icon is one more row's icon plus SprkIcons.Item.&lt;icon&gt;.png; nothing else changes.</summary>
	public sealed class CatalogRow
	{
		public int Hero;

		public string HeroName;

		/// <summary>The icon's number in the 50-icon set (0 without one).</summary>
		public int IconNumber;

		/// <summary>The sprite name under Icon/Item, or "" for the shared fallback icon.</summary>
		public string Icon;

		public string RingName;
	}

	public const string CatalogResource = "SprkWeddingRings.csv";

	public const string VariantsResource = "SprkWeddingRingVariants.csv";

	public const string FallbackIcon = "SPRK_WEDDING_RING";

	private static Dictionary<int, CatalogRow> catalog;

	private static Dictionary<int, int> variants;

	private static Dictionary<string, int> modelCodes;

	private static readonly object catalogLock = new object();

	private static List<string[]> ReadCsv(string resource)
	{
		List<string[]> rows = new List<string[]>();
		byte[] bytes = SprkEmbeddedResources.Read(typeof(SprkImageRecovery).Assembly, resource);
		if (bytes == null)
		{
			UnityEngine.Debug.LogError("[SPRK-RING] missing " + resource);
			return rows;
		}
		string[] lines = System.Text.Encoding.UTF8.GetString(bytes).TrimStart('﻿').Split('\n');
		for (int i = 1; i < lines.Length; i++)
		{
			string line = lines[i].Trim();
			if (line.Length > 0)
			{
				rows.Add(line.Split(','));
			}
		}
		return rows;
	}

	private static int ParseInt(string text)
	{
		int.TryParse(text, NumberStyles.Integer, CultureInfo.InvariantCulture, out int value);
		return value;
	}

	/// <summary>Every wife's row by hero index.</summary>
	public static Dictionary<int, CatalogRow> Catalog
	{
		get
		{
			lock (catalogLock)
			{
				if (catalog == null)
				{
					Dictionary<int, CatalogRow> rows = new Dictionary<int, CatalogRow>();
					foreach (string[] cells in ReadCsv(CatalogResource))
					{
						if (cells.Length < 6 || ParseInt(cells[0]) <= 0)
						{
							continue;
						}
						rows[ParseInt(cells[0])] = new CatalogRow
						{
							Hero = ParseInt(cells[0]),
							HeroName = cells[1].Trim(),
							IconNumber = ParseInt(cells[2]),
							Icon = cells[4].Trim(),
							RingName = cells[5].Trim()
						};
					}
					catalog = rows;
				}
				return catalog;
			}
		}
	}

	public static CatalogRow Row(int hero)
	{
		return Catalog.TryGetValue(hero, out CatalogRow row) ? row : null;
	}

	/// <summary>The ring's icon sprite path: the wife's own, or the shared one.</summary>
	public static string IconPathOf(int item)
	{
		CatalogRow row = Row(item - First);
		return row != null && row.Icon != string.Empty ? "Icon/Item/" + row.Icon : IconPath;
	}

	/// <summary>The embedded PNG of the ring's icon (SprkImageRecovery).</summary>
	public static string IconResource(int item)
	{
		return "SprkIcons.Item." + IconPathOf(item).Substring("Icon/Item/".Length) + ".png";
	}

	/// <summary>Creature indices of the wives' enemy forms that ModelCode does not name
	/// (SprkWeddingRingVariants.csv).</summary>
	public static Dictionary<int, int> Variants
	{
		get
		{
			lock (catalogLock)
			{
				if (variants == null)
				{
					Dictionary<int, int> rows = new Dictionary<int, int>();
					foreach (string[] cells in ReadCsv(VariantsResource))
					{
						if (cells.Length >= 2 && ParseInt(cells[0]) > 0 && ParseInt(cells[1]) > 0)
						{
							rows[ParseInt(cells[0])] = ParseInt(cells[1]);
						}
					}
					variants = rows;
				}
				return variants;
			}
		}
	}

	/// <summary>"Hero.Frey" (and her pet's "Hero.Maya.Pet") -> the wife. Monster, boss and
	/// event forms of a hero use her code as their ModelCode; "Hero.Frey.Fallen" is not
	/// "Hero.Frey", so Frey sa ngã stays her own wife (variants table).</summary>
	private static Dictionary<string, int> ModelCodes
	{
		get
		{
			Dictionary<int, CatalogRow> rows = Catalog;
			lock (catalogLock)
			{
				if (modelCodes == null)
				{
					Dictionary<string, int> codes = new Dictionary<string, int>(System.StringComparer.Ordinal);
					foreach (int hero in rows.Keys)
					{
						string code = GameRoot.Instance.CreatureDataContainer.GetData(hero)?.CodeName;
						if (!string.IsNullOrEmpty(code))
						{
							codes[code] = hero;
							codes[code + ".Pet"] = hero;
						}
					}
					if (codes.Count == 0)
					{
						// Creature data not loaded yet: try again next time.
						return codes;
					}
					modelCodes = codes;
				}
				return modelCodes;
			}
		}
	}

	/// <summary>The wife a creature is (her hero index), or 0. Costume, level and stars do
	/// not change a creature's data, so they do not change the answer.</summary>
	public static int WifeOf(CreatureData data)
	{
		if (data == null)
		{
			return 0;
		}
		if (Catalog.ContainsKey(data.Index))
		{
			return data.Index;
		}
		if (Variants.TryGetValue(data.Index, out int hero))
		{
			return hero;
		}
		return !string.IsNullOrEmpty(data.ModelCode) && ModelCodes.TryGetValue(data.ModelCode, out hero) ? hero : 0;
	}

	/// <summary>The attacker is <paramref name="wife"/> on the other team, or a summon of hers.</summary>
	public static bool IsEnemyWife(BattleCreature owner, BattleCreature attacker, int wife)
	{
		if (owner == null || attacker == null || wife <= 0 || attacker == owner)
		{
			return false;
		}
		if (owner.TeamController != null && attacker.TeamController != null && owner.TeamController.TeamType == attacker.TeamController.TeamType)
		{
			return false;
		}
		if (WifeOf(attacker.CreatureData) == wife)
		{
			return true;
		}
		int summoner = attacker.SummonerUid;
		if (summoner == 0 || attacker.BattleInstance?.CreatureContainer == null)
		{
			return false;
		}
		BattleCreature master = attacker.BattleInstance.CreatureContainer.GetCreature(summoner);
		return master != null && master != attacker && WifeOf(master.CreatureData) == wife;
	}

	public static string Description(int item)
	{
		return "Nhẫn kết hôn của người vợ, mang hiệu ứng buff PvE theo chủng tộc và nghề nghiệp của vợ. Nâng cấp bằng vàng và Linh hồn tình yêu kết tinh.";
	}

	private static string HeroName(int item)
	{
		CatalogRow row = Row(item - First);
		if (row != null && row.HeroName != string.Empty)
		{
			return row.HeroName;
		}
		return GameRoot.Instance.CreatureDataContainer.GetData(item - First)?.Name ?? string.Empty;
	}

	// ---- Hero Info 5A: stats, level, stars, the wife's effect lines, material ----

	/// <summary>"Linh hồn tình yêu kết tinh", the level-up material (server wedding_rings::MATERIAL).</summary>
	public const int Material = 9900101;

	public const string MaterialCode = "SPRK_LOVE_CRYSTAL";

	public const int MaxLevel = 50;

	public static bool IsMaterial(int item)
	{
		return item == Material;
	}

	public static ItemBaseData MaterialItem()
	{
		return new ItemBaseData
		{
			Index = Material,
			Code = MaterialCode,
			Type = ItemType.Etc,
			Grade = 6,
			NotForSale = true,
			Breakable = false
		};
	}

	public const string MaterialName = "Linh hồn tình yêu kết tinh";

	public const string MaterialDescription = "Kết tinh tình yêu của người vợ, dùng để nâng cấp nhẫn kết hôn. Thắng trận PvE có vợ trong đội nhận tối đa 1 viên mỗi trận.";

	/// <summary>Main stat codes in EnchantOptionIndex1 (server wedding_rings.rs).</summary>
	public const int MainAtk = 1;

	public const int MainHp = 2;

	/// <summary>Sub lines (EnchantOptionIndex2, 1-based); values in tenths of a percent.</summary>
	private static readonly OperationType[] SubOperations = new OperationType[6]
	{
		OperationType.ModCriticalChance,
		OperationType.ModCriticalPower,
		OperationType.ModAttackSpeed,
		OperationType.ModDodgeChance,
		OperationType.ModPiercePower,
		OperationType.ModRecoverPower
	};

	private static readonly string[] SubNames = new string[6] { "Tỉ lệ chí mạng", "Sát thương chí mạng", "Tốc độ đánh", "Né", "Xuyên giáp", "Hiệu quả hồi phục nhận" };

	/// <summary>A ring's level: 1 until the server set it, then the level column.</summary>
	public static int Level(EquipItemInfo ring)
	{
		return ring == null ? 0 : System.Math.Max(1, System.Math.Min(MaxLevel, ring.Level));
	}

	/// <summary>A star every 10 levels; the DB star column stays 0.</summary>
	public static int StarOfLevel(int level)
	{
		return System.Math.Max(0, System.Math.Min(5, level / 10));
	}

	public static bool HasStats(EquipItemInfo ring)
	{
		return ring != null && Is(ring.ItemIndex) && (ring.EnchantOptionIndex1 == MainAtk || ring.EnchantOptionIndex1 == MainHp);
	}

	public static int StatKey(EquipItemInfo ring)
	{
		if (!HasStats(ring))
		{
			return 0;
		}
		unchecked
		{
			int key = ring.SlotIndex;
			key = key * 31 + ring.EnchantOptionIndex1;
			key = key * 31 + ring.EnchantOptionStep1;
			key = key * 31 + ring.EnchantOptionIndex2;
			return key * 31 + ring.EnchantOptionStep2;
		}
	}

	/// <summary>The main stat as the hero gets it: ATK of the hero's attack kind, or HP.</summary>
	public static bool MainStat(EquipItemInfo ring, HeroInfo hero, out StatType type, out int value)
	{
		type = StatType.MaxHp;
		value = 0;
		if (!HasStats(ring))
		{
			return false;
		}
		value = ring.EnchantOptionStep1;
		if (ring.EnchantOptionIndex1 == MainAtk)
		{
			type = (hero?.CreatureData?.HeroAttrType == SkillAttrType.Magical) ? StatType.MagicalAttack : StatType.PhysicalAttack;
		}
		return true;
	}

	public static bool SubOption(EquipItemInfo ring, out OperationType operation, out int value)
	{
		operation = OperationType.ModCriticalChance;
		value = 0;
		if (!HasStats(ring) || ring.EnchantOptionIndex2 < 1 || ring.EnchantOptionIndex2 > SubOperations.Length)
		{
			return false;
		}
		operation = SubOperations[ring.EnchantOptionIndex2 - 1];
		value = ring.EnchantOptionStep2;
		return true;
	}

	public static string MainStatName(EquipItemInfo ring)
	{
		return ring != null && ring.EnchantOptionIndex1 == MainAtk ? "ATK" : "HP";
	}

	public static string SubText(EquipItemInfo ring, out string value)
	{
		value = string.Empty;
		if (!SubOption(ring, out _, out int tenth))
		{
			return null;
		}
		value = "+" + Percent(tenth / 10.0);
		return SubNames[ring.EnchantOptionIndex2 - 1];
	}

	/// <summary>"8,4%"</summary>
	public static string Percent(double value)
	{
		return value.ToString("0.#", CultureInfo.InvariantCulture).Replace('.', ',') + "%";
	}

	/// <summary>A line's value in per-mille, as the battle uses it: coefficient x (1 + (Lv-1) x 0.1
	/// + stars x 0.5), rounded half up to whole per-mille. <paramref name="coefficient10"/> is the
	/// coefficient in tenths of a percent (1.5 -> 15).</summary>
	public static int EffectPermille(int coefficient10, int level)
	{
		level = System.Math.Max(1, System.Math.Min(MaxLevel, level));
		int factor = 100 + (level - 1) * 10 + StarOfLevel(level) * 50;
		return (coefficient10 * factor + 50) / 100;
	}

	/// <summary>"3,8%" for 38 per-mille: the text the popup shows is the battle's number.</summary>
	public static string PermilleText(int permille)
	{
		return Percent(permille / 10.0);
	}

	public enum Kin
	{
		Human,
		Elf,
		Demon,
		Beastkin,
		Undead,
		Special,
		Angel,
		Dragon
	}

	private struct KinLine
	{
		public string Name;

		/// <summary>Tenths of a percent at Lv1 (1.5% -> 15).</summary>
		public int Coefficient10;

		public string Format;

		public KinLine(string name, int coefficient10, string format)
		{
			Name = name;
			Coefficient10 = coefficient10;
			Format = format;
		}
	}

	private static readonly KinLine[] KinLines = new KinLine[8]
	{
		new KinLine("Nhân tộc", 10, "Sát thương lên quái vật +{0}"),
		new KinLine("Tiên tộc", 15, "Sát thương lên Ác quỷ/bóng tối +{0}"),
		new KinLine("Ác quỷ", 20, "Sát thương lên Thiên thần/thần thánh/linh hồn +{0}"),
		new KinLine("Thú lai", 15, "Sát thương lên Dã thú +{0}"),
		new KinLine("Bất tử", 5, "Hút máu {0} sát thương gây ra"),
		new KinLine("Đặc biệt", 10, "Sát thương lên mọi địch +{0}"),
		new KinLine("Thiên thần", 15, "Sát thương lên Ác quỷ và Xác sống +{0}"),
		new KinLine("Rồng", 20, "Sát thương lên Rồng +{0}")
	};

	/// <summary>The 63 female Heroes of HeroProfileTable, by kin group (Hero Info 5 table,
	/// approved 2026-12-14). Every other race is Nhân tộc; these are the rest.</summary>
	private static readonly Dictionary<int, Kin> Kins = new Dictionary<int, Kin>
	{
		{ 10, Kin.Elf }, { 13, Kin.Elf }, { 37, Kin.Elf }, { 65, Kin.Elf }, { 89, Kin.Elf }, { 96, Kin.Elf },
		{ 9, Kin.Demon }, { 23, Kin.Demon }, { 43, Kin.Demon }, { 53, Kin.Demon }, { 86, Kin.Demon }, { 102, Kin.Demon },
		{ 21, Kin.Beastkin }, { 29, Kin.Beastkin }, { 50, Kin.Beastkin }, { 71, Kin.Beastkin },
		{ 25, Kin.Undead }, { 32, Kin.Undead }, { 56, Kin.Undead },
		{ 63, Kin.Special }, { 76, Kin.Special }, { 77, Kin.Special }, { 81, Kin.Special },
		{ 51, Kin.Angel }, { 85, Kin.Angel },
		{ 30, Kin.Dragon }, { 57, Kin.Dragon }
	};

	/// <summary>Nhân tộc: the 36 others (34 Human, Yanne, Nia).</summary>
	public static readonly int[] Humans = new int[36]
	{
		2, 3, 11, 12, 14, 18, 20, 22, 26, 34, 39, 41, 44, 45, 47, 48, 49, 55,
		58, 60, 62, 64, 66, 68, 70, 72, 82, 87, 90, 92, 94, 95, 97, 99, 101, 111
	};

	public static Kin KinOf(int hero)
	{
		return Kins.TryGetValue(hero, out Kin kin) ? kin : Kin.Human;
	}

	private static string ClassText(CreatureTagType tag, string percent, out string name)
	{
		switch (tag)
		{
		case CreatureTagType.Knight:
			name = "Hiệp sĩ";
			return "Giảm sát thương nhận " + percent;
		case CreatureTagType.Warrior:
			name = "Chiến binh";
			return "ATK +" + percent;
		case CreatureTagType.Assassin:
			name = "Sát thủ";
			return "Sát thương chí mạng +" + percent;
		case CreatureTagType.Archer:
			name = "Cung thủ";
			return "Tỉ lệ chí mạng +" + percent;
		case CreatureTagType.Mechanic:
			name = "Thợ máy";
			return "Tốc độ đánh +" + percent;
		case CreatureTagType.Wizard:
			name = "Phù thuỷ";
			return "Sát thương phép +" + percent;
		case CreatureTagType.Priest:
			name = "Linh mục";
			return "Hiệu quả hồi máu/khiên +" + percent;
		default:
			name = string.Empty;
			return null;
		}
	}

	/// <summary>The ring's two PvE lines at its level: the wife's kin, then her class.
	/// Kept by the ring whoever wears it.</summary>
	public static List<string> EffectLines(EquipItemInfo ring, out string subject)
	{
		return EffectLines(ring, Level(ring), out subject);
	}

	/// <summary>The same lines at another level (the awakening screen's before/after).</summary>
	public static List<string> EffectLines(EquipItemInfo ring, int level, out string subject)
	{
		List<string> lines = new List<string>();
		subject = string.Empty;
		if (ring == null || !Is(ring.ItemIndex))
		{
			return lines;
		}
		int hero = ring.ItemIndex - First;
		level = System.Math.Max(1, System.Math.Min(MaxLevel, level));
		KinLine kin = KinLines[(int)KinOf(hero)];
		lines.Add(string.Format(kin.Format, PermilleText(EffectPermille(kin.Coefficient10, level))));
		CreatureTagType tag = GameRoot.Instance.CreatureDataContainer.GetData(hero)?.TagType ?? CreatureTagType.None;
		string className;
		string classLine = ClassText(tag, PermilleText(EffectPermille(ClassCoefficient10, level)), out className);
		if (classLine != null)
		{
			lines.Add(classLine);
		}
		string wife = HeroName(ring.ItemIndex);
		if (wife != string.Empty)
		{
			lines.Add("Giảm sát thương nhận từ " + wife + " phía địch " + PermilleText(EffectPermille(WifeCoefficient10, level)));
		}
		subject = "Hiệu ứng PvE · " + kin.Name + (className != string.Empty ? " · " + className : string.Empty);
		return lines;
	}

	// ---- Hero Info 5B: the two lines in PvE battles ----

	/// <summary>The class line's coefficient: 1.0% at Lv1.</summary>
	private const int ClassCoefficient10 = 10;

	/// <summary>Skill indices made in code, one per (line, level): EffectSkillFirst + line x 100 +
	/// level. Lines 0-7 are the kin lines (Kin order), 8-14 the class lines (ClassLines order);
	/// 15 x 50 = 750 skills. The SkillTable has nothing between 99,000,000 and 99,990,099.</summary>
	public const int EffectSkillFirst = 99100000;

	private const int KinLineCount = 8;

	private const int LineCount = 15;

	private static readonly CreatureTagType[] ClassLines = new CreatureTagType[7]
	{
		CreatureTagType.Knight,
		CreatureTagType.Warrior,
		CreatureTagType.Assassin,
		CreatureTagType.Archer,
		CreatureTagType.Mechanic,
		CreatureTagType.Wizard,
		CreatureTagType.Priest
	};

	/// <summary>The kin lines' target races (ModAttackByRace value 0). Nhân tộc hits every race
	/// but Hero/NPC/Human (reversed); Đặc biệt every enemy (reversed "End", a race no creature
	/// has). Bất tử (null) is life steal instead.</summary>
	private static readonly string[] KinRaces = new string[8]
	{
		"Hero|NPC|Human",
		"Devil|Darkness|DarkElf",
		"Angel|DivineGolem|Spirit",
		"Beast|Wolf|Boar|HornedBear|Harpy|Gnoll|Lizardman",
		null,
		"End",
		"Devil|Darkness|DarkElf|Undead|Skeleton|Mummy",
		"Dragon|Draconian|Hydra"
	};

	private static readonly bool[] KinReversed = new bool[8] { true, false, false, false, false, true, false, false };

	/// <summary>Battle types against other players' teams: League of Victory (also SPRK Solo,
	/// whose OfflineArenaContext reports Arena, and SPRK Practice, which SprkArenaPractice turns
	/// into the Arena dungeon), League of Honor and SPRK Honor duels (ArenaBanPick), Guild War,
	/// Battlefield of Ordeals and Lucky Arena. The ring's lines never work in them.</summary>
	public static readonly BattleType[] PvpBattleTypes = new BattleType[5]
	{
		BattleType.Arena,
		BattleType.ArenaBanPick,
		BattleType.GuildArena,
		BattleType.OrdealArena,
		BattleType.LuckyArena
	};

	/// <summary>The SPRK arena chapter (server community/solo.rs, arena.rs): every dungeon in it
	/// is a fight against a player's team, whatever its table says.</summary>
	public const int ArenaChapter = 1000;

	public static bool IsPvp(CampaignDungeonData dungeon)
	{
		if (dungeon == null || dungeon.ChapterIndex == ArenaChapter)
		{
			return true;
		}
		return System.Array.IndexOf(PvpBattleTypes, dungeon.BattleType) >= 0;
	}

	public static bool IsEffectSkill(int skill)
	{
		return (skill > EffectSkillFirst && skill < EffectSkillFirst + LineCount * 100 && (skill - EffectSkillFirst) % 100 >= 1 && (skill - EffectSkillFirst) % 100 <= MaxLevel) || IsWifeSkill(skill);
	}

	/// <summary>Prompt 7: the third line, one skill per (wife, level): WifeSkillFirst + hero x 100
	/// + level, 99,200,101..99,299,950. The SkillTable has nothing between 99,000,000 and
	/// 99,990,099.</summary>
	public const int WifeSkillFirst = 99200000;

	/// <summary>The third line's coefficient: 1.0% at Lv1, 8.4% at Lv50 (EffectPermille).</summary>
	public const int WifeCoefficient10 = 10;

	public static bool IsWifeSkill(int skill)
	{
		int rest = skill - WifeSkillFirst;
		return rest > 100 && rest < 1000 * 100 && rest % 100 >= 1 && rest % 100 <= MaxLevel;
	}

	public static int WifeSkillIndex(int hero, int level)
	{
		return WifeSkillFirst + hero * 100 + System.Math.Max(1, System.Math.Min(MaxLevel, level));
	}

	public static int EffectSkillIndex(int line, int level)
	{
		return EffectSkillFirst + line * 100 + System.Math.Max(1, System.Math.Min(MaxLevel, level));
	}

	/// <summary>The skills of the ring the hero wears: its wife's kin line and class line at the
	/// ring's level. Empty without a ring; the battle drops them in PvP (SkillController).</summary>
	public static ExtraSkillInfo[] EffectSkills(EquipItemInfo ring)
	{
		if (ring == null || !Is(ring.ItemIndex))
		{
			return new ExtraSkillInfo[0];
		}
		int hero = ring.ItemIndex - First;
		int level = Level(ring);
		List<ExtraSkillInfo> skills = new List<ExtraSkillInfo>(2);
		skills.Add(new ExtraSkillInfo(EffectSkillIndex((int)KinOf(hero), level), 1));
		CreatureTagType tag = GameRoot.Instance.CreatureDataContainer.GetData(hero)?.TagType ?? CreatureTagType.None;
		int classLine = System.Array.IndexOf(ClassLines, tag);
		if (classLine >= 0)
		{
			skills.Add(new ExtraSkillInfo(EffectSkillIndex(KinLineCount + classLine, level), 1));
		}
		// Built here, before the battle thread asks who an attacker is.
		WifeOf(GameRoot.Instance.CreatureDataContainer.GetData(hero));
		skills.Add(new ExtraSkillInfo(WifeSkillIndex(hero, level), 1));
		return skills.ToArray();
	}

	private static readonly Dictionary<int, SkillData> effectSkills = new Dictionary<int, SkillData>();

	private static readonly Dictionary<OperationDataKey, OperationData> effectOperations = new Dictionary<OperationDataKey, OperationData>();

	/// <summary>The passive skill for an effect index, made like the game's artifacts (OnStart,
	/// on its owner, lasting the whole battle; OnStart operations are not dispelled).</summary>
	public static SkillData EffectSkill(int skill)
	{
		if (!IsEffectSkill(skill))
		{
			return null;
		}
		lock (effectSkills)
		{
			if (!effectSkills.TryGetValue(skill, out SkillData data))
			{
				data = new SkillData
				{
					Index = skill,
					TriggerType = SkillTriggerType.OnStart,
					TriggerRatio = 1000,
					TargetCount = 1,
					IgnoreBlock = true,
					Name = "Vật định tình"
				};
				effectSkills.Add(skill, data);
				OperationData.LoadData[] loads = EffectLoads(skill);
				for (int i = 0; i < loads.Length; i++)
				{
					effectOperations[new OperationDataKey(skill, loads[i].OperationNo)] = new OperationData(loads[i]);
				}
			}
			return data;
		}
	}

	public static OperationData EffectOperation(int skill, int operationNo)
	{
		if (EffectSkill(skill) == null)
		{
			return null;
		}
		lock (effectSkills)
		{
			return effectOperations.TryGetValue(new OperationDataKey(skill, operationNo), out OperationData data) ? data : null;
		}
	}

	/// <summary>The line's operations with their per-mille value (see EffectPermille).</summary>
	public static OperationData.LoadData[] EffectLoads(int skill)
	{
		if (IsWifeSkill(skill))
		{
			int wife = (skill - WifeSkillFirst) / 100;
			int cut = EffectPermille(WifeCoefficient10, (skill - WifeSkillFirst) % 100);
			return new OperationData.LoadData[1] { Load(skill, 1, OperationType.SprkModDamageFromWife, wife.ToString(CultureInfo.InvariantCulture), cut.ToString(CultureInfo.InvariantCulture)) };
		}
		int line = (skill - EffectSkillFirst) / 100;
		int level = (skill - EffectSkillFirst) % 100;
		if (line < KinLineCount)
		{
			string value = EffectPermille(KinLines[line].Coefficient10, level).ToString(CultureInfo.InvariantCulture);
			if (KinRaces[line] == null)
			{
				return new OperationData.LoadData[1] { Load(skill, 1, OperationType.ModHpStealPower, value) };
			}
			return new OperationData.LoadData[1] { Load(skill, 1, OperationType.ModAttackByRace, KinRaces[line], value, "0", KinReversed[line] ? "True" : "False") };
		}
		int permille = EffectPermille(ClassCoefficient10, level);
		string text = permille.ToString(CultureInfo.InvariantCulture);
		switch (ClassLines[line - KinLineCount])
		{
		case CreatureTagType.Knight:
			// Toughness is the game's damage-taken reduction; a negative Weakness would be
			// clamped to 0 (StatAttributeTable: Weakness does not allow negative values).
			return new OperationData.LoadData[1] { Load(skill, 1, OperationType.ModToughness, text) };
		case CreatureTagType.Warrior:
			return new OperationData.LoadData[1] { Load(skill, 1, OperationType.ModPowerR, text) };
		case CreatureTagType.Assassin:
			return new OperationData.LoadData[1] { Load(skill, 1, OperationType.ModCriticalPower, text) };
		case CreatureTagType.Archer:
			return new OperationData.LoadData[1] { Load(skill, 1, OperationType.ModCriticalChance, text) };
		case CreatureTagType.Mechanic:
			return new OperationData.LoadData[1] { Load(skill, 1, OperationType.ModAttackSpeed, text) };
		case CreatureTagType.Wizard:
			return new OperationData.LoadData[1] { Load(skill, 1, OperationType.ModAttackByRace, "End", text, "0", "True") };
		default:
			return new OperationData.LoadData[2]
			{
				Load(skill, 1, OperationType.ModHealPower, text),
				Load(skill, 2, OperationType.ModShieldPowerR, text)
			};
		}
	}

	private static OperationData.LoadData Load(int skill, int operationNo, OperationType type, params string[] values)
	{
		return new OperationData.LoadData
		{
			SkillIndex = skill,
			OperationNo = operationNo,
			Type = type,
			Value = values,
			DurationMs = 9999999
		};
	}
}
