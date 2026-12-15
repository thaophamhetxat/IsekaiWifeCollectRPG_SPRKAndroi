"""Bake the battle "screen sleep" button sprites into the battle UI atlas.

The in-battle row AUTO / x2 is drawn from whole-button sprites of the NGUI atlas
`NguiAtlas_UI_Prefab_Battle4`. SprkBattleSleep adds a third button (fake screen
sleep) and shows it with two sprites of the same atlas, `btn_sprk_sleep_off` and
`btn_sprk_sleep_on` (248x128 like `Btn_Continue_Off/On`):

* the frame is the native `Btn_Continue_Off/On` with its arrow icon removed and the
  carbon weave filled back in (the weave repeats every 19 px);
* the icon (minimize box over crossed swords) is
  `client/overrides/sources/battle-sleep/icon_ngu_kiem_cheo_trong_suot.png`, recolored
  like the native buttons: white core with a green outline and glow when on, flat
  grey when off.

The sprites go into transparent rows of the texture that no sprite uses, in the
CURRENT override atlas (client/overrides/files/...), so the 18 SPRK speed sprites and
every original sprite and pixel stay unchanged. Running it again replaces the two
sprites in place.

    python client/scripts/build/bake_battle_sleep_sprites.py icon --source <icon.jpg|png>
        one-time: cut the white background out of the supplied icon (writes the PNG above)
    python client/scripts/build/bake_battle_sleep_sprites.py bake [--check]
        render the two sprites (also written next to the icon for review) and pack them
        into the override atlas; --check only reports whether the atlas is up to date

Android gets the atlas through `client/android/dev.py assets` (Windows bundles are
converted); see client/overrides/README.md.
"""

from __future__ import annotations

import argparse
import sys
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

REPO = Path(__file__).resolve().parents[3]
ATLAS = (REPO / "client/overrides/files/King's Raid_Data/Documents/Patch/StandaloneWindows"
         / "Assetbundle/NguiAtlas_UI_Prefab_Battle4.unity3d")
SOURCES = REPO / "client/overrides/sources/battle-sleep"
ICON = SOURCES / "icon_ngu_kiem_cheo_trong_suot.png"
SPRITES = {"btn_sprk_sleep_off": "Btn_Continue_Off", "btn_sprk_sleep_on": "Btn_Continue_On"}
SPEED_SPRITES = 18
WIDTH, HEIGHT = 248, 128
WEAVE = 19            # carbon weave period of the button interior, in pixels
ICON_HEIGHT = 96      # icon height inside the 128 px button (native icons are 80-95 px)
GAP = 4               # transparent pixels kept around a packed sprite

ON_FILL = (255, 255, 255)
ON_LINE = (24, 161, 49)          # the native green edge of Btn_Continue_On's arrows
OFF_FILL = (115, 115, 115)       # the native grey of the off icons
OFF_LINE = (78, 78, 78)


# --- icon -------------------------------------------------------------------------------

def cut_background(source: Path) -> Image.Image:
    """White background -> transparent. The background is what a flood fill from the
    border reaches through near-white pixels; white inside the gold outline stays.
    Edge pixels get alpha from how far their blue channel left white (gold has little
    blue), and their color is un-mixed from white."""
    rgb = np.asarray(Image.open(source).convert("RGB")).astype(np.float64)
    h, w, _ = rgb.shape
    near_white = (rgb.min(axis=2) >= 228)
    background = np.zeros((h, w), dtype=bool)
    queue = deque((y, x) for y in range(h) for x in (0, w - 1)) + deque((y, x) for x in range(w) for y in (0, h - 1))
    while queue:
        y, x = queue.popleft()
        if background[y, x] or not near_white[y, x]:
            continue
        background[y, x] = True
        for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            ny, nx = y + dy, x + dx
            if 0 <= ny < h and 0 <= nx < w and not background[ny, nx] and near_white[ny, nx]:
                queue.append((ny, nx))
    alpha = np.ones((h, w))
    alpha[background] = 0.0
    # Anti-aliased rim: icon pixels touching the background are partly white.
    grown = np.asarray(Image.fromarray((background * 255).astype(np.uint8)).filter(ImageFilter.MaxFilter(3))) > 0
    rim = grown & ~background
    blue = rgb[..., 2]
    rim_alpha = np.clip((255.0 - blue) / (255.0 - 70.0), 0.35, 1.0)
    alpha[rim] = rim_alpha[rim]
    out = rgb.copy()
    a = alpha[..., None]
    with np.errstate(divide="ignore", invalid="ignore"):
        unmixed = (rgb - 255.0 * (1.0 - a)) / np.where(a > 0, a, 1.0)
    out = np.where(rim[..., None], np.clip(unmixed, 0, 255), out)
    out[background] = 0
    rgba = np.dstack([out, alpha * 255.0]).round().clip(0, 255).astype(np.uint8)
    return Image.fromarray(rgba, "RGBA")


def recolor(icon: Image.Image, on: bool) -> Image.Image:
    """The icon's pale fill becomes the core color, its gold outline the line color."""
    a = np.asarray(icon).astype(np.float64)
    blue = a[..., 2]
    # Fill (white / pale yellow) has a lot of blue, the gold outline little.
    fill = np.clip((blue - 70.0) / (150.0 - 70.0), 0.0, 1.0)
    # The anti-aliased rim belongs to the outline, never to the core.
    fill[a[..., 3] < 250] = 0.0
    fill = fill[..., None]
    core = np.array(ON_FILL if on else OFF_FILL, dtype=np.float64)
    line = np.array(ON_LINE if on else OFF_LINE, dtype=np.float64)
    rgb = fill * core + (1.0 - fill) * line
    return Image.fromarray(np.dstack([rgb, a[..., 3]]).round().clip(0, 255).astype(np.uint8), "RGBA")


# --- frame ------------------------------------------------------------------------------

def icon_mask(frame: np.ndarray, on: bool) -> np.ndarray:
    rgb = frame[..., :3].astype(np.float64)
    if on:
        mask = (rgb[..., 1] - np.maximum(rgb[..., 0], rgb[..., 2]) > 12) | (rgb.min(axis=2) > 140)
    else:
        mask = rgb.min(axis=2) > 60
    inner = np.zeros_like(mask)
    inner[16:112, 22:226] = True      # inside the rim; the rim itself is light too
    mask &= inner
    grown = Image.fromarray((mask * 255).astype(np.uint8)).filter(ImageFilter.MaxFilter(7))
    return np.asarray(grown) > 0


def clear_icon(frame: np.ndarray, on: bool) -> np.ndarray:
    """Removes the native icon: each masked pixel takes the weave from the clean strips
    left and right of the icon, at the same phase, blended by position."""
    out = frame.astype(np.float64).copy()
    mask = icon_mask(frame, on)
    cols = np.where(mask.any(axis=0))[0]
    left_end, right_start = int(cols.min()), int(cols.max()) + 1
    left_lo, right_hi = max(18, left_end - WEAVE), min(230, right_start + WEAVE)
    if left_end - left_lo < WEAVE or right_hi - right_start < WEAVE:
        raise SystemExit(f"no clean weave beside the icon (columns {left_end}..{right_start})")
    ys, xs = np.where(mask)
    for y, x in zip(ys, xs):
        xl = left_lo + (x - left_lo) % WEAVE
        xr = right_start + (x - right_start) % WEAVE
        w = (x - left_end) / max(1, right_start - left_end)
        out[y, x, :3] = (1 - w) * out[y, xl, :3] + w * out[y, xr, :3]
    return out.round().astype(np.uint8)


def glow(icon: Image.Image, radius: float, color, strength: float) -> Image.Image:
    alpha = icon.getchannel("A").filter(ImageFilter.MaxFilter(5)).filter(ImageFilter.GaussianBlur(radius))
    a = (np.asarray(alpha).astype(np.float64) * strength).clip(0, 255).astype(np.uint8)
    layer = Image.new("RGBA", icon.size, tuple(color) + (0,))
    layer.putalpha(Image.fromarray(a))
    return layer


def render(frame: Image.Image, icon: Image.Image, on: bool) -> Image.Image:
    base = Image.fromarray(clear_icon(np.asarray(frame.convert("RGBA")), on), "RGBA")
    scale = ICON_HEIGHT / icon.height
    size = (max(1, round(icon.width * scale)), ICON_HEIGHT)
    pad = 10
    sized = Image.new("RGBA", (size[0] + 2 * pad, size[1] + 2 * pad), (0, 0, 0, 0))
    sized.alpha_composite(recolor(icon, on).resize(size, Image.LANCZOS), (pad, pad))
    left = (WIDTH - sized.width) // 2
    top = (HEIGHT - sized.height) // 2
    layer = Image.new("RGBA", base.size, (0, 0, 0, 0))
    if on:
        layer.alpha_composite(glow(sized, 3.5, ON_LINE, 2.0), (left, top))
    else:
        layer.alpha_composite(glow(sized, 2.0, (0, 0, 0), 1.2), (left, top + 1))
    layer.alpha_composite(sized, (left, top))
    base.alpha_composite(layer)
    return base


# --- atlas ------------------------------------------------------------------------------

def load_atlas():
    import UnityPy
    env = UnityPy.load(str(ATLAS))
    texture = atlas = None
    for obj in env.objects:
        if obj.type.name == "Texture2D":
            texture = obj
        elif obj.type.name == "MonoBehaviour":
            tree = obj.read_typetree()
            if "mSprites" in tree:
                atlas = (obj, tree)
    if texture is None or atlas is None:
        raise SystemExit(f"{ATLAS}: no atlas texture/sprite list")
    return env, texture, atlas


def free_rect(sprites: list[dict], image: np.ndarray, width: int, height: int, taken: list[tuple]) -> tuple[int, int]:
    h, w = image.shape[:2]
    used = np.zeros((h, w), dtype=bool)
    for s in sprites:
        used[max(0, s["y"] - GAP):s["y"] + s["height"] + GAP, max(0, s["x"] - GAP):s["x"] + s["width"] + GAP] = True
    for x, y, rw, rh in taken:
        used[max(0, y - GAP):y + rh + GAP, max(0, x - GAP):x + rw + GAP] = True
    used |= image[..., 3] > 0
    # Bottom-up scan in 8 px steps; prefer the rows the speed sprites already use (top).
    integral = np.pad(used.astype(np.int32).cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    for y in range(0, h - height + 1, 4):
        for x in range(0, w - width + 1, 4):
            if integral[y + height, x + width] - integral[y, x + width] - integral[y + height, x] + integral[y, x] == 0:
                return x, y
    raise SystemExit("no free 248x128 area left in the atlas texture")


def bake(check: bool) -> int:
    if not ICON.is_file():
        raise SystemExit(f"{ICON} is missing; run `icon --source ...` first")
    icon = Image.open(ICON).convert("RGBA")
    env, texture_obj, (atlas_obj, tree) = load_atlas()
    texture = texture_obj.read()
    image = texture.image.convert("RGBA")
    pixels = np.asarray(image).copy()
    sprites = tree["mSprites"]
    speed = [s for s in sprites if s["name"].startswith("btn_sprk_speed_")]
    if len(speed) != SPEED_SPRITES:
        raise SystemExit(f"expected {SPEED_SPRITES} SPRK speed sprites in the override atlas, found {len(speed)}")
    by_name = {s["name"]: s for s in sprites}
    others = [s for s in sprites if s["name"] not in SPRITES]
    # Clear old copies of our sprites so they can be re-placed (same spot when it still fits).
    for name in SPRITES:
        old = by_name.get(name)
        if old:
            pixels[old["y"]:old["y"] + old["height"], old["x"]:old["x"] + old["width"]] = 0
    SOURCES.mkdir(parents=True, exist_ok=True)
    changed = False
    taken: list[tuple] = []
    for name, frame_name in SPRITES.items():
        frame = by_name.get(frame_name)
        if frame is None:
            raise SystemExit(f"atlas has no {frame_name}")
        crop = image.crop((frame["x"], frame["y"], frame["x"] + frame["width"], frame["y"] + frame["height"]))
        if crop.size != (WIDTH, HEIGHT):
            raise SystemExit(f"{frame_name} is {crop.size}, expected {(WIDTH, HEIGHT)}")
        sprite_image = render(crop, icon, on=name.endswith("_on"))
        preview = SOURCES / f"{name}.png"
        old = by_name.get(name)
        if old and old["width"] == WIDTH and old["height"] == HEIGHT:
            x, y = old["x"], old["y"]
        else:
            x, y = free_rect(others, pixels, WIDTH, HEIGHT, taken)
        taken.append((x, y, WIDTH, HEIGHT))
        before = np.asarray(image)[y:y + HEIGHT, x:x + WIDTH]
        after = np.asarray(sprite_image)
        if not old or (old["x"], old["y"]) != (x, y) or not np.array_equal(before, after):
            changed = True
        pixels[y:y + HEIGHT, x:x + WIDTH] = after
        entry = {"name": name, "x": x, "y": y, "width": WIDTH, "height": HEIGHT,
                 "borderLeft": 0, "borderRight": 0, "borderTop": 0, "borderBottom": 0,
                 "paddingLeft": 0, "paddingRight": 0, "paddingTop": 0, "paddingBottom": 0}
        if old:
            old.update(entry)
        else:
            sprites.append(entry)
        if not check:
            sprite_image.save(preview)
        print(f"{name}: {WIDTH}x{HEIGHT} at ({x},{y}) from {frame_name}")
    if check:
        print("atlas up to date" if not changed else "atlas needs a bake")
        return 1 if changed else 0
    if not changed:
        print("atlas already up to date")
        return 0
    # Every pixel outside the two sprite rectangles must be unchanged.
    original = np.asarray(image)
    diff = np.any(original != pixels, axis=2)
    for x, y, rw, rh in taken:
        diff[y:y + rh, x:x + rw] = False
    for name in SPRITES:
        old = by_name.get(name)
        if old:
            diff[old["y"]:old["y"] + old["height"], old["x"]:old["x"] + old["width"]] = False
    if diff.any():
        raise SystemExit("refusing to write: pixels outside the new sprites would change")
    texture.set_image(Image.fromarray(pixels, "RGBA"))
    texture.save()
    atlas_obj.save_typetree(tree)
    ATLAS.write_bytes(env.file.save(packer="original"))
    print(f"wrote {ATLAS.relative_to(REPO)} ({ATLAS.stat().st_size} bytes, {len(sprites)} sprites)")
    return 0


def verify() -> None:
    """Re-reads the written bundle: the speed sprites and the two new ones are present."""
    _, texture_obj, (_, tree) = load_atlas()
    names = {s["name"] for s in tree["mSprites"]}
    missing = [n for n in SPRITES if n not in names]
    speed = sum(1 for n in names if n.startswith("btn_sprk_speed_"))
    if missing or speed != SPEED_SPRITES:
        raise SystemExit(f"verify failed: missing {missing}, speed sprites {speed}")
    image = texture_obj.read().image.convert("RGBA")
    for s in tree["mSprites"]:
        if s["name"] in SPRITES:
            crop = np.asarray(image.crop((s["x"], s["y"], s["x"] + s["width"], s["y"] + s["height"])))
            ref = np.asarray(Image.open(SOURCES / f"{s['name']}.png").convert("RGBA"))
            if not np.array_equal(crop, ref):
                raise SystemExit(f"verify failed: {s['name']} pixels differ from its preview")
    print(f"verified: {len(names)} sprites, {speed} speed sprites, sleep sprites match previews")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)
    icon_cmd = sub.add_parser("icon", help="cut the white background out of the supplied icon")
    icon_cmd.add_argument("--source", required=True, type=Path)
    bake_cmd = sub.add_parser("bake", help="render the sprites and pack them into the override atlas")
    bake_cmd.add_argument("--check", action="store_true")
    args = ap.parse_args()
    if args.command == "icon":
        SOURCES.mkdir(parents=True, exist_ok=True)
        image = cut_background(args.source)
        image.save(ICON)
        alpha = np.asarray(image)[..., 3]
        print(f"wrote {ICON.relative_to(REPO)} {image.size} RGBA, "
              f"{int((alpha == 0).sum())} transparent / {int((alpha == 255).sum())} opaque pixels")
        return 0
    code = bake(args.check)
    if not args.check and code == 0:
        verify()
    return code


if __name__ == "__main__":
    sys.exit(main())
