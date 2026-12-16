#!/usr/bin/env python3
"""Generate the Vox Ice functional icon set (96px PNGs, transparent).

Original geometric glyphs drawn with PIL primitives — no third-party
icon font material. Palette follows docs/brand/tokens.json
(terracotta #C45A2E, ink #3B332A). Run: python3 packaging/gen_icons.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "assets" / "icons"
INK = (59, 51, 42, 255)
TERRA = (196, 90, 46, 255)
OCHRE = (217, 142, 50, 255)
GLACIER = (127, 182, 196, 255)
S = 96


def canvas():
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    return img, ImageDraw.Draw(img)


def save(img, name):
    OUT.mkdir(parents=True, exist_ok=True)
    img.save(OUT / f"{name}.png")


def icon_attach():
    img, d = canvas()
    d.rectangle([22, 22, 74, 74], outline=INK, width=7)
    d.line([48, 32, 48, 64], fill=TERRA, width=8)
    d.line([32, 48, 64, 48], fill=TERRA, width=8)
    save(img, "attach")


def icon_erase():
    img, d = canvas()
    d.line([28, 28, 68, 68], fill=TERRA, width=9)
    d.line([68, 28, 28, 68], fill=TERRA, width=9)
    save(img, "erase")


def icon_paint():
    img, d = canvas()
    d.polygon([(30, 18), (66, 18), (74, 52), (22, 52)], outline=INK, fill=None, width=6)
    d.rectangle([38, 52, 58, 66], fill=OCHRE)
    d.arc([30, 58, 74, 84], start=0, end=180, fill=TERRA, width=7)
    save(img, "paint")


def icon_box():
    img, d = canvas()
    d.rectangle([22, 30, 74, 74], outline=INK, width=7)
    d.line([22, 30, 48, 14], fill=INK, width=6)
    d.line([74, 30, 48, 14], fill=INK, width=6)
    d.line([48, 14, 48, 30], fill=INK, width=6)
    save(img, "box")


def icon_face():
    img, d = canvas()
    d.rectangle([18, 40, 78, 80], outline=INK, width=7)
    d.polygon([(18, 40), (38, 18), (78, 18), (78, 40)], fill=GLACIER)
    save(img, "face")


def icon_line():
    img, d = canvas()
    d.line([22, 74, 74, 22], fill=TERRA, width=8)
    d.ellipse([16, 68, 28, 80], fill=INK)
    d.ellipse([68, 16, 80, 28], fill=INK)
    save(img, "line")


def icon_circle():
    img, d = canvas()
    d.ellipse([20, 20, 76, 76], outline=INK, width=7)
    d.ellipse([42, 42, 54, 54], fill=TERRA)
    save(img, "circle")


def icon_select():
    img, d = canvas()
    for x0, y0, x1, y1 in [(16, 16, 80, 16), (80, 16, 80, 80), (80, 80, 16, 80), (16, 80, 16, 16)]:
        steps = 6
        for i in range(steps):
            if i % 2 == 0:
                xa = x0 + (x1 - x0) * i // steps
                xb = x0 + (x1 - x0) * (i + 1) // steps
                ya = y0 + (y1 - y0) * i // steps
                yb = y0 + (y1 - y0) * (i + 1) // steps
                d.line([xa, ya, xb, yb], fill=INK, width=6)
    save(img, "select")


def icon_pattern():
    img, d = canvas()
    for gy in range(3):
        for gx in range(3):
            cx, cy = 26 + gx * 22, 26 + gy * 22
            col = TERRA if (gx + gy) % 2 == 0 else OCHRE
            d.rectangle([cx - 8, cy - 8, cx + 8, cy + 8], fill=col)
    save(img, "pattern")


def icon_undo():
    img, d = canvas()
    d.arc([24, 22, 74, 72], start=40, end=300, fill=INK, width=7)
    d.polygon([(16, 34), (38, 26), (32, 50)], fill=TERRA)
    save(img, "undo")


def icon_redo():
    img, d = canvas()
    d.arc([22, 22, 72, 72], start=240, end=140, fill=INK, width=7)
    d.polygon([(80, 34), (58, 26), (64, 50)], fill=TERRA)
    save(img, "redo")


def icon_save():
    img, d = canvas()
    d.rectangle([22, 18, 74, 78], outline=INK, width=7)
    d.rectangle([34, 18, 58, 40], fill=GLACIER)
    d.rectangle([34, 52, 62, 78], fill=OCHRE)
    save(img, "save")


def icon_open():
    img, d = canvas()
    d.polygon([(16, 30), (42, 30), (50, 40), (80, 40), (80, 74), (16, 74)], outline=INK, fill=None, width=6)
    save(img, "open")


def icon_new():
    img, d = canvas()
    d.rectangle([26, 14, 70, 82], outline=INK, width=6)
    d.line([48, 34, 48, 62], fill=TERRA, width=8)
    d.line([34, 48, 62, 48], fill=TERRA, width=8)
    save(img, "new")


def icon_cube():
    img, d = canvas()
    d.polygon([(48, 12), (80, 30), (48, 48), (16, 30)], fill=GLACIER)
    d.polygon([(16, 30), (48, 48), (48, 84), (16, 66)], fill=TERRA)
    d.polygon([(48, 48), (80, 30), (80, 66), (48, 84)], fill=OCHRE)
    save(img, "cube")


ICONS = {
    "attach": icon_attach, "erase": icon_erase, "paint": icon_paint,
    "box": icon_box, "face": icon_face, "line": icon_line,
    "circle": icon_circle, "select": icon_select, "pattern": icon_pattern,
    "undo": icon_undo, "redo": icon_redo, "save": icon_save,
    "open": icon_open, "new": icon_new, "cube": icon_cube,
}

if __name__ == "__main__":
    for name, fn in ICONS.items():
        fn()
    print(f"wrote {len(ICONS)} icons to {OUT}")
