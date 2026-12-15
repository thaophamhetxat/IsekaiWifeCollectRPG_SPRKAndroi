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
