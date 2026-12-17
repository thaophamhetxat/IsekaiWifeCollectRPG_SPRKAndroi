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

	private static readonly string[] NpcRoots = new string[2] { "Bone_Cape_L_00", "Bone_Cape_R_00" };

	private static readonly string[] RaidRoots = new string[2] { "Bone060", "Bone065" };

	private static readonly string[] RaidChains = new string[6] { "Bone061", "Bone062", "Bone063", "Bone066", "Bone067", "Bone068" };

	private Animation _animation;

	private Transform _spine;

	private Bone[] _roots;

	private Bone[] _bones;

	private bool _npcRig;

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
			for (int i = 0; i < roots.Length; i++)
			{
				Transform root = named[roots[i]];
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
		if (rest <= 0.001f)
		{
			return;
		}
		for (int j = 0; j < _bones.Length; j++)
		{
			Transform bone = _bones[j].Transform;
			if (bone != null)
			{
				bone.localRotation = Quaternion.Slerp(bone.localRotation, _bones[j].Rest, rest);
			}
		}
	}
}
