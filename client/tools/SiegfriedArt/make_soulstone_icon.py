#!/usr/bin/env python3
"""Hero 103 Siegfried's soulstone icon (item 111103, Icon/Item/SOULSTONE_SIEGFRIED_1).

Warrior soulstones share one frame: a violet crystal on a pink burst with the hero's face in
a gold badge (bottom left). This takes Priscilla's soulstone from the game's atlas as that
frame, puts a close-up of Siegfried's unique weapon icon inside the crystal (tinted and
blended so the facets stay visible) and his hero icon in the badge.

    python client/tools/SiegfriedArt/make_soulstone_icon.py \
        "<game>/King's Raid_Data/Documents/Patch/StandaloneWindows/Assetbundle/HighAndMidSpec" \
        client/managed/SprkImageRecovery

reads NguiAtlas_Icon_Item_SoulWeapon_Item1.unity3d (sprite SOULSTONE_PRISCILLA_1) and, from
the output folder, SprkIcons.Item.WEAPON_UNIQUE_SIEGFRIED_1.png and
SprkIcons.Siegfried_Corrupted.png; writes SprkIcons.Item.SOULSTONE_SIEGFRIED_1.png (124x124).
Needs UnityPy, Pillow and NumPy.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

SIZE = 124
FRAME_SPRITE = "SOULSTONE_PRISCILLA_1"
# Crystal outline in the 124 px frame (clockwise), measured on Priscilla's soulstone.
CRYSTAL = [(52, 4), (76, 5), (92, 22), (102, 52), (100, 80), (90, 104), (72, 118), (52, 116),
           (40, 100), (30, 72), (30, 32), (40, 14)]
# Hero badge: centre and inner radius of the gold ring.
BADGE_CENTRE = (29, 95)
BADGE_RADIUS = 22
# Close-up of the weapon icon: the cross guard and the upper blade.
WEAPON_CROP = (10, 25, 100, 115)


def frame_from_atlas(bundle_dir: Path) -> Image.Image:
    import UnityPy

    env = UnityPy.load(str(bundle_dir / "NguiAtlas_Icon_Item_SoulWeapon_Item1.unity3d"))
    texture, sprites = None, None
    for obj in env.objects:
        if obj.type.name == "Texture2D":
            data = obj.read()
            if texture is None or data.m_Width * data.m_Height > texture.m_Width * texture.m_Height:
                texture = data
        elif obj.type.name == "MonoBehaviour":
            try:
                tree = obj.read_typetree()
            except Exception:
                continue
            if tree.get("mSprites"):
                sprites = tree["mSprites"]
    sprite = next(s for s in sprites or [] if s["name"] == FRAME_SPRITE)
    x, y, w, h = sprite["x"], sprite["y"], sprite["width"], sprite["height"]
    return texture.image.convert("RGBA").crop((x, y, x + w, y + h)).resize((SIZE, SIZE), Image.LANCZOS)


def crystal_mask() -> Image.Image:
    mask = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(mask).polygon(CRYSTAL, fill=255)
    return mask.filter(ImageFilter.GaussianBlur(3))


def main(bundle_dir: Path, out_dir: Path) -> None:
    frame = frame_from_atlas(bundle_dir)
    weapon = Image.open(out_dir / "SprkIcons.Item.WEAPON_UNIQUE_SIEGFRIED_1.png").convert("RGB")
    hero = Image.open(out_dir / "SprkIcons.Siegfried_Corrupted.png").convert("RGB")

    base = np.asarray(frame).astype(np.float32) / 255.0
    sword = np.asarray(weapon.crop(WEAPON_CROP).resize((SIZE, SIZE), Image.LANCZOS)).astype(np.float32) / 255.0
    # Keep the crystal's facets: the sword is screened over the crystal's luminance, then the
    # whole interior gets a violet tint so it reads as sealed in the stone.
    luma = base[..., :3].mean(axis=2, keepdims=True)
    screened = 1.0 - (1.0 - sword) * (1.0 - 0.3 * luma)
    violet = np.array([0.92, 0.82, 1.0], dtype=np.float32)
    inside = np.clip(screened * violet * 1.1, 0.0, 1.0)
    alpha = (np.asarray(crystal_mask()).astype(np.float32) / 255.0)[..., None] * 0.9
    rgb = base[..., :3] * (1.0 - alpha) + inside * alpha

    out = Image.fromarray((np.concatenate([rgb, base[..., 3:]], axis=2) * 255).round().astype(np.uint8), "RGBA")

    # Badge: Siegfried's face replaces Priscilla's inside the gold ring.
    d = BADGE_RADIUS * 2
    face = hero.crop((24, 38, 88, 102)).resize((d, d), Image.LANCZOS)
    ring = Image.new("L", (d, d), 0)
    ImageDraw.Draw(ring).ellipse((0, 0, d - 1, d - 1), fill=255)
    cx, cy = BADGE_CENTRE
    out.paste(face, (cx - BADGE_RADIUS, cy - BADGE_RADIUS), ring)

    target = out_dir / "SprkIcons.Item.SOULSTONE_SIEGFRIED_1.png"
    out.save(target)
    print(target)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(Path(sys.argv[1]), Path(sys.argv[2]))
