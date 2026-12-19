using UnityEngine;

namespace NGameAsset.NCreature;

// Soul weapon display models turn slowly: each released weapon (Object.<Hero>Unique) plays a 7 sec
// Idle clip on its Point001 node. Siegfried's sword (NPC.SiegfriedUnique, an NPC prop) has neither
// the node nor the clip, and a clip cannot be borrowed from another model, so it stood still on the
// Manage Soul Weapon screen. This turns its model about the vertical axis at the same pace (one
// turn per 7 sec) with a slight swell. See docs/heroes/siegfried.md.
public sealed class SprkWeaponSpin : MonoBehaviour
{
	private const float TurnSeconds = 7f;

	private const float PulseSeconds = 3.5f;

	private const float PulseAmount = 0.04f;

	private static readonly string[] ModelCodes = new string[1] { "NPC.SiegfriedUnique" };

	private Quaternion _baseRotation;

	private Vector3 _baseScale;

	private float _time;

	public static void Attach(GameObject model, string modelCode)
	{
		if (model == null || string.IsNullOrEmpty(modelCode))
		{
			return;
		}
		if (modelCode.StartsWith("Creature.", System.StringComparison.Ordinal))
		{
			modelCode = modelCode.Substring("Creature.".Length);
		}
		if (System.Array.IndexOf(ModelCodes, modelCode) >= 0 && model.GetComponent<SprkWeaponSpin>() == null)
		{
			model.AddComponent<SprkWeaponSpin>();
		}
	}

	private void Awake()
	{
		_baseRotation = transform.localRotation;
		_baseScale = transform.localScale;
	}

	private void LateUpdate()
	{
		_time += Time.unscaledDeltaTime;
		float angle = _time / TurnSeconds * 360f % 360f;
		transform.localRotation = Quaternion.AngleAxis(angle, Vector3.up) * _baseRotation;
		float swell = 1f + PulseAmount * Mathf.Sin(_time / PulseSeconds * 2f * Mathf.PI);
		transform.localScale = _baseScale * swell;
	}
}
