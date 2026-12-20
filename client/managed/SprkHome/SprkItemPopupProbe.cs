using NGame2;
using NGame2.NUI;
using NGame2.NUI.NManager;
using NGame2.NUI.NWindow;
using NShared;
using NVespa.NSingleton;

/// <summary>SprkHomeProbe "item:&lt;index&gt;": the bag's own item popup.</summary>
internal static class SprkItemPopupProbe
{
	public static string Show(int index)
	{
		ItemData data = GameRoot.Instance.ItemDataContainer.GetData(index);
		if (data == null)
		{
			return index + " is not an item";
		}
		WindowPrefab<InvenItemDesc> popup = new WindowPrefab<InvenItemDesc>(InvenItemDesc.PrefabPath, GameUIRoot.ELayerType.UI);
		popup.instance.Open(data, 1L, null);
		GlobalAutoBehaviour<PopupManegement>.instance.Add(popup);
		return data.Name + " | main: " + data.Description2 + " | short: " + data.Description;
	}
}
