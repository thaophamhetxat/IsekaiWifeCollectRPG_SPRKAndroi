using System;
using NGame2.NUI;
using NGame2.NUI.NWindow;
using NVespa;
using UnityEngine;

/// <summary>
/// The new wedding ring shown the way the game shows a new unique weapon: its 3D item
/// popup, playing SprkNodeTreeFallbacks' weapon-less copy of that scene, with the wife's
/// ring icon, the ring's name and hers on top. Display only: the server has already put
/// the ring in the inventory.
/// </summary>
internal static class SprkWeddingRingDirection
{
	private static readonly string[] Scene = new string[2] { "Item/3dModel_UniqueItem", "SPRK_WEDDING_RING" };

	private const float IconSize = 420f;

	private const float IconY = 0f;

	/// <summary>Starts loading; the popup appears once its scene is ready (check IsOpen).
	/// <paramref name="onClose"/> runs when the player taps it away.</summary>
	public static Item3dModelPopup Open(string ringName, string wife, byte[] png, Action onClose)
	{
		// No item data: nothing of another item (name, stars, stats) can show.
		Item3dModelPopup popup = Item3dModelPopup.PreLoadGlobal(null, Scene);
		if (popup == null || popup.CinemaTexture == null || popup.NameLabel == null)
		{
			return null;
		}

		// The popup is pooled for the game's own items, so what is added here goes on close.
		Texture2D picture = Cutout(png);
		// On the background picture itself, so it shares its panel and is drawn over it.
		GameObject iconRoot = Child("SprkRingIcon", popup.CinemaTexture.transform);
		UITexture icon = iconRoot.AddComponent<UITexture>();
		icon.shader = Shader.Find("Unlit/Transparent Colored");
		icon.mainTexture = picture;
		icon.depth = popup.CinemaTexture.depth + 1;
		icon.width = (int)IconSize;
		icon.height = (int)IconSize;
		iconRoot.transform.localPosition = new Vector3(0f, IconY, 0f);
		iconRoot.AddComponent<Appear>().Widget = icon;

		UILabel name = popup.NameLabel;
		GameObject wifeRoot = Child("SprkRingWife", name.transform);
		UILabel line = wifeRoot.AddComponent<UILabel>();
		line.bitmapFont = name.bitmapFont;
		if (line.bitmapFont == null)
		{
			line.trueTypeFont = name.trueTypeFont;
		}
		line.fontSize = Mathf.Max(20, name.fontSize * 3 / 4);
		line.color = new Color(1f, 0.82f, 0.86f);
		line.effectStyle = UILabel.Effect.Outline;
		line.effectColor = Color.black;
		line.depth = name.depth + 1;
		line.overflowMethod = UILabel.Overflow.ResizeFreely;
		line.text = "Bạn đời: " + wife;
		wifeRoot.transform.localPosition = new Vector3(0f, -(name.height / 2f + line.fontSize), 0f);

		popup.OpenPopup(delegate
		{
			UnityEngine.Object.Destroy(iconRoot);
			UnityEngine.Object.Destroy(wifeRoot);
			UnityEngine.Object.Destroy(picture);
			onClose?.Invoke();
		});
		UIHelper.EnableGameObject(popup.HeroInfoRoot, enable: false);
		UIHelper.SetLabelText(name, ringName);
		return popup;
	}

	/// <summary>The ring art is a square picture, on black or on a colour: black becomes
	/// clear and the edges fade out, so the ring glows into the effect without a box.</summary>
	private static Texture2D Cutout(byte[] png)
	{
		Texture2D source = new Texture2D(2, 2);
		source.LoadImage(png, markNonReadable: false);
		Color32[] pixels = source.GetPixels32();
		for (int i = 0; i < pixels.Length; i++)
		{
			Color32 pixel = pixels[i];
			// -1..1 from the middle; a rounded square keeps more of the corners than a circle.
			float x = Mathf.Abs((i % source.width + 0.5f) / source.width * 2f - 1f);
			float y = Mathf.Abs((i / source.width + 0.5f) / source.height * 2f - 1f);
			float edge = Mathf.Clamp01((1f - Mathf.Pow(x * x * x + y * y * y, 1f / 3f)) / 0.28f);
			int light = Mathf.Max(pixel.r, Mathf.Max(pixel.g, pixel.b));
			int key = Mathf.Clamp((light - 16) * 7, 0, pixel.a);
			pixels[i].a = (byte)(key * edge * edge * (3f - 2f * edge));
		}
		Texture2D picture = new Texture2D(source.width, source.height, TextureFormat.RGBA32, mipChain: false);
		picture.wrapMode = TextureWrapMode.Clamp;
		picture.SetPixels32(pixels);
		picture.Apply();
		UnityEngine.Object.Destroy(source);
		return picture;
	}

	private static GameObject Child(string name, Transform parent)
	{
		GameObject child = new GameObject(name);
		child.layer = parent.gameObject.layer;
		child.transform.SetParent(parent, worldPositionStays: false);
		return child;
	}

	/// <summary>The icon fades in from larger, then breathes slowly.</summary>
	private sealed class Appear : MonoBehaviour
	{
		[NonSerialized]
		public UIWidget Widget;

		private float age;

		private void Update()
		{
			age += Time.unscaledDeltaTime;
			float t = Mathf.Clamp01(age / 0.6f);
			float eased = 1f - (1f - t) * (1f - t);
			transform.localScale = Vector3.one * (Mathf.Lerp(1.8f, 1f, eased) + Mathf.Sin(age * 2f) * 0.02f * t);
			Widget.alpha = eased;
		}
	}
}
