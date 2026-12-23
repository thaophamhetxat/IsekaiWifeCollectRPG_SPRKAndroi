# Prompt log

Nhật ký các prompt đã nghiệm thu trên nhánh `sqlite-offline` (mới nhất ở cuối). Hash commit
không ghi ở đây; xem `git log`.

## 2026-12-15 — Nút Ngủ màn hình trong trận (chạm 5 lần mở lại)

- Nút thứ ba sau AUTO / x2 trong trận PvE (FastContinue của Eclipse: nút thứ tư; hàng chỉ có
  AUTO của Raid / Chinh phạt: ngay sau AUTO). Ẩn ở PvP (Đấu trường, Solo, Honor, Guild Arena,
  Ordeal/Lucky Arena, luyện tập Arena), replay và trận không cho AUTO.
- Sprite `btn_sprk_sleep_off/on` 248×128 dựng từ khung `Btn_Continue_Off/On` + icon minimize /
  kiếm chéo (ảnh Sư Huynh gửi, đã tách nền trong suốt), ghép vào atlas override Battle4 bằng
  `client/scripts/build/bake_battle_sleep_sprites.py`; 18 sprite tốc độ và mọi pixel khác giữ nguyên.
- Nút là bản sao x2/Continue đã gỡ `OnClickFastSpeed`, `UISpriteSelector`, `SprkBattleSpeedButton`,
  hiệu ứng glow (`client/managed/SprkBattleSleep`).
- Ngủ giả: tự bật AUTO, giữ tốc độ, camera đen phủ toàn màn hình, độ sáng cửa sổ Android về thấp
  nhất, giữ màn hình không tự tắt (chỉ trong trận), chặn mọi chạm NGUI. Chạm 5 lần (mỗi lần ≤ 2 s)
  mở lại; trận kết thúc lúc ngủ vẫn đen tới khi mở. Back bị bỏ qua khi đang ngủ; ra Home/khóa
  máy tự mở lại và trả độ sáng.
- APK offline tự mang atlas Battle4 Android (`StreamingAssets/sprk/patch/` + `patch-assets.txt`);
  bootstrap chép đè đúng file đó vào thư mục Patch khi sha256 khác, không đụng DB/file khác.
- Nghiệm thu trên điện thoại qua APK `sprk-sleepbtn-20261215-1401.apk` (Drive).

## 2026-12-15 — Đồng bộ nút trái Phòng Nhà + Lễ đường với nút Cửa hàng

- Cột nút trái của Phòng Nhà (Phòng khách, Phòng ngủ, Phòng thay đồ, Tương tác, Đổi hero) và Lễ
  đường (Cầu hôn / Vào lễ đường / Tương tác, Danh sách bạn đời) dùng chính nút danh mục của Cửa
  hàng: prefab gốc `PayShopCategoryComponent`, atlas `PayShop`, khung nâu `Btn_PayShop_Meun_01`
  khi thường, xanh `Btn_PayShop_Meun_02` khi đang chọn; không icon, không ruy băng.
- Khung 440×92, ô chữ 300, chữ Default cỡ 28 màu be/trắng không viền như Cửa hàng; giữ vị trí
  cột (x=232) và khoảng cách 98. Gỡ script gốc và `OpenAnimationClass` để nút hiện ngay, đủ sáng;
  lớp hình nâng depth +20. `SprkInnWindow.MenuButton` / `Select` thay `Tint` / `Dim`.
- Giữ kiểu cũ: nút lớn Cầu hôn giữa màn, 2 nút lựa chọn trả lời, nút xác nhận bảng chọn hero.
- Không sửa atlas, không đăng asset version (sprite có sẵn trong bản gốc Windows + Android).
- Probe màn Login (`home-probe` "vietnamese" + "menu"): 9 nút đúng sprite, chữ dài nhất
  "Danh sách bạn đời" 239/300 ở cỡ 28 không co.
- APK `sprk-shopbtn-20261215-1518.apk` (Drive).

## 2026-12-15 — Bot thông minh Bước 2+3 (bộ nhớ, thư, khắc chế, tăng trưởng)

- Module mới `server/src/api/community/bot_mind.rs` (+ `bot_mind_tests.rs`): bot nhớ từng trận
  với người chơi (`extension_state` kind `bot_memory`, idx = người chơi) sau Đấu trường
  (`arena.rs complete_match`) và Solo (`solo.rs`).
- Thư bot: tối đa 2 thư/ngày cho mỗi người chơi, mỗi bot ≤ 1 thư/2 ngày, hết hạn 7 ngày, không
  quà, dừng khi có ≥ 4 thư bot chưa đọc. Lời thoại mục Rematch mới trong `BotDialogues.json`
  (sinh bằng `server/scripts/bots/build_bot_dialogues.py`).
- Khắc chế: bot mạnh/elite hoặc tính cách pvp_lover/hothead/trash_talker có thể đổi đội/tướng
  khắc chế người chơi (Solo: tướng ≥ 85% sức mạnh tướng mạnh nhất của bot). Dữ liệu lớp/hệ tướng
  `server/tables/HeroMeta.json` sinh từ BattleHero bằng `server/scripts/bots/build_hero_meta.py`.
- Tăng trưởng theo tính cách, đuổi kịp người chơi, có phanh; trần Elite (p+15).max(min(1.5p,70));
  `bots.rs` xoay đội chuẩn + đội khắc chế, vòng làm mới 60 s; `bot_life.rs` mở vài hàm cho
  bot_mind.
- Test: 50 test bot (`cargo test bot_`) đạt. Nghiệm thu trên điện thoại đạt.

## 2026-12-15 — Trang phục Frey 1 (Frey bãi biển bản mới, mã 9900207)

- Clone trang phục 207 (Cos17Summer, Frey bãi biển) thành 9900207, chỉ cho Frey: chép nguyên dòng
  207 ở server (`server/tables/HeroShopSupport.json`) và client (patch
  `client/tables/costumes/40-frey-beach-clone.json`), chỉ đổi CostumeIndex, ReqBuyGem = 1,
  Mileage = 0; giữ HeroIndex 2, nhóm Vacance, Body/WeaponPrefix Cos17Summer, đường dẫn ảnh,
  BonusGold 3, các cờ như bộ gốc. Đã dump dòng 207 bảng gốc client đối chiếu server trước khi viết.
- Tên `COSTUME_NAME_9900207`: tiếng Việt "Frey bãi biển (bản mới)", 9 ngôn ngữ còn lại "Beachside
  Frey (New)"; `COSTUME_OBTAIN_DESC_9900207` chép đúng mô tả của 207 từng ngôn ngữ
  (`41-frey-beach-clone-text.json`). Sinh lại CostumeTable.jit, 10 LocalizationAll_*.jit,
  SPRK-NativeData.json, SPRK-NativeLocalization.json bằng `build_tables.py`; `--check` đạt.
- APK offline tự mang bảng mới (`StreamingAssets/sprk/table-update/` + `table-update.txt`, dấu phiên
  bản bảng 1, khóa `table-update.lock` chặn build hạ phiên bản). Lần mở đầu sau cài đè,
  `SprkOfflineBoot` chỉ ghi đè đúng các file đó vào Patch/StandaloneWindows và
  `sprk-offline/tables/` khi bản APK mới hơn máy, sao lưu file cũ vào `sprk-offline/table-backups/`
  (giữ 2 bản), APK cũ không ghi đè ngược; lỗi ghi log `[SPRK-TABLES]`, không kẹt màn tải; không
  đụng DB, bản sao lưu hay file Patch khác.
- Test: `cargo test` heroes/tables/costume 64 test đạt.
- APK `sprk-frey-costume1-20261215-1713.apk` (Drive), ký cùng chứng chỉ, cài đè giữ data. Nghiệm
  thu trên điện thoại đạt (trang phục và sát thương OK).

## 2026-12-15 — Trang phục Frey 2 (bỏ váy quấn + cụm lá cho 9900207 bằng vá runtime)

- Vá runtime cho riêng trang phục 9900207 "Frey bãi biển (bản mới)" (cách C, hook theo
  CostumeIndex): không đổi bundle, BundlePack.bin, texture, bảng, BodyPrefix, TableUpdateVersion,
  BotCatalog hay DB.
- `client/managed/SprkAccessories/SprkCostumeMeshes.cs` (mới): khi CostumeIndex 9900207,
  Code Hero.Frey, BodyPrefix Cos17Summer, thay sharedMesh của renderer
  `Hero_Frey_Cos17Summer_Body` trên đúng bản model vừa tạo bằng một bản clone đã bỏ trong submesh
  Fabric: váy quấn (2 đảo, 344 tam giác) và cụm lá/nút hông trái (13 đảo, 328 tam giác). Đảo
  nhận diện theo vị trí (gộp đỉnh trùng ở đường nối UV); kiểm chứng cứng readable, 3924 đỉnh,
  3 submesh, đúng 344/2 + 328/13, sai thì không vá và ghi log `[SPRK-COSTUME]`. Quần bơi (đảo
  134), áo ngực, dây chuyền vàng (submesh Metal), hoa tóc, vũ khí giữ nguyên. Clone một lần cho
  mỗi mesh nguồn, xóa khi mesh nguồn bị hủy.
- `CreatureInstance.cs`: gọi `SprkCostumeMeshes.Apply` ngay sau `InstantiateModel` (model nhân vật
  không có pool: mỗi lần tạo là Instantiate mới, nên bộ gốc 207 và Frey bộ gốc cùng trận giữ mesh
  gốc). `CreatureStock.cs`: `IsEquals` coi 9900207 khác bộ khác để màn xem trước nạp lại.
- Khảo sát mesh thật ở Android Low/Mid/OriginalSpec và Windows: cùng một mesh, readable.
- Build: `python client/dev.py build` exit 0; `python client/android/dev.py build` exit 0.
- APK `sprk-frey-costume2-20261215-2027.apk` (Drive), ký cùng chứng chỉ, cài đè giữ data. Nghiệm
  thu trên điện thoại đạt, không lỗi.

## 2026-12-16 — Prompt 7 (nhẫn riêng từng vợ)

- Mỗi vợ cưới được (42 hero theo luật `allowed()` người trưởng thành, giữ nguyên) có nhẫn riêng
  "Vật định tình <tên>" (9910000+hero). Catalog duy nhất
  `client/managed/SprkImageRecovery/SprkWeddingRings.csv` (từ BANG_GAN_TEN_NHAN.csv): 32 vợ có
  icon riêng `SprkIcons.Item.SPRK_RING_<hero>.png` (PNG 124x124 dùng nguyên byte), 10 vợ (gồm
  Seria) dùng icon dự phòng SPRK_WEDDING_RING. Thêm icon sau này = 1 dòng CSV + 1 PNG.
  18 nhân vật trong bộ icon không cưới được (dưới 18 tuổi, chiều cao, không phải nữ) không mở.
- Dòng hiệu ứng thứ 3: giảm sát thương nhận từ chính vợ đó ở phe địch, Lv1 1,0% → Lv50 8,4%
  theo công thức cũ, chỉ PvE. Runtime mới `SprkModDamageFromWife` (OperationType thêm cuối enum):
  giảm đòn thường/chí mạng/DoT/phản đòn và đòn vật triệu hồi (tính cho người triệu hồi), không
  giảm DerivedDamage. Nhận diện vợ phía địch qua Index, ModelCode `Hero.<Code>` và bảng tay
  `SprkWeddingRingVariants.csv` (19 dòng; Frey sa ngã là hero 85 riêng; 50064-66 Ophelia không tính).
- Lễ đường: cảnh nhẫn hiện ảnh nhẫn đúng vợ, sau đó BaseRewardPopup tiêu đề tên nhẫn; đóng popup
  mới về Orvel. `UIHelper.GetItemIconPath` lấy icon theo catalog.
- Server: cờ `RingGiven` ghi khi kết hôn; `backfill_rings` lúc khởi động bù lặng lẽ đúng 1 nhẫn
  cho vợ cũ chưa có, có cờ chống chạy lại; vợ đã có nhẫn (Seria 9910055 Lv2) giữ nguyên chỉ số.
- Test: `cargo test` wedding 24/24 (5 test mới); `python client/dev.py build` exit 0; probe
  ring-battle, ring-awaken, chapel-card PASS; bước bù chạy thử trên bản sao DB.
- `libkr_server.so` build lại bản release; APK `sprk-wiferings-20261216-0547.apk` (Drive), build
  exit 0, ký cùng chứng chỉ, cài đè giữ data. Lúc build adb không thấy máy nên chưa sao lưu DB mới.

## 2026-12-16 — Prompt Siegfried 1 (khung dữ liệu hero ID 103, nhận hero và xem model)

- Siegfried (boss raid Technomagic) thành hero 103 `Hero.Siegfried`, model dạng Corrupted
  (`Monster.SiegFried.Corrupted`, chỉ có Star0; game tự chọn sao gần nhất nên không cần hook).
  Warrior / Physical / Forward, 3 sao, perk T1/T2 Warrior. Patch ở `client/tables/siegfried/`:
  CreatureTable, SkillTable (khung 3 skill + nội tại 10300-10345, sách I-III kiểu Priscilla),
  ItemTable `HERO_SIEGFRIED`, 3 costume mặc định 10303-10305, HeroProfile, ClientCreature,
  HeroAnimationView, 10 dòng voice `Voice.Hero.Siegfried.*`; text Việt + Anh, ngôn ngữ khác
  chép bản Anh. Tài liệu `docs/heroes/siegfried.md`.
- Hook H1 `SprkHeroStatAliases` (103 -> Priscilla 44): CreatureStarGradeStatTable không đóng gói
  lại được bằng JitTables, hero thiếu dòng chỉ số thì mượn của peer. Probe chạy đúng code game
  trên bảng thật: 3/4/5 sao đều khác 0 và bằng Priscilla.
- Portrait/icon/skill icon mượn sprite boss qua `SprkAtlasAliases`.
- Server: HeroShopSupport (Heroes/Items/Costumes 103), ItemRewardMetadata, ItemCodeToIndex; mua ở
  Cửa hàng Đặc biệt 6.000 ruby + 600 mileage, 3 sao. Không migration, không Inn/gacha/selector.
  Test mới `siegfried_is_sold_in_the_special_shop_with_default_costumes`; cargo test toàn bộ
  1003 đạt, 0 lỗi.
- APK mang bảng mới qua table-update v2 (thêm 7 bảng .jit + 2 file server). `build_tables.py`
  và `--check` exit 0; `python client/android/dev.py build` exit 0.
- APK `sprk-siegfried1-20261216-0731.apk` (Drive), cài đè giữ data. Nghiệm thu trên điện thoại
  đạt (kèm Prompt 7). Chưa có NodeTree nên chưa có phim nhận hero và hiệu ứng khi đánh: để Prompt 2.

## 2026-12-16 — Prompt Siegfried 2 (alias NodeTree, hiệu ứng trận, âm thanh, clip, cân bằng)

- Alias pack NodeTree dùng lại được `SprkNodeTreeAliases` (hook `PackLoad.IsExists/Open/LoadPack`, chỉ chạy
  khi pack hero không có file): `Raid/Tech/SiegFried` -> `Hero/Siegfried`, danh sách trắng 7 tree
  (10300, 10310 + op1, 10320 + op1, 10330 + op1), đổi tên tree + `SkillIndex`/`OperationNo`, loại node
  `CreatureScale`/`WriteToExternal`, bỏ 3591001/002/032, ChildRoot, BossIntro, CH10_27; S3 co x0,6 = 6720 ms.
  Priscilla: pack 28 tree giống hệt trước/sau hook (dump so sánh, 0 khác biệt).
- Alias âm thanh `SprkSoundAliases`: âm hiệu ứng boss theo nhịp skill mới, voice boss thay bằng
  `Voice.Hero.Siegfried.Casting1/2/3` (mặc định/kr/jp), `Victory.Hero.Siegfried` -> Victory1.
  Alias clip `SprkMotionAliases` (model Monster.SiegFried.Corrupted): Victory->Advant, Lose->Down,
  Looting->Astand, Dash->Run, Idle->Astand. Không thêm phim GetNewHero (để Prompt 3).
- Cân bằng theo bảng mục 6 Việc 0; `OnAttack` bắn theo từng lần gây sát thương (StatController.DamageEvent)
  nên nội tại 10344 = 35 Mana/hit. `build_tables.py` chặn op boss trong bộ 103xx (+ test). TableUpdateVersion 3.
- Test PC (DB nháp, chapter 1): log alias/âm/clip qua `SPRK_NODETREE_DUMP`; S3 đúng hướng khi đứng đội trái.
  Đo DPS solo cấp 20 màn boss: Siegfried khoảng 46% Priscilla (~3,4k vs ~7,5k); giữ nguyên số cân bằng,
  chỉnh sau ở Prompt 3 nếu cần.
- `cargo test heroes` 78/78; `build_tables.py --check` 0; `client/dev.py build` 0; Android build exit 0, APK
  `sprk-siegfried2-20261216-1044.apk` (Drive, md5 khớp). Nghiệm thu trên điện thoại đạt: hiệu ứng đánh
  thường/S1/S2/S3, voice, màn thắng OK.

## 2026-12-16 — Prompt Siegfried 3A (trang phục NPC 10306, GetNewHero/Transcendence, cân bằng Gói 2)

- Trang phục **10306** "Vị vua cuối cùng (Chưa sa ngã)" (dạng NPC `Creature.NPC.Siegfried`): 3.000 ruby + 300
  mileage, mọi sao. `SprkModelVariants` (gọi từ `BuilderContainer.Get`) thêm model NPC + kiếm Star4 vào catalogue
  model raid, `ModelData.SprkSetLists`/`LazyLoadList.SetValue` cho model thêm danh sách clip/facial riêng (43 clip,
  30 của NPC). Không đóng gói lại bundle. Server `HeroShopSupport.json` `Costumes.10306` + test
  `siegfried_untainted_costume_is_sold_equipped_and_matches_the_client_row`.
- Phim nhận hero / siêu việt: `SprkNodeTreeFallbacks` chép `GetNewHero` và `Transcendence` của donor Theo vào
  `Hero/Siegfried` (bỏ chữ tên + flare + aura của Theo); `SprkSoundAliases` dựng `Get.Siegfried`/
  `Transcendence.Siegfried` với voice Siegfried; `SprkMotionAliases` Get/Transcendence -> `Advant`.
- Cân bằng Gói 2: S1 luôn chí mạng, đánh thường 3 x 90% ATK, S3 co x0,45 (5.040 ms), mưa kiếm 10 x (50% ATK + 112),
  nhát chém cuối 300% ATK + 680. Đo PC (màn 1-20, solo cấp 20 5 sao, AUTO): Priscilla TB 7.956 DPS, Siegfried
  Gói 2 TB 5.118 = **khoảng 64%**, **chưa đạt mục tiêu 75-85%**; giữ nguyên Gói 2, chưa nâng số tiếp. Cùng mục tiêu,
  mỗi % ATK của Siegfried yếu hơn Priscilla khoảng 2,5 lần dù ATK gần bằng (1.848/1.768): nguyên nhân chưa rõ,
  **còn điều tra ở prompt sau**. Thêm `SprkDamageLog` (bật bằng `SPRK_DAMAGE_LOG=<file>`) để đo.
- Bảng qua table-update v4 (`TableUpdateVersion` 4). Tài liệu `docs/heroes/siegfried.md`.
- APK `sprk-siegfried3a-20261216-1312.apk`; build exit 0. Nghiệm thu trên điện thoại **tạm thời OK**.
  Prompt 3B tiếp theo: Inn, perk T3/T5, UW/UT.

## 2026-12-16 — Prompt Siegfried 3B1 (Inn, cân bằng S4 ModPower 73, table v5)

- Nguyên nhân yếu 2,5x (từ 3A): phần cộng phẳng của operation tăng theo cấp (x12,26 ở cấp 20 5 sao); Priscilla có
  S4 `ModPower 111 [5,111]` = +1.360 ATK cả trận, Siegfried không có. Sửa: S4 10340 thêm operation 3 `ModPower 73`,
  `OperationValueFactor3 [5,73]` (+895 ATK ở cấp 20 5 sao), mô tả S4 "+73 ATK (tăng theo cấp)"; số Gói 2 giữ nguyên,
  sách S4 vẫn chỉ tăng Đỡ và Xuyên giáp. Thử v56 trước: DPS span 74%, thua 6/6 màn 1-20.
- Đo PC (màn 1-20, solo cấp 20 5 sao, AUTO, DB nháp, đặt lại cấp 20 trước mỗi trận vì thắng trận được EXP lên cấp):
  Siegfried v73 span 5.904 / pha boss 6.220, **thắng 6/6**; Priscilla cấp 20 (10 lượt) span 7.778 / pha boss 7.465.
  **DPS pha boss 83,3% Priscilla** (span 75,9%: bị chặn trần vì sát thương dư vào quái sắp chết). Chi tiết trong
  `docs/heroes/siegfried.md` mục "Measuring (Prompt 3B1)".
- Inn: server thêm 103 vào `get_available_inn_hero_indices`, `HeroInnRecruitment.json` `"103": 1200`, test
  `inn_offers_recruits_siegfried_once_and_keeps_his_closeness` (chiêu mộ 1 lần, chặn trùng `AlreadyRecruited`/
  `AlreadyHave`, điểm thân hữu giữ sau khi sở hữu). Client `80-inn.json` (HeroFriendlyTable theo số của Priscilla),
  `81-inn-actions.json` (chào Aff1 + Stop, trò chuyện Dialogue1-3 + Stop, quà Think1 + Hug3), 14 câu thoại Việt/Anh.
  Lệch sẵn có: server thu phí quà 40.000/25.000 vàng cho mọi hero.
- Sửa comment `TableUpdateVersion` 4 thành "auto 3x90%"; bảng qua table-update v5 (thêm HeroFriendlyTable,
  HeroFriendlyActionTable, HeroInnRecruitment.json). Chốt thiết kế 3B2 (UW/UT/perk) ghi trong docs.
- `build_tables.py` + `--check` 0, chặn op boss đạt; `cargo test` heroes 58/58 (cả bộ 1005 + 3 đạt). APK
  `sprk-siegfried3b1-20261216-2119.apk` (Drive, md5 khớp). Nghiệm thu trên điện thoại **đạt**.

## 2026-12-17 — Prompt Siegfried 3B2 (UW/UT, perk T3/T5, chân dung trận, S2 quét, tiếng S3, sửa nâng sao; table v7)

- Vũ khí riêng 1103 "Kiếm của Vị vua cuối cùng" và 4 báu vật riêng 101103-104103 (S3/S2/S1/S4), option
  11103-15103, perk T3 60010310-41 và T5 60010350/51 theo số Sư Huynh chốt (chi tiết trong
  `docs/heroes/siegfried.md`). Thêm vào 25 hộp chọn đồ riêng + 6 dòng GACHA `SelectItemTable`, khớp server
  `InventorySupport.json`. Icon từ PNG của Sư Huynh (`SprkIcons.Item.*`), icon perk ghép bằng
  `client/tools/PerkIcons/make_perk_icons.py`; không đổi asset version.
- S2 quét: 10301 (vòng 6,5 m, mẫu 3591001 của boss) bật trong thời gian buff; `NShared/SprkBaseAttackVariants`
  cho `SkillController.FireAutoSkill` bắn như đánh thường; 10346 cộng Mana mỗi nhát.
- Chân dung trận `SprkPortraits.Battle_Siegfried.png` (tách nền ảnh boss). Tiếng S3: cắt mưa kiếm ở 5,04 s,
  fade 0,6 s (`SprkSoundAliases.ClipShapes`, `ClipInstance`, `AudioManager`).
- Sửa sau lần nghiệm thu đầu: nâng sao 3→4→5 và siêu việt (báo "không có internet" = thiếu dòng `Awake` 103):
  thêm HeroAwake, vật phẩm 10314/10315 và 15901-15905, chương thử thách 10103 + boss 9103/9104; đồ riêng lên cấp
  theo hero (`ExtensionSupport.json` `EquipItem`); UW Xuyên giáp/Chí mạng thành chỉ số hero
  (`NShared/SprkUniqueGearStats`, `StatCalculator`). `JitTables` khóa struct (`CampaignWaveKey2`).
- Test server mới: `siegfried_awakens_from_three_to_five_stars_and_transcends_through_his_trial`,
  `siegfried_unique_gear_levels_with_his_hero_like_other_unique_gear`, gear selectors, perks.
- Đo (chưa đổi số): nền 78,3% span / 88,5% boss so với Priscilla; full đồ 152% span.
- Bảng qua table-update v7. APK `sprk-siegfried3b2fix-20261217-0526.apk` (md5 808c4d20…). Nghiệm thu trên
  điện thoại **đạt**.

## 2026-12-17 — Prompt Siegfried trang phục sao (4 sao Hắc Vương đỏ đen, 5 sao Ngọc Vương mặt sạch; table v8)

- Trang phục sao miễn phí khi đạt sao (cách B): **10307** "Hắc Vương / The Black King" (`HeroStar` 4) và
  **10308** "Ngọc Vương / The Emerald King" (`HeroStar` 5), `IsDefault` + `NeedAwaken`, prefix
  `BlackKing`/`EmeraldKing`; 10303-10306 giữ nguyên (dòng mới xếp sau nên trang phục mặc định theo sao vẫn là
  Corrupted). Server `HeroShopSupport.json` + test `siegfried_star_costumes_need_their_star_and_match_the_client_rows`
  (3 sao không mặc được, 4 sao chỉ Hắc Vương, 5 sao cả hai, không bán). Thêm `COSTUME_OBTAIN_DESC_10303-10308`
  (10304/10305 trước đó hiện khóa thô).
- Model: `SprkModelVariants` thêm model raid + kiếm `Weapon1` dưới prefix mới (kèm clip `Calm` của NPC);
  `SprkAccessories/SprkCostumeTextures` thay texture theo từng instance (`CreatureInstance`, `WeaponInstance`) bằng
  PNG nhúng DLL, không repack bundle, không asset version. Texture sinh bằng
  `client/tools/SiegfriedArt/recolor_siegfried.py` (tách theo mặt nạ UV submesh, đảo UV áo choàng, sắc độ; mặt sạch
  chép từ NPC vì UV mặt trùng 100%).
- Idle màn Thông tin anh hùng (`Hero3DViewPanel`, chỉ hero 103): Corrupted `Stop`, NPC và hai bộ sao `Calm`, mức nạp
  `IncludeFacial` để có clip cảm xúc; đổi trang phục chọn lại clip; hai mức zoom giữ camera.
- Áo choàng: xương áo choàng gắn xương đòn nên clip giơ kiếm làm áo choàng văng ra trước ngực.
  `SprkAccessories/SprkCapeKeeper` giữ gốc áo choàng theo `Bip001 Spine2` (rig NPC luôn, rig raid khi chạy `Calm`),
  ảnh trước/sau ở màn Thông tin anh hùng và trong trận (`SPRK_CAPE_KEEPER=0` cho automation).
- Avatar 4 dạng dựng từ model trong game (`SprkSiegfriedPortraitBake` + `client/tools/SiegfriedArt/make_portraits.py`):
  biểu tượng 124, thẻ 256x632, chân dung trận 301x323; đường ảnh riêng cho 10306-10308 qua `SprkImageRecovery`.
  Đổi đúng ở danh sách, đội hình, Thông tin anh hùng, phòng thay đồ, trận. VFX vệt kiếm để prompt sau.
- `build_tables` + `--check` 0, test_build_tables 6/6, cargo Siegfried 8/8, costume 20/20, shop 28/28. APK
  `sprk-siegfried-starcos-20261217-1101.apk` (md5 f7d1fded…). Nghiệm thu trên điện thoại **đạt**.

## 2026-12-17 — Prompt hao pin Nhịp 2 (C: nút ngủ hạ FPS + tắt camera; E: giảm log)

- Việc 0 (chỉ đọc): 20%/10 phút mà máy không nóng ≈ 22 W, không khớp tiêu thụ thật → nghi pin/gauge sụt áp là
  chính; game góp tải vì FPS `Auto` = tần số quét tối đa (120 Hz) và màn không tự tắt (B, D chưa duyệt). Không có
  log/polling mới ghi liên tục trong các commit 12-12 → 12-17.
- C: `SprkBattleSleep` khi màn đen tắt mọi camera (3D + NGUI) trừ camera đen, kể cả camera cảnh mới khi hết trận/trận
  lặp; hạ `targetFrameRate` (VSync 0); khi thức trả đúng FPS, VSync và đúng các camera đã tắt. Đếm cả chạm kết thúc
  mà không thấy pha Began (FPS thấp), bỏ qua ngón vừa bấm nút ngủ. FPS khi tối màn **30** (không phải 15): đo PC
  ải 1-20 AUTO x2, không ngủ 25,3 s, 30 fps 25,2 s, 20 fps 26,7 s (+5,5%), 15 fps 27,2 s (+7,6%); thời gian game
  luôn đúng 1×/2×; GPU 3D ~64% → ~32% (30 fps) / ~27% (15 fps). x1: 44,4 s cả hai. 5 cú bấm thật đánh thức đạt.
  Automation `battle-sleep-probe` (text `wake`, `dark-fps=N`).
- E: vòng đo FPS bootstrap chỉ chạy khi `debug:probes`; server nhúng (`start_server`) log mặc định `warn`
  (bản PC giữ `info,tower_http=debug`), test `log_filter_tests` 2/2; cargo lib 1011/1012 (websocket lỗi 1 lần khi
  máy bận build Unity, chạy lại riêng đạt).
- `libkr_server.so` build lại (bản trong APK trước là 12-16 05:35) nên APK mang thêm dòng `hero_inn.rs` Siegfried
  103 của 3B1. APK `sprk-battery-20261217-1351.apk` (md5 4f501b63…), cùng chứng chỉ. Chưa đo pin trên máy (không
  cắm adb). Commit theo yêu cầu anh, nghiệm thu điện thoại chưa báo.

## 2026-12-17 — Prompt Siegfried SW (Soul Weapon hero 103)

- Việc 0 (chỉ đọc): "Phòng thử thách" là Room of Ordeals; không hero nào nhận SW qua đó (chapter thử thách chỉ có
  dungeon thức tỉnh 1-5 và siêu việt 10-14). Server từ chối giải phóng UW 1103 vì thiếu `SoulWeaponUpgradePrice`
  (`ItemDataNotFound`); popup "Vào Ngục tối" chưa có log, không phải do SW (ghi cách đọc logcat trong tài liệu).
- Duyệt: nhận SW như hero thường (đá linh hồn + Unleash, Đền Thần Vương 65-11). "Hồn kiếm Serineu" / "Soul Sword of
  Serineu": sạc 20 s, 6 lượt, bản thân +40% ATK +200 ATK Spd 12 s; đột phá 1 +4 s và sạc 17 s; đột phá 2 +40% Crit
  DMG. Không hồi sinh/miễn CC/phong ấn. Kiểm cấm op boss quét 93010300-19, ngoại lệ hẹp chỉ mẫu sạc gốc 93010310.
- Client: kỹ năng/state/`SoulWeaponSkillTable`/giá/đá 111103 (rương chọn tất cả + Chiến binh + gacha)/creature trưng bày
  901103 (`NPC.SiegfriedUnique`, kiếm của chính anh) và 911103/`SoulWeaponNodeTreeTable`; `SoulWeaponBasicSkillIndex`
  93010300 ở dòng hero (thiếu thì trong trận không có SW); icon đá ghép từ khung đá Chiến binh + kiếm UW + mặt
  (`make_soulstone_icon.py`); cảnh giải phóng/cường hóa mượn Priscilla; alias động tác SoulWeaponGet/GetLoop/Skill1.
- Server: `ExtensionSupport` giá, `HeroShopSupport` item + `Heroes.103`, `InventorySupport` item/rương chọn/BreakRewards,
  mã item và metadata; Khôi phục đá linh hồn tự lấy đá mới. Test 2 mới; cargo cả bộ 1014 đạt, siegfried/soul/maya 37.
- `build_tables` + `--check` 0, test_build_tables 7/7, table v9. PC DB nháp (sao lưu `kingsraid-before-sw.db`): giải
  phóng, Quản lý, đột phá 1→2, thoát vào lại còn Grade 2; mô phỏng trận (bảng tạm sạc ngắn) SW kích hoạt, ATK +40%,
  Grade 2 thêm Crit DMG. Lỗi đã biết: icon kỹ năng màn Quản lý là đĩa xám. VFX vệt kiếm để prompt sau.
- APK `sprk-siegfried-sw-20261217-1913.apk` (md5 9511ca31…), cùng chứng chỉ. Commit theo yêu cầu anh, nghiệm thu
  điện thoại chưa báo.

## 2026-12-18 — Prompt Siegfried icon buff S2

- Thêm state `10320_1` với icon S2 và gắn vào hiệu ứng buff 10 giây của kỹ năng, để icon hiển thị thời gian đếm ngược; cập nhật SkillTable, StateTable và metadata tương ứng.
- Sư Huynh nghiệm thu icon buff S2 đếm ngược trên điện thoại: đạt. Checksum hai bảng khớp metadata; chưa chạy được `build_tables.py --check` do môi trường không tìm thấy `gh` để lấy baseline.

## 2026-12-19 — Prompt Siegfried perk (5 perk hero 103)

- Thay hẳn 5 perk: S1 Bóng tối (trong buff S2: S1 +50%, vùng đánh và hiệu ứng 1,5 lần), S3 Bóng tối (miễn sát
  thương khi cast), T5 Bóng tối (mỗi hit thường +1 tầng tối đa 100, +0,5%/tầng, tốn 0,02% HP tối đa, không dưới
  1 HP; icon chỉ hiện số tầng), S3 Ánh sáng (đòn cuối +100%, choáng 2 s), S4 Ánh sáng (đánh thường xuyên khiên).
- Code chung: 2 operation mới thêm cuối enum, `DamageFlag` 2 cờ, `HpShield` bỏ qua hit có `IgnoreShield`.
  `build_tables` + `--check` 0, test_build_tables 7/7, build client 0 lỗi. Không chạy cargo test (không sửa server).
- Test PC (màn 1-20): T5 đủ 100 tầng và dừng trừ HP; S4 đánh thường xuyên khiên thử, S3 bị chặn; Priscilla bị
  khiên chặn như cũ; S1 bật tắt khớp S2; S3 miễn nhiễm 5 s; S3 Ánh sáng địch dính Stun. Chưa đo: thời lượng
  choáng 2 s, boss kháng choáng, so ảnh hiệu ứng S1 1,5 lần. T5 cộng cả lên hero địch trong Arena.
- Commit theo yêu cầu anh trước khi nghiệm thu điện thoại; chưa build APK.

## 2026-12-19 — Prompt Siegfried SW kiem nang cap (Ngục/Thần Vương, vé đá SW, áo choàng vòng 2, Idle)

- Ngục tối/Thử thách Thần Vương báo "Ngục tối không tồn tại": server thiếu dòng `BattleHero` 103 nên luật đội
  hình trả `DungeonNotFound`. Thêm dòng (Chiến binh, vật lý) + test mọi hero trong danh mục phải có dòng này.
- Vé chọn đá SW mua/chế thiếu đá Siegfried: cửa sổ đọc `WeaponUniqueSelectItemTable`; thêm 111103 vào vé
  5001/5011/5044/5046, khớp pool server + test so client/server. Số liệu SW không đổi.
- Áo choàng NPC 10306 vòng 2 (Astand/Chuẩn bị chiến đấu): giữ cong clip, rủ 7°/đốt theo trọng lực, đầu đốt cách
  mặt phẳng lưng tối thiểu 10 cm, chặn loe hem trái 0,3, lắc 7° 0,6 Hz; Calm giữ như vòng 1. Đo PC: 42→26° thay
  vì tấm phẳng 48-54°, tay trái 34 cm không đổi; Corrupted/Hắc Vương/Ngọc Vương không đổi.
- Idle: thêm mục Idle ("Wait") đầu danh sách Hoạt ảnh; ngoài trận Idle chạy Calm (NPC/sao) hoặc Stop (raid),
  trong trận giữ Astand. PC: Wait đúng 4 dạng, màn phần thưởng sau trận Calm, trong trận Astand.
- Icon đĩa xám màn Quản lý SW: chưa sửa; đo được không phải grayscale, nghi shader khung tròn, cần prompt riêng.
- TableUpdateVersion 12. `build_tables --check` 0, test_build_tables đạt, cargo 3 test đạt. APK
  `sprk-siegfried-sw-cape-idle-20261219-0837.apk` (md5 a4c3295f…). Commit theo yêu cầu anh.

## 2026-12-19 — Prompt Siegfried chân dung tay vẽ (biểu tượng 124 + thẻ 256x632, 4 dạng)

- Biểu tượng 124x124 và thẻ hero 256x632 của 4 dạng (Corrupted, NPC, Hắc Vương, Ngọc Vương) thay bằng tranh tay
  vẽ của anh (`assets/heros/Siegfried/portrait_*`), chép nguyên file, không cắt/đổi cỡ (md5 khớp nguồn).
  Chân dung trận 301x323 vẫn là ảnh dựng từ model; `make_portraits.py` không còn sinh biểu tượng/thẻ.
- `client/dev.py build` 73 assembly 0 lỗi. Thư mục tranh gốc `assets/` không commit.
- Chưa nghiệm thu riêng trên điện thoại. Commit theo yêu cầu anh khi dọn hàng đợi trước Landing Loading.

## 2026-12-19 — Prompt Landing Loading (landing hiện ngay, thanh tím sát đáy, bỏ Guest/Logout/Social Login)

- Bootstrap Android tách 2 phần: Prepare (giải nén lần đầu, đồng bộ đường dẫn, ghi asset/bảng mang theo APK)
  chạy trước khi nạp game; DB (copy lần đầu, sao lưu/khôi phục, vé) + `start_server` chạy nền song song với
  nạp code game và landing. Trạng thái sang game qua AppDomain `SPRK_BOOT_PHASE` (db → server → ready | failed),
  Thử lại qua `SPRK_BOOT_RETRY` (không tạo server/DB trùng), mốc thời gian `mark:` vào `sprk-probe.txt`.
  Bỏ màn tối spinner ở lần mở thường; đoạn nạp code/content trước scene Login vẫn là màn đen ngắn.
- Game: `SprkBootProgress` dùng dòng chữ `LoginBackground` + thanh tím `LoginPatchDownloader` sẵn có;
  "Đang khởi động cơ sở dữ liệu / máy chủ nội bộ / chuẩn bị đăng nhập", thanh chỉ tiến trong đoạn của giai
  đoạn, đầy rồi ẩn ở TAP TO PLAY. `StateBase_QueryHost` chờ server; lỗi hiện "Khởi động thất bại. Chạm để thử
  lại." Cài đặt khóa tới khi DB xong. `SPRK_BOOT_SIMULATE` mô phỏng giai đoạn trên PC.
- Bỏ hẳn dòng `@GUEST_LOGIN_MESSAGE`, nút `@OPTION_MEMBER_LOGOUT`, dòng "Social Login — Guest"; Cài đặt giữ
  hàng cũ để Giới thiệu/Cài đặt cùng hàng trên Nickname. Probe automation `landing-probe` (profile landing-*).
- `client/dev.py build` 0 lỗi; test PC qua automation (giai đoạn, lỗi + thử lại, trước/sau bỏ 3 mục).
  APK `sprk-landing-loading-20261219-1017.apk` (md5 52f97a58…). Anh nghiệm thu điện thoại đạt.

## 2026-12-19 — Prompt fix SW Siegfried (ARCDIM, crash giải phóng SW, vị trí kiếm, kết quả Ether)

- Kích hoạt Soul Sword of Serineu triệu hồi ARCDIM Cross Zeta (creature 25103, skill 2510300/02/04): dịch tới
  cạnh boss gần nhất, đánh 1 đòn 300% ATK của Siegfried, tính damage vào dòng của Siegfried; không triệu hồi ở PvP.
- Sửa crash khi giải phóng SW (bỏ node 136 trong `GetSoulWeapon`), đặt lại kiếm ở màn Quản lý (y 1.45, xoay
  bằng `SprkWeaponSpin`), màn kết quả Ether hiện đúng kiếm của Siegfried.
- `client/dev.py build` 0 lỗi, `build_tables.py --check` 0, 8 test bảng đạt. Chưa nghiệm thu trên điện thoại.
- Lưu ý: `SkillTable.jit` dựng lúc 16:42 thiếu operation của perk 60010340/60010352; đã sinh lại trước khi
  commit. APK dựng 17:27 còn bảng cũ: cần tăng `TableUpdateVersion` lên 15 và build APK mới.
- Build lại APK `sprk-arcdim-v15-20261219-1916.apk` (TableUpdateVersion 15). Test trên máy test (tài khoản giả):
  ARCDIM triệu hồi, nhảy tới boss và ra đòn; sát thương riêng chưa tách được khỏi dòng Siegfried. Bấm SW ngay
  khi boss vừa ra thì đòn rơi vào lúc boss miễn sát thương. Chờ Sư Huynh nghiệm thu trên máy chính.

## 2026-12-20 — Tháp Thử Thách tầng 81–100

- 20 tầng mới, mỗi trận 5 phút (tầng 1–80 giữ 90+30 giây). Nguồn duy nhất
  `server/scripts/tables/build_tower_floors.py` (boss, đường cong, thưởng) → `client/tables/tower/` + bảng server.
  92/97/98 đổi thành Gushak/Maviel/Nordik (Thorpe, Kallax, Fallen Frey cần nhiều đội); 99 là bản ARCDIM Delta
  (910002) bỏ khóa máu; boss gốc ở raid/Guild không đổi. HP nhân 3 so với đường cong duyệt.
- Thưởng hằng tháng: vàng ×3, ruby như duyệt. Đá cường hóa (85), vé đá linh hồn (90), vé bảo vật/vũ khí 3 sao
  (95, 100) chỉ nhận một lần mỗi tài khoản. Trần vé tháp và quét tầng lên 100.
- Sửa `JitTables` (dựng lại `RewardTable` không mất vật phẩm, thêm `CreatureStarGradeStatTable`); ô thưởng
  hiện vàng/ruby ở tầng 81+; ảnh boss tầng 83/88/100; tên Kerberen/Sithrael/Thorpe. TableUpdateVersion 16.
- `build_tables.py --check` 0; `cargo test` 1017 + 3 đạt, 20 bỏ qua. PC: chạy trận không giao diện đủ tầng
  81–100; trên giao diện mới đánh tầng 81. Đội tối đa đánh auto không qua được tầng 80 (216 đội hình).
- APK `sprk-tower100-20261220-0128.apk` (md5 f8463798…). Commit theo yêu cầu anh; chưa ghi nhận nghiệm thu máy.

## 2026-12-20 — Tháp 81–100: đội 4+2, 1 ruby, background theo tầng

- Tầng 81+: đội chính 4 (tự điều khiển) + đội phụ 2 (tự đánh), 2 ô còn lại khóa xích; đội lưu riêng với tầng 1–80.
  Vào trận/quét tốn 1 ruby, không tốn vé tháp, không x2 vật phẩm. Tầng 1–80 giữ nguyên.
- Nền màn Tháp: tầng 81–99 Tower Strike, tầng 100 Huyết Nguyệt (`SprkTowerFloors`, phủ lớp mới, không ghi đè atlas).
- Sửa `IsEnoughStamina` chưa tính ruby (báo không đủ tiền khi vào tầng 81). TableUpdateVersion 17.
- `client/dev.py build` 0 lỗi, `build_tables.py --check` 0; `cargo test` 1017 đạt, 20 bỏ qua, 1 test chat websocket
  hỏng khi chạy cả bộ, đạt khi chạy riêng. PC (DB nháp): xem tầng 80/81/100, đánh tầng 81, Retry trừ đúng 1 ruby.
  Chưa thử trên giao diện: quét tầng 81+, đánh liên tiếp 80→81, preset 6 hero.
- APK `sprk-tower100-doi6-20261220-0500.apk` (md5 f2000877…). Commit theo yêu cầu anh; chưa ghi nhận nghiệm thu máy.

## 2026-12-20 — Tháp 81–100: sửa quà

- Quà lớn (lần qua đầu mỗi tháng): 500 ruby (mốc 85/90/95/100: 1.000), vàng 1.000.000 tăng 4% mỗi tầng,
  thẻ chọn UW/UT 1 sao 700134 (mốc: 3 sao 700099), tầng 90/100 thêm Ether rực rỡ ×50, mỗi tầng rơi 1–5
  Đột phá thạch (43090) và 1–5 Tiềm năng thạch (43091). Bỏ toàn bộ quà cũ, kể cả lớp một lần mỗi tài khoản.
- Đánh lại/quét lại trong tháng: vàng 1.800–3.000 và mảnh cổ vật 10–12 tăng dần, không rơi đá.
- Cờ `tower_month` theo tầng và tháng: reset tháp trả phí không cho nhận lại quà lớn. Quét đầu tháng vẫn nhận đủ.
- Hai đá `NotForSale`, chưa có hệ dùng đá. TableUpdateVersion 18.
- `client/dev.py build` đạt, `build_tables.py --check` 0; `cargo test` 1019 đạt, 20 bỏ qua, 1 test bot chat
  hỏng khi chạy cả bộ (bộ test chạy lâu nên sang mốc giờ game mới), đạt khi chạy riêng. Test DB nháp đủ ca thưởng,
  quét, reset, sang tháng, mở hai thẻ, bán đá. Chưa xem túi/popup hai đá trên giao diện.
- APK `sprk-towerreward-v18-20261220-1131.apk` (md5 672af8e4…). Commit theo yêu cầu anh trước nghiệm thu máy.
  Việc bù tầng 81 (hạ CompletedFloor 81→80 trên máy chính) chờ nghiệm thu APK.

## 2026-12-20 — Siêu Việt 6–9, cấp tới 999, lọ EXP xanh

- Trên Siêu Việt 5 thêm 4 bậc (lưu `heroes.ascend` 1–4, migration 0019 / SQLite 0006): trần cấp 120/140/160/999,
  +2% HP, công, thủ mỗi bậc. Mỗi bậc cần đạt trần cấp bậc trước, 250 tinh chất mỗi loại và 10/15/20/25 Đá Siêu Việt
  (43090); vàng thanh tẩy 1,0/1,2/1,4/1,6 triệu mỗi lần bấm.
- Boss thử thách là bản tối của hero (dungeon 15–18, Lv100/120/140/160), đủ 101 hero (Kirze lấy creature 571 vì
  không có trận thức tỉnh bóng tối). Vật phẩm thắng boss dùng lại của hero ánh sáng bậc 5.
- Lọ EXP Chòm Sao (43093, 200 triệu EXP, từ Lv100, cảnh báo EXP thừa); Tháp thêm 3 lọ mỗi tầng.
- Sao 6/7/8/9 lớn và mini (`SprkAscendStars`). Placeholder chuỗi của game là `{1}`, không phải `{0}`.
- TableUpdateVersion 19; danh sách APK thêm `CreatureLevelTable`, `CreatureLevelFactorTable`, `PotionItemTable`
  và `TutorialSupport.json`.
- `build_tables.py --check` 0; `cargo test` 1025 đạt, 20 bỏ qua. PC (DB nháp): sao, cấp 117–999, +8% ở bậc 9,
  phòng thử thách, boss tối, thanh tẩy đến bậc 9. Chưa thấy trên giao diện: mục Siêu Việt ở khung chỉ số
  (máy test PC không vẽ khung này), popup và icon lọ xanh, thao tác tay Siêu Việt 1–5.
- APK `sprk-ascend69-v19-20261220-1736.apk` (md5 f400b53a…). Commit theo yêu cầu anh; chưa ghi nhận nghiệm thu máy.

## 2026-12-20 — Lọ hồng hảo cảm và màn Tặng quà Phòng Nhà

- Lọ hồng hảo cảm (43094, `SPRK_HEART_POTION`): +1000 độ thân hữu Phòng Nhà (trần 10.000), bán ở Cửa hàng Đặc
  biệt 500 ruby, tối đa 5 lọ mỗi chu kỳ 30 ngày cố định.
- Nút "Tặng quà" mở màn mới (`SprkGiftPanel`, dùng khung quà của `NPCRecruitView`): lọ hồng và quà vàng, chọn số
  lượng, xác nhận điểm trước/sau. Đầy điểm thì chặn, kể cả vợ (quà vàng không còn cộng điểm tình nghĩa).
- Thêm `ITEM_DESC2` cho hai đá tháp, lọ EXP xanh, item Siegfried 103 và nguyên liệu thức tỉnh; đổi mô tả nhẫn vợ
  và Linh hồn tình yêu kết tinh.
- TableUpdateVersion 20; danh sách APK thêm `SpecialShopRules.json`.
- `cargo test` cả bộ 1023 đạt, 4 hỏng (3 do thay đổi này, đã sửa và chạy lại 65 test liên quan đạt; 1 test chat
  websocket chạy riêng đạt); chưa chạy lại cả bộ. PC (bản chép DB điện thoại): mua shop, tối đa, hủy, gần trần,
  đầy điểm, vợ đầy điểm, quà vàng 3 lượt, popup mô tả.
- APK `sprk-lohong-v20-20261220-2217.apk` (md5 f22e28eb…). Sư Huynh báo ok và yêu cầu commit.

## 2026-12-21 — Aura Siêu Việt T6–T9 (khói Glenwys + tia sét quanh thân)

- Module mới `SprkAscendAura`: mỗi hero có `ascend >= 1` được đúng 2 lớp: khói Aura của Glenwys 8709 (bundle Light) và
  node Spark của Theo. Gắn vào Bip001 Spine1 (offset 0,55/0/0); tia sét là emitter con của model, không gắn vũ khí.
- Màu theo bậc và cấp: lerp nhạt → đậm trong 20 cấp đầu mỗi bậc (T6 #00DBFF, T7 #A66BFF, T8 #C724FF, T9 #FF2E3E).
  Tia sét: số tia/giây ×1/1,8/2,8/4 và kích thước ×1/1,25/1,5/1,8 theo T6–T9.
- Material nhân bản theo hero, renderQueue 2999 (popup NGUI che được aura). Release khi đổi trang phục, hủy model, vào/ra trận.
- Glenwys 8709: ẩn lớp khói xanh của trang phục khi bật (còn đúng 1 lớp), tắt thì trở lại hiệu ứng gốc.
- Cài đặt "Aura Siêu Việt" Bật/Tắt (mặc định Bật), lưu cục bộ (`Sprk.AscendAura`). `HeroInfo` mang theo qua `CreatureStock.SprkHero`.
- Đếm: 1 hero = 2 emitter, ~5–10 hạt; 4 hero trong trận = 8 emitter, 28–36 hạt (6 hero chưa đo, suy ra ~12 emitter).
- PC đạt: T5 không có, T6–T9 đủ mốc, Lv999 giữ đỏ, bật/tắt và lưu qua khởi động lại, Hero Info/Tủ đồ/Phòng Nhà/Inn/trận.
  Chưa kiểm: hero của người chơi khác, Siegfried dạng NPC, hero rất nhỏ/to, FPS và pin (cần máy thật).
- APK `sprk-aura-v21-20261221-0120.apk` (md5 9fc987f5…). Commit theo yêu cầu anh; chưa ghi nhận nghiệm thu máy.

## 2026-12-21 — Popup Thông báo Trợ lý: chữ to căn trái + màn quà gốc

- Popup tổng kết giữ khung/tiêu đề/X/OK của game; thân thay bằng danh sách cỡ 30 (`ReferenceBoldFont`), căn trái, dấu chấm
  thẳng cột, dòng xuống hàng thẳng với nội dung, cuộn được. Bỏ dòng "Nhận: ...", dòng "Tốn" tách bằng đường kẻ.
  Module `SprkAssistant/SprkAssistantPopup.cs`.
- OK (hoặc X) mở `BaseRewardPopup` gốc: tiền tệ trước, vật phẩm, trang bị (`SprkCurrencyFirst`); chỉ hiển thị, không cộng
  lại. Không có quà thì đóng luôn. Cửa sổ Trợ lý giữ nguyên.
- Server `assistant.rs` gửi thêm `Equips` (ItemIndex, Star, Count). Test trợ lý 7/7.
- PC (server thử, 3 thư quà thật): số dư trước/sau màn quà giống nhau. Automation `assistant-probe` text `popup-*`.
- APK `sprk-trolypopup-20261221-0953.apk` (md5 65043c83…), ảnh `sprk-trolypopup-anh`. Sư Huynh nghiệm thu đạt.

## 2026-12-21 — Sửa aura Siêu Việt che nhân vật trong battle

- Nguyên nhân: shader khói Glenwys (`Vespa/Effect2/Overlay`) luôn vẽ đè (ZTest Always), bản gốc nằm sau người nhờ được vẽ
  trước thân (renderQueue 2400, thân 2450). Bản cấy ép 2999 nên phủ lên mặt, giáp, chân. Vị trí, scale, kích thước hạt,
  lifetime, lượng phát và màu T6 #00DBFF đều trùng bản gốc.
- Sửa `SprkAscendAura.cs`: khói giữ queue gốc; tia sét (queue 2999, có depth test) dời ra sau thân (0,25 chiều cao thay vì
  trước ngực 0,35), vùng phát 0,7×0,9 → 1,1×1,0. Không đổi màu, số hạt, cỡ hạt, hệ số bậc, bundle/material gốc.
- PC đạt: Siegfried T6 Lv120, Glenwys 8709 (tắt = costume gốc, bật = 1 lớp), T5 không aura, battle 6 hero 9-20
  (12 emitter, ~50–54 hạt).
- Giới hạn: nhân vật trên bản đồ lobby không thấy aura quanh người (nền bản đồ vẽ đè khói). FPS và pin chưa đo.
- APK `sprk-auralung-20261221-1444.apk` (md5 e39941da…), ảnh `sprk-auralung-anh`. Sư Huynh nghiệm thu đạt.

## 2026-12-21 — Hiệu ứng nhận nhẫn cưới kiểu vũ khí/kho báu độc quyền

- Nhẫn mới sau lễ cưới hiện bằng popup 3D vật phẩm của game (`SprkWeddingRingDirection`): cảnh `SPRK_WEDDING_RING` là bản
  cảnh UW của Kasel bỏ model vũ khí và giọng (`SprkNodeTreeFallbacks`), vẽ icon nhẫn riêng của vợ, tên nhẫn và
  "Bạn đời: <tên>". Chạm để đóng rồi về Orvel; cảnh không tải được sau 8 giây thì dùng popup quà thường.
- Automation: probe `chapel-wed-*` (`SprkChapelProbe`). Server không đổi.
- APK `sprk-nhancuoi-uwfx-20261221-1204.apk` (md5 d6981886…), ảnh `sprk-nhancuoi-uwfx-anh`; mã này cũng nằm trong
  `sprk-auralung-20261221-1444.apk`. Sư Huynh yêu cầu commit.

## 2026-12-21 — Sửa class bot (trước khi build đồ PvP)

- Lỗi: `build_hero_meta.py` gán TagType 1=Knight, 2=Warrior…, trong khi `CreatureTagType` là 1 Warrior, 2 Archer, 3 Knight,
  4 Wizard, 5 Priest, 6 Assassin, 7 Mechanic. Đội bot lấy Warrior làm tank, Mechanic làm healer. AttrType đã đúng.
- Sửa mapping, sinh lại `HeroMeta.json`. Pool bot thiếu Knight/Priest được thay hero (cố định theo bot, cùng level/sao/
  transcend). Đội Danh Dự được dùng lại Knight/Priest của đội Đấu Trường. Đăng ký lại đội một lần (`ROSTER_VERSION`),
  `GEAR_VERSION` 2 (thay món sai class; thực tế 0 món).
- Bản sao DB 20/12: đội đủ Knight + Priest + 2 DPS Đấu Trường 13/99 → 99/99, Danh Dự 10/99 → 99/99; 15 bot thay 16 hero;
  chạy lại không đổi; hero/đồ/vật phẩm người chơi giống hệt.
- `cargo test api::community` 155 đạt. APK `sprk-botclass-20261221-1645.apk` (md5 c60de395…). Sư Huynh yêu cầu commit.

## 2026-12-21 — Bot build đồ PvP/PvE (Technomagic) và công thức PvE mô phỏng

- `build_bot_pvp_build.py` sinh `BotPvpBuild.json` (102 hero: set, cờ yếu PvP, dòng TM) từ bảng
  "TM PvP Additional Option Builds" của Shinx; bảng xlsx không commit.
- `bot_gear.rs`: medium trở lên, hero Lv91+ mặc 4 món TM đúng set và class (giáp, phụ, trang sức, orb ô 6). Dòng đúng:
  medium 2/4, strong 3–4/4, elite 4/4; sao medium ≤2, strong ≤4, elite 5. Cố định theo (bot, hero); lên sao giữ dòng,
  tự thức tỉnh theo giờ không đụng TM. Weak và Maya/Cassandra/Yanne/Ophelia giữ đồ thường; hero yếu PvP không có dòng
  trong bảng dùng bộ dòng phổ biến nhất của class. `GEAR_VERSION` 3.
- Đội strong/elite và Solo đẩy hero yếu PvP ra sau. `daily()` mặc đồ trước rồi mới đăng ký đội; đổi đồ thì đăng ký lại.
- PvE mô phỏng (World Boss, Challenge Raid, Guild Raid, Conquest) nhân `(1 + đồ bot/60) / (1 + đồ TB tầng/60)`, đồ bot
  là trung bình trên pool; nhánh World Boss/Raid tính theo lực đội (chưa có kỷ lục người chơi) không nhân.
- PC (trận cốt truyện thật): dòng ATK +50%, Crit +250, orb và set bonus đổi chỉ số. `combat-simulation` của automation
  không kích kỹ năng OnStart nên không dùng để đo dòng TM.
- Bản sao DB 20/12: Đấu Trường/Danh Dự vẫn 99/99 đủ Knight + Priest + 2 DPS; hero/đồ người chơi giống hệt; chạy lại
  không thêm món. `cargo test api::community` 158 đạt. APK `sprk-botgear-20261221-2101.apk` (md5 1492fa81…).
  Sư Huynh nghiệm thu điện thoại đạt.

## 2026-12-22 — Bot nâng max mọi tầng (UT/UW/artifact/skill/T5/SW)

- Mọi hero pool của bot, mọi tầng: 5 sao, T5 (perk 95 điểm: T1×2, T2×1, T3×3, T5×1), skill 1–4 = min(level, 91) cùng cường hóa I–III,
  UW 5 sao (nâng tại chỗ, SW không mất), artifact 5 sao theo vai trò, 4 UT 5 sao (ô 7 là UT chính, ô 8–10 chỉ có dòng phụ),
  SW Grade 2 +20, bonus 200/200 (ATK 700/300 DPS, 500/500 healer, 300/700 tank). Ascend T6–9 để đợt riêng.
- `bot_max.rs` mới; `bot_gear.rs` (UW mọi tầng, `GEAR_VERSION` 4), `bots.rs` (5 sao/T5 mọi tầng, bỏ trần transcend), `soul.rs` (`maxed_info`).
  Bảng `BotMaxBuild.json` sinh bằng `build_bot_max.py` (UT, artifact, perk); bảng T3 từng hero: `docs/bots/bot-max-perks-t3.md`.
  Cột `awakened` không có nơi ghi/đọc, `ExtraSkill` tự lấy level hero: không cần thêm.
- Bản sao DB 20/12 (release): 1311/1311 hero max, 12.783 món, 1311 SW, khởi động lần đầu 9,6 giây trên PC; chạy lại không đổi; dữ liệu người chơi giống hệt.
  Trận mô phỏng engine thật 8 tổ hợp vai trò: artifact, UT chính, perk, SW đều đổi chỉ số/kích hoạt; model 98/98 hero dựng được với SW; trận Đấu Trường thật không crash.
- `cargo test api::community` 159 đạt. APK `sprk-botmax-20261222-0701.apk` (md5 fcdf65b0cba1cfc998bd61086bd9d7a2). Sư Huynh nghiệm thu điện thoại đạt.

## 2026-12-22 — Info boss Tháp 81–100 trong khung phải

- Tầng 81–100: bấm boss mở trang monster-book trong khung phải cửa sổ tháp (`BossMonsterInfoBook.OpenTower`), tầng 1–80 giữ popup cũ.
  Nền sương điện xanh của tháp, tiêu đề "Tháp Thách Đấu • Tầng NN" (mọi tầng), nút X cuối hàng 3 tab, model tự khung,
  tab thiếu dữ liệu bị tắt, Status là số thật của trận (`BattleCreatureCreateInfo`).
- Vòng 4 sửa 3 lỗi nghiệm thu: (1) trang tháp không về pool cửa sổ (trước đó `Destroy(…, 1f)` hủy bản pool cấp lại → info tự tắt,
  cửa sổ hủy khi đang mở kẹt trong stack → sảnh mất nút); (2) kỹ năng thiếu dữ liệu gốc ở mọi ngôn ngữ (82, 85, 86, 87, 89, 94)
  hiện "Kỹ năng N" + "Chưa có mô tả" + icon `Guide_Question`, tầng 83 lấy mô tả skill gốc 6605xx qua liên kết icon,
  tầng 99 skill 3595010 có `{1}{2}` không tham số hiện "?"; (3) toggle Giới thiệu ẩn chưa Start báo `startsActive` → đổi tab
  hiện nhầm nội dung Giới thiệu, nay bỏ qua toggle ẩn.
- PC (probe `tower-boss-*`): 24 lần mở/đóng nhiều tầng không sót trang/stack; quét 20 tầng không còn mã thô; chụp từng khung đổi tab sạch.
  APK `sprk-tower-infoframe4-20261222-2246.apk` (md5 22457f981bd61b9f4a4a8bfc5c0927d4). Sư Huynh nghiệm thu điện thoại đạt.

## 2026-12-23 — Tháp 150: mở tầng 101–150, xếp lại boss 81–150 theo Danh mục quái vật

- Mở tháp 101–150, Lv = tầng + 20; boss không có kỹ năng %HP tối đa nhân 10 HP (10 tầng giữ HP gốc: 90, 104, 110, 113, 122, 129, 131, 138, 149, 150).
- Boss 81–150 không trùng. Mốc từ Raid Thử Thách: 90 Kallax, 100 Garrow, 110 Satria, 120 Kerberen, 130 Thorpe, 140 Sithrael, 150 Obrigard (Urkak ở 88).
  Lẻ 5 từ Vương quốc Ma thuật: 95 ARCDIM Delta, 105 Ascalon, 115 Cross Zeta, 125 Cross Delta, 135 Siegfried, 145 Galgoria.
  Tầng thường: Eclipse, Boss chương, Guild Raid, Thần phạt; 22 tầng (102–104, 106–109, 111–114, 116–119, 121–124, 126–128) phải dùng boss ngục/event
  vì các tab trên chỉ đủ 48 boss. Bỏ Tersio, Solenis (quá to so với sân), ARCDIM Zeta (thừa).
- Clone 9100xx gỡ khóa máu/hồi sinh/khiên lặp; kỹ năng ẩn OnStart 50010000+tầng (`TUNES` trong `build_tower_floors.py`) hạ hồi máu, khiên, đòn %HP.
- Thưởng: quà lớn 101–150; đánh lại = vàng thang tầng + 5% lọ EXP + 5% Đá Siêu Việt quay độc lập, loot booster không nhân;
  ruby tầng chưa qua 1, đã qua 100 (`SprkTowerReplay.cs`, `dungeons.rs`, `BattleRules.json`).
- Thẻ BOSS dùng ảnh Danh mục quái vật, hết thẻ trống; trang Info thấy trọn model rất to (105, 141, 144, 146–148) nhờ nới camera (`ShowTowerFar`).
- PC: probe `tower-fight` 70/70 boss chết dưới 300 giây (đội giả lập, máu hồi liên tục); xem đủ 70 thẻ và 70 trang Info.
  `cargo test` 1032 đạt, 4 hỏng ở test lọ EXP/trang bị hero do `potion()` chọn lọ ngẫu nhiên (có từ trước, chạy lại đạt).
- `TableUpdateVersion` 22. APK `sprk-tower150-boss-20261223-0843.apk` (md5 a11ffb9e8f3bd28f18e1b36fbfcbc2d4). Sư Huynh nghiệm thu đạt.

## 2026-12-23 — Hồ sơ vinh quang: tượng top 1 ở sảnh Orvel, sửa màn Hồ sơ

- Bật 3 bệ tượng có sẵn của game trước toà Hồ sơ (`WorldMapPropTable` chương 99): Danh Dự trái, Boss Thế Giới giữa, Chinh phạt Guild phải.
  Bảng tên có thêm điểm; tượng guild dùng tên guild + avatar hội trưởng. Chỉ tính mùa hiện tại và người đã đánh ít nhất 1 trận;
  chưa có top 1 thì bệ trống, ẩn bảng tên. Hero 83/84/85/103 không có mẫu tượng (`ModelPrefix=Trans`) dùng model thường + trang phục avatar.
- Dữ liệu: login gửi `RecordsOfHonorTopInfos`; về Orvel làm mới tối đa 10 phút một lần qua `/sprk/honor/top` (`SprkHonorStatues.cs`), không dùng API màn Hồ sơ.
- Màn Hồ sơ: server gửi `ContentType` dạng số trong khi client chỉ đọc dạng tên nên ô mùa, bảng điểm, logo guild chưa từng hiện → gửi tên.
  Tab Danh Dự hiện 4 hero ra trận; đồng điểm xếp theo số trận thắng như bảng Danh Dự; tab Guild gộp 8 kỳ thành 1 mùa, lấy logo guild thật.
- Bấm nhãn toà nhà (trước là prop không có collider) hoặc tượng: nhân vật chạy tới rồi mở Hồ sơ.
- PC: probe `honor-*` (`SprkHonorStatuesProbe.cs`) xem đủ 83/84/85/103, bệ trống, người chơi top 1, 4 tab, đổi mùa, làm mới đúng 1 lần/10 phút.
  `cargo test`: 967 test API đạt; test chat websocket trượt 1 lần khi máy quá tải, chạy lại đạt.
  APK `sprk-honorstatues-20261223-1114.apk` (md5 cc83b940c56b38a2c165c4dcccd4eed1). Commit theo lệnh Sư Huynh.

## 2026-12-23 — Vào Nhà/Lễ đường/Hồ sơ bằng nút góc phải, panel tháp 81+ đủ 6 hero

- Nhà, Lễ đường, Hồ sơ vinh quang: bấm nhãn/toà nhà/tượng thì nhân vật chạy tới, hiện nút góc phải dưới như Quán trọ, bấm nút mới mở.
  Bỏ đoạn tự mở khi tới nơi trong `AvatarController.OnTouchNode`, về đúng dòng gốc của game; không đổi cơ chế chung.
  Đứng sẵn tại chỗ mà bấm nhãn thì vẫn mở thẳng như mọi toà nhà gốc.
- Panel DPS/HPS/STAT: 2 hero phụ là hero AI nên bị `DamageMeter` lọc bỏ; nay hiện ở trận dùng `ChallengeTowerLong` (chỉ tầng 81-150).
- PC: vào/ra/vào lại 3 nơi, đổi toà nhà không kẹt nút, Quán trọ và Lâu đài như cũ; tầng 81 đủ 6 dòng cả 3 tab, tầng 80 và ải 1-20 vẫn 4 dòng.
  Trong các tầng 81-150 mới đánh thật tầng 81. Probe mới: `node-*` (`SprkNodeProbe.cs`), `tower-meter`.
- Không đổi server và bảng. APK `sprk-nha-leduong-hoso-thap6hero-20261223-1215.apk` (md5 519cf5b9e72590e31b35e536b91d5b80). Commit theo lệnh Sư Huynh.

## 2026-12-23 — SW Siegfried 103: ARCDIM có hoạt ảnh thật, buff mới, mô tả mới

- Bật SW: hero làm động tác kỹ năng 2, ARCDIM hiện ở hero, chạy tới boss, đánh thường 5 lần, xoáy lưỡi kiếm, chém thêm 2 nhát rồi tan biến.
  Model Zeta xanh mượn động tác và hiệu ứng của Delta, ghép đạt. Tổng 300% ATK hero sau buff: 5x30% + 8x12,5% + 2x25%; SW 16 giây giãn nhịp 4/3.
- Buff hero: +50% ATK, +200 tốc độ đánh, +50% sát thương chí mạng (đột phá 2: 90%), đủ 3 icon, hết SW thì tắt. ARCDIM thừa kế 50% chỉ số sau buff, trừ hai tốc độ.
- Số HP nội tại (đặc tính T5 Bóng tối) hiện màu đỏ tại hero; SW không trừ HP. Thêm tên kỹ năng, viết lại mô tả tiếng Việt.
- Sửa thêm: qua wave ARCDIM bị trong suốt; ARCDIM đuổi không kịp boss chạy liên tục. Khi trễ nhịp thì bỏ bớt nhát chém, giữ đòn xoáy, nên tổng có thể dưới 300%.
- PC: mỗi mức đột phá 58 trận mô phỏng và 1 trận 300 giây bật SW 6 lần, không crash. PvP bot với bảng thử nạp SW 2 giây (chỉ ở bản test): SW bật, có 3 buff, không triệu hồi ARCDIM.
- Bảng Android v23. APK `sprk-arcdim-sw-20261223-1516.apk` (md5 7109094ebbacf89c5d3367dcd2ebc69f), Sư Huynh nghiệm thu điện thoại đạt. Commit theo lệnh Sư Huynh.
