# Siegfried: the Technomagic raid boss as hero 103

Siegfried (`CREATURE_NAME_35910`, "Distorted Dawn", raid row 35910
`Raid.Tech.SiegFried`) becomes playable hero **103** `Hero.Siegfried`. Process
and tooling follow Maya ([maya.md](maya.md), [maya-art.md](maya-art.md),
[jit-tables.md](../jit-tables.md)).

Status: **Prompt star costumes** (4-star Black King 10307, 5-star Emerald King 10308, hero-screen
idle, cape kept behind the back, portraits and icons from his model). Prompt 1: data frame,
obtaining, hero screens. Prompt 2: battle visuals from the boss pack. Prompt 3A: untainted
costume, balance, recruit and transcendence scenes. Prompt 3B1: balance root cause, inn. Prompt
3B2: unique weapon and treasures, perks T3/T5, S2 sweep, S3 sound. Later: sword trail colours per
costume, bot catalogue. Prompt SW: soul weapon (below).

## Decisions (Prompt 1)

| Topic | Decision |
| --- | --- |
| Model | `ModelCode: Monster.SiegFried.Corrupted` (raid form: 20 clips incl. `Skill1`, `Skill2`, `Skill3_1-3`). Only a Star0 model exists; `ModelData.SelectDataFromList` picks the nearest star, so 3-5 star heroes load it without a hook. The NPC form (`NPC.Siegfried`, no skill clips, weapon only at Star4) is kept for a later costume |
| Class | Warrior, Physical, Forward, `PositionWeight` 600, `SizeMm` 500, `HeightMm` 1850, `StartHeroStar` 3, Warrior T1/T2 perks (Priscilla's sets) |
| Stats | Priscilla (44). `CreatureStarGradeStatTable` cannot be rebuilt by JitTables (its stat columns become a lookup at load; `verify` is not identical), so `NShared/SprkHeroStatAliases.cs` lets a listed hero use its peer's `CreatureLevelStatTable2` and `CreatureStarGradeStatTable` rows when it has none (`CreatureStatDataContainer`) |
| Obtaining | Special Shop: `Buyable`, 3 stars, 6,000 rubies + 600 mileage (the `Prices` row for 3 stars). Inn since Prompt 3B1 (below). No gacha or selectors yet |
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
| Patches | `client/tables/siegfried/` (inn: `80-inn.json`, `81-inn-actions.json`) |
| Unique gear (3B2) | UW item 1103 `WEAPON_UNIQUE_SIEGFRIED_1`, UT items 101103-104103 `TREASURE_UNIQUE_SIEGFRIED_1-4`; options 11103-15103; skills UW 90001030-35, UT 91010310-45; perks T3 60010310-41, T5 60010350/51; S2 sweep 10301, its Mana 10346; states `10320_4/5/6`, `60010351`, `60010351_2` |
| Android | listed in `SprkAndroidBuild.cs` table update (version 2: Prompt 1, 3: Prompt 2, 4: Prompt 3A, 5: Prompt 3B1, 6: Prompt 3B2, which also ships `InventorySupport.json`, `StateTable`, `EquipItemTable`, `EquipOptionTable`, `WeaponUniqueSelectItemTable`, `SelectItemTable`; 7: 3B2 fixes; 8: star costumes, `CostumeTable` and `HeroShopSupport.json`; 9: soul weapon, adds `SoulWeaponSkillTable`, `SoulWeaponUpgradePriceTable`, `SoulWeaponNodeTreeTable`) |
| Soul weapon (Prompt SW) | `SoulWeaponSkillTable` `WEAPON_UNIQUE_SIEGFRIED_1`: base 93010300 (its present numbers: "ARCDIM summon"), advancements 93010301/02, condition 93010310 (state `SoulWeapon103`, `MaxStack` 20); buff states `SiegfriedSoulWeapon1-3`; `CreatureTable`/server `Heroes.103` `SoulWeaponBasicSkillIndex` 93010300; soulstone 111103 `SOULSTONE_SIEGFRIED_1`; display creatures 901103 (`NPC.SiegfriedUnique`) / 911103 |

## Kit (Prompt 2 balance)

Clips are stretched to the skill's `DurationTimeMs` (`CreatureAction` + `AnimationData.TimeLength`),
so durations and hit times follow the boss clips.

| Slot | Name (vi / en) | Clip / effect (boss tree) | Timing | Effect |
| --- | --- | --- | --- | --- |
| Auto | – | `Attack1` (3591000), clip 2.8 s at 2x | 1400 ms, hits 200/400/900 | 3 x 90% ATK (Prompt 3A; Prompt 2: 72%) |
| S1 | Cú đánh thần thánh / Divine Strike | `Skill1` (3591010), 4.0 s at 1.25x | 3200 ms, Acting 1900, hits 1120/1920 | 2 orbs, 8 s: 2 x (200% ATK + 450) in a line, always Crit (Prompt 3A, like Priscilla's S1); 2nd hit Down 2 s, P.DEF -15% 10 s |
| S2 | Sức mạnh thần thánh / Divine Power | `Skill2` + weapon glow (3591031) | 2200 ms, tick 1200 (all operations) | 3 orbs, 15 s: cleanse self, ATK +30% 10 s (glow lasts the buff); Prompt 3B2: the sweep (below) for 10 s; disabled operations 4 (ATK Spd, UT S2), 5 (more damage taken, UW), 6 (Crit DMG +50%, perk S2 Dark) |
| S3 | Mưa kiếm thần thánh / Divine Storm of Blades | `Skill3_1-3` (3591020), tree x0.45 | 5040 ms, Acting 1170, 10 rain hits 1215-3645 every 270, slash 4410 | 3 orbs, 22 s: 10 x (50% ATK + 112) to all, then 300% ATK + 680 to all (Prompt 3A; Prompt 2: x0.6, 6720 ms, 40% + 90, 150% + 340) |
| S4 | Rạng đông méo mó / Distorted Dawn | – | – | Block +15%, Penetration +100, ATK +73 level-scaled (`ModPower [5, 73]`, Prompt 3B1); 10344: +35 Mana per auto-attack hit; 10345 (boss 3591041 pattern): `OnTimer 100/100`, `ActiveCondition $Me.MpRatioM>=1000`, `CoolTime 10000`: Penetration +300 for 10 s |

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
slash or auto. The cause is found in Prompt 3B1 (next section).

## Balance root cause (Prompt 3B1)

The flat part of an operation value grows with level: `OperationData.GetOperationLevelValue`
adds `factor x SkillLevelFactorTable[level].Factor<type> / 1000 x LevelStatFactor / 1000`
(`OperationValueFactor` = `[type, factor]` per value). At level 20, 5 stars: type 5 = 1,407,
`LevelStatFactor` 8,000, so a value `v` with factor `[5, v]` is worth `v x 12.26`.

- Priscilla's S4 4440 has `ModPower 111` with `[5, 111]`: **+1,360 ATK** for the whole battle,
  which the hero screen does not show (1,848 there is her level 21 base). Her S2 4424/4425 adds
  15% ATK + `78 x 12.26` = +956 ATK. In battle she has 3,128 ATK (4,553 with S2).
- Siegfried's S4 gave Block and Penetration only, his S2 +30% ATK: 1,768 (2,298).
- The 3A samples (5,367 for Priscilla's 124% auto, 1,545 for Siegfried's 90%) were her
  S2-buffed hits against his unbuffed ones: 4,553 / 1,768 = 2.58, times the same defence factor
  (0.955-0.964 on that monster). The model matches every logged hit within 1% (auto, S1,
  rain, slash, S2 on/off). Both heroes were level 20, 5 stars, T0, books 1, no gear or perks.
- Flat parts of skills scale the same way (S1 450, rain 112, slash 680 are x12.26), which is
  why "per % ATK" the S3 rain looked stronger.

Fix (approved): S4 10340 operation 3 `ModPower 73`, `OperationValueFactor3 [5, 73]`
(+895 ATK at level 20, 5 stars), Priscilla's mechanism at about two thirds of her value; the 3A
numbers stay. S4 books keep raising operations 1 and 2 only. The first try, v 56 (+686 ATK), was
predicted at 80% from the 3A damage shares but measured below the target with the span method,
so v 73 (the top of the approved 38-73 range) was chosen.

### Measuring (Prompt 3B1)

Same stage and setup as Prompt 3A (1-20, solo, level 20, 5 stars, T0, books 1, no gear, AUTO,
scratch database). Two rules learned:

- **Reset levels before every run.** A won battle gives EXP: Priscilla went from level 20 to 23
  in three wins, and the 3A Priscilla runs were already at level 21. Before each run set both
  heroes back to level 20 (`level 20, exp 3729`) in the scratch database and log in again.
  Selling the T1 drops (Sell All, T1, 0 stars) keeps the 280-slot inventory from blocking the
  start of a battle.
- **Two DPS figures.** *Span* DPS (damage / first to last hit, the 3A figure) is capped: most of
  S1's and S3's damage is overkill on monsters about to die (S1 totalled exactly 135,346 in two
  different runs), and walking between waves counts as time, so more ATK barely moves it.
  *Boss* DPS (damage to the chapter boss 1301 / time from first to last hit on it) reflects the
  hero's real strength and is the figure the target uses.

| Hero | Runs | Span DPS | Boss DPS | Result |
| --- | --- | --- | --- | --- |
| Siegfried, package 2 (3A) | 3 | 5,118 | 5,592 | 2 lose, 1 win |
| Siegfried, S4 v 56 | 6 | 5,768 | 6,056 | 6 lose |
| **Siegfried, S4 v 73** | 6 | **5,904** | **6,220** | 6 win |
| Priscilla, level 20 | 10 | 7,778 (6,399-9,313) | 7,465 (5,124-10,457) | mixed |
| **v 73 / Priscilla** | | 75.9% | **83.3%** (target 75-85%) | |

Per skill, v 73 (span, boss DPS): auto 10300 2,713 / 2,823, S1 10310 1,710 / 1,777, S3 10330
1,480 / 1,619. Priscilla: auto 4400-4402 3,795 / 4,249, S1 4410 2,349 / 1,778, S3 4430
1,635 / 1,438. Priscilla's runs spread widely (her S1 count and crits decide a run), so the
ratio is only good to about +-7%: her last five runs alone give 89.7% at the boss.

## Inn (Prompt 3B1)

- Server: 103 in `get_available_inn_hero_indices` (`server/src/models/hero_inn.rs`),
  `server/tables/HeroInnRecruitment.json` `"103": 1200` (also lets him visit once owned).
  Duplicate recruits are refused by the visitor filter, `change_recruit_hero` (`AlreadyHave`)
  and `recruit_hero` (`AlreadyRecruited`); test `inn_offers_recruits_siegfried_once_and_keeps_his_closeness`.
- Client: `client/tables/siegfried/80-inn.json` (`HeroFriendlyTable`, Priscilla's values: 1,200
  points, gift 60,000 gold, closeness gift 45,000, `HeroSelectChance` 3) and
  `81-inn-actions.json` (`HeroFriendlyActionTable`): greetings `Voice.Hero.Siegfried.Aff1` +
  `Stop`, conversations `Dialogue1-3` + `Stop`, gifts `Think1` + `Hug3`. Both the raid model and
  the NPC form have the emotion clips `Stop` and `Hug3`; the sounds are in `BundlePack.bin`'s
  `SoundTable_Json` (checked by reading the pack with the game's `JsonRead`).
- 14 lines `INN_SIEGFRIED_*` in `90-text.json` (Vietnamese and English, others copy English).
- The server charges the gift gold from its own constants (40,000 / 25,000), not the table's
  60,000 / 45,000; this is the same for every hero.

## Unique weapon, treasures and perks (Prompt 3B2)

Numbers decided by Sư Huynh (not to be changed without him). Stars 0-5:

| Item | Name (vi / en) | Effect | Operations |
| --- | --- | --- | --- |
| UW 1103 | Kiếm của Vị vua cuối cùng / Sword of the Last King | DMG +35/48/61/74/87/100%, Penetration and Crit +200/260/.../500; while S2's buff lasts, takes +10/12/.../20% more damage | `ModAttackPower` (final DMG increase, OnStart, self); Penetration/Crit are Disabled operations 2-3 read by `NShared/SprkUniqueGearStats` into the hero's stats (status board and battle, `StatCalculator`); `ModSkillEnabled` + `ModSkill` on 10320 op 5 (`ModWeakness`, state `10320_5`, not a cleansable debuff) |
| UT 103103 (S1) | Mặt dây chuyền Serineu / Serineu Pendant | S1 +50%, P.DEF reduction 20/22/.../30%, Mana -1 | `ModSkillPowerR`, `ModSkill` op 3 Value, `ModSkill SkillMp -1000` |
| UT 102103 (S2) | Áo choàng Vương giả / Royal Cloak | ATK buff +10/12/.../20 points, ATK Spd +100/160/.../400 | `ModSkill` op 1 Value, `ModSkillEnabled` + `ModSkill` op 4 (`ModAttackSpeed`, state `10320_4`) |
| UT 101103 (S3) | Giáp ngực Ngọc lục bảo / Emerald Breastplate | rain +50/60/.../100%, final slash +100%, Mana +1 | `ModSkillPowerR` ops 1 and 2, `ModSkill SkillMp +1000` |
| UT 104103 (S4) | Vương miện vỡ / Broken Crown | S4 operations 1-3 (Block, Penetration, level-scaled ATK) +10/14/.../30%, no P.DEF; not 10344/10345 | `ModSkillPowerR` ops 1-3 |

Perks (Prompt Siegfried perk, 2026-12-18; each of the five below replaced the older effect):

| Perk | Effect | How |
| --- | --- | --- |
| T3 S1 Light 60010310 | Down +1 s, P.DEF reduction +10 points (40% with UT S1 5 stars) | unchanged |
| T3 S1 Dark 60010311 | While S2's buff lasts, S1 deals +50% and its hit area and effects are 1.5x; S1 keeps its forced crit | `RegisterPassiveSkill 60010312` (on S2 fire: `ModSkillPowerR`, `ModSkill` radius/width, marker state `10320_7`; 9900 ms from 100 ms, +5000 ms with S2 Light); effects scaled by `SprkSkillVfx` |
| T3 S2 Light 60010320 | +5 s for S2 operations 1, 3, 4, 5 and for 60010312 | `ModSkill DurationMs` |
| T3 S2 Dark 60010321 | S2 operation 6 (Crit DMG +50%) | unchanged |
| T3 S3 Light 60010330 | Final slash +100% and stun 2 s (boss CC resistance applies) | `ModSkillPowerR` + S3 operation 4 (`Stun`) |
| T3 S3 Dark 60010331 | Takes no damage while casting S3; CC still interrupts | S3 operation 3, state `10330_3`, `WhileSkillUse` |
| T3 S4 Light 60010340 | Basic attacks ignore every shield (crits too) | `SprkIgnoreShieldBaseAttack`, `DamageFlag.IgnoreShield` in `HpShield` |
| T3 S4 Dark 60010341 | Crit +250 | unchanged |
| T5 Dark 60010351 | Each basic hit +1 stack (max 100): +0.5% damage per stack, each new stack costs 0.02% max HP (never below 1); icon shows the count | passive 60010352: `SprkHpCostByMaxHp`, `ModAttackByBoss` boss and non-boss (also hits enemy heroes in Arena), states `60010351`, `60010351_2` |

T5 Light 60010350 is Priscilla's 60004450 copy. `SPRK_DAMAGE_LOG` also writes `NOTE` lines for state
changes and T5 HP costs.

- Obtaining: the 25 full unique-gear selectors (11 weapon: 2000, 2016, 700066, 700067, 700308,
  700314, 700316, 700333, 700334, 700335, 700338; 10 treasure: 2017, 700068, 700069, 700309,
  700329-700331, 700336, 700337, 700339; 4 both: 700071, 700099, 700134, 700303) and the 6 GACHA
  `SelectItemTable` rows; `NotForSale`. Client `72-unique-selectors.json` /
  `73-unique-gacha-selectors.json` rows start from the patched rows (Maya's items included) and
  must equal the server pools (`siegfried_unique_gear_is_in_the_full_selectors_and_matches_the_client_patches`).
  Never delete granted rows; take them out of the pools or hide them.
- Server perk validation reads `HeroShopSupport.json` `Heroes.103` (`TranscendSkill3/5`), kept equal
  to `10-creature.json` (`siegfried_perks_and_extra_skills_match_the_client_creature_row`).
- Treasure slots (game rule, unchanged): `EquipSlotTable` slots 8-10 have `IgnoreStat` and
  `IgnoreFixedOption`, so only the treasure in slot 7 applies its UT skill, for every hero.
- Icons: Sư Huynh's PNGs (`assets/heros/Siegfried`, byte-identical copies) as
  `SprkImageRecovery/SprkIcons.Item.<CODE>.png` (also listed in `bundleImages` for
  `UIBundleLoader`); perks composed with `client/tools/PerkIcons/make_perk_icons.py <src> <out>
  siegfried` from the boss skill icons 3591010/30/20/42 and his boss icon (T5). `SprkAtlasAliases`
  keeps atlas fallbacks. No asset version.
- Sword: `WeaponPrefix` empty. `Creature.NPC.SiegfriedUnique` exists but its mesh and textures
  are byte-identical to the NPC Star4 sword the untainted costume already shows.
- `build_tables.py` scans the UW/UT/perk IDs up to 60010359 too; there are no perk exceptions
  (tests in `test_build_tables.py`).

## S2 sweep (Prompt 3B2)

The boss's S2 (3591031) swaps its auto 3591000 (3 m circle) for 3591001 (6.5 m circle around
itself, the long `Attack2.Casting` slash). Siegfried's S2 op 3 enables 10301 (`OnAuto`,
`TriggerDisabled`, 10300's timing, `OperationRadiusMm1` 6500, no target type = around the caster)
for the buff; `EnablePassiveSkill` ends with the buff. `SprkNodeTreeAliases` serves
`BeginFireSkill_3591001` as `BeginFireSkill_10301`, `SprkSoundAliases` gives it 10300's sound.
The game fires `OnAuto` passives as skills (no `MpOnAttack`, no `OnBaseAttack`), so
`NShared/SprkBaseAttackVariants` makes `SkillController.FireAutoSkill` fire 10301 as a base
attack. 10346 (`OnAttack 10301`, `CoolTimeMs 50`) gives 10344's +35 Mana once per hit tick,
however many enemies the sweep hits.

## Battle portrait (Prompt 3B2)

Replaced by the model renders below (star costumes prompt); the 3B2 cut-out of the boss's UI
portrait is gone.

## S3 sound (Prompt 3B2)

The S3 alias moved only the clips' start times (x0.45); the sword rain `Swd_thunder_01` (7.448 s,
from 1.186 s) ran to 8.6 s, 3.6 s after the 5.04 s skill. `SprkSoundAliases.ClipShapes`: the
rain is cut at 5.04 s with a 0.6 s fade (`ClipInstance` -> `UpdateClip`). The alternative, speed
x2.22 (`AudioSource.pitch`, reset on release in `AudioManager`), raises the pitch about 14
semitones (spectral centroid 3.6 -> 4.4 kHz) and turns the rumble into a hiss, so cut was chosen;
`SPRK_S3_SOUND=speed` switches on PC. The boss table's `Impact-02` at about 100 s (45 s scaled)
moved to the final slash (4.41 s). S1, S2 and auto sounds are unchanged (their tails end 0.2-1.3 s
after the skill).

## Measuring (Prompt 3B2)

Same stage and method as Prompt 3B1 (1-20, solo, level 20 reset before every run, AUTO, scratch
database, `SPRK_DAMAGE_LOG`). Not changed by these numbers: they are for Sư Huynh's decision.

| Setup | Hero | Runs | Span DPS | Boss DPS | Result |
| --- | --- | --- | --- | --- | --- |
| Base (5 stars, T0, no gear) with the S2 sweep | Siegfried | 3 | 6,088 (5,814-6,491) | 6,608 | 3 wins, ~110 s |
| Base, Prompt 3B1 | Priscilla | 10 | 7,778 | 7,465 | |
| Base ratio | | | 78.3% | 88.5% | target 75-85% |
| Full: T5, perks 60000001/60000033, S1 Dark, S2 Light, T5 both; UW + 4 UT 5 stars (S3 UT in slot 7) | Siegfried | 3 | 20,702 (18,475-24,870) | 78,023 (boss alive 2-4.5 s) | 3 wins, ~51 s |
| Full, same perks and gear | Priscilla | 3 | 13,625 (12,988-14,373) | 14,093 (boss 9-17 s) | 3 wins, ~70 s |
| Full ratio | | | 152% | not meaningful | |

Base runs: the sweep 10301 deals 23-34% of his damage. Full runs: stage 1-20 is too easy (the
boss dies in seconds), so span DPS is the usable figure. Treasure slots 8-10 apply no UT skill
(above), so in "4 UT" only the slot-7 treasure (S3 for both heroes) counts.

Setup in the scratch database: `UPDATE heroes SET transcend=5`, `hero_details.data`
`TranscendSkillPage1` `[10,14,31,32,50,51]` + `ApplySkillPage 1`, five `equip_items` rows (star 5)
in slots 1 and 7-10. The scratch server must serve a patch index matching the installed one:
an empty `/cdn/` patch (no `SPRK_ASSETS_CDN_URL`) rewrites the test copy's `PatchInfo` and
`patch.bjs` and the client then cannot find `BundlePack.bin`; with `SPRK_LOCAL_PATCH_DIR` pointing
at a folder whose `PatchInfo/patch.json` equals the installed index (`patch.bjs`), nothing is
downloaded. Never point it at the test copy's own patch folder: its asset bundles are hard links
to the real game's files.

## Fixes after the first phone test (Prompt 3B2)

- **Awakening 3 -> 4 -> 5 and transcendence** failed ("no internet"): the server found no
  `HeroShopSupport.json` `Awake` row for hero 103 (`AwakeDataNotFound`). Added like Priscilla's:
  client `HeroAwakeTable` (68), materials `DARKNESS_SIEGFRIED_4/5` (10314/10315) and
  `LIGHTNESS_SIEGFRIED_1-5` (15901-15905, 67; names use the game's "Sealed Darkness/Light of {1}"),
  his Room of Ordeals chapter **10103** (69-71: Priscilla's 10 trial dungeons, `ForcedHeroIndex
  [103]`), server `Awake` row, `Items`, `InventorySupport`, `ItemCodeToIndex`,
  `ItemRewardMetadata`, `BattleSupport.json` (`CampaignChapter` 10103 + 10 `CampaignDungeon`) and
  `CampaignDungeonTable.json`. The server finds a trial by its chapter, so he cannot share 10044.
  Trial bosses (12-ordeal-creature.json): 9103 `Monster.Ordeal.DarkSiegfried` (raid model,
  awakening dungeons) and 9104 `Monster.Ordeal.LightSiegfried` (`ModelPrefix NpcForm`, the
  untainted form, transcendence dungeons), his kit, stats of Priscilla's ordeal bosses 544/644
  (`SprkHeroStatAliases`; the hero row as boss would grow like a hero and hit much harder);
  `SprkNodeTreeAliases` serves his trees as `Monster/Ordeal/Dark|LightSiegfried`. Test
  `siegfried_awakens_from_three_to_five_stars_and_transcends_through_his_trial` (3 -> 5, T0 -> T5).
  On PC: 3 -> 4 -> 5 through the trial UI, T0 -> T1 through the purification UI. At 4 stars level
  60 with only UW/UT, both Siegfried and Priscilla lose their own 4 -> 5 trial on AUTO.
- **Low UW/UT base stats**: unique gear grows with its hero's level through
  `ExtensionSupport.json` `EquipItem` (`server/src/api/inventory/hero_level.rs`); his five items had
  no rows and stayed at level 0. Added (test
  `siegfried_unique_gear_levels_with_his_hero_like_other_unique_gear`); on PC his gear bonus at
  level 60 equals Priscilla's (ATK +42,203, HP +1,317,651).
- **UW Penetration/Crit missing from the status board**: now hero stats (above); the status board
  shows Penetration and Crit 650 (150 + 500) at 5 stars.
- `client/tools/JitTables`: a struct key without `ToString` (`CampaignWaveKey2`) made every row share
  one key ("duplicate keys after patching"); keys now spell out the struct's fields.

## Star costumes (Prompt star costumes)

Decided by Sư Huynh (2026-12-17): free star costumes, like the heroes' awakened looks, on the
recoloured raid model; the Corrupted star costumes 10303-10305 and the NPC form 10306 stay.

| Costume | Name (vi / en) | Rule | Look |
| --- | --- | --- | --- |
| 10307 | Hắc Vương / The Black King | `IsDefault`, `NeedAwaken`, `HeroStar` 4, `BodyPrefix`/`WeaponPrefix` `BlackKing` | black steel armour with red, black cape with dark red patterns and red lining, red gems, black sword with red; white hair, cracked face |
| 10308 | Ngọc Vương / The Emerald King | `IsDefault`, `NeedAwaken`, `HeroStar` 5, prefixes `EmeraldKing` | silver armour, deep gold, emerald gems, the white cape with gold patterns unchanged, silver sword with gold; face without the fallen cracks, the NPC form's eyes |

- Rows: client `18-costumes.json` (appended after 10306, so `GetDataByHeroStar` still returns
  10304/10305 for 4/5 stars and nobody's look changes by itself), server `HeroShopSupport.json`
  `Costumes`, names and `COSTUME_OBTAIN_DESC_10303-10308` in `90-text.json` (10303-10305 had none).
  Star check: client `Helper.GetCostumeState`/`HeroCostume` (`NeedAwaken`, the dressing room shows
  "Require Awakening"), server `check_costume` (`IsDefault` rows need `HeroStar`; test
  `siegfried_star_costumes_need_their_star_and_match_the_client_rows`). Free costumes are not sold.
- Model: `SprkModelVariants` adds the raid model and its `Weapon1` sword again under the prefixes
  (with the NPC's `Calm` clip for the idle). `SprkAccessories/SprkCostumeTextures` gives each
  instance (`CreatureInstance.Open`, `WeaponInstance.Open`) materials with the recoloured textures,
  embedded PNGs `SprkCostumeTex.Siegfried_*.png` (body 1024, sword 512, eyes 128); bundles and
  their materials are untouched, no asset version. The game's textures are not readable at run
  time, hence shipped PNGs.
- Textures: `python client/tools/SiegfriedArt/recolor_siegfried.py ../sprk-client
  client/managed/SprkAccessories`. One body texture serves three submeshes: Metal (the gold
  pieces), Fabric (cape and crystal armour) and Skin. Parts come from the submesh UV masks, the
  cape's UV islands (Fabric islands right of x 700 and above y 700) and hue (armour 230-300
  degrees, fallen purple 305-14, gold 14-52, gems 75-175). The NPC face uses exactly the same UV
  layout (0 pixels differ), so the clean face is its pixels matched to his skin tone.

## Hero-screen idle (Prompt star costumes)

The game's Idle for him is the boss's battle stance (Idle -> BattleIdle, `SprkMotionAliases`).
On the hero info screen only, `Hero3DViewPanel` sets a custom idle (`Action.SetCustomIdle`) once
the preview model is loaded, and again after a costume change (a new preview model): costumes
without a body prefix (10303-10305) `Stop` (sword sheathed), the NPC form and the star costumes
`Calm` (sword held point down). Its preview loads at `ELoadLevel.IncludeFacial` for him (the
Normal level leaves emotion clips out of the raid model's list) with the clip preloaded. Both zoom
levels keep the game's camera. Other heroes and screens are unchanged.

Since Prompt Siegfried SW kiem nang cap (2026-12-19) the same holds everywhere outside battle.
`Action.MotionIdle` plays `Idle` outside battle and `BattleIdle` in it, so `SprkMotionAliases`
now maps `Idle` to the first of `Calm`, `Stop`, `BattleIdle` the model has (NPC form and star
costumes `Calm`, raid form `Stop`). `Builder.CreateAnimationList` adds that clip at every load
level and `CreatureStock.NeedPreload` preloads it. His Animation list starts with Idle ("Wait",
`HeroAnimationViewTable` 10300; the other rows moved to 10301-10311), as other heroes' do.
Checked on PC: Wait plays `Calm`/`Stop` for all four forms, the battle reward screen plays
`Calm`, battles keep `Astand`. The party screen shows portraits only.

## Cape (Prompt star costumes)

Both rigs hang the cape from the clavicles: the raid rig's `Bone060-063`/`Bone065-068`, the NPC
rig's `Bone_Cape_L/R_00-04` (plus skirt and shoulder armour). A clip moves only the bones it has
curves for: raid clips the raid cape, NPC clips the NPC cape. So the NPC form in attacks and
skills kept the last NPC pose relative to the clavicles, and a raised sword arm threw the cape
over the chest; its own battle stance (`Astand`) does the same. `SprkAccessories/SprkCapeKeeper`
(added in `CreatureInstance.Open` for the NpcForm, BlackKing and EmeraldKing models) runs after
the animation: the NPC rig's cape roots always keep their prefab orientation relative to
`Bip001 Spine2` (behind the back), and its lower cape, skirt and shoulder bones their prefab pose
while raid clips play (blended by clip weight); the raid rig gets the same while the NPC `Calm`
plays.

The NPC cape is one wide sheet, so the curl of the NPC's own clips flared its left hem over the arm
on the hero screen. The keeper therefore also moves the NPC cape roots 6 cm back and 3 cm inward
(all clips). In `Calm` its four lower bones per side keep 20% of the clip's curl. `Astand` (the
battle stance, "Prepare for Battle" in the Animation list) leans the spine forward 50 degrees and
the roots follow the back, so the cape stuck out behind as a stiff flat sheet (segments 48-54
degrees from vertical, Black King's cape 57 -> 36). Round 2 (2026-12-19): in `Astand` the chain
keeps the clip's curl, each segment (root included) droops 7 degrees towards the ground (the
segments below inherit it) as far as its end stays 10 cm behind the plane of the back at
`Spine2`, and the left chain's sideways share is capped at 0.3. Measured on PC: segments 42 ->
26 degrees, ends 12-20 cm behind the back, forearm distance unchanged (34 cm). Both stances get a
generated sway that only swings backwards: per bone, peak 1.2 degrees at 0.25 Hz in `Calm`, 7
degrees at 0.6 Hz in `Astand`, each segment lagging 0.9 rad. `Run` and the other NPC clips keep
their own cape motion; the raid rig (Corrupted, Black King, Emerald King) is unchanged.

For before/after screenshots an automation client started with `SPRK_CAPE_KEEPER=0`
skips it.

## Portraits and icons (Prompt star costumes)

The game has no 2D art of his NPC form (1,832 NGUI atlases searched; `Siegfried_Icon` in
`UI_Prefab_Quest2` is a quest emblem), so every form's portraits are rendered from his model in
the game: an automation client started with `SPRK_SIEGFRIED_PORTRAIT_BAKE=<folder>`
(`SprkImageRecovery/SprkSiegfriedPortraitBake.cs`) renders costumes 10305-10308 in the hero
preview (same lighting, the hero-screen idle) over black and white, and writes transparent
1024x2048 PNGs. `python client/tools/SiegfriedArt/make_portraits.py <folder>
client/managed/SprkImageRecovery` crops them:

| File | Size | Paths (`SprkImageRecovery.bundleImages`) |
| --- | --- | --- |
| `SprkIcons.Siegfried_<form>.png` | 124x124, gradient backdrop | `Icon/Creature/Hero/Siegfried[_3/_4/_5/_Npc/_BlackKing/_EmeraldKing]` |
| `SprkPortraits.Hero_Siegfried_<form>.png` | 256x632, gradient backdrop, head a fifth down (the cards hide the top sixth) | `Portrait/Hero/Siegfried...` |
| `SprkPortraits.Battle_Siegfried[_<form>].png` | 301x323, transparent bust | `Battle/Portrait/Hero/Siegfried...` |

**Replaced 2026-12-18:** the 124x124 icons and 256x632 hero cards of all four forms are Sư Huynh's
hand-drawn art (`assets/heros/Siegfried/portrait_<form>_124x124.png` / `_256x632.png`), copied unchanged
over the `SprkIcons.Siegfried_<form>.png` and `SprkPortraits.Hero_Siegfried_<form>.png` files (no
resize or crop; the Emerald King is bare-headed on purpose, the crown comes off). The battle
portraits (`SprkPortraits.Battle_Siegfried*`, 301x323) stay the model renders above, so the in-battle
bust is a different style from the cards. `make_portraits.py` no longer owns the icons and cards.

Forms: Corrupted (10303-10305 and the bare paths), Npc (10306), BlackKing (10307), EmeraldKing
(10308); 10306-10308 have their own paths in the costume rows. `TryIconTexture` now also reads
`bundleImages` for `Icon/` paths. The hero list, party setup, hero info list, dressing room and
battle use them; the Inn and the Home room show heroes with the same `HeroPortraitComponent`
(the Home room lists only the wives). `Portrait/Illust/Siegfried` stays the boss illustration.

## Soul weapon (Prompt SW)

Decided by Sư Huynh (2026-12-17): obtained like every hero's (soulstones, then Unleash in the
Soul Weapon menu once the Temple of the God King 65-11 is cleared); no trial dungeon of its own.

| Item | Value |
| --- | --- |
| Name | `SOULWEAPON_NAME_1103` "Hồn kiếm Serineu" / "Soul Sword of Serineu" (Serineu is his fallen kingdom) |
| Charge | `Time`, 20 sec (`SoulWeapon103` `MaxStack` 20), 6 uses, cooldown 20 sec (Priscilla 19 s/6, Maya 20 s/7) |
| 93010300 | self, 12 sec: ATK +40% (`ModPowerR` 400), ATK Spd +200 (`ModAttackSpeed`); op 3 Crit DMG +40% (`ModCriticalPower` 400) is disabled |
| 93010301 (phase 1) | +4 sec on all three buffs, charge 20 -> 17 sec (`ChangeStateValue`) |
| 93010302 (phase 2) | enables op 3 (Crit DMG +40%) |
| 93010310 | the native charge counter: `OnTimer 1000/1000`, `IgnoreStateType CC`, `ModToughness` 999999 ms into `SoulWeapon103` |
| Prices | shared: 1/2/4/8 soulstones and 10/20/30/40 million gold (client `76-soul-weapon-prices.json`, server `ExtensionSupport` `SoulWeaponUpgradePrice`); advancement stops at phase 2 for every soul weapon (`SoulWeaponUpgrade` has grades 0-2) |
| Soulstone 111103 | Priscilla's row (warrior, 15,000 rubies, `Breakable`), break reward 65901 like hers; joins `SOULSTONE_SELECT_ITEM(_GATCHA)` and `SOULSTONE_SELECT_ITEM_WARRIOR(_GATCHA)` (client `82-soulstone-selectors.json`, server `Selectors`/`EquipmentSelectors` 5001/5011/5044/5046); Soulstone Restoration draws it automatically (pool = every grade-0 liberation material) |
| Icon | `SprkIcons.Item.SOULSTONE_SIEGFRIED_1.png` from `client/tools/SiegfriedArt/make_soulstone_icon.py`: Priscilla's warrior soulstone frame, a close-up of his UW icon in the crystal, his face in the badge |
| Display | weapon 901103 uses `NPC.SiegfriedUnique` (his own sword object, static: it has no idle clip); soulstone 911103 Priscilla's `SoulStonePriscilla`; placement Priscilla's (`79-soul-weapon-display.json`) |
| Scenes | `SprkNodeTreeFallbacks`: `Hero/Siegfried` `GetSoulWeapon` from Priscilla's (her `CreatureCode` swapped for his), `SOULWEAPON_SIEGFRIED_REINFORCESUCCESS/FAIL` from hers. `SprkMotionAliases`: `SoulWeaponGet` -> `Advant`, `SoulWeaponGetLoop` -> `BattleIdle`, `SoulWeaponSkill1` -> `Skill2` (he has no soul weapon clips; without them he stood in his bind pose) |
| Boss check | `build_tables.py` scans 93010300-93010319; the only exception is 93010310 when it is exactly the native charge pattern (`SOUL_WEAPON_CHARGE_ALLOWED`, `test_soul_weapon_is_scanned_and_only_its_native_charge_is_allowed`) |
| Text | Vietnamese and English; the other languages copy English |
| Tests | `siegfried_soul_weapon_liberates_advances_and_matches_the_client_prices`, `siegfried_soulstone_joins_selectors_restoration_and_breaking_like_priscillas` |

Once soul weapons or soulstones are given out, never delete these rows: to withdraw it, remove the
soulstone from the selectors (and prices only if no one owns one).

Verified on PC (scratch database, account 1, 2026-12-17): Unleash from the hero screen's unique
weapon (`Unleash` -> Unleash window: soulstone 15/1, 10,000,000 gold, skill text), the liberation
scene (Priscilla's scene with Siegfried, then Cain), the Manage window (his sword, 20 sec / 6
uses, phase text), Advance to phase 1 and 2 (2 + 4 soulstones, 20 + 30 million gold, both
reinforce scenes), relogin keeps grade 2. In combat (`combat-simulation` `7004;1;0;103;soul` with a
throwaway table whose charge is 2-3 sec): phase 0 fires once (uses 6 -> 5) with ATK +40% of base (the value before 2026-12-23)
(68,332 -> 92,301) and ATK Spd; phase 2 adds Crit DMG, and the buffs were still on 10 sec later (16 sec by design; the fight ended first). Seen but not fixed: the
Manage window's skill icon (`SoulWeaponSkillComponentSanctum/IconTexture`) is a flat grey disc.
Measured 2026-12-19: it is not grayscale, its material is null like other icons and its texture is
the embedded `SPRK Icon/Item/WEAPON_UNIQUE_SIEGFRIED_1`, which other 130x130 icons draw fine; only
this round frame fails, probably its clipping shader with a texture loaded at run time (not
verified). The Unleash/Advance windows show the icon.

Testing the PC unleash path needs dungeons 6-21 (`ContentsOpenCondition` SoulWeapon) and 65-11
(God King Temple) cleared; the scratch database got both as `campaign_progress` rows.

### Soulstone tickets and party rules (Prompt Siegfried SW kiem nang cap)

Found on the phone (2026-12-19): Trial of the God King refused a party with Siegfried with "Ngục
tối không tồn tại." (`DungeonNotFound`), and the bought or crafted soulstone tickets did not list
his soulstone.

- Party rules (`restrictions::party`: God King trials 303-305, Shakmeh, tower class floors,
  challenge raids, raid `BanIndex`) look every hero up in the server's `BattleHero`
  (`server/tables/BattleSupport.json`), which had no row 103; `row()` refuses a missing row with
  `DungeonNotFound`. Row added: `Hero.Siegfried`, `TagType` 1 (warrior), `AttrType` [1]. Heroes
  that have a row were never affected.
- The ticket window (`SoulStoneSelect`, items of type `SoulStonePackageSelectItem`) lists
  `WeaponUniqueSelectItemTable`, not `SelectItemTable` (`82-soulstone-selectors.json` patched only
  the latter). `83-soulstone-package-selectors.json` adds 111103 to 5001, 5011, 5044 and 5046, the
  same pools the server already accepted.
- A new hero is not added automatically: it needs its `BattleHero` row and the four ticket rows
  in both the client and the server. Two regression tests catch a missing one:
  `every_catalog_hero_has_a_battle_hero_row_for_party_rules` (server) and
  `test_client_soulstone_tickets_match_the_server_pools` (`test_build_tables.py`).
- Android `TableUpdateVersion` 12.

Verified on PC (scratch database, 2026-12-19): Trial of the Earth with Siegfried in the party
started and was won; ticket 5001 lists "Soulstone: Soul Sword of Serineu" and redeeming it gave
the soulstone (8 -> 9); ticket 5044 lists him and Priscilla; in a campaign battle his soul weapon
button fired (uses 6 -> 5). The soul weapon buttons only appear once the client's SoulWeapon
content is open (sub-quest of 6-21), for every hero alike.

### "Enter Dungeon" network popup (open)

On the phone (2026-12-16), "Vào Ngục tối" (Enter Dungeon) showed "kết nối mạng không ổn định"; the cause is not known and
it is not the soul weapon (Enter Dungeon starts a battle; it never liberates). The server logs
every refused battle request at `warn`: with the phone on adb, run
`adb logcat | grep "Battle request rejected"` while pressing it and read `reason=` (Room of
Ordeals trials refuse only with `InvalidDungeon`: a dungeon not matching his star/transcendence
step, or no open purification; Trial of the God King also refuses on its party restrictions or a
closed gate). Fix the real cause in a later prompt if it happens again.

### ARCDIM summon (Prompt fix SW)

Activating the Soul Sword of Serineu plays Siegfried's Skill 2 motion, buffs him and summons ARCDIM
Cross Zeta, the guardian of Serineu, at his side. Reworked 2026-12-23 (Prompt ARCDIM SW animation);
20 sec charge and 6 uses are unchanged.

| Buff on Siegfried (12 sec; 16 with advancement 1) | State | Icon |
| --- | --- | --- |
| +50% ATK (was 40%) | `SiegfriedSoulWeapon1` | his unique weapon |
| +200 ATK Spd | `SiegfriedSoulWeapon2` | `Icon/Status/SpeedUp` |
| +50% Crit DMG, from the start; advancement 2 (93010302, `ModSkill`) adds 40% = 90% | `SiegfriedSoulWeapon3` | `Icon/Status/AttackUp` |

The soul weapon costs no HP. The HP he loses while attacking is his T5 [Dark] perk
(`SprkHpCostByMaxHp`, 0.02% max HP per new stack); it is now shown as a red "-N" over him
(`HealFlag.SprkHpCost` on the Heal event, `NDamageOn3d.Manager.SprkOnHpCost`).

| Part | Source |
| --- | --- |
| Creature | 25103 `Summon.Siegfried.ArcdimCross` (`84-arcdim-creature.json`), model prefix `SprkDelta`: the blue ARCDIM X Zeta raid model (`Boss.PredatorMK-X.Magician`) playing ARCDIM X Delta's Run, Attack1 and Skill1 clips (`SprkModelVariants`; the skeletons match, no distortion seen in run, slash or spin) |
| Summon | Operation 4 of 93010300: `SpawnCreature 25103` beside him. One ARCDIM per Siegfried: while it lives, a new activation refreshes it instead of adding one |
| Inherited stats | the operation's ratio 500‰: every final stat of Siegfried at the summon, buffs of the same activation included, x 0.5; the two speeds are not halved (`SpawnCreature`) |
| Sequence | `SprkArcdimSummon.Update`, one skill per step (`85-arcdim-skills.json`): runs to the target (1.0 sec), slashes 2510300 twice and 2510305 once = 5 x 30%, blade spin 2510306 = 8 x 12.5%, from 9.0 sec slashes 2510307 = 2 x 25%, dies at 11.2 and dissolves for 0.8 sec. Total 300% of Siegfried's ATK after the buff, captured at the summon; its own halved ATK is not used for the hits, its halved Crit and Crit DMG are. Advancement 1 plays the same sequence at 3/4 speed over 16 sec |
| Behind schedule | after a wave change or a long chase slashes are left out, so that the spin and the last slashes are not cut off; such a summon deals less than 300%. After the opening run it sprints (8-12 m/s) to keep up with a moving boss |
| Effects | `SprkNodeTreeAliases.ArcdimSummonTrees`: Delta's own trees (`Boss/PredatorMK-X_Warrior`) for the slashes and the spin, `Skill.Boss.PredatorMK-X.Magician.Dead` at half scale for the dissolve |
| Lifetime | `SprkArcdimSummon.StartLifetime` (code, not a delayed operation: those are cancelled at wave end and summons cannot use skills between waves): 2510302 or, with the advancement passive 93010301, 2510304: Untargetable, then `Die` (flag `AliveOnWaveEnd`). A refresh cancels the pending Die first. It also dies with Siegfried |
| PvP | `SprkArcdimSummon.IsBlocked`: no summon where `SprkWeddingRing.IsPvp` (Arena chapter and PvP battle types); the buffs still apply |
| View | `CreatureVisualTable SprkArcdimSummon` (`86-arcdim-visual.json`): no HP bar; `CreatureScaleR` 400 (40% size). It is removed at once when the battle ends |
| Loading | `RootPreloader.AddCreature`: Siegfried with a soul weapon preloads creature 25103 |
| Damage lists | DPS meter and Battle Stats count ARCDIM's damage in Siegfried's row |

`SPRK_DAMAGE_LOG` notes: `ARCDIM_SPAWN` (stats as summoner/summon), `ARCDIM_RUN`, `ARCDIM_STEP`
(step, skill, ms since the summon), `HPCOST`.

The view keeps ARCDIM visible between waves: `BattleCache.IsBattleEnded` is also set at every wave
end, so `Creature.SprkIsWholeBattleEnded` asks for the last wave (or the campaign's real end). Before
2026-12-23 a wave change left it invisible while it went on dealing damage.

Measured on PC 2026-12-23 (test client, scratch database):

- Stage 6-22, advancement 0: steps at 1.0/3.1/5.2/6.2/9.1 sec, 15 hits, 300%. Siegfried's own 900‰ hit
  dealt 180,088 where ARCDIM's 300‰ hit dealt 60,028 (same enemy, no crit).
- Inherited (Siegfried/ARCDIM): max HP 2,244,911/1,122,455, ATK 98,293/49,146, P.DEF 3,664/1,832,
  M.DEF 4,392/2,196, Crit 650/325, Crit DMG 500/250 (900/450 with advancement 2).
- Tower floor 101 (simulation, 300 sec, a boss that keeps running, 6 activations): 75 hits with
  advancement 0, 68 with 1, 82 with 2, out of 90. The chase costs one slash step in most
  activations, and once the spin or part of a step.
- 58 simulated campaign battles per advancement level (chapters 5-8) ended normally.
- Arena rules (Practice, `BattleType` Arena): the three buffs and icons for 12 sec, no ARCDIM; Auto
  fires the soul weapon by itself. League of Victory against a bot, with a throwaway 2 sec charge
  table in the test copy: the soul weapon fired (uses 6 -> 5), the three buffs came on, no ARCDIM.

### Liberation crash, Manage screen sword, Ether result (Prompt fix SW)

- **Liberation crash.** The liberation scene is Priscilla's `GetSoulWeapon` (SprkNodeTreeFallbacks).
  Its node 136 (`Battle/ModifyWeaponPrefix "Unique01"`) swaps her weapon for her soul weapon
  model. Siegfried's raid model has no such weapon variant: Unity logged `The file 'none' is
  corrupted!` and `[Position out of bounds!]` and the game closed, after the server had already
  saved the liberation (reproduced on PC 2026-12-19 with a pre-liberation scratch database). The
  fallback now drops node 136; the scene then plays to the SOUL WEAPON result. Kain's
  `SoulWeaponGetTop` was not involved (it stays and plays).
- **Manage Soul Weapon.** His row copied Priscilla's `ManageWeaponPosition` y 2.4, which suits a
  weapon pivoted mid-blade; his sword is pivoted at the hilt like Kasel's (mesh centre 0.64 m up
  the blade), so the hilt sat above the circle's centre. y is 1.45 (`79-soul-weapon-display.json`).
  Released weapons turn by a 7 sec Idle clip on a `Point001` node that his NPC sword lacks;
  `SprkWeaponSpin` turns `NPC.SiegfriedUnique` once per 7 sec about the vertical axis with a ±4%
  swell, wherever the model is shown.
- **Ether Enhancement result.** `SOULWEAPON_SIEGFRIED_REINFORCESUCCESS/FAIL` were Priscilla's trees
  and showed her weapon. They are now Kasel's (a hilt-pivoted sword at y 1.4) with
  `Object.KaselUnique` replaced by `NPC.SiegfriedUnique`. Verified on PC: Ether 0 -> 1, ATK
  4000 -> 4120, the result shows the Soul Sword of Serineu, turning.
