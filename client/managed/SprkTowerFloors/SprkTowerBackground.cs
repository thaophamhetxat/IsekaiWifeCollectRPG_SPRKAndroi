using System;
using System.Collections.Generic;
using System.IO;
using UnityEngine;

/// <summary>The Tower of Challenge window's art follows the selected floor: the native
/// layers up to floor 80, Tower Strike on 81-99, Blood Moon from floor 100. The sky is a
/// texture the window loads late and the tower is an atlas sprite, so both are hidden
/// behind a texture of our own instead of being changed.</summary>
public static class SprkTowerBackground
{
	private const string LayerName = "SPRK Tower Art";

	private static readonly Dictionary<string, Texture2D> Loaded = new Dictionary<string, Texture2D>();

	public static void Apply(Component window, int floor)
	{
		try
		{
			string theme = floor >= 100 ? "_blood_moon_tower_strike" : floor > 80 ? "_tower_strike" : null;
			foreach (UIWidget widget in window.GetComponentsInChildren<UIWidget>(includeInactive: true))
			{
				if (widget.name == "ChallengeTower_Bg")
				{
					Cover(widget, theme == null ? null : "ChTower_bg_2" + theme);
				}
				else if (widget is UISprite sprite && sprite.spriteName == "ChTower_2")
				{
					Cover(widget, theme == null ? null : "ChTower_2" + theme);
				}
			}
		}
		catch (Exception ex)
		{
			Debug.LogError("SPRK tower: background failed: " + ex);
		}
	}

	private static void Cover(UIWidget native, string image)
	{
		Transform child = native.transform.Find(LayerName);
		UITexture layer = child != null ? child.GetComponent<UITexture>() : null;
		if (image == null)
		{
			if (layer != null)
			{
				layer.gameObject.SetActive(value: false);
				native.enabled = true;
			}
			return;
		}
		if (layer == null)
		{
			layer = NGUITools.AddChild<UITexture>(native.gameObject);
			layer.name = LayerName;
		}
		layer.gameObject.SetActive(value: true);
		layer.mainTexture = Load(image);
		layer.pivot = native.pivot;
		layer.width = native.width;
		layer.height = native.height;
		layer.depth = native.depth;
		layer.transform.localPosition = Vector3.zero;
		native.enabled = false;
	}

	private static Texture2D Load(string name)
	{
		if (Loaded.TryGetValue(name, out Texture2D texture) && texture != null)
		{
			return texture;
		}
		using Stream stream = typeof(SprkTowerBackground).Assembly.GetManifestResourceStream("SprkTowerFloors." + name + ".png");
		MemoryStream bytes = new MemoryStream();
		stream.CopyTo(bytes);
		texture = new Texture2D(2, 2, TextureFormat.RGBA32, mipChain: false) { name = name, wrapMode = TextureWrapMode.Clamp };
		texture.LoadImage(bytes.ToArray(), markNonReadable: true);
		return Loaded[name] = texture;
	}
}
