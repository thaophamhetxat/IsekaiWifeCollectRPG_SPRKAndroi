#!/usr/bin/env python3
"""Hero 103 Siegfried's portraits and icons from in-game renders.

NOTE (2026-12-18): the 124x124 icons and 256x632 hero cards of all four forms are now Sư Huynh's
hand-drawn art (assets/heros/Siegfried/portrait_*), copied unchanged; do not regenerate them with
this script. Only the 301x323 battle portraits (SprkPortraits.Battle_Siegfried*) still come from it.

The renders come from the game itself: an automation client started with
SPRK_SIEGFRIED_PORTRAIT_BAKE=<folder> (SprkImageRecovery/SprkSiegfriedPortraitBake.cs) writes
<costume>.png, 1024x2048 with a transparent background, for costumes 10305 (raid form),
10306 (NPC form), 10307 (Black King) and 10308 (Emerald King), each in its hero-screen idle.

    python client/tools/SiegfriedArt/make_portraits.py <render folder> client/managed/SprkImageRecovery

writes, per form (Corrupted, Npc, BlackKing, EmeraldKing):
  SprkIcons.Siegfried_<form>.png            124x124  hero icon (Icon/Creature/Hero/...)
  SprkPortraits.Hero_Siegfried_<form>.png   256x632  hero card portrait (Portrait/Hero/...)
  SprkPortraits.Battle_Siegfried[_<form>].png 301x323 battle portrait, transparent like the heroes'
Icons and cards get a plain gradient backdrop in the costume's colours (no drawn art).
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

FORMS = {
    10305: ("Corrupted", (60, 52, 74), (22, 18, 28), (170, 150, 190)),
    10306: ("Npc", (42, 62, 92), (16, 22, 34), (160, 190, 230)),
    10307: ("BlackKing", (70, 18, 24), (14, 7, 9), (210, 60, 70)),
    10308: ("EmeraldKing", (26, 70, 52), (9, 24, 18), (235, 215, 140)),
}


def backdrop(size, top, bottom, glow, center):
    w, h = size
    y = np.linspace(0, 1, h)[:, None]
    base = np.array(top, float) * (1 - y[..., None]) + np.array(bottom, float) * y[..., None]
    base = np.repeat(base, w, axis=1)
    yy, xx = np.mgrid[0:h, 0:w]
    d = np.sqrt(((xx - center[0]) / (w * 0.75)) ** 2 + ((yy - center[1]) / (h * 0.45)) ** 2)
    g = np.clip(1 - d, 0, 1) ** 2 * 0.55
    base = base * (1 - g[..., None]) + np.array(glow, float) * g[..., None]
    rng = np.random.default_rng(103)
    noise = Image.fromarray((rng.random((h // 8 + 1, w // 8 + 1)) * 255).astype("uint8")).resize((w, h), Image.BICUBIC)
    base += (np.asarray(noise, float)[..., None] - 128) * 0.06
    return Image.fromarray(np.clip(base, 0, 255).astype("uint8")).convert("RGBA")


def clean(render):
    """Drops the faint glow the preview's rim light and bloom leave around the model."""
    px = np.asarray(render).astype(float)
    px[..., 3] = np.clip((px[..., 3] - 24) / (255 - 24), 0, 1) * 255
    return Image.fromarray(px.astype("uint8"), "RGBA")


def head(render):
    a = np.asarray(render)[..., 3] > 40
    rows = np.where(a.any(axis=1))[0]
    top = rows[0]
    band = a[top:top + 140]
    xs = np.where(band.any(axis=0))[0]
    return top, int((xs[0] + xs[-1]) / 2)


def crop(render, cx, top, w, h):
    box = (cx - w // 2, top, cx - w // 2 + w, top + h)
    return render.crop(box)


def main(src, out):
    src, out = Path(src), Path(out)
    for costume, (form, top_c, bottom_c, glow) in FORMS.items():
        render = clean(Image.open(src / f"{costume}.png").convert("RGBA"))
        top, cx = head(render)
        # Card: head to hips, like the heroes' 256x632 portraits. The hero cards hide about the top
        # sixth of the portrait, so the head starts a fifth of the way down.
        card = crop(render, cx, top - 240, 466, 1150).resize((256, 632), Image.LANCZOS)
        bg = backdrop((256, 632), top_c, bottom_c, glow, (128, 120))
        bg.alpha_composite(card)
        bg.convert("RGB").save(out / f"SprkPortraits.Hero_Siegfried_{form}.png", optimize=True)
        # Icon: face and shoulders.
        icon = crop(render, cx, top - 20, 300, 300).resize((124, 124), Image.LANCZOS)
        bg = backdrop((124, 124), top_c, bottom_c, glow, (62, 50))
        bg.alpha_composite(icon)
        bg.convert("RGB").save(out / f"SprkIcons.Siegfried_{form}.png", optimize=True)
        # Battle portrait: transparent bust, 301x323.
        bust = crop(render, cx, top - 30, 470, 504).resize((301, 323), Image.LANCZOS)
        name = "SprkPortraits.Battle_Siegfried.png" if form == "Corrupted" else f"SprkPortraits.Battle_Siegfried_{form}.png"
        bust.save(out / name, optimize=True)
        print(form, "head top", top, "x", cx)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
