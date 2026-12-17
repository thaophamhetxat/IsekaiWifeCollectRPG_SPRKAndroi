using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using NGame2;
using NGame2.N3D;
using NGame2.NAccount;
using NGame2.NUI.NRender3D;
using NGame2.NUI.NRender3D.NPreviewCamera;
using NGameAsset;
using NGameAsset.NCreature;
using NShared;
using NVespa.NSingleton;
using UnityEngine;

// Development tool, not used by players: renders hero 103 Siegfried's costumes from the game's own
// hero-screen preview (HeroPreview: same model, lighting and rim light, upright idle) to PNGs with
// a transparent background, the source of his portraits and icons (SprkIcons/SprkPortraits
// Siegfried_*; docs/heroes/siegfried.md, "Portraits"). Runs once in the lobby of an automation
// client started with SPRK_SIEGFRIED_PORTRAIT_BAKE=<folder>; writes <costume>.png and done.txt.
// The background is removed by rendering every frame twice, over black and over white.
public sealed class SprkSiegfriedPortraitBake : MonoBehaviour
{
	private const int Siegfried = 103;

	private const int Width = 1024;

	private const int Height = 2048;

	private static readonly int[] Costumes = new int[4] { 10305, 10306, 10307, 10308 };

	private static bool started;

	private static string folder;

	private string _folder;

	public static void Tick()
	{
		if (started)
		{
			return;
		}
		if (folder == null)
		{
			folder = Environment.GetEnvironmentVariable("SPRK_SIEGFRIED_PORTRAIT_BAKE") ?? string.Empty;
			if (string.IsNullOrEmpty(Environment.GetEnvironmentVariable("SPRK_AUTOMATION_PROFILE")))
			{
				folder = string.Empty;
			}
		}
		if (folder.Length == 0)
		{
			started = true;
			return;
		}
		if (UnityEngine.SceneManagement.SceneManager.GetActiveScene().name != "Lobby" || Time.frameCount % 30 != 0)
		{
			return;
		}
		AccountManager account = GlobalAutoBehaviour<AccountManager>.instance;
		if (account == null || account.HeroManager == null || account.HeroManager.Get(Siegfried) == null || GameRoot.Instance == null || GameRoot.Instance.CostumeDataContainer == null)
		{
			return;
		}
		started = true;
		GameObject host = new GameObject("SPRK Siegfried portrait bake");
		UnityEngine.Object.DontDestroyOnLoad(host);
		SprkSiegfriedPortraitBake bake = host.AddComponent<SprkSiegfriedPortraitBake>();
		bake._folder = folder;
		bake.StartCoroutine(bake.Run());
	}

	private IEnumerator Run()
	{
		Directory.CreateDirectory(_folder);
		File.WriteAllText(Path.Combine(_folder, "started.txt"), DateTime.Now.ToString("s"));
		List<string> report = new List<string>();
		yield return new WaitForSecondsRealtime(3f);
		foreach (int costume in Costumes)
		{
			HeroPreview preview = null;
			Exception error = null;
			IEnumerator step = Bake(costume, p => preview = p, report);
			while (true)
			{
				object current = null;
				try
				{
					if (!step.MoveNext())
					{
						break;
					}
					current = step.Current;
				}
				catch (Exception ex)
				{
					error = ex;
					break;
				}
				yield return current;
			}
			if (error != null)
			{
				report.Add(costume + " FAIL " + error);
			}
			if (preview != null)
			{
				HeroPreview.ReleaseInstance(preview);
			}
			yield return null;
		}
		File.WriteAllText(Path.Combine(_folder, "done.txt"), string.Join("\n", report));
	}

	private IEnumerator Bake(int costume, Action<HeroPreview> keep, List<string> report)
	{
		CostumeData data = GameRoot.Instance.CostumeDataContainer.GetData(costume) ?? throw new InvalidOperationException("no costume " + costume);
		CachedHeroInfo hero = new CachedHeroInfo
		{
			HeroIndex = Siegfried,
			Star = 5,
			CostumeIndex = costume
		};
		AnimationKeyData idle = new AnimationKeyData(DefineCreature.EMotion.EmotiMotion, string.IsNullOrEmpty(data.BodyPrefix) ? "Stop" : "Calm");
		RenderFacadeBuilder builder = new RenderFacadeBuilder(null, TeamType.Left, hero);
		builder.LoadLevel = CreatureStock.ELoadLevel.IncludeFacial;
		builder.SetPreload(new HashSet<AnimationKeyData>(AnimationKeyData.Comparer.Default) { idle });
		HeroPreview preview = HeroPreview.CreateInstance(new HeroPreview.InfoData
		{
			RenderTargetWidth = Width,
			RenderTargetHeight = Height,
			BackgroundName = string.Empty,
			RenderFacadeBuilder = builder
		});
		keep(preview);
		if (preview == null || preview.RenderFacade == null)
		{
			throw new InvalidOperationException("no preview");
		}
		float until = Time.realtimeSinceStartup + 30f;
		while (!preview.RenderFacade.AssetCreatureAsync.IsDone || preview.RenderFacade.AnimationData == null || preview.RenderFacade.AnimationData.Runtime == null)
		{
			if (Time.realtimeSinceStartup > until)
			{
				throw new TimeoutException("model " + costume);
			}
			yield return null;
		}
		OrthographicDefault camera = preview.DefaultOrtho;
		preview.PreviewCamera = camera;
		camera.ZoomOutRate = 1f;
		camera.ZoomOut_ViewSize = 1.2f;
		camera.ZoomOut_Offset = Vector3.zero;
		camera.LookAngleX = GameSetting.data.Ui.Hero3dView.CameraAngle;
		preview.RenderFacade.Action.SetCustomIdle(idle);
		// Let the idle blend in and the cape settle.
		yield return new WaitForSecondsRealtime(2.5f);
		((IPreviewCamera)camera).UpdateCamera();
		Texture2D black = Capture(preview, Color.black);
		Texture2D white = Capture(preview, Color.white);
		Texture2D result = new Texture2D(Width, Height, TextureFormat.RGBA32, mipChain: false);
		Color[] b = black.GetPixels();
		Color[] w = white.GetPixels();
		Color[] o = new Color[b.Length];
		for (int i = 0; i < b.Length; i++)
		{
			float alpha = Mathf.Clamp01(1f - ((w[i].r - b[i].r) + (w[i].g - b[i].g) + (w[i].b - b[i].b)) / 3f);
			o[i] = (alpha > 0.004f) ? new Color(Mathf.Clamp01(b[i].r / alpha), Mathf.Clamp01(b[i].g / alpha), Mathf.Clamp01(b[i].b / alpha), alpha) : Color.clear;
		}
		result.SetPixels(o);
		result.Apply();
		File.WriteAllBytes(Path.Combine(_folder, costume + ".png"), result.EncodeToPNG());
		report.Add(costume + " OK " + data.BodyPrefix + " " + idle.Name);
		UnityEngine.Object.Destroy(black);
		UnityEngine.Object.Destroy(white);
		UnityEngine.Object.Destroy(result);
	}

	private static Texture2D Capture(HeroPreview preview, Color background)
	{
		Camera camera = preview.MainCamera;
		CameraClearFlags flags = camera.clearFlags;
		Color color = camera.backgroundColor;
		camera.clearFlags = CameraClearFlags.SolidColor;
		camera.backgroundColor = background;
		camera.Render();
		camera.clearFlags = flags;
		camera.backgroundColor = color;
		RenderTexture previous = RenderTexture.active;
		RenderTexture.active = preview.RenderTarget;
		Texture2D texture = new Texture2D(preview.RenderTarget.width, preview.RenderTarget.height, TextureFormat.RGBA32, mipChain: false);
		texture.ReadPixels(new Rect(0f, 0f, texture.width, texture.height), 0, 0);
		texture.Apply();
		RenderTexture.active = previous;
		if (texture.width != Width || texture.height != Height)
		{
			throw new InvalidOperationException("render target " + texture.width + "x" + texture.height);
		}
		return texture;
	}
}
