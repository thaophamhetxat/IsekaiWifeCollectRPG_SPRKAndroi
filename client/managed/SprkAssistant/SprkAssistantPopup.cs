using System;
using System.Collections;
using System.Collections.Generic;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NGame2.NUI.NWindow.NBattle;
using NShared;
using NShared.NLocalization;
using NVespa.NGlobal;
using NVespa.NSingleton;
using NVespa.NUtil;
using UnityEngine;

/// <summary>
/// The "Thông báo" popup of a run: the game's MessagePopup frame, title and
/// buttons, with the message replaced by a left-aligned, scrollable list at the
/// popup's body size. Closing it opens the game's reward window with what the
/// run received. That window only displays: the server already paid everything.
/// </summary>
internal static class SprkAssistantPopup
{
	/// <summary>Body area of MessagePopup, between its title bar and its button.</summary>
	private const int ViewWidth = 914;

	private const int ViewHeight = 416;

	private const int Padding = 16;

	private const int Indent = 30;

	private const int FontSize = 30;

	private const int Gap = 6;

	private static readonly Color Ink = new Color(0.329f, 0.239f, 0.141f);

	/// <summary>Probe only: the last list built.</summary>
	internal static GameObject Content;

	internal static MessagePopup Show(IDictionary summary)
	{
		BaseRewardPopup.PopupOpenData rewards = Rewards(summary);
		GameObject content = null;
		UILabel message = null;
		MessagePopup popup = MessagePopup.SprkOpenInform("", delegate
		{
			// The popup is pooled: give the next user its own message label back.
			if (content != null)
			{
				UnityEngine.Object.Destroy(content);
			}
			if (message != null)
			{
				message.enabled = true;
			}
			if (rewards != null)
			{
				SprkAssistant.Runner().StartCoroutine(OpenRewards(rewards));
			}
		});
		message = popup.MessageLabel;
		content = Build(popup, summary);
		message.enabled = false;
		Content = content;
		return popup;
	}

	/// <summary>The run's rewards for the native reward window (currencies first),
	/// or null when it received nothing.</summary>
	internal static BaseRewardPopup.PopupOpenData Rewards(IDictionary s)
	{
		List<CurrencyResultInfo3> currencies = new List<CurrencyResultInfo3>();
		AddCurrency(currencies, CurrencyType.Gold, SprkAssistant.Number(s, "Gold"));
		AddCurrency(currencies, CurrencyType.Gem, SprkAssistant.Number(s, "Gem"));
		long stamina = SprkAssistant.Number(s, "Stamina");
		AddCurrency(currencies, CurrencyType.Stamina, stamina);
		if (s?["Currencies"] is IDictionary other)
		{
			foreach (DictionaryEntry e in other)
			{
				// Stamina is already counted from the wallet.
				if (Enum.TryParse((string)e.Key, out CurrencyType type) && type != CurrencyType.Gold && type != CurrencyType.Gem && (type != CurrencyType.Stamina || stamina <= 0))
				{
					AddCurrency(currencies, type, SprkAssistant.Number(other, (string)e.Key));
				}
			}
		}
		List<ItemResultInfo> items = new List<ItemResultInfo>();
		if (s?["Items"] is IList itemRows)
		{
			foreach (object row in itemRows)
			{
				IDictionary i = row as IDictionary;
				int count = (int)System.Math.Min(SprkAssistant.Number(i, "Count"), int.MaxValue);
				if (count > 0)
				{
					items.Add(new ItemResultInfo
					{
						ItemIndex = (int)SprkAssistant.Number(i, "ItemIndex"),
						AddCount = count
					});
				}
			}
		}
		// Every piece of equipment is its own cell, as in the game.
		List<EquipItemInfo> equips = new List<EquipItemInfo>();
		if (s?["Equips"] is IList equipRows)
		{
			foreach (object row in equipRows)
			{
				IDictionary e = row as IDictionary;
				for (long i = 0; i < SprkAssistant.Number(e, "Count"); i++)
				{
					equips.Add(new EquipItemInfo
					{
						ItemIndex = (int)SprkAssistant.Number(e, "ItemIndex"),
						Star = (int)SprkAssistant.Number(e, "Star")
					});
				}
			}
		}
		if (currencies.Count == 0 && items.Count == 0 && equips.Count == 0)
		{
			return null;
		}
		BaseRewardPopup.PopupOpenData data = new BaseRewardPopup.PopupOpenData().SetTitle("Phần thưởng").SetCurrencyResultInfos3(currencies.ToArray()).SetItemResultInfos(items.ToArray()).SetEquipResultInfos(equips.ToArray());
		data.SprkCurrencyFirst = true;
		return data;
	}

	private static void AddCurrency(List<CurrencyResultInfo3> list, CurrencyType type, long value)
	{
		if (value > 0)
		{
			list.Add(new CurrencyResultInfo3
			{
				CurrencyType = type,
				AddValue = value
			});
		}
	}

	private static IEnumerator OpenRewards(BaseRewardPopup.PopupOpenData rewards)
	{
		// After the closing popup has left the popup stack.
		yield return null;
		BaseRewardPopup.OpenPopup(rewards, GlobalAutoBehaviour<GlobalManagement>.instance.WindowOpenedUI3DUI());
	}

	private static GameObject Build(MessagePopup popup, IDictionary summary)
	{
		UILabel message = popup.MessageLabel;
		Transform root = message.transform.parent;
		GameObject body = Child("SprkAssistantSummary", root, 0f, -1f);
		GameObject view = Child("List", body.transform, 0f, 0f);
		UIPanel panel = view.AddComponent<UIPanel>();
		UIPanel frame = message.GetComponentInParent<UIPanel>();
		panel.depth = frame.depth + 1;
		panel.sortingOrder = frame.sortingOrder;
		panel.clipping = UIDrawCall.Clipping.SoftClip;
		panel.baseClipRegion = new Vector4(0f, 0f, ViewWidth, ViewHeight);
		panel.clipSoftness = new Vector2(1f, 6f);
		UIScrollView scroll = view.AddComponent<UIScrollView>();
		scroll.movement = UIScrollView.Movement.Vertical;
		scroll.dragEffect = UIScrollView.DragEffect.MomentumAndSpring;
		scroll.contentPivot = UIWidget.Pivot.Top;
		scroll.disableDragIfFits = true;

		float left = -ViewWidth / 2f + Padding;
		int width = ViewWidth - Padding * 2;
		float y = ViewHeight / 2f - 4f;
		void Line(string text, bool bullet)
		{
			if (bullet)
			{
				Label(view, message, "•", left, y, Indent);
			}
			float indent = bullet ? Indent : 0;
			y -= Label(view, message, text, left + indent, y, width - (int)indent) + Gap;
		}

		Line("Trợ lý đã chạy lúc " + SprkAssistant.Text(summary, "Time") + " (giờ server).", bullet: false);
		Line(SprkAssistant.AbsentLine(summary), bullet: false);
		y -= Gap;
		if (summary["Tasks"] is IList tasks)
		{
			foreach (object task in tasks)
			{
				Line(SprkAssistant.TaskLine(task as IDictionary), bullet: true);
			}
		}
		GameObject rule = Child("Rule", view.transform, 0f, y - 2f);
		UITexture line = rule.AddComponent<UITexture>();
		line.mainTexture = Texture2D.whiteTexture;
		line.color = new Color(Ink.r, Ink.g, Ink.b, 0.35f);
		line.width = width;
		line.height = 2;
		line.depth = 1;
		y -= Gap * 2;
		Line(SprkAssistant.SpentLine(summary), bullet: false);

		// Drag anywhere in the body. It stays outside the list (it would count as
		// content) and needs a widget to be hit above the popup's own background.
		GameObject drag = Child("Drag", body.transform, 0f, 0f);
		UIWidget area = drag.AddComponent<UIWidget>();
		area.width = ViewWidth;
		area.height = ViewHeight;
		area.depth = 50;
		drag.AddComponent<BoxCollider>().size = new Vector3(ViewWidth, ViewHeight, 1f);
		drag.AddComponent<UIDragScrollView>().scrollView = scroll;
		return body;
	}

	/// <summary>A left-aligned label with its top-left corner at (x, y); returns its height.</summary>
	private static float Label(GameObject view, UILabel template, string text, float x, float y, int width)
	{
		UILabel label = Child("Text", view.transform, x, y).AddComponent<UILabel>();
		FontSelector fonts = FontSelector.instance;
		if (fonts != null && fonts.ReferenceBoldFont != null)
		{
			label.bitmapFont = fonts.ReferenceBoldFont;
		}
		else
		{
			label.bitmapFont = template.bitmapFont;
			label.trueTypeFont = template.trueTypeFont;
		}
		label.fontSize = FontSize;
		label.pivot = UIWidget.Pivot.TopLeft;
		label.alignment = NGUIText.Alignment.Left;
		label.overflowMethod = UILabel.Overflow.ResizeHeight;
		label.width = width;
		label.spacingY = 4;
		label.depth = 2;
		label.supportEncoding = false;
		label.effectStyle = UILabel.Effect.None;
		label.color = Ink;
		label.text = text;
		label.transform.localPosition = new Vector3(x, y, 0f);
		return label.printedSize.y;
	}

	private static GameObject Child(string name, Transform parent, float x, float y)
	{
		GameObject go = new GameObject(name);
		go.layer = parent.gameObject.layer;
		go.transform.SetParent(parent, worldPositionStays: false);
		go.transform.localPosition = new Vector3(x, y, 0f);
		return go;
	}
}
