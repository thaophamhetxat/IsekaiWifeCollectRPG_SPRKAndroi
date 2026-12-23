using System.Collections.Generic;
using NGame2.N3D;
using NGame2.NHonoraryChamber;
using NGameAsset;
using NGameAsset.NPatch;
using NNguiExtension;
using NShared;
using NVespa;
using NVespa.NGlobal;
using NVespa.NSingleton;
using UnityEngine;

namespace NGame2.NUI.NWorldMap.NMapLayout;

internal class HonorRenderFacadePropDecorator : NGame2.NUI.NWorldMap.NMapLayout.RenderFacadePropDecorator
{
	private const string CreaturePrefix = "Trans";

	private const string LabelRoot = "LabelRoot";

	private const string TitleGO = "RankingTitle";

	private const string NameGO = "UserlName";

	private const string TextureGO = "Texture_CountryFlag";

	private const string BackGroundGO = "SpriteTag";

	private const string LocaleBanpick = "HONOR_RANK1_PVP2";

	private const string LocaleWorldBoss = "HONOR_RANK1_WORLDBOSS";

	private const string LocaleGuildSuppress = "HONOR_RANK1_GUILD_PUNITIVE";

	private Transform _labelRoot;

	private UIPanel _clipPanel;

	private UILabel _titleLabel;

	private UILabel _nameLabel;

	private UITexture _countryTexture;

	private UISprite _spriteLabelBg;

	private RecordsOfHonorTopInfo _topRankerInfo;

	private string[] _propActionArgs;

	private float _shownAlpha = 1f;

	public override void SetPropComponent(PropComponent prop, string[] propActionArgs, Mediator mapMediator)
	{
		base.SetPropComponent(prop, propActionArgs, mapMediator);
		SetUICache();
		_propActionArgs = propActionArgs;
		Show();
	}

	private void Show()
	{
		SetTopRankerInfo(_propActionArgs);
		SetRankerInfoLabels();
		CreateRenderFacadeStock(_propActionArgs);
		PauseMotion();
	}

	/// <summary>SPRK: the server sent the best players again.</summary>
	public override void Refresh()
	{
		base.Refresh();
		RecordsOfHonorTopInfo old = _topRankerInfo;
		SetTopRankerInfo(_propActionArgs);
		RecordsOfHonorTopInfo now = _topRankerInfo;
		if (old == now || (old != null && now != null && old.Name == now.Name && old.Score == now.Score && old.AvatarHeroIndex == now.AvatarHeroIndex))
		{
			return;
		}
		base.Release();
		Show();
		SetExtraAlpha(_shownAlpha);
	}

	private void SetUICache()
	{
		_clipPanel = _propComponent.transform.GetComponentInChildren<UIPanel>();
		_labelRoot = GetComponentByChildName<Transform>(_propComponent.transform, "LabelRoot");
		_titleLabel = GetComponentByChildName<UILabel>(_propComponent.transform, "RankingTitle");
		_nameLabel = GetComponentByChildName<UILabel>(_propComponent.transform, "UserlName");
		_countryTexture = GetComponentByChildName<UITexture>(_propComponent.transform, "Texture_CountryFlag");
		_spriteLabelBg = GetComponentByChildName<UISprite>(_propComponent.transform, "SpriteTag");
	}

	private T GetComponentByChildName<T>(Transform trs, string name)
	{
		Transform transform = Vespa_Unity_Transform_Extension_Method.FindChildRecursively(trs, name);
		if (transform == null)
		{
			return default(T);
		}
		return transform.GetComponent<T>();
	}

	private void SetTopRankerInfo(string[] propActionArgs)
	{
		RecordsOfHonorContentType valueEnum = ArgParser.GetValueEnum<string, RecordsOfHonorContentType>((IList<string>)propActionArgs, 1, RecordsOfHonorContentType.None);
		_topRankerInfo = SingletonAuto<HonoraryChamberManager>.instance.Get(valueEnum);
	}

	private void SetRankerInfoLabels()
	{
		UIHelper.EnableGameObject(_spriteLabelBg, _topRankerInfo != null);
		UIHelper.EnableGameObject(_clipPanel, _topRankerInfo != null);
		SetLabelPosition(ArgParser.GetValueInt(_propActionArgs, 4));
		if (_topRankerInfo != null)
		{
			SetSign();
		}
	}

	protected void CreateRenderFacadeStock(string[] propActionArgs)
	{
		if (!GlobalAutoBehaviour<PatchDownloader>.instance.IsPatchDownloading() && _topRankerInfo != null)
		{
			UIAvatarHelper.AvatarInfo avatar = new UIAvatarHelper.AvatarInfo(_topRankerInfo.AvatarHeroIndex);
			int heroIndex = avatar.HeroIndex;
			int valueInt = ArgParser.GetValueInt(propActionArgs, 2);
			int valueInt2 = ArgParser.GetValueInt(propActionArgs, 3);
			CreatureData creatureDataForPrefix = GetCreatureDataForPrefix(heroIndex, "Trans");
			if (creatureDataForPrefix == null)
			{
				// SPRK: Heroes without a statue form (Demon Clause, Dark Lord Kasel, Fallen
				// Frey, Siegfried) stand here as they are, in the avatar's costume.
				CreatureData hero = avatar.GetCreatureData();
				RenderFacadeCreateStock stock = CreateStock(hero, valueInt, valueInt2);
				if (stock == null)
				{
					VespaDebug.LogError($"HonorRenderFacadeProp:: no creature for avatar {_topRankerInfo.AvatarHeroIndex}");
					return;
				}
				stock.RenderFacadeBuilder = new RenderFacadeBuilder(GetFacadeTransform(), TeamType.Left, hero.CodeName, avatar.Star);
				stock.RenderFacadeBuilder.SetCostume(avatar.CostumeIndex);
				CreateRenderFacade(stock);
				return;
			}
			CreateRenderFacade(CreateStock(creatureDataForPrefix, valueInt, valueInt2));
		}
	}

	/// <summary>SPRK: "Rank 1 in ... name, score", scrolling through the sign.</summary>
	private void SetSign()
	{
		UIHelper.SetLabelText(_titleLabel, GetContentsLocale(_topRankerInfo.ContentType));
		string score = LocalizationManager.GetStringDirect("HONOR_RANK_SCORE") + " " + Vespa_Long_Extension_Method.ToCommaString(_topRankerInfo.Score);
		UIHelper.SetLabelText(_nameLabel, _topRankerInfo.Name + "  " + score);
		SetCountryTexture(_topRankerInfo.CountryCode);
		UIFlowWidget flow = _propComponent.GetComponentInChildren<UIFlowWidget>(includeInactive: true);
		if (flow != null)
		{
			flow.Refresh();
		}
	}

	private void SetLabelPosition(int yPos)
	{
		if (!(_labelRoot == null) && yPos != 0)
		{
			_labelRoot.localPosition = new Vector3(0f, yPos, 0f);
		}
	}

	private void SetCountryTexture(string countryCode)
	{
		CountryCodeData dataByCode = GameRoot.Instance.CountryCodeDataContainer.GetDataByCode(countryCode);
		if (dataByCode != null)
		{
			AssetTexture plainTexture = UIHelper.GetPlainTexture(dataByCode.IconPath);
			UIHelper.ResetPlaneAssetTextureAsync(_propComponent, _countryTexture, plainTexture);
		}
	}

	private string GetContentsLocale(RecordsOfHonorContentType contentType)
	{
		string key = contentType.ToString();
		switch (contentType)
		{
		case RecordsOfHonorContentType.BanPick:
			key = "HONOR_RANK1_PVP2";
			break;
		case RecordsOfHonorContentType.WorldBoss:
			key = "HONOR_RANK1_WORLDBOSS";
			break;
		case RecordsOfHonorContentType.GuildSuppress:
			key = "HONOR_RANK1_GUILD_PUNITIVE";
			break;
		}
		return LocalizationManager.GetStringDirect(key);
	}

	private CreatureData GetCreatureDataForPrefix(int heroIndex, string prefix)
	{
		string codeName = GameRoot.Instance.CreatureDataContainer.GetCode(heroIndex);
		if (String_Extension_Method.IsNullOrEmpty(codeName))
		{
			VespaDebug.LogError($"heroIndex[{heroIndex}] CodeName is Null or Empty ");
			return null;
		}
		return GameRoot.Instance.CreatureDataContainer.GetDataOf((CreatureData data) => data.ModelCode == codeName && data.ModelPrefix == prefix);
	}

	public override void SetExtraAlpha(float alpha)
	{
		base.SetExtraAlpha(alpha);
		_shownAlpha = alpha;
		if (!(_clipPanel == null))
		{
			_clipPanel.alpha = alpha;
		}
	}

	public override void Release()
	{
		base.Release();
		_topRankerInfo = null;
		UIHelper.ClearPlaneAssetTexture(_countryTexture);
	}
}
