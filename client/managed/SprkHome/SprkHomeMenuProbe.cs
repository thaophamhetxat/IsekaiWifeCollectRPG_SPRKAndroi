using System;
using System.Collections.Generic;
using System.Text;
using NGameAsset;
using UnityEngine;

/// <summary>
/// Login-screen fixture of the left column of Nhà and Lễ đường in the Shop's
/// style (client automation "home-probe", profile "home-*"): "menu" builds the
/// buttons the two windows build, the first of each selected, checks that every
/// text fits at the Shop's size and that the frames show, and leaves them on
/// screen for a screenshot; "menu-off" removes them.
/// </summary>
public static class SprkHomeMenuProbe
{
	private static GameObject shown;

	public static string Run(string mode)
	{
		if (shown != null)
		{
			UnityEngine.Object.Destroy(shown);
			shown = null;
		}
		if (mode == "menu-off")
		{
			return "menu removed";
		}
		// Without a server the Login screen shows "cannot read Host files" over a
		// black veil, and its OK quits: hide them so the screenshot shows true colours.
		foreach (MonoBehaviour veil in UnityEngine.Object.FindObjectsOfType<MonoBehaviour>())
		{
			string type = veil.GetType().Name;
			if (type == "GlobalMessagePopup" || type == "BackgroundBlack")
			{
				veil.gameObject.SetActive(value: false);
			}
		}
		// Where the windows themselves are: the game's UI root, its contents group.
		Transform group = NGame2.GameUIRoot.instance.ContentsGroup.transform;
		int layer = NGame2.GameUIRoot.instance.GetLayerInfo(NGame2.GameUIRoot.ELayerType.UI).Camera.gameObject.layer;
		shown = new GameObject("SprkHomeMenuProbe");
		shown.layer = layer;
		shown.transform.SetParent(group, worldPositionStays: false);
		UIPanel panel = shown.AddComponent<UIPanel>();
		panel.depth = 9000;
		// Black behind both columns, like the rooms' dark corners, so the frames read.
		UITexture shade = NGUITools.AddWidget<UITexture>(shown, 0);
		shade.mainTexture = Texture2D.whiteTexture;
		shade.color = new Color(0.08f, 0.08f, 0.1f, 1f);
		shade.width = 1200;
		shade.height = 620;

		bool downloaded = Define.PatchDownloaded;
		Define.PatchDownloaded = true;
		List<UIButton> buttons = new List<UIButton>();
		try
		{
			Transform home = Column("Home", -290f);
			string[] names = new string[5] { "Phòng khách", "Phòng ngủ", "Phòng thay đồ", "Tương tác", "Đổi hero" };
			for (int i = 0; i < names.Length; i++)
			{
				buttons.Add(SprkInnWindow.MenuButton(home, "Button_Home_" + i, names[i], 0f, 196f - 98f * i, delegate { }));
			}
			Transform hall = Column("Wedding", 290f);
			string[] wedding = new string[4] { "Cầu hôn", "Danh sách bạn đời", "Vào lễ đường", "Tương tác" };
			for (int i = 0; i < wedding.Length; i++)
			{
				buttons.Add(SprkInnWindow.MenuButton(hall, "Button_Wedding_" + i, wedding[i], 0f, 196f - 98f * i, delegate { }));
			}
		}
		finally
		{
			Define.PatchDownloaded = downloaded;
		}
		SprkInnWindow.Select(buttons[0], selected: true);
		SprkInnWindow.Select(buttons[6], selected: true);
		NGUITools.SetLayer(shown, layer);

		StringBuilder sb = new StringBuilder();
		List<string> failures = new List<string>();
		foreach (UIButton button in buttons)
		{
			Transform root = button.transform.Find("Root");
			bool on = root.Find("Group_On").gameObject.activeSelf;
			UISprite frame = root.Find(on ? "Group_On/Sprite_Toggle" : "Group_Off/Sprite_Toggle").GetComponent<UISprite>();
			UILabel label = root.Find(on ? "Group_On/Label_Name" : "Group_Off/Label_Name").GetComponent<UILabel>();
			// The text's natural width at its own size, against the room it has.
			UILabel.Overflow overflow = label.overflowMethod;
			label.overflowMethod = UILabel.Overflow.ResizeFreely;
			label.ProcessText();
			float natural = label.printedSize.x;
			label.overflowMethod = overflow;
			label.width = SprkInnWindow.MenuTextWidth;
			label.height = SprkInnWindow.MenuHeight - 20;
			label.ProcessText();
			string font = label.bitmapFont != null ? label.bitmapFont.name : label.trueTypeFont != null ? label.trueTypeFont.name : "-";
			sb.Append(button.name).Append(on ? " ON" : " off").Append(" \"").Append(label.text).Append("\" fs=").Append(label.fontSize)
				.Append(" natural=").Append(natural.ToString("F0")).Append("/").Append(label.width)
				.Append(" font=").Append(font).Append(" col=").Append(ColorUtility.ToHtmlStringRGB(label.color)).Append(" eff=").Append(label.effectStyle)
				.Append(" frame=").Append(frame.spriteName).Append("@").Append(frame.atlas != null ? frame.atlas.name : "null")
				.Append(" ").Append(frame.width).Append("x").Append(frame.height)
				.Append(" d=").Append(frame.depth).Append("/").Append(label.depth)
				.Append(" alpha=").Append(root.GetComponent<UIWidget>().finalAlpha.ToString("F2"))
				.Append(" box=").Append(button.GetComponent<BoxCollider>().size.ToString("F0"))
				.Append("; ");
			if (frame.atlas == null || string.IsNullOrEmpty(frame.spriteName) || frame.atlas.GetSprite(frame.spriteName) == null)
			{
				failures.Add(button.name + " has no frame");
			}
			if (natural > label.width)
			{
				failures.Add(button.name + " text " + natural.ToString("F0") + " wider than " + label.width);
			}
			if (frame.width != SprkInnWindow.MenuWidth || frame.height != SprkInnWindow.MenuHeight)
			{
				failures.Add(button.name + " frame " + frame.width + "x" + frame.height);
			}
			if (root.GetComponent<UIWidget>().finalAlpha < 0.99f)
			{
				failures.Add(button.name + " not opaque");
			}
			if (root.Find("Sprite_MenuIcon").gameObject.activeSelf || root.Find("Flag").gameObject.activeSelf)
			{
				failures.Add(button.name + " shows the icon or ribbon");
			}
		}
		if (failures.Count > 0)
		{
			throw new Exception("FAIL: " + string.Join("; ", failures.ToArray()) + " | " + sb);
		}
		return "PASS: " + sb;
	}

	private static Transform Column(string name, float x)
	{
		GameObject column = new GameObject(name);
		column.layer = shown.layer;
		column.transform.SetParent(shown.transform, worldPositionStays: false);
		column.transform.localPosition = new Vector3(x, 0f, 0f);
		return column.transform;
	}
}
