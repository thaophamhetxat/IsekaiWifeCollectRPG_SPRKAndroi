using System.Collections.Generic;
using UnityEngine;

/// <summary>
/// The 6-9 star sprites (SprkStars.*.png), drawn over the game's transcendence 5
/// sprite: step 1 recolours the middle star, step 2 its neighbours too, step 3 all
/// of them purple and step 4 all of them red.
/// </summary>
public static class SprkAscendStars
{
	private const string ChildName = "SprkAscendStar";

	private static readonly Dictionary<string, Texture2D> Textures = new Dictionary<string, Texture2D>();

	/// <param name="fifthStar">The widget showing transcendence 5.</param>
	/// <param name="step">1-4, or 0 to show the game's own sprite again.</param>
	public static void Show(UIWidget fifthStar, int step)
	{
		if (fifthStar == null)
		{
			return;
		}
		Transform child = fifthStar.transform.Find(ChildName);
		// The mini sprite is 226x66, the large one 226x100.
		Texture2D texture = step > 0 ? Load(5 + step, fifthStar.height * 100 < fifthStar.width * 37) : null;
		if (texture == null)
		{
			if (child != null)
			{
				child.gameObject.SetActive(false);
			}
			return;
		}
		if (child == null)
		{
			GameObject gameObject = new GameObject(ChildName);
			gameObject.layer = fifthStar.gameObject.layer;
			child = gameObject.transform;
			child.SetParent(fifthStar.transform, false);
			gameObject.AddComponent<UITexture>();
		}
		child.gameObject.SetActive(true);
		UITexture overlay = child.GetComponent<UITexture>();
		overlay.mainTexture = texture;
		overlay.pivot = fifthStar.pivot;
		overlay.width = fifthStar.width;
		overlay.height = fifthStar.height;
		overlay.depth = fifthStar.depth + 1;
		child.localPosition = Vector3.zero;
	}

	private static Texture2D Load(int number, bool mini)
	{
		string name = "SprkStars." + number + (mini ? ".mini" : "") + ".png";
		if (Textures.TryGetValue(name, out Texture2D cached) && cached != null)
		{
			return cached;
		}
		byte[] bytes = SprkEmbeddedResources.Read(typeof(SprkAscendStars).Assembly, name);
		if (bytes == null)
		{
			return null;
		}
		Texture2D texture = new Texture2D(2, 2, TextureFormat.RGBA32, mipChain: false);
		texture.LoadImage(bytes, markNonReadable: true);
		texture.wrapMode = TextureWrapMode.Clamp;
		texture.hideFlags = HideFlags.HideAndDontSave;
		Textures[name] = texture;
		return texture;
	}
}
