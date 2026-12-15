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
