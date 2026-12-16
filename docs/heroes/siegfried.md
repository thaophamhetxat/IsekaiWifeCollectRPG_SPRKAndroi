# Siegfried: the Technomagic raid boss as hero 103

Siegfried (`CREATURE_NAME_35910`, "Distorted Dawn", raid row 35910
`Raid.Tech.SiegFried`) becomes playable hero **103** `Hero.Siegfried`. Process
and tooling follow Maya ([maya.md](maya.md), [maya-art.md](maya-art.md),
[jit-tables.md](../jit-tables.md)).

Status: **Prompt 3A** (untainted costume, balance, recruit and transcendence scenes).
Prompt 1: data frame, obtaining, hero screens. Prompt 2: battle visuals from the boss
pack. Prompt 3B (next): inn, perks T3/T5, unique weapon and treasures. Later: soul
weapon, bot catalogue.

## Decisions (Prompt 1)

| Topic | Decision |
| --- | --- |
| Model | `ModelCode: Monster.SiegFried.Corrupted` (raid form: 20 clips incl. `Skill1`, `Skill2`, `Skill3_1-3`). Only a Star0 model exists; `ModelData.SelectDataFromList` picks the nearest star, so 3-5 star heroes load it without a hook. The NPC form (`NPC.Siegfried`, no skill clips, weapon only at Star4) is kept for a later costume |
| Class | Warrior, Physical, Forward, `PositionWeight` 600, `SizeMm` 500, `HeightMm` 1850, `StartHeroStar` 3, Warrior T1/T2 perks (Priscilla's sets) |
| Stats | Priscilla (44). `CreatureStarGradeStatTable` cannot be rebuilt by JitTables (its stat columns become a lookup at load; `verify` is not identical), so `NShared/SprkHeroStatAliases.cs` lets a listed hero use its peer's `CreatureLevelStatTable2` and `CreatureStarGradeStatTable` rows when it has none (`CreatureStatDataContainer`) |
| Obtaining | Special Shop: `Buyable`, 3 stars, 6,000 rubies + 600 mileage (the `Prices` row for 3 stars). No inn, gacha or selectors yet |
| Art | Boss sprites through `SprkAtlasAliases`: hero/item/battle icons `NguiAtlas.Icon.Creature.Boss1/SiegFried`, portraits and illustration `NguiAtlas.UI.Portrait.Boss3/SiegFried`, circle `NguiAtlas.Portrait.Circle.Party4/SiegFried`; skill icons `NguiAtlas.Icon.Skill15/3591010, 3591030, 3591020, 3591042` |
| Node trees | Prompt 2: `NodeTree/Hero/Siegfried` does not exist; `SprkNodeTreeAliases` serves the boss pack `Raid/Tech/SiegFried` under the hero's name (below). Prompt 3A: `GetNewHero` and `Transcendence` come from Theo's pack (below) |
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
| Android | listed in `SprkAndroidBuild.cs` table update (version 2: Prompt 1, version 3: Prompt 2) |

## Kit (Prompt 2 balance)

Clips are stretched to the skill's `DurationTimeMs` (`CreatureAction` + `AnimationData.TimeLength`),
so durations and hit times follow the boss clips.

| Slot | Name (vi / en) | Clip / effect (boss tree) | Timing | Effect |
| --- | --- | --- | --- | --- |
| Auto | – | `Attack1` (3591000), clip 2.8 s at 2x | 1400 ms, hits 200/400/900 | 3 x 90% ATK (Prompt 3A; Prompt 2: 72%) |
| S1 | Cú đánh thần thánh / Divine Strike | `Skill1` (3591010), 4.0 s at 1.25x | 3200 ms, Acting 1900, hits 1120/1920 | 2 orbs, 8 s: 2 x (200% ATK + 450) in a line, always Crit (Prompt 3A, like Priscilla's S1); 2nd hit Down 2 s, P.DEF -15% 10 s |
| S2 | Sức mạnh thần thánh / Divine Power | `Skill2` + weapon glow (3591031) | 2200 ms, tick 1200 | 3 orbs, 15 s: cleanse self, ATK +30% 10 s (glow lasts the buff) |
| S3 | Mưa kiếm thần thánh / Divine Storm of Blades | `Skill3_1-3` (3591020), tree x0.45 | 5040 ms, Acting 1170, 10 rain hits 1215-3645 every 270, slash 4410 | 3 orbs, 22 s: 10 x (50% ATK + 112) to all, then 300% ATK + 680 to all (Prompt 3A; Prompt 2: x0.6, 6720 ms, 40% + 90, 150% + 340) |
| S4 | Rạng đông méo mó / Distorted Dawn | – | – | Block +15%, Penetration +100; 10344: +35 Mana per auto-attack hit; 10345 (boss 3591041 pattern): `OnTimer 100/100`, `ActiveCondition $Me.MpRatioM>=1000`, `CoolTime 10000`: Penetration +300 for 10 s |

Books: +10/15/25% of the skill's main effect (`ModSkillPowerR`); S3 books raise both the rain and
the final slash, S4 books raise both Block and Penetration (Prompt 2 added operation 2).

`OnAttack` fires once per damage event (`StatController.DamageEvent`), so 10344 counts every hit of
the 3-hit auto attack (about 105 Mana per attack).

Dropped from the boss: revives and full heals, CC immunity, immunity to DEF/ATK
Spd changes, permanent DEF shred, skill seal, self-down vulnerability, stage
scaling. Books: +10/15/25% of the skill's main effect (`ModSkillPowerR`, as
Priscilla's).

`client/scripts/build/build_tables.py` refuses boss mechanics in this kit (`BOSS_HERO_KITS`):
`EscapeDeath`, `OverrideStat`, `DisableSkillSlotToTarget`, `SetSkill`, `IgnoreStateType`, effects of
999999 ms or more except OnStart passives on the hero itself, and values that point at 3591xxx
skills (`client/scripts/build/test_build_tables.py`).

## Battle visuals (Prompt 2)

Everything is applied at load time; no `.bjs`, bundle or asset version is added.

| Hook | What it does |
| --- | --- |
| `NGame2.NNodeTree/SprkNodeTreeAliases.cs` (`PackLoad.IsExists/Open/LoadPack`) | Only when the hero's pack file is missing: reads `Raid/Tech/SiegFried` as `Hero/Siegfried`, keeps a whitelist of 7 trees (below), renames them and rewrites the root `SkillIndex` (and `OperationNo`) because handlers register by `SkillIndex`, removes `Effect/CreatureScale` and `Execute/WriteToExternal` nodes and their links, scales S3's constant times by `SiegfriedS3TimeScale` (0.45; the skill's times in `30-skills.json` and its sound follow it). Packs with their own file are untouched (Priscilla's pack: 28 trees, identical before/after) |
| `NGameAsset.NSound/SprkSoundAliases.cs` (`SoundDataContainer`) | Builds `BeginFireSkill.103x0` from the boss's `BeginFireSkill.3591xxx`: effect clips kept with times scaled like the skill, boss voice clips (`IsVoice`) replaced by `Voice.Hero.Siegfried.Casting1/2/3` (default, Korean, Japanese) at the boss voice's time; `Victory.Hero.Siegfried` plays `Voice.Hero.Siegfried.Victory1` |
| `NGameAsset.NCreature/SprkMotionAliases.cs` (`Builder.GetAnimationData`, `CreatureInstance`) | Model `Monster.SiegFried.Corrupted` only, when the motion is missing: Victory -> Advant, Lose -> Down, Looting -> Astand, Dash -> Run, Idle -> Astand |

| Hero tree | Boss tree |
| --- | --- |
| `BeginFireSkill_10300` | `BeginFireSkill_3591000` |
| `BeginFireSkill_10310`, `BeginOperation_10310_1` | `BeginFireSkill_3591010`, `BeginOperation_3591010_1` |
| `BeginFireSkill_10320`, `BeginOperation_10320_1` | `BeginFireSkill_3591031`, `BeginOperation_3591031_3` |
| `BeginFireSkill_10330`, `BeginOperation_10330_1` | `BeginFireSkill_3591020` (x0.45), `BeginOperation_3591020_1` |

Dropped: `BeginFireSkill_3591001/002` (phase 2/3 autos), `3591032` and its operation (permanent
1.2x growth), the unnamed ChildRoot (1.5x scale of the boss), both `BossIntro` films and `CH10_27`.
S3's effects are placed from the caster's position and direction, so they land on the enemy side
when Siegfried stands on the left team (checked on PC); no flip is needed.

Testing: set `SPRK_NODETREE_DUMP=<folder>` before starting the client to write every loaded pack
as JSON and `nodetree.log` lines for pack loads and sound/motion aliases (the game's logger keeps
only errors).

## Untainted costume (Prompt 3A)

Costume **10306** "Vị vua cuối cùng (Chưa sa ngã)" / "The Last King (Untainted)": 3,000 rubies
+ 300 mileage, any star (`HeroStar` 0), `BodyPrefix`/`WeaponPrefix` `NpcForm`, the boss sprites
as icons (no NPC-form sprite exists). Client `client/tables/siegfried/18-costumes.json`, server
`HeroShopSupport.json` `Costumes.10306` (test
`siegfried_untainted_costume_is_sold_equipped_and_matches_the_client_row`). Once sold, never
delete the row: hide it (`IsShow`/`Buyable`).

A costume changes star and prefixes but not the model code, and the NPC form is its own
catalogue entry (`Creature.NPC.Siegfried`). `NGameAsset.NCreature/SprkModelVariants.cs` (called
from `BuilderContainer.Get`) adds the NPC model (`Creature_NPC_Siegfried_Star0`, prefix
`NpcForm`) and its Star4 sword (`Creature_NPC_Siegfried_Star4`, to `Weapon1`, which is shown) to
the raid model's catalogue. Nothing is repacked; the NPC bundles ship on Windows and Android.
`ModelData.SprkSetLists`/`LazyLoadList.SetValue` give the added model its own lists:

- Clips: the NPC's own `BattleIdle`, `Run`, `Down`, `Getup` and every `EmotiMotion` (they move
  the cape and armour skirt), then the raid model's clips for the rest (`Attack1`, skills,
  damage, death, stun, `Advant`). 43 clips, 30 from the NPC.
- Facial meshes: the NPC's (its facial nodes are named after it).

Both rigs share the 53 `Bip001` bones (same paths; read from the bundles). The raid clips are
Legacy and bind 66 of the NPC's nodes; they have no curves for its 34 own bones (cape 10, skirt
12, shoulder armour 2, 4 twist bones, `Bone001/003`, `Point_Thigh_L/R`), so during attacks and
skills the cape and skirt keep the pose of the last NPC clip. Checked on PC (screenshots of S1,
S3, hero screen): no broken or covering mesh at battle distance.

## Recruit and transcendence scenes (Prompt 3A)

`SprkNodeTreeFallbacks` copies Theo's `GetNewHero` and `Transcendence` into `Hero/Siegfried`
(after the alias). `GetNewHero` drops Theo's name text (node 105) and flare (118); the text
node also held the pivot of the star-effect commands (111-113), which go too, and the gate (106)
now starts the wait (114) that fires the firecracker. `Transcendence` drops Theo's aura (118).
Cameras stay Theo's. Sounds: `SprkSoundAliases` builds `Get.Siegfried` and
`Transcendence.Siegfried` from Theo's sounds with his voice replaced by
`Voice.Hero.Siegfried.Get1`/`Awaken1`. `SprkMotionAliases` plays `Advant` for the emotion
motions `Get` and `Transcendence`. Checked on PC by buying him on a scratch account: gate,
Siegfried raising his sword, NEW HERO panel. The transcendence scene is not yet seen in game.

## Balance measurements (Prompt 3A)

Set `SPRK_DAMAGE_LOG=<file>` before starting the client to append every damage event
(`NShared/SprkDamageLog.cs`, from `StatController`): time, attacker, skill, operation, damage,
crit, target. Unset, it does nothing.

PC, chapter 1 boss stage 1-20 (4 waves, monsters level 18-19), solo, level 20, 5 stars, no
gear, skill level 1, AUTO on, DPS = damage / time from first to last hit:

| Hero | Runs (DPS, result) | Mean |
| --- | --- | --- |
| Priscilla | 6,560 lose; 9,027 win 76 s; 8,280 win 74 s | 7,956 |
| Siegfried, package 1 (S1 crit, auto 3 x 80%, slash 250% + 560, S3 x0.45) | 3,991 lose | 50% |
| Siegfried, package 2 (auto 3 x 90%, rain 50% + 112, slash 300% + 680) | 5,524 win 108 s; 4,506 lose; 5,324 lose | 5,118 = 64% |

Package 2 is below the 75-85% target; numbers were not raised further. Same target, non-crit:
Priscilla's auto (124%) hits 5,367 and Siegfried's (90%) 1,545, 2.5x less per % of ATK although
their ATK is close (1,848 and 1,768 on the hero screen); per % his S3 rain hits harder than his
slash or auto. The cause is not yet known.
