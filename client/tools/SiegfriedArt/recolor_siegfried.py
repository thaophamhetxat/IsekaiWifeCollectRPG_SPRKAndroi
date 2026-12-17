#!/usr/bin/env python3
"""Recoloured textures of hero 103 Siegfried's star costumes (SprkAccessories/SprkCostumeTextures).

    python client/tools/SiegfriedArt/recolor_siegfried.py ../sprk-client client/managed/SprkAccessories

Reads the raid model (Creature_Monster_SiegFried_Corrupted_Star0, OriginalSpec) and the NPC form
(Creature_NPC_Siegfried_Star0) from the installed game and writes SprkCostumeTex.Siegfried_*.png:
  BlackKing   (10307, 4 stars): black steel armour with red, black cape with dark red patterns,
              red gems; hair and cracked face unchanged.
  EmeraldKing (10308, 5 stars): silver armour, deep gold, emerald gems, the white cape unchanged,
              the face without the fallen cracks (the NPC form's face, toned to his skin; both
              faces share one UV layout) and the NPC form's eyes.
The body texture is shared by three submeshes: Metal (the gold pieces), Fabric (the cape and the
crystal armour) and Skin. Parts are told apart by submesh UV masks, the cape's UV islands and hue
(armour 230-300 degrees, fallen purple 305-14, gold 14-52, gems 75-175). Needs UnityPy, numpy,
scipy and Pillow.
"""
import os
import sys
from pathlib import Path

import numpy as np
import UnityPy
from PIL import Image, ImageDraw
from scipy import ndimage
from UnityPy.helpers.MeshHelper import MeshHandler

BUNDLES = "King's Raid_Data/Documents/Patch/StandaloneWindows/Assetbundle/OriginalSpec"
RAID = "Creature_Monster_SiegFried_Corrupted_Star0"
NPC = "Creature_NPC_Siegfried_Star0"


def load(game, bundle):
    env = UnityPy.load(str(Path(game) / BUNDLES / (bundle + ".unity3d")))
    textures, masks = {}, {}
    for o in env.objects:
        if o.type.name == "Texture2D":
            t = o.read()
            textures[t.m_Name] = np.asarray(t.image.convert("RGBA")).astype(np.float32) / 255
        elif o.type.name == "SkinnedMeshRenderer":
            r = o.read()
            mesh = r.m_Mesh.read()
            handler = MeshHandler(mesh)
            handler.process()
            uv = np.array(handler.m_UV0, dtype=float).reshape(-1, 2)
            for triangles, material in zip(handler.get_triangles(), r.m_Materials):
                image = Image.new("L", (1024, 1024), 0)
                draw = ImageDraw.Draw(image)
                for tri in triangles:
                    draw.polygon([(uv[i][0] * 1024, (1 - uv[i][1]) * 1024) for i in tri], fill=255)
                key = (mesh.m_Name.split("_")[-1] if "Facial" not in mesh.m_Name else mesh.m_Name.split("_")[-2] + "_" + mesh.m_Name.split("_")[-1], material.read().m_Name.split("_")[-1])
                masks[key] = masks.get(key, np.zeros((1024, 1024), bool)) | (np.asarray(image) > 127)
    return textures, masks


def hsv(img):
    r, g, b = img[..., 0], img[..., 1], img[..., 2]
    mx = np.max(img[..., :3], -1)
    mn = np.min(img[..., :3], -1)
    d = mx - mn + 1e-6
    h = np.where(mx == r, ((g - b) / d) % 6, np.where(mx == g, (b - r) / d + 2, (r - g) / d + 4)) * 60
    s = np.where(mx > 0, (mx - mn) / (mx + 1e-6), 0)
    return h, s, mx


def hue_masks(img):
    h, s, v = hsv(img)
    gem = (h > 75) & (h < 175) & (s > 0.30) & (v > 0.15)
    gold = (h > 14) & (h < 52) & (s > 0.12) & (v > 0.22) & ~gem
    dark = (v < 0.60) & (s > 0.13) & ((h > 305) | (h < 14)) & ~gold & ~gem
    return gem, gold, dark


def luma(img):
    return 0.299 * img[..., 0] + 0.587 * img[..., 1] + 0.114 * img[..., 2]


def ramp(y, lo, hi, gamma=1.0):
    lo = np.array(lo, np.float32) / 255
    hi = np.array(hi, np.float32) / 255
    return lo + (hi - lo) * (np.clip(y, 0, 1) ** gamma)[..., None]


def apply(base, mask, colour):
    a = np.clip(ndimage.gaussian_filter(mask.astype(np.float32), 1.2), 0, 1)[..., None]
    base[..., :3] = base[..., :3] * (1 - a) + colour * a


def stretch(y, mask):
    lo, hi = np.percentile(y[mask], 2), np.percentile(y[mask], 98)
    return np.clip((y - lo) / (hi - lo + 1e-6), 0, 1)


def save(img, path):
    Image.fromarray((np.clip(img, 0, 1) * 255).astype("uint8"), "RGBA").save(path, optimize=True)


def main(game, out):
    out = Path(out)
    raid_tex, raid = load(game, RAID)
    npc_tex, _ = load(game, NPC)
    body = raid_tex["Monster_Siegfried_Corrupted_Body_D"]
    weapon = raid_tex["Monster_Siegfried_Corrupted_Weapon_D"]
    npc = npc_tex["NPC_Siegfried_Body_D"]
    metal, fabric = raid[("Body", "Metal")], raid[("Body", "Fabric")]
    face = raid[("Facial_A", "Skin")] | raid[("Facial_B", "Skin")]
    skin = raid[("Body", "Skin")]
    # The cape: Fabric's UV islands in the upper right of the texture.
    labels, count = ndimage.label(fabric)
    cape = np.zeros_like(fabric)
    for index, box in enumerate(ndimage.find_objects(labels), start=1):
        if box[1].start >= 700 and box[0].stop <= 700:
            cape |= labels == index
    region = np.zeros(metal.shape, np.uint8)
    region[metal], region[fabric], region[cape], region[face], region[skin] = 1, 2, 3, 4, 5
    nearest = ndimage.distance_transform_edt(region == 0, return_distances=False, return_indices=True)
    region = region[nearest[0], nearest[1]]
    gem, gold, dark = hue_masks(body)
    y = luma(body)
    armor = (region == 2) & ~gem & ~gold & ~dark
    metal_base = (region == 1) & ~gem & ~gold
    cape_white, cape_gold = (region == 3) & ~gold & ~gem, (region == 3) & gold

    black = body.copy()
    apply(black, armor, ramp(stretch(y, armor | cape_white), (8, 8, 11), (96, 98, 110), 1.45))
    apply(black, metal_base, ramp(stretch(y, metal_base), (14, 10, 12), (150, 140, 146), 1.3))
    apply(black, gold & (region == 1), ramp(stretch(y, gold & (region == 1)), (16, 6, 8), (176, 62, 66), 1.5))
    apply(black, gold & (region == 2), ramp(stretch(y, gold), (40, 2, 6), (225, 48, 52), 1.1))
    apply(black, cape_white, ramp(stretch(y, cape_white), (6, 5, 7), (58, 52, 60), 1.5))
    apply(black, cape_gold, ramp(stretch(y, cape_gold), (60, 4, 8), (190, 30, 36), 1.0))
    apply(black, dark & (region < 3), ramp(stretch(y, dark), (14, 3, 5), (92, 16, 22), 1.1))
    apply(black, dark & (region == 3), ramp(stretch(y, dark & (region == 3)), (8, 2, 3), (58, 10, 14), 1.2))
    apply(black, gem & (region < 4), ramp(stretch(y, gem), (70, 0, 8), (255, 70, 80), 0.9))
    save(black, out / "SprkCostumeTex.Siegfried_BlackKing_Body.png")

    emerald = body.copy()
    apply(emerald, armor, ramp(stretch(y, armor), (70, 64, 52), (255, 250, 236), 1.15))
    apply(emerald, metal_base, ramp(stretch(y, metal_base), (90, 62, 14), (255, 226, 140), 1.0))
    apply(emerald, gold & (region != 3) & (region < 4), ramp(stretch(y, gold), (96, 60, 8), (255, 222, 120), 0.95))
    apply(emerald, dark & (region < 4) & (region != 3), ramp(stretch(y, dark), (16, 18, 24), (84, 92, 108), 1.1))
    apply(emerald, gem & (region < 4), ramp(stretch(y, gem), (0, 70, 30), (140, 255, 170), 0.8))
    # The clean face: the NPC face's pixels, matched to his skin (cracks left out of the statistics).
    _, s, v = hsv(body)
    crack = face & (s < 0.10) & (v > 0.6)
    ref = face & ~crack & ~(v < 0.45)
    clean = npc[..., :3].copy()
    for c in range(3):
        ms, ss = npc[..., c][ref].mean(), npc[..., c][ref].std()
        mt, st = body[..., c][ref].mean(), body[..., c][ref].std()
        clean[..., c] = (npc[..., c] - ms) / (ss + 1e-6) * st + mt
    apply(emerald, ndimage.binary_dilation(face, iterations=3), np.clip(clean, 0, 1))
    save(emerald, out / "SprkCostumeTex.Siegfried_EmeraldKing_Body.png")

    wgem, wgold, _ = hue_masks(weapon)
    wy = luma(weapon)
    blade = ~wgold & ~wgem
    black_sword = weapon.copy()
    apply(black_sword, blade, ramp(stretch(wy, blade), (10, 10, 13), (130, 128, 138), 1.3))
    apply(black_sword, wgold, ramp(stretch(wy, wgold), (40, 2, 6), (225, 48, 52), 1.1))
    save(black_sword, out / "SprkCostumeTex.Siegfried_BlackKing_Weapon.png")
    emerald_sword = weapon.copy()
    apply(emerald_sword, blade, ramp(stretch(wy, blade), (70, 64, 52), (255, 250, 236), 1.15))
    apply(emerald_sword, wgold, ramp(stretch(wy, wgold), (96, 60, 8), (255, 222, 120), 0.95))
    save(emerald_sword, out / "SprkCostumeTex.Siegfried_EmeraldKing_Weapon.png")
    save(npc_tex["NPC_Siegfried_Eye_D"], out / "SprkCostumeTex.Siegfried_EmeraldKing_Eye.png")
    print("cape px", int(cape.sum()), "face px", int(face.sum()), "cracks", int(crack.sum()))


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
