using System;
using NGame2;
using NVespa;
using NGame2.NUI;
using NGame2.NUtil;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// A room's picture. Like the Inn's backdrop (EntryMenuBackground) it sits on
/// a camera below the window's, behind the 3D Hero, and switches the cameras
/// under it off. It uses the topmost of the map's cameras, because festival
/// props (the World Tree) are 3D and would show through a lower one.
/// One picture is in memory at a time. The pictures are embedded in this DLL.
/// </summary>
internal sealed class SprkHomeBackground
{
	public const string Living = "phong_khach";

	public const string Bedroom = "phong_ngu";

	public const string Dressing = "phong_thay_do";

	public const string Hall = "sanh_le_duong";

	public const string Altar = "phong_ket_hon";

	/// <summary>This part of the picture (its share of the width and height, from the
	/// upper left) is the altar and, down to the feet behind it, the floor before it.</summary>
	private static readonly Rect AltarByDay = Rect.MinMaxRect(1005f / 2240f, 580f / 1008f, 1238f / 2240f, 940f / 1008f);

	private static readonly Rect AltarByNight = Rect.MinMaxRect(945f / 2240f, 610f / 1008f, 1300f / 2240f, 940f / 1008f);

	/// <summary>Automation only: pretend it is this hour (-1: the device's clock).</summary>
	internal static int TestHour = -1;

	private const float AltarZ = -1500f;

	private GameObject root;

	private UITexture picture;

	/// <summary>The altar once more, over whoever stands behind it.</summary>
	private UITexture altar;

	private Texture2D texture;

	private Camera camera;

	private float nextClock;

	private string room = Living;

	internal string Shown { get; private set; }

	internal static int Hour => TestHour >= 0 ? TestHour : DateTime.Now.Hour;

	/// <summary>06:00–18:00 is day.</summary>
	internal static bool IsDay(int hour)
	{
		return hour >= 6 && hour < 18;
	}

	/// <summary>Whoever stands behind the altar goes here; null while nothing is shown.</summary>
	internal Transform Behind => root != null ? root.transform : null;

	public void Show(string newRoom)
	{
		room = newRoom;
		if (root == null)
		{
			LayerInfo layer = GameUIRoot.instance.GetLayerInfo(GameUIRoot.ELayerType.Bottom3DUI);
			camera = layer.Camera;
			root = new GameObject("SprkHomeBackground");
			root.layer = camera.gameObject.layer;
			root.transform.SetParent(camera.transform, worldPositionStays: false);
			UIPanel panel = root.AddComponent<UIPanel>();
			panel.depth = 5000;
			// Drawn before 3D models, so who stands behind the altar is seen.
			panel.renderQueue = UIPanel.RenderQueue.StartAt;
			panel.startingRenderQueue = 1000;
			picture = NGUITools.AddChild<UITexture>(root);
			GameObject front = new GameObject("Altar");
			front.layer = root.layer;
			front.transform.SetParent(root.transform, worldPositionStays: false);
			front.transform.localPosition = new Vector3(0f, 0f, AltarZ);
			front.AddComponent<UIPanel>().depth = 5001;
			altar = NGUITools.AddChild<UITexture>(front);
			GlobalAutoBehaviour<GlobalCameraManager>.instance.PushMinCameraDepth(root.layer, root);
		}
		Refresh();
		Update();
	}

	/// <summary>Every frame: follow the camera's zoom; every minute: day or night.</summary>
	public void Update()
	{
		if (root == null)
		{
			return;
		}
		root.transform.localScale = Vector3.one * camera.orthographicSize;
		float view = 1080f * Mathf.Max(camera.aspect, 0.1f);
		float aspect = texture != null ? (float)texture.width / texture.height : 2.22f;
		int height = Mathf.CeilToInt(Mathf.Max(1080f, view / aspect)) + 2;
		if (picture.height != height)
		{
			picture.height = height;
			picture.width = Mathf.CeilToInt(height * aspect);
			PlaceAltar();
		}
		if (Time.unscaledTime >= nextClock)
		{
			Refresh();
		}
	}

	private void PlaceAltar()
	{
		altar.gameObject.SetActive(room == Altar);
		if (room != Altar)
		{
			return;
		}
		Rect part = IsDay(Hour) ? AltarByDay : AltarByNight;
		altar.mainTexture = texture;
		altar.uvRect = new Rect(part.x, 1f - part.yMax, part.width, part.height);
		altar.width = Mathf.RoundToInt(part.width * picture.width);
		altar.height = Mathf.RoundToInt(part.height * picture.height);
		altar.transform.localPosition = new Vector3((part.center.x - 0.5f) * picture.width, (0.5f - part.center.y) * picture.height, 0f);
	}

	private void Refresh()
	{
		DateTime now = DateTime.Now;
		nextClock = Time.unscaledTime + 60f - now.Second;
		string name = room == Hall ? room : room + (IsDay(Hour) ? "_ngay" : "_dem");
		if (name == Shown)
		{
			return;
		}
		byte[] bytes = SprkEmbeddedResources.Read(typeof(SprkHomeBackground).Assembly, "SprkHome." + name + ".jpg");
		if (bytes == null)
		{
			Debug.LogError("SPRK home: missing picture " + name);
			return;
		}
		Texture2D next = new Texture2D(2, 2, TextureFormat.RGB24, mipChain: false);
		next.name = name;
		next.wrapMode = TextureWrapMode.Clamp;
		next.LoadImage(bytes, markNonReadable: true);
		picture.mainTexture = next;
		if (texture != null)
		{
			UnityEngine.Object.Destroy(texture);
		}
		texture = next;
		Shown = name;
		PlaceAltar();
	}

	internal void CheckClockNow()
	{
		nextClock = 0f;
	}

	public void Hide()
	{
		if (root != null)
		{
			if (GlobalAutoBehaviour<GlobalCameraManager>.isValidInstance)
			{
				GlobalAutoBehaviour<GlobalCameraManager>.instance.PopMinCameraDepth(root);
			}
			UnityEngine.Object.Destroy(root);
			root = null;
		}
		if (texture != null)
		{
			UnityEngine.Object.Destroy(texture);
			texture = null;
		}
		Shown = null;
	}
}
