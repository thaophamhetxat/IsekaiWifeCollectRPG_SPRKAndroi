namespace NShared.TranscendHero;

[Response]
public class Response : GenericResponse<ResultType>
{
	public ItemResultInfo ItemResult { get; set; }

	public int NewTranscended { get; set; }

	/// <summary>SPRK: the step reached above transcendence 5 (6-9), else 0.</summary>
	public int SprkAscend { get; set; }

	public ExpResultInfo TeamExpResult { get; set; }

	public StaminaResultInfo StaminaResult { get; set; }
}
