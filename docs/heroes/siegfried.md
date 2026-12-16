# Siegfried: the Technomagic raid boss as hero 103

Siegfried (`CREATURE_NAME_35910`, "Distorted Dawn", raid row 35910
`Raid.Tech.SiegFried`) becomes playable hero **103** `Hero.Siegfried`. Process
and tooling follow Maya ([maya.md](maya.md), [maya-art.md](maya-art.md),
[jit-tables.md](../jit-tables.md)).

Status: **Prompt 1** (data frame, obtaining, hero screens). Battle visuals
(node trees), balance, perks T3/T5, unique items, soul weapon, inn and
presentation clips come in later prompts.

## Decisions (Prompt 1)

| Topic | Decision |
| --- | --- |
| Model | `ModelCode: Monster.SiegFried.Corrupted` (raid form: 20 clips incl. `Skill1`, `Skill2`, `Skill3_1-3`). Only a Star0 model exists; `ModelData.SelectDataFromList` picks the nearest star, so 3-5 star heroes load it without a hook. The NPC form (`NPC.Siegfried`, no skill clips, weapon only at Star4) is kept for a later costume |
| Class | Warrior, Physical, Forward, `PositionWeight` 600, `SizeMm` 500, `HeightMm` 1850, `StartHeroStar` 3, Warrior T1/T2 perks (Priscilla's sets) |
| Stats | Priscilla (44). `CreatureStarGradeStatTable` cannot be rebuilt by JitTables (its stat columns become a lookup at load; `verify` is not identical), so `NShared/SprkHeroStatAliases.cs` lets a listed hero use its peer's `CreatureLevelStatTable2` and `CreatureStarGradeStatTable` rows when it has none (`CreatureStatDataContainer`) |
| Obtaining | Special Shop: `Buyable`, 3 stars, 6,000 rubies + 600 mileage (the `Prices` row for 3 stars). No inn, gacha or selectors yet |
| Art | Boss sprites through `SprkAtlasAliases`: hero/item/battle icons `NguiAtlas.Icon.Creature.Boss1/SiegFried`, portraits and illustration `NguiAtlas.UI.Portrait.Boss3/SiegFried`, circle `NguiAtlas.Portrait.Circle.Party4/SiegFried`; skill icons `NguiAtlas.Icon.Skill15/3591010, 3591030, 3591020, 3591042` |
| Node trees | None yet. Packs follow the code name and `NodeTree/Hero/Siegfried` does not exist, so the recruit scene ends without a cinematic (`GetNewHero2` `StartNodeTree` false). Prompt 2: alias the whole pack `Raid/Tech/SiegFried` (trees `BeginFireSkill_3591000/10/20/31`) |
| Voice | Own lines `Voice.Hero.Siegfried.*` (10 `HeroVoiceTable` rows) |
| Text | Vietnamese and English; the other languages copy English. Story = the raid archive story |

## Data map

| What | IDs |
| --- | --- |
| Hero row | `CreatureTable` 103; server `HeroShopSupport.json` `Heroes.103` |
| Skills | auto 10300, S1 10310 (+10311-10313), S2 10320 (+10321-10323), S3 10330 (+10331-10333), S4 10340 (+10341-10343), S4 extras 10344 (Mana on auto attack), 10345 (Penetration at full Mana) |
| Hero item | `ItemTable` 103 `HERO_SIEGFRIED`; server `Items.103`, `ItemRewardMetadata.json` 103, `ItemCodeToIndex.json` |
| Default costumes | `CostumeTable` 10303-10305; server `Costumes` |
| Other rows | `HeroProfileTable` 103, `ClientCreatureTable` `Hero.Siegfried` (Priscilla's framing, inn motion `Astand`), `HeroAnimationViewTable` 10300-10310 |
| Patches | `client/tables/siegfried/` |
| Android | listed in `SprkAndroidBuild.cs` table update (version 2) |

## Frame kit (balance in Prompt 2)

| Slot | Name (vi / en) | Clip / effect (boss tree) | Effect |
| --- | --- | --- | --- |
| Auto | – | `Attack1` (3591000) | 124% ATK |
| S1 | Cú đánh thần thánh / Divine Strike | `Skill1` (3591010) | 2 orbs, 8 s: line P.DMG 400% ATK + 900, Down 2 s, P.DEF -15% 10 s |
| S2 | Sức mạnh thần thánh / Divine Power | `Skill2` (3591031) | 3 orbs, 15 s: cleanse self, ATK +30% 10 s |
| S3 | Mưa kiếm thần thánh / Divine Storm of Blades | `Skill3_1-3` (3591020) | 3 orbs, 22 s: 10 x 40% ATK + 90 to all, then 150% ATK + 340 to all |
| S4 | Rạng đông méo mó / Distorted Dawn | – | Block +15%, Penetration +100, auto attacks +100 Mana, every 10 s at full Mana Penetration +300 for 10 s |

Dropped from the boss: revives and full heals, CC immunity, immunity to DEF/ATK
Spd changes, permanent DEF shred, skill seal, self-down vulnerability, stage
scaling. Books: +10/15/25% of the skill's main effect (`ModSkillPowerR`, as
Priscilla's).
