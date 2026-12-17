using System.Collections.Generic;

namespace NGameAsset.NNguiAtlas;

// Sprite paths that SPRK draws from another atlas sprite. BundlePack.bin maps
// every sprite path to an atlas; this table takes precedence for the listed
// paths, so missing or placeholder art can borrow an existing sprite without
// rebuilding the 44 MB index. Art the game never had (Maya's framed perk icons)
// is embedded in SprkImageRecovery (TryIconTexture) and drawn first. See docs/heroes/maya-art.md.
public static class SprkAtlasAliases
{
	private static readonly Dictionary<string, (string AtlasCode, string SpriteName)> Aliases = new Dictionary<string, (string, string)>
	{
		// Maya has no full illustration; use her own UI portrait.
		{ "Portrait/Illust/Maya_5", ("NguiAtlas.UI.Portrait.Hero6", "Maya_5") },
		// Maya's unique treasure icons are missing (3, 4) or developer placeholders (1, 2); each uses the
		// icon of the skill it enhances. Item codes do not follow slot order: _1 is the S3 treasure (UT3),
		// _3 the S1 treasure (UT1).
		{ "Icon/Item/TREASURE_UNIQUE_MAYA_1", ("NguiAtlas.Icon.Skill2", "1430") },
		{ "Icon/Item/TREASURE_UNIQUE_MAYA_2", ("NguiAtlas.Icon.Skill2", "1420") },
		{ "Icon/Item/TREASURE_UNIQUE_MAYA_3", ("NguiAtlas.Icon.Skill2", "1410") },
		{ "Icon/Item/TREASURE_UNIQUE_MAYA_4", ("NguiAtlas.Icon.Skill2", "1440") },
		// Maya's Light transcendence items have no icons; show her face from the Dark icon.
		{ "Icon/Item/LIGHTNESS_MAYA_1", ("NguiAtlas.Icon.Item.Awaken2", "DARKNESS_MAYA_5") },
		{ "Icon/Item/LIGHTNESS_MAYA_2", ("NguiAtlas.Icon.Item.Awaken2", "DARKNESS_MAYA_5") },
		{ "Icon/Item/LIGHTNESS_MAYA_3", ("NguiAtlas.Icon.Item.Awaken2", "DARKNESS_MAYA_5") },
		{ "Icon/Item/LIGHTNESS_MAYA_4", ("NguiAtlas.Icon.Item.Awaken2", "DARKNESS_MAYA_5") },
		{ "Icon/Item/LIGHTNESS_MAYA_5", ("NguiAtlas.Icon.Item.Awaken2", "DARKNESS_MAYA_5") },
		// Maya's soulstone has no icon; other soulstone icons show their hero's face, so use her weapon.
		{ "Icon/Item/SOULSTONE_MAYA_1", ("NguiAtlas.Icon.Item.UniqueWeapon1", "WEAPON_UNIQUE_MAYA_1") },
		// Maya's perks have no icons. UIHelper.GetSkillIcon2 needs an atlas entry to show one,
		// so these remain; AssetTexture draws the framed PNGs embedded in SprkImageRecovery instead.
		{ "Icon/Skill/60001410", ("NguiAtlas.Icon.Skill2", "1410") },
		{ "Icon/Skill/60001411", ("NguiAtlas.Icon.Skill2", "1410") },
		{ "Icon/Skill/60001420", ("NguiAtlas.Icon.Skill2", "1420") },
		{ "Icon/Skill/60001421", ("NguiAtlas.Icon.Skill2", "1420") },
		{ "Icon/Skill/60001430", ("NguiAtlas.Icon.Skill2", "1430") },
		{ "Icon/Skill/60001431", ("NguiAtlas.Icon.Skill2", "1430") },
		{ "Icon/Skill/60001440", ("NguiAtlas.Icon.Skill2", "1440") },
		{ "Icon/Skill/60001441", ("NguiAtlas.Icon.Skill2", "1440") },
		{ "Icon/Skill/60001450", ("NguiAtlas.Icon.Creature.Hero1", "Maya_5") },
		{ "Icon/Skill/60001451", ("NguiAtlas.Icon.Item.Awaken2", "DARKNESS_MAYA_5") },
		// Siegfried (hero 103, from the Technomagic raid boss) uses the boss's skill icons; each book
		// shows its skill's icon. Exact paths: a prefix such as "Icon/Skill/1031" would catch other heroes.
		{ "Icon/Skill/10310", ("NguiAtlas.Icon.Skill15", "3591010") },
		{ "Icon/Skill/10311", ("NguiAtlas.Icon.Skill15", "3591010") },
		{ "Icon/Skill/10312", ("NguiAtlas.Icon.Skill15", "3591010") },
		{ "Icon/Skill/10313", ("NguiAtlas.Icon.Skill15", "3591010") },
		{ "Icon/Skill/10320", ("NguiAtlas.Icon.Skill15", "3591030") },
		{ "Icon/Skill/10321", ("NguiAtlas.Icon.Skill15", "3591030") },
		{ "Icon/Skill/10322", ("NguiAtlas.Icon.Skill15", "3591030") },
		{ "Icon/Skill/10323", ("NguiAtlas.Icon.Skill15", "3591030") },
		{ "Icon/Skill/10330", ("NguiAtlas.Icon.Skill15", "3591020") },
		{ "Icon/Skill/10331", ("NguiAtlas.Icon.Skill15", "3591020") },
		{ "Icon/Skill/10332", ("NguiAtlas.Icon.Skill15", "3591020") },
		{ "Icon/Skill/10333", ("NguiAtlas.Icon.Skill15", "3591020") },
		{ "Icon/Skill/10340", ("NguiAtlas.Icon.Skill15", "3591042") },
		{ "Icon/Skill/10341", ("NguiAtlas.Icon.Skill15", "3591042") },
		{ "Icon/Skill/10342", ("NguiAtlas.Icon.Skill15", "3591042") },
		{ "Icon/Skill/10343", ("NguiAtlas.Icon.Skill15", "3591042") },
		{ "Icon/Item/HERO_SIEGFRIED", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		// Prompt 3B2: his unique weapon/treasures and perks draw embedded PNGs (SprkImageRecovery); these
		// entries are the atlas fallbacks the UI needs (UIHelper.GetSkillIcon2 requires an atlas entry).
		{ "Icon/Item/WEAPON_UNIQUE_SIEGFRIED_1", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Item/TREASURE_UNIQUE_SIEGFRIED_1", ("NguiAtlas.Icon.Skill15", "3591020") },
		{ "Icon/Item/TREASURE_UNIQUE_SIEGFRIED_2", ("NguiAtlas.Icon.Skill15", "3591030") },
		{ "Icon/Item/TREASURE_UNIQUE_SIEGFRIED_3", ("NguiAtlas.Icon.Skill15", "3591010") },
		{ "Icon/Item/TREASURE_UNIQUE_SIEGFRIED_4", ("NguiAtlas.Icon.Skill15", "3591042") },
		{ "Icon/Item/SOULSTONE_SIEGFRIED_1", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Skill/60010310", ("NguiAtlas.Icon.Skill15", "3591010") },
		{ "Icon/Skill/60010311", ("NguiAtlas.Icon.Skill15", "3591010") },
		{ "Icon/Skill/60010320", ("NguiAtlas.Icon.Skill15", "3591030") },
		{ "Icon/Skill/60010321", ("NguiAtlas.Icon.Skill15", "3591030") },
		{ "Icon/Skill/60010330", ("NguiAtlas.Icon.Skill15", "3591020") },
		{ "Icon/Skill/60010331", ("NguiAtlas.Icon.Skill15", "3591020") },
		{ "Icon/Skill/60010340", ("NguiAtlas.Icon.Skill15", "3591042") },
		{ "Icon/Skill/60010341", ("NguiAtlas.Icon.Skill15", "3591042") },
		{ "Icon/Skill/60010350", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Skill/60010351", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		// Awakening/transcendence materials (3B2 fix): no art exists; his boss icon.
		{ "Icon/Item/DARKNESS_SIEGFRIED_4", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Item/DARKNESS_SIEGFRIED_5", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Item/LIGHTNESS_SIEGFRIED_1", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Item/LIGHTNESS_SIEGFRIED_2", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Item/LIGHTNESS_SIEGFRIED_3", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Item/LIGHTNESS_SIEGFRIED_4", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") },
		{ "Icon/Item/LIGHTNESS_SIEGFRIED_5", ("NguiAtlas.Icon.Creature.Boss1", "SiegFried") }
	};

	// Path prefixes (with every star/costume suffix) that SPRK draws from one sprite. Seves, Maya's
	// summon (creature 25004, Hero.Maya.Pet), has no icon or portrait art at all; the game asks for
	// Icon/Creature/Hero/Maya/Pet_N (battle DPS list, battle stats) and Battle/Portrait/... variants.
	// He uses the icon of Maya's S2 (the skill that summons him).
	private static readonly (string Prefix, string AtlasCode, string SpriteName)[] PrefixAliases = new (string, string, string)[]
	{
		("Icon/Creature/Hero/Maya/Pet", "NguiAtlas.Icon.Skill2", "1420"),
		("Battle/Portrait/Hero/Maya/Pet", "NguiAtlas.Icon.Skill2", "1420"),
		("Portrait/Hero/Maya/Pet", "NguiAtlas.Icon.Skill2", "1420"),
		("Portrait/Circle/Hero/Maya/Pet", "NguiAtlas.Icon.Skill2", "1420"),
		// Siegfried (hero 103) has no hero art; every star/costume variant shows the raid boss's sprites.
		("Icon/Creature/Hero/Siegfried", "NguiAtlas.Icon.Creature.Boss1", "SiegFried"),
		("Battle/Portrait/Hero/Siegfried", "NguiAtlas.Icon.Creature.Boss1", "SiegFried"),
		("Portrait/Hero/Siegfried", "NguiAtlas.UI.Portrait.Boss3", "SiegFried"),
		("Portrait/Illust/Siegfried", "NguiAtlas.UI.Portrait.Boss3", "SiegFried"),
		("Portrait/Circle/Hero/Siegfried", "NguiAtlas.Portrait.Circle.Party4", "SiegFried"),
		// His Room of Ordeals bosses (creatures 9103/9104, Monster.Ordeal.Dark/LightSiegfried).
		("Icon/Creature/Monster/Ordeal/DarkSiegfried", "NguiAtlas.Icon.Creature.Boss1", "SiegFried"),
		("Icon/Creature/Monster/Ordeal/LightSiegfried", "NguiAtlas.Icon.Creature.Boss1", "SiegFried"),
		("Portrait/Monster/Ordeal/DarkSiegfried", "NguiAtlas.UI.Portrait.Boss3", "SiegFried"),
		("Portrait/Monster/Ordeal/LightSiegfried", "NguiAtlas.UI.Portrait.Boss3", "SiegFried")
	};

	public static bool TryGet(string spritePath, out AtlasDataContainer.AtlasLink link)
	{
		if (spritePath != null && !Aliases.ContainsKey(spritePath))
		{
			foreach (var prefix in PrefixAliases)
			{
				if (spritePath.StartsWith(prefix.Prefix, System.StringComparison.Ordinal))
				{
					link = new AtlasDataContainer.AtlasLink
					{
						AtlasCode = prefix.AtlasCode,
						SpriteName = prefix.SpriteName
					};
					return true;
				}
			}
		}
		if (spritePath != null && Aliases.TryGetValue(spritePath, out var alias))
		{
			link = new AtlasDataContainer.AtlasLink
			{
				AtlasCode = alias.AtlasCode,
				SpriteName = alias.SpriteName
			};
			return true;
		}
		link = null;
		return false;
	}
}
