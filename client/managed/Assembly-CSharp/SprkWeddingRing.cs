using System.Collections.Generic;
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

	/// <summary>Equipment data: tier 10, any Hero, no stats, options or runes.</summary>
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
		return "Vật định tình " + HeroName(item);
	}

	public static string Description(int item)
	{
		return "Nhẫn kết hôn với " + HeroName(item) + ".";
	}

	private static string HeroName(int item)
	{
		return GameRoot.Instance.CreatureDataContainer.GetData(item - First)?.Name ?? string.Empty;
	}
}
