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
			Type = ItemType.Etc,
			Grade = 6,
			NotForSale = true,
			ItemMaxCap = 1
		};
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
