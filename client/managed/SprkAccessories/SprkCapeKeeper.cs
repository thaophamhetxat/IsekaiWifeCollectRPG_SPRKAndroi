using System;
using System.Collections.Generic;
using UnityEngine;

// Keeps a cape hanging behind the back while a clip made for another rig plays.
//
// Hero 103 Siegfried mixes two rigs (SprkModelVariants): the NPC form (costume 10306, prefix
// NpcForm) plays the raid boss's clips for attacks, skills, hits and Idle, and the recoloured raid
// model (10307 BlackKing, 10308 EmeraldKing) plays the NPC's Calm on the hero screen. A clip
// only moves the bones it has curves for: raid clips move the raid cape (Bone060-063, 065-068),
// NPC clips the NPC cape (Bone_Cape_L/R_00-04) and skirt. A bone no clip moves keeps its last
// pose, relative to its parent; the cape roots hang from the clavicles, so a raised sword arm
// swings the cape through the chest (docs/heroes/siegfried.md, "Cape").
//
// While the playing clips do not move this rig's cape, each frame after the animation the cape
// roots get their rest orientation relative to Bip001 Spine2 (the prefab pose, cape hanging
// behind the back) and the other cape, skirt and shoulder-armour bones their rest local rotation; during a
// cross-fade the rest pose is blended by the weight of the clips that do not move them. The NPC
// rig's cape roots always follow Spine2: its own battle stance (Astand) also throws the cape over
// the chest from the raised sword arm's clavicle; its NPC clips still move the lower cape bones.
//
// The NPC cape is one wide sheet, so the curl of its clips flares the left hem over the arm. Its
// roots are moved back and inward. In Calm the chain keeps only NpcCurl of the clip's curl. In
// Astand (the battle stance, a deep forward lean) the roots follow the leaning back, so the chain
// stuck out behind as a stiff sheet: there it keeps the clip's curl, each segment (root included)
// droops AstandDroop degrees towards the ground (the segments below inherit it, so the hem hangs
// most) as far as its end stays BackGap behind the plane of the back at Spine2, and the left chain's sideways flare
// is capped at LeftFlare. Both stances get a generated sway that swings backwards only, so it
// never swings into the body or the arm.
public sealed class SprkCapeKeeper : MonoBehaviour
{
	private struct Bone
	{
		public Transform Transform;

		// Roots: rotation relative to Spine2; others: local rotation.
		public Quaternion Rest;
	}

	private const string NpcClips = "NPC_Siegfried";

	private const string RaidClips = "Monster_Siegfried_Corrupted";

	// Share of Calm's curl the NPC cape keeps.
	private const float NpcCurl = 0.2f;

	// Offset of the NPC cape roots in Spine2 space: -y is behind the back, +z the left side.
	private static readonly Vector3 NpcLeftOffset = new Vector3(0f, -0.06f, -0.03f);

	private static readonly Vector3 NpcRightOffset = new Vector3(0f, -0.06f, 0.03f);

	// Astand: droop of each NPC cape segment towards the ground (degrees), the least distance of a
	// segment's end behind the plane of the back at Spine2, and the most share of a left
	// segment's direction that may point sideways out of the body.
	private const float AstandDroop = 7f;

	private const float BackGap = 0.1f;

	private const float LeftFlare = 0.3f;

	// Sway of each lower NPC cape bone: peak angle (degrees), frequency (Hz), lag per segment (radians).
	private const float CalmSway = 1.2f;

	private const float CalmSwayHz = 0.25f;

	private const float AstandSway = 7f;

	private const float AstandSwayHz = 0.6f;

	private const float SwayLag = 0.9f;

	private static readonly string[] NpcRoots = new string[2] { "Bone_Cape_L_00", "Bone_Cape_R_00" };

	private static readonly string[] RaidRoots = new string[2] { "Bone060", "Bone065" };

	private static readonly string[] RaidChains = new string[6] { "Bone061", "Bone062", "Bone063", "Bone066", "Bone067", "Bone068" };

	private Animation _animation;

	private Transform _spine;

	private Bone[] _roots;

	private Bone[] _bones;

	private bool _npcRig;

	// NPC rig only: the roots' prefab local positions and the cape bones in parent-first order
	// (segment 0 is the root), with their segment and side.
	private Vector3[] _rootPositions;

	private Transform[] _cape;

	private int[] _segments;

	private bool[] _left;

	public static void Attach(GameObject model, string prefix)
	{
		if (model == null || string.IsNullOrEmpty(prefix))
		{
			return;
		}
		if (prefix != "NpcForm" && !SprkCostumeTextures.IsVariant(prefix))
		{
			return;
		}
		// Automation only: SPRK_CAPE_KEEPER=0 shows the old behaviour for before/after screenshots.
		if (Environment.GetEnvironmentVariable("SPRK_CAPE_KEEPER") == "0" && !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_PROFILE")))
		{
			return;
		}
		try
		{
			Animation animation = model.GetComponent<Animation>();
			Dictionary<string, Transform> named = new Dictionary<string, Transform>(StringComparer.Ordinal);
			foreach (Transform transform in model.GetComponentsInChildren<Transform>(includeInactive: true))
			{
				if (!named.ContainsKey(transform.name))
				{
					named.Add(transform.name, transform);
				}
			}
			bool npcRig = named.ContainsKey(NpcRoots[0]);
			string[] roots = npcRig ? NpcRoots : RaidRoots;
			if (animation == null || !named.TryGetValue("Bip001 Spine2", out Transform spine) || !named.ContainsKey(roots[0]) || !named.ContainsKey(roots[1]))
			{
				Debug.LogError("[SPRK-CAPE] " + prefix + ": " + model.name + " has no cape rig");
				return;
			}
			List<Bone> rest = new List<Bone>();
			foreach (KeyValuePair<string, Transform> pair in named)
			{
				string name = pair.Key;
				bool chain = npcRig ? ((name.StartsWith("Bone_Cape_", StringComparison.Ordinal) && Array.IndexOf(NpcRoots, name) < 0) || name.StartsWith("Bone_Skirt_", StringComparison.Ordinal) || name.StartsWith("Bone_Armor_", StringComparison.Ordinal)) :(Array.IndexOf(RaidChains, name) >= 0);
				if (chain)
				{
					rest.Add(new Bone
					{
						Transform = pair.Value,
						Rest = pair.Value.localRotation
					});
				}
			}
			SprkCapeKeeper keeper = model.AddComponent<SprkCapeKeeper>();
			keeper._animation = animation;
			keeper._spine = spine;
			keeper._npcRig = npcRig;
			keeper._bones = rest.ToArray();
			keeper._roots = new Bone[roots.Length];
			keeper._rootPositions = new Vector3[roots.Length];
			List<Transform> cape = new List<Transform>();
			List<int> segments = new List<int>();
			List<bool> left = new List<bool>();
			for (int segment = 0; npcRig && segment <= 4; segment++)
			{
				foreach (string side in new string[2] { "Bone_Cape_L_0", "Bone_Cape_R_0" })
				{
					if (named.TryGetValue(side + segment, out Transform bone))
					{
						cape.Add(bone);
						segments.Add(segment);
						left.Add(side == "Bone_Cape_L_0");
					}
				}
			}
			keeper._cape = cape.ToArray();
			keeper._segments = segments.ToArray();
			keeper._left = left.ToArray();
			for (int i = 0; i < roots.Length; i++)
			{
				Transform root = named[roots[i]];
				keeper._rootPositions[i] = root.localPosition;
				keeper._roots[i] = new Bone
				{
					Transform = root,
					Rest = Quaternion.Inverse(spine.rotation) * root.rotation
				};
			}
		}
		catch (Exception ex)
		{
			Debug.LogError("[SPRK-CAPE] " + prefix + " failed: " + ex);
		}
	}

	private bool Moves(AnimationClip clip)
	{
		if (clip == null)
		{
			return false;
		}
		string name = clip.name;
		if (_npcRig)
		{
			// The raid model's two Shoulderattack clips also carry the NPC cape's curves.
			return name.StartsWith(NpcClips, StringComparison.Ordinal) || name.IndexOf("Shoulderattack", StringComparison.Ordinal) >= 0;
		}
		return name.StartsWith(RaidClips, StringComparison.Ordinal);
	}

	private void LateUpdate()
	{
		if (_animation == null || _spine == null)
		{
			return;
		}
		float total = 0f;
		float moving = 0f;
		float calm = 0f;
		float astand = 0f;
		foreach (AnimationState state in _animation)
		{
			if (state == null || !state.enabled || state.weight <= 0f)
			{
				continue;
			}
			total += state.weight;
			if (Moves(state.clip))
			{
				moving += state.weight;
				if (_npcRig)
				{
					string clip = state.clip.name;
					if (clip.EndsWith("Calm", StringComparison.Ordinal))
					{
						calm += state.weight;
					}
					else if (clip.EndsWith("Astand", StringComparison.Ordinal))
					{
						astand += state.weight;
					}
				}
			}
		}
		float rest = (total > 0f) ? Mathf.Clamp01(1f - moving / total) : 0f;
		// The NPC's own clips keep the cape roots relative to the clavicles too: its battle stance
		// raises the sword arm and throws the cape over the chest. Its roots always follow the back;
		// the cape's lower bones keep the NPC clips' motion.
		float rootRest = _npcRig ? 1f : rest;
		if (rootRest <= 0.001f)
		{
			return;
		}
		Quaternion spine = _spine.rotation;
		for (int i = 0; i < _roots.Length; i++)
		{
			Transform root = _roots[i].Transform;
			if (root != null)
			{
				root.rotation = Quaternion.Slerp(root.rotation, spine * _roots[i].Rest, rootRest);
			}
		}
		if (_npcRig)
		{
			MoveRoots();
		}
		if (rest > 0.001f)
		{
			RestBones(rest);
		}
		if (_npcRig && total > 0f)
		{
			Stand(calm / total, astand / total);
		}
	}

	private void RestBones(float rest)
	{
		for (int j = 0; j < _bones.Length; j++)
		{
			Transform bone = _bones[j].Transform;
			if (bone != null)
			{
				bone.localRotation = Quaternion.Slerp(bone.localRotation, _bones[j].Rest, rest);
			}
		}
	}

	private void MoveRoots()
	{
		for (int i = 0; i < _roots.Length; i++)
		{
			Transform root = _roots[i].Transform;
			if (root != null)
			{
				// From the prefab position every frame: no clip has to move the root back.
				root.position = root.parent.TransformPoint(_rootPositions[i]) + _spine.TransformVector((i == 0) ? NpcLeftOffset : NpcRightOffset);
			}
		}
	}

	private void Stand(float calm, float astand)
	{
		if (calm + astand <= 0.001f)
		{
			return;
		}
		Vector3 back = _spine.TransformDirection(Vector3.down);
		Vector3 leftSide = _spine.TransformDirection(Vector3.forward);
		// Parents come first (segment order), so each change carries the segments below it.
		for (int i = 0; i < _cape.Length; i++)
		{
			Transform bone = _cape[i];
			if (bone == null || bone.childCount == 0)
			{
				continue;
			}
			int segment = _segments[i];
			if (segment > 0 && calm > 0.001f)
			{
				for (int j = 0; j < _bones.Length; j++)
				{
					if (_bones[j].Transform == bone)
					{
						bone.localRotation = Quaternion.Slerp(bone.localRotation, _bones[j].Rest, (1f - NpcCurl) * calm);
						break;
					}
				}
			}
			Transform child = bone.GetChild(0);
			if (astand > 0.001f)
			{
				Droop(bone, child, astand * AstandDroop, _spine.position, back);
				if (_left[i])
				{
					CapFlare(bone, child, astand, leftSide);
				}
			}
			if (segment > 0)
			{
				float lag = segment * SwayLag;
				float angle = calm * CalmSway * Swing(CalmSwayHz, lag) + astand * AstandSway * Swing(AstandSwayHz, lag);
				// Turns the segment's direction towards the back.
				Vector3 axis = Vector3.Cross(child.position - bone.position, back);
				bone.rotation = Quaternion.AngleAxis(angle, axis) * bone.rotation;
			}
		}
	}

	// Turns the segment towards the ground by up to the angle, as far as its end stays BackGap
	// behind the plane of the back (or where it was, if closer).
	private static void Droop(Transform bone, Transform child, float angle, Vector3 plane, Vector3 back)
	{
		Vector3 offset = child.position - bone.position;
		if (offset.sqrMagnitude < 1e-8f)
		{
			return;
		}
		Vector3 axis = Vector3.Cross(offset, Vector3.down);
		if (axis.sqrMagnitude < 1e-8f)
		{
			return;
		}
		angle = Mathf.Min(angle, Vector3.Angle(offset, Vector3.down));
		float floor = Mathf.Min(BackGap, Vector3.Dot(child.position - plane, back));
		for (int step = 0; step < 5; step++)
		{
			Quaternion turn = Quaternion.AngleAxis(angle, axis);
			if (Vector3.Dot(bone.position + turn * offset - plane, back) >= floor)
			{
				bone.rotation = turn * bone.rotation;
				return;
			}
			angle *= 0.5f;
		}
	}

	// Caps the share of the left segment's direction that points out of the body's left side.
	private static void CapFlare(Transform bone, Transform child, float weight, Vector3 leftSide)
	{
		Vector3 dir = (child.position - bone.position).normalized;
		float side = Vector3.Dot(dir, leftSide);
		if (side <= LeftFlare)
		{
			return;
		}
		Vector3 capped = (dir - (side - LeftFlare) * leftSide).normalized;
		bone.rotation = Quaternion.Slerp(Quaternion.identity, Quaternion.FromToRotation(dir, capped), weight) * bone.rotation;
	}

	// 0..1 wave.
	private static float Swing(float hz, float lag)
	{
		return 0.5f + 0.5f * Mathf.Sin(Time.time * hz * 2f * Mathf.PI - lag);
	}
}
