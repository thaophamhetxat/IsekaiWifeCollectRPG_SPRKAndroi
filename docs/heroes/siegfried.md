# Siegfried: the Technomagic raid boss as hero 103

Siegfried (`CREATURE_NAME_35910`, "Distorted Dawn", raid row 35910
`Raid.Tech.SiegFried`) becomes playable hero **103** `Hero.Siegfried`. Process
and tooling follow Maya ([maya.md](maya.md), [maya-art.md](maya-art.md),
[jit-tables.md](../jit-tables.md)).

Status: **Prompt 3B2** (unique weapon and treasures, perks T3/T5, battle portrait, S2 sweep,
S3 sound). Prompt 1: data frame, obtaining, hero screens. Prompt 2: battle visuals from the
boss pack. Prompt 3A: untainted costume, balance, recruit and transcendence scenes. Prompt 3B1:
balance root cause, inn. Later: idle pose on the hero screen, soul weapon, bot catalogue.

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
| Android | listed in `SprkAndroidBuild.cs` table update (version 2: Prompt 1, 3: Prompt 2, 4: Prompt 3A, 5: Prompt 3B1, 6: Prompt 3B2, which also ships `InventorySupport.json`, `StateTable`, `EquipItemTable`, `EquipOptionTable`, `WeaponUniqueSelectItemTable`, `SelectItemTable`) |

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

Perks: T3 S1 Light Down +1 s and P.DEF reduction +10 points (added to UT S1: 40% with UT 5 stars);
S1 Dark no forced crit (`SetSkill` on 10310 only), Crit DMG +150%; S2 Light +5 s for operations 1,
3, 4 and 5 (ATK, sweep, ATK Spd, UW curse); S2 Dark enables op 6; S3 Light final slash +100%;
S3 Dark +60% to rain and slash with one enemy left; S4 Light Penetration +100; S4 Dark Crit +250.
T5 copies Priscilla's 60004450/51 (states `60010351`, `60010351_2`).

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
- `build_tables.py` scans the UW/UT/perk IDs too; exceptions are only `SetSkill` in 60010311 on
  103xx skills and the permanent ally buffs of 60010351 (tests in `test_build_tables.py`).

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

`Battle/Portrait/Hero/Siegfried` (and `_3/_4/_5`, all costumes) showed the boss's square icon
with its background. `SprkPortraits.Battle_Siegfried.png` (301x323 like the heroes' battle
portraits, about 51% transparent) is the bust of `NguiAtlas.UI.Portrait.Boss3 / SiegFried` cut
out of its background (flood fill of the dark background from the edges, holes closed, 1 px
feather); `SprkImageRecovery` serves it to `UIBundleLoader` and `AssetTexture`.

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

