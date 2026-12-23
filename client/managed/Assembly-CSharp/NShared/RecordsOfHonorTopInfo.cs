namespace NShared;

[JsonSerializable(Javascript = true)]
public class RecordsOfHonorTopInfo
{
	public RecordsOfHonorContentType ContentType { get; set; }

	public string CountryCode { get; set; }

	public string Name { get; set; }

	public int AvatarHeroIndex { get; set; }

	/// <summary>SPRK: the best score, shown on the statue's sign.</summary>
	public long Score { get; set; }
}
