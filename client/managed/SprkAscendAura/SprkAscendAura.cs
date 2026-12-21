using System;
using System.Collections.Generic;
using System.Linq;
using NGame2;
using NGame2.NAccount;
using NGame2.NUI;
using NGame2.NUI.NComponent2;
using NGame2.NUI.NWindow;
using NGameAsset;
using NShared;
using NVespa;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// The aura of transcendence 6-9 (HeroInfo.SprkAscend 1-4) on a hero's model: the
/// smoke of Glenwys' costume 8709 ("Light" effect, Aura particle only) and the
/// lightning of Theo's Glory League costume (the body Spark, not the weapon one),
/// both tinted by stage and level. CreatureInstance attaches it to every model built
/// from a HeroInfo, so it shows wherever that model does and dies with it. Each hero
/// has its own two emitters and materials; the game's bundles are never changed.
///
/// Settings > Game > "Transcendence Aura" (On by default) is a local preference.
/// </summary>
public sealed class SprkAscendAura : MonoBehaviour
{
	private const string EnabledKey = "Sprk.AscendAura";

	private const string SmokeBundle = "Effect_Skill_Hero_GlenwysCos19GloryLeague_Cos19GloryLeagueLight.unity3d";

	private const string SmokeAsset = "0.GameObject.Effect_Hero_GlenwysCos19GloryLeague_Cos19GloryLeagueLight_Aura";

	private const string SparkBundle = "Effect_Skill_Hero_TheoCos19GloryLeague_Cos19GloryLeagueLight2.unity3d";

	private const string SparkAsset = "2.GameObject.Effect_Skill_Hero_TheoCos19GloryLeague_TheoCos19GloryLeagueLight2_Spark";

	/// <summary>Glenwys' costume 8709 wears the same smoke; it is hidden while the tinted one shows.</summary>
	private const string CostumeSmokePrefix = "Cos20GloryLeague1";

	private const string CostumeSmokeName = "Cos19GloryLeagueLight_Aura";

	/// <summary>Where Glenwys' effect puts the smoke on the spine bone.</summary>
	private static readonly Vector3 SmokeOffset = new Vector3(0.55f, 0f, 0f);

	// The spark prefab's own values; each stage multiplies the rate and size.
	private const float SparkRate = 5f;

	private const float SparkSizeMin = 0.2f;

	private const float SparkSizeMax = 0.4f;

	private static readonly float[] SparkRateByStep = new float[4] { 1f, 1.8f, 2.8f, 4f };

	private static readonly float[] SparkSizeByStep = new float[4] { 1f, 1.25f, 1.5f, 1.8f };

	/// <summary>Colour at the stage's first level (100/120/140/160) and 20 levels later.</summary>
	private static readonly Color32[] Pale = new Color32[4]
	{
		new Color32(0xC9, 0xF6, 0xFF, 0xFF),
		new Color32(0xE7, 0xDB, 0xFF, 0xFF),
		new Color32(0xF3, 0xD1, 0xFF, 0xFF),
		new Color32(0xFF, 0xD6, 0xDA, 0xFF)
	};

	private static readonly Color32[] Full = new Color32[4]
	{
		new Color32(0x00, 0xDB, 0xFF, 0xFF),
		new Color32(0xA6, 0x6B, 0xFF, 0xFF),
		new Color32(0xC7, 0x24, 0xFF, 0xFF),
		new Color32(0xFF, 0x2E, 0x3E, 0xFF)
	};

	private static bool enabledLoaded;

	private static bool auraEnabled = true;

	private static readonly List<SprkAscendAura> Instances = new List<SprkAscendAura>();

	private HeroInfo hero;

	private Transform spine;

	private Renderer body;

	private bool coversCostume;

	private float height;

	private IBundleAssetLoad<GameObject> smokeLoad;

	private IBundleAssetLoad<GameObject> sparkLoad;

	private GameObject smoke;

	private GameObject spark;

	private readonly List<Material> materials = new List<Material>();

	private readonly List<Material> smokeMaterials = new List<Material>();

	private readonly List<ParticleSystemRenderer> renderers = new List<ParticleSystemRenderer>();

	private readonly List<ParticleSystemRenderer> costume = new List<ParticleSystemRenderer>();

	private readonly List<ParticleSystemRenderer> found = new List<ParticleSystemRenderer>();

	private int shownStep;

	private int shownLevel;

	private int shownLayer = -1;

	private bool shownVisible;

	public static bool Enabled
	{
		get
		{
			if (!enabledLoaded)
			{
				enabledLoaded = true;
				auraEnabled = SprkTestPrefs.GetInt(EnabledKey, 1) != 0;
			}
			return auraEnabled;
		}
		set
		{
			enabledLoaded = true;
			auraEnabled = value;
			SprkTestPrefs.SetInt(EnabledKey, value ? 1 : 0);
			SprkTestPrefs.Save();
		}
	}

	/// <summary>Live emitters and particles over every model, for tests and reports.</summary>
	public static string Census()
	{
		int models = 0;
		int emitters = 0;
		int particles = 0;
		foreach (SprkAscendAura instance in Instances)
		{
			if (instance == null || instance.smoke == null && instance.spark == null)
			{
				continue;
			}
			models++;
			foreach (GameObject go in new GameObject[2] { instance.smoke, instance.spark })
			{
				if (go == null)
				{
					continue;
				}
				foreach (ParticleSystem system in go.GetComponentsInChildren<ParticleSystem>(includeInactive: true))
				{
					emitters++;
					particles += system.particleCount;
				}
			}
		}
		return $"models={models} emitters={emitters} particles={particles}";
	}

	/// <summary>Automation only: "census", "on", "off", or "set:hero:ascend:level" on the
	/// client's copy of an owned hero (nothing is saved).</summary>
	public static string Probe(string command)
	{
		string[] parts = (command ?? "census").Split(':');
		if (parts[0] == "on" || parts[0] == "off")
		{
			Enabled = parts[0] == "on";
		}
		else if (parts[0] == "set")
		{
			CachedHeroInfo owned = GlobalAutoBehaviour<AccountManager>.instance.HeroManager.Get(int.Parse(parts[1]));
			owned.SprkAscend = int.Parse(parts[2]);
			owned.Level = short.Parse(parts[3]);
		}
		string models = string.Join("; ", Instances.Where((SprkAscendAura a) => a != null && a.gameObject.activeInHierarchy)
			.Select((SprkAscendAura a) => $"{a.hero.HeroIndex} asc={a.hero.SprkAscend} lv={a.hero.Level} on={a.smoke != null}/{a.spark != null} hidden={a.costume.Count} h={a.height:0.00}"));
		return $"enabled={Enabled} {Census()} [{models}]";
	}

	public static Color Tint(int step, int level)
	{
		int i = Mathf.Clamp(step, 1, 4) - 1;
		float p = Mathf.Clamp01((level - (100 + 20 * i)) / 20f);
		return Color.Lerp(Pale[i], Full[i], p);
	}

	/// <param name="model">The hero's model, before its effects are attached to it.</param>
	/// <param name="modelPrefix">The body model's prefix (the costume).</param>
	public static void Attach(GameObject model, HeroInfo hero, string modelPrefix)
	{
		if (model == null || hero == null || model.GetComponent<SprkAscendAura>() != null)
		{
			return;
		}
		Transform bone = model.transform.Find("Bip001/Bip001 Pelvis/Bip001 Spine/Bip001 Spine1")
			?? model.GetComponentsInChildren<Transform>(includeInactive: true).FirstOrDefault((Transform t) => t.name.EndsWith("Spine1", StringComparison.Ordinal));
		if (bone == null)
		{
			return;
		}
		SprkAscendAura aura = model.AddComponent<SprkAscendAura>();
		aura.hero = hero;
		aura.spine = bone;
		aura.body = model.GetComponentInChildren<SkinnedMeshRenderer>(includeInactive: true);
		aura.coversCostume = modelPrefix == CostumeSmokePrefix;
		float up = Mathf.Abs(model.transform.InverseTransformPoint(bone.position).y);
		aura.height = up > 0.2f ? up : 1f;
		Instances.Add(aura);
	}

	/// <summary>Gives the costume its own smoke back before its effects return to the pool.</summary>
	public static void Release(GameObject model)
	{
		SprkAscendAura aura = model != null ? model.GetComponent<SprkAscendAura>() : null;
		if (aura != null)
		{
			aura.RestoreCostume();
		}
	}

	private void LateUpdate()
	{
		int step = hero.SprkAscend;
		if (!Enabled || step < 1 || step > 4)
		{
			Clear();
			return;
		}
		if (smokeLoad == null)
		{
			smokeLoad = SingletonAuto<BundleAssetManager>.instance.LockAsset<GameObject>(SmokeBundle, SmokeAsset);
			sparkLoad = SingletonAuto<BundleAssetManager>.instance.LockAsset<GameObject>(SparkBundle, SparkAsset);
		}
		bool created = false;
		if (smoke == null && smokeLoad.IsDone && smokeLoad.IsValid)
		{
			// The smoke keeps the prefab's own queue (2400). Its shader ignores depth, so what
			// keeps it off the hero is being drawn before the body (2450), as on Glenwys.
			smoke = Spawn(smokeLoad.Asset, spine, "SprkAscendSmoke", 0, smokeMaterials);
			smoke.transform.localPosition = SmokeOffset;
			Play(smoke);
			created = true;
		}
		if (spark == null && sparkLoad.IsDone && sparkLoad.IsValid)
		{
			// After the models so the body's depth hides it, before the UI so a popup covers it.
			spark = Spawn(sparkLoad.Asset, transform, "SprkAscendSpark", 2999, null);
			SetupSpark(spark);
			Play(spark);
			created = true;
		}
		int level = hero.Level;
		if (created || step != shownStep || level != shownLevel)
		{
			shownStep = step;
			shownLevel = level;
			Paint(Tint(step, level), step);
		}
		Follow(created);
		if (spark != null)
		{
			PlaceSpark();
		}
		if (coversCostume)
		{
			CoverCostume();
		}
	}

	private GameObject Spawn(GameObject prefab, Transform parent, string name, int queue, List<Material> own)
	{
		GameObject holder = new GameObject(name);
		holder.transform.SetParent(parent, false);
		GameObject instance = Instantiate(prefab, holder.transform, false);
		foreach (ParticleSystemRenderer renderer in instance.GetComponentsInChildren<ParticleSystemRenderer>(includeInactive: true))
		{
			Material[] copies = renderer.sharedMaterials;
			for (int i = 0; i < copies.Length; i++)
			{
				if (copies[i] != null)
				{
					copies[i] = new Material(copies[i]);
					if (queue != 0)
					{
						copies[i].renderQueue = queue;
					}
					materials.Add(copies[i]);
					own?.Add(copies[i]);
				}
			}
			renderer.sharedMaterials = copies;
			renderers.Add(renderer);
		}
		return holder;
	}

	private void SetupSpark(GameObject holder)
	{
		foreach (ParticleSystem system in holder.GetComponentsInChildren<ParticleSystem>(includeInactive: true))
		{
			system.transform.localPosition = Vector3.zero;
			system.transform.localRotation = Quaternion.identity;
			ParticleSystem.MainModule main = system.main;
			// The prefab is moved about Theo by a model animation; here it fills the trunk and follows the hero.
			main.simulationSpace = ParticleSystemSimulationSpace.Local;
			main.scalingMode = ParticleSystemScalingMode.Hierarchy;
			main.startColor = Color.white;
			ParticleSystem.ShapeModule shape = system.shape;
			shape.enabled = true;
			shape.shapeType = ParticleSystemShapeType.Box;
			shape.position = Vector3.zero;
			shape.rotation = Vector3.zero;
			shape.scale = new Vector3(1.1f, 1f, 0.1f) * height;
		}
	}

	private static void Play(GameObject holder)
	{
		foreach (ParticleSystem system in holder.GetComponentsInChildren<ParticleSystem>(includeInactive: true))
		{
			ParticleSystem.EmissionModule emission = system.emission;
			emission.enabled = true;
			system.Play(withChildren: false);
		}
	}

	private void Paint(Color color, int step)
	{
		foreach (Material material in smokeMaterials)
		{
			material.SetColor("_Color", color);
		}
		if (spark == null)
		{
			return;
		}
		// A near-white core that turns into the stage's colour.
		Gradient gradient = new Gradient();
		gradient.SetKeys(new GradientColorKey[3]
		{
			new GradientColorKey(Color.Lerp(color, Color.white, 0.85f), 0f),
			new GradientColorKey(color, 0.4f),
			new GradientColorKey(color, 1f)
		}, new GradientAlphaKey[2]
		{
			new GradientAlphaKey(1f, 0f),
			new GradientAlphaKey(1f, 1f)
		});
		float rate = SparkRate * SparkRateByStep[step - 1];
		float size = SparkSizeByStep[step - 1];
		foreach (ParticleSystem system in spark.GetComponentsInChildren<ParticleSystem>(includeInactive: true))
		{
			ParticleSystem.MainModule main = system.main;
			main.startSize = new ParticleSystem.MinMaxCurve(SparkSizeMin * size, SparkSizeMax * size);
			// Alive at once is rate x 0.3 s of life; the cap bounds a long frame.
			main.maxParticles = Mathf.CeilToInt(rate * 0.3f) + 2;
			ParticleSystem.EmissionModule emission = system.emission;
			emission.rateOverTime = rate;
			ParticleSystem.ColorOverLifetimeModule overLife = system.colorOverLifetime;
			overLife.enabled = true;
			overLife.color = gradient;
		}
	}

	// Upright from the hips to the shoulders (below the face) and behind the trunk as the
	// camera sees it: the body hides the middle, the lightning shows around its outline.
	private void PlaceSpark()
	{
		float unit = height * Mathf.Abs(transform.lossyScale.y);
		Camera view = GlobalAutoBehaviour<GlobalCameraManager>.instance.GetCameraByLayer(shownLayer);
		Vector3 position = spine.position - Vector3.up * (0.15f * unit);
		Vector3 forward = view != null ? view.transform.forward : Vector3.forward;
		forward.y = 0f;
		if (forward.sqrMagnitude > 0.01f)
		{
			forward.Normalize();
			position += forward * (0.25f * unit);
			spark.transform.rotation = Quaternion.LookRotation(forward, Vector3.up);
		}
		spark.transform.position = position;
	}

	// The model's layer (UI and battle cameras differ) and whether it is drawn at all.
	private void Follow(bool force)
	{
		int layer = body != null ? body.gameObject.layer : gameObject.layer;
		bool visible = body == null || body.enabled && body.gameObject.activeInHierarchy;
		if (!force && layer == shownLayer && visible == shownVisible)
		{
			return;
		}
		shownLayer = layer;
		shownVisible = visible;
		foreach (ParticleSystemRenderer renderer in renderers)
		{
			renderer.gameObject.layer = layer;
			renderer.enabled = visible;
		}
	}

	private void CoverCostume()
	{
		if (costume.Count == 0 || costume.Any((ParticleSystemRenderer r) => r == null || !r.transform.IsChildOf(transform)))
		{
			costume.Clear();
			GetComponentsInChildren(includeInactive: true, found);
			foreach (ParticleSystemRenderer renderer in found)
			{
				if (renderer.name.Contains(CostumeSmokeName) && !renderers.Contains(renderer))
				{
					costume.Add(renderer);
				}
			}
			found.Clear();
		}
		if (smoke == null)
		{
			return;
		}
		foreach (ParticleSystemRenderer renderer in costume)
		{
			renderer.enabled = false;
		}
	}

	private void RestoreCostume()
	{
		foreach (ParticleSystemRenderer renderer in costume)
		{
			if (renderer != null)
			{
				renderer.enabled = true;
			}
		}
		costume.Clear();
	}

	private void Clear()
	{
		RestoreCostume();
		if (smoke != null)
		{
			Destroy(smoke);
			smoke = null;
		}
		if (spark != null)
		{
			Destroy(spark);
			spark = null;
		}
		foreach (Material material in materials)
		{
			Destroy(material);
		}
		materials.Clear();
		smokeMaterials.Clear();
		renderers.Clear();
		if (smokeLoad != null)
		{
			BundleAssetManager.ReleaseAsset(smokeLoad, false, null);
			BundleAssetManager.ReleaseAsset(sparkLoad, false, null);
			smokeLoad = null;
			sparkLoad = null;
		}
	}

	private void OnDisable()
	{
		RestoreCostume();
	}

	private void OnDestroy()
	{
		Instances.Remove(this);
		Clear();
	}

	private const string SettingsRowName = "SPRK Transcendence Aura";

	/// <summary>Adds (once) the On/Off row at the end of the Game tab.</summary>
	public static GameOptionToggle4Component SetupSettings(GameOptionWindow window)
	{
		if (window == null || window.MainTabs == null)
		{
			return null;
		}
		GameOptionWindow.TabUIInfo tab = window.MainTabs.FirstOrDefault((GameOptionWindow.TabUIInfo t) => t.GameOptionTab == GameOptionTab.Game && t.GameOptionGrid != null);
		if (tab == null)
		{
			return null;
		}
		GameOptionToggle4Component row = tab.GameOptionGrid.GetComponentsInChildren<GameOptionToggle4Component>(includeInactive: true).FirstOrDefault((GameOptionToggle4Component r) => r.name == SettingsRowName);
		bool created = row == null;
		if (created)
		{
			row = UIHelper.AddGridItem(tab.GameOptionGrid, GameOptionToggle4Component.PrefabAuto);
			row.name = SettingsRowName;
			// The row is driven here, not by the options table.
			row.enabled = false;
			row.ParentRoot.Root.SetActive(value: true);
			if (row.ChildRoot != null && row.ChildRoot.Root != null && row.ChildRoot.Root != row.ParentRoot.Root)
			{
				row.ChildRoot.Root.SetActive(value: false);
			}
			if (row.ParentRoot.ToolTipImage != null)
			{
				row.ParentRoot.ToolTipImage.SetActive(value: false);
			}
		}
		row.ParentRoot.Label_OptionName.text = SprkText.Get("Transcendence Aura");
		UIToggle[] all = new UIToggle[4]
		{
			row.toggleInfo.Toggle1,
			row.toggleInfo.Toggle2,
			row.toggleInfo.Toggle3,
			row.toggleInfo.Toggle4
		};
		string[] choices = new string[2] { "On", "Off" };
		UIToggle[] toggles = all.Take(choices.Length).ToArray();
		for (int i = 0; i < all.Length; i++)
		{
			all[i].onChange.Clear();
			all[i].group = 0;
			if (i >= toggles.Length)
			{
				all[i].Set(state: false);
				all[i].gameObject.SetActive(value: false);
			}
		}
		UIGrid grid = toggles[0].transform.parent.GetComponent<UIGrid>();
		if (grid != null)
		{
			// Positions are set below; the grid must not rearrange them.
			grid.arrangement = UIGrid.Arrangement.CellSnap;
			grid.cellWidth = 0f;
			grid.cellHeight = 0f;
			grid.pivot = UIWidget.Pivot.TopLeft;
			grid.animateSmoothly = false;
			grid.hideInactive = true;
		}
		bool syncing = false;
		Action refresh = delegate
		{
			syncing = true;
			int on = Enabled ? 0 : 1;
			for (int k = 0; k < toggles.Length; k++)
			{
				toggles[k].startsActive = k == on;
				toggles[k].Set(k == on);
			}
			syncing = false;
		};
		for (int j = 0; j < toggles.Length; j++)
		{
			UIToggle toggle = toggles[j];
			int choice = j;
			toggle.gameObject.SetActive(value: true);
			UILabel label = toggle.GetComponentInChildren<UILabel>(includeInactive: true);
			if (label != null)
			{
				label.text = SprkText.Get(choices[j]);
				label.width = 180;
				label.overflowMethod = UILabel.Overflow.ShrinkContent;
			}
			// Same placement as the other two- and three-choice SPRK rows.
			Vector3 position = toggle.transform.localPosition;
			position.x = 420f + (j - (toggles.Length - 1) * 0.5f) * 280f;
			toggle.transform.localPosition = position;
			EventDelegate.Add(toggle.onChange, delegate
			{
				if (!syncing)
				{
					if (toggle.value)
					{
						Enabled = choice == 0;
					}
					refresh();
				}
			});
		}
		refresh();
		if (created)
		{
			tab.GameOptionGrid.RepositionGrid();
		}
		return row;
	}
}
