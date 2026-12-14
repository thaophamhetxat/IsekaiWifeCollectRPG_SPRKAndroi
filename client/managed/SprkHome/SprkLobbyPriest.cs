using NGame2;
using NGame2.N3D;
using NGame2.NRender;
using NGame2.NRender.NRenderFacade;
using NGame2.NUI;
using NGame2.NUI.NWorldMap;
using NGame2.NUI.NWorldMap.NMapLayout;
using NGameAsset;
using NGameAsset.NCreature;
using NShared;
using NVespa;
using NVespa.NNGUIExtension;
using NVespa.NSingleton;
using UnityEngine;

/// <summary>The priest who stands by Lễ đường in Orvel: the ceremony room's Hero
/// (Baudouin, five stars), his victory motion over and over, only scenery (no collider, so no touch and nothing in the avatar's way).</summary>
public sealed class SprkLobbyPriest : MonoBehaviour
{
	private RenderFacade model;

	public static GameObject Stand(MapNode node, Vector2 at)
	{
		MapLayout layout = node.GetComponentInParent<MapLayout>();
		if (layout == null)
		{
			layout = FindObjectOfType<MapLayout>();
		}
		if (layout == null)
		{
			return null;
		}
		GameObject go = new GameObject("SprkLobbyPriest");
		go.layer = GameUIRoot.instance.GetLayerInfo(GameUIRoot.ELayerType.Bottom3D).Layer;
		go.transform.SetParent(layout.AvatarRoot, worldPositionStays: false);
		go.transform.localPosition = layout.Mediator.ConvertNodePosition((int)at.x, (int)at.y);
		// The size of the player's avatar on this map.
		CampaignChapterData chapter = GameRoot.Instance.CampaignChapterDataContainer.GetData(SprkHomeNode.Chapter);
		float percent = chapter != null && chapter.AvatarScale > 0 ? chapter.AvatarScale : 100;
		go.transform.localScale = Vector3.one * layout.Mediator.MapComponent.ScaleData.PlayerScale * percent / 100f;
		go.AddComponent<SprkLobbyPriest>().Build(layout.Render3dAngle);
		return go;
	}

	private void Build(float angle)
	{
		HeroInfo priest = SprkWeddingWindow.Priest();
		RenderFacadeBuilder builder = new RenderFacadeBuilder(transform, TeamType.Left, priest)
		{
			LoadLevel = CreatureStock.ELoadLevel.IncludeFacial
		};
		model = builder.Build().DISABLEGROUNDCLIP();
		model.Action.SetBattleMode(false, blendMotion: false);
		// An idle loops: Victory plays again as soon as it ends.
		model.Action.SetCustomIdle(SprkWeddingWindow.PriestVictory);
		model.Action.SetDirection(Vespa_Unity_Vector2_Extension_Method.ToVecXZ(Vector2.down), blendMotion: false);
		model.AssetCreature.SetShaderTransform(new ShaderTransformData(angle, depthShift: true), null);
	}

	/// <summary>Automation only: the motion the priest plays.</summary>
	internal string Motion => model != null ? model.Action.CurrentMotionStock?.AnimationKey.PlayName ?? "" : "";

	private void LateUpdate()
	{
		if (model != null)
		{
			model.ChainUpdate();
		}
	}

	private void OnDestroy()
	{
		if (model != null)
		{
			RenderFacadeBuilder.ReleaseRenderFacade(model);
			model = null;
		}
	}
}
