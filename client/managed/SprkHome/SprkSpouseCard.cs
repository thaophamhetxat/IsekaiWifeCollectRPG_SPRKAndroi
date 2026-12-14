using NGame2;
using NGame2.NUI;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NGame2.NUtil.NStringProxy;
using NShared;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>
/// A wife's card in Lễ đường: the game's own item popup (InvenItemDesc2, as the bag
/// shows "Thẻ càn quét") with her wedding ring's picture, her name as the title and
/// the marriage as the text, closed with its X. The popup fills itself when it has
/// opened (a coroutine), so this writes over its title and text until it is closed.
/// </summary>
public sealed class SprkSpouseCard : MonoBehaviour
{
	private const string Prefab = "Resources/Prefab2/Window/Inventory/InvenItemDesc2";

	private InvenItemDesc window;

	private int item;

	private string title;

	private string text;

	/// <summary>Automation only: the card last opened, while it is shown.</summary>
	internal static SprkSpouseCard Shown;

	internal string Title => window != null ? window.Label_ItemName.text : "";

	internal string Text => window != null ? window.Label_Description.text : "";

	internal bool IsShown => window != null && window.gameObject.activeInHierarchy && window.ItemData != null && window.ItemData.Index == item;

	public static void Open(int ring, string name, string text)
	{
		ItemData data = GameRoot.Instance.ItemDataContainer.GetData(ring);
		if (data == null)
		{
			Debug.LogWarning("SPRK: spouse card has no ring item " + ring);
			return;
		}
		WindowPrefab<InvenItemDesc> prefab = new WindowPrefab<InvenItemDesc>(Prefab, GameUIRoot.ELayerType.UI);
		InvenItemDesc window = prefab.instance;
		SprkSpouseCard card = window.GetComponent<SprkSpouseCard>() ?? window.gameObject.AddComponent<SprkSpouseCard>();
		card.window = window;
		card.item = ring;
		// The ring's name keeps its grade colour; only the words become hers.
		string full = ItemNameBuilder.GetItemName(data);
		card.title = !string.IsNullOrEmpty(data.Name) && full.Contains(data.Name) ? full.Replace(data.Name, name) : name;
		card.text = text;
		card.enabled = true;
		Shown = card;
		window.Open(data, 1L, null);
		window.DisableAllButtons();
		card.Apply();
		GlobalAutoBehaviour<PopupManegement>.instance.Add(prefab);
	}

	private void LateUpdate()
	{
		Apply();
	}

	/// <summary>Only while the popup shows this ring: the bag uses the same window.</summary>
	private void Apply()
	{
		if (window == null || window.ItemData == null || window.ItemData.Index != item)
		{
			return;
		}
		if (window.Label_ItemName != null && window.Label_ItemName.text != title)
		{
			window.Label_ItemName.text = title;
		}
		if (window.Label_Description != null && window.Label_Description.text != text)
		{
			window.Label_Description.text = text;
			if (window.Widget_Desc != null)
			{
				window.Widget_Desc.gameObject.SetActive(true);
			}
			if (window.DescScrollView != null)
			{
				window.DescScrollView.ResetPosition();
			}
		}
		if (window.Label_Description2 != null && window.Label_Description2.text != "")
		{
			window.Label_Description2.text = "";
		}
		window.DisableAllButtons();
	}

	private void OnDisable()
	{
		// Closed: the next item the bag shows in this window is not hers.
		item = 0;
		if (Shown == this)
		{
			Shown = null;
		}
	}
}
