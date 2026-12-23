#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Draw the M1 test sheet (docs/05): text in several scripts, a photo, gradients and saturated
swatches, in a light and a dark version. Needs Pillow with raqm, and Noto fonts.

    python3 scripts/test-sheet.py OUT_DIR [--photo PICTURE]

The photo is any picture on this computer (default: a Fedora or GNOME wallpaper if one is
installed). Sheets are written to OUT_DIR and are not committed.
"""
import argparse, colorsys, pathlib, sys
from PIL import Image, ImageDraw, ImageFont, features

W, H = 1404, 1872                     # a 7.8 inch panel at 300 ppi, portrait
PT = 300 / 72                         # pixels per point at 300 ppi

FONTS = {
    "latin": ["/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf", "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf"],
    "serif": ["/usr/share/fonts/google-noto-vf/NotoSerif[wght].ttf", "/usr/share/fonts/dejavu-serif-fonts/DejaVuSerif.ttf"],
    "hebrew": ["/usr/share/fonts/google-noto-vf/NotoSansHebrew[wght].ttf"],
    "arabic": ["/usr/share/fonts/google-noto-vf/NotoSansArabic[wght].ttf"],
    "ja": ["/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc"],
    "zh": ["/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc"],
    "thai": ["/usr/share/fonts/google-noto-vf/NotoSansThai[wght].ttf"],
}
PHOTOS = ["/usr/share/backgrounds/fedora-workstation/petals_light.webp",
          "/usr/share/backgrounds/fedora-workstation/glasscurtains_light.webp"]

# Reference colors (docs/02) and the Signal theme's control colors (docs/11).
SWATCHES = [("white", "#ffffff"), ("black", "#000000"), ("gray", "#808080"), ("red", "#ff0000"),
            ("green", "#00ff00"), ("blue", "#0000ff"), ("yellow", "#ffff00"), ("cyan", "#00ffff"),
            ("magenta", "#ff00ff"), ("skin", "#e0ac69"), ("navy", "#1f3a5f"), ("accent", "#1f3a5f"),
            ("wifi", "#7ccf9a"), ("bluetooth", "#84b8f4"), ("airplane", "#f9ab66"), ("color", "#f3a6cd"),
            ("dark", "#c3b2ef"), ("fast", "#f8d233"), ("dark accent", "#8fc0ea"), ("light gray", "#cccccc")]

# Short public-domain or common phrases.
LINES = [("latin", "The quick brown fox jumps over the lazy dog. 0123456789", "ltr"),
         ("latin", "Съешь же ещё этих мягких булок.", "ltr"),
         ("hebrew", "ספר טוב הוא חבר נאמן", "rtl"),
         ("arabic", "القراءة غذاء العقل والروح", "rtl"),
         ("ja", "吾輩は猫である。名前はまだ無い。", "ja"),
         ("zh", "学而时习之，不亦说乎。", "zh-Hans"),
         ("thai", "การอ่านหนังสือทำให้เราฉลาด", "ltr")]


COLLECTION_FACE = {"ja": 0, "zh": 2}   # Noto Sans CJK: JP, KR, SC, TC, HK


def font(kind, size, weight="Regular"):
    for path in FONTS[kind]:
        if pathlib.Path(path).exists():
            index = COLLECTION_FACE.get(kind, 0) if path.endswith(".ttc") else 0
            f = ImageFont.truetype(path, round(size * PT), index=index)
            try:                                       # variable fonts start at their first instance
                f.set_variation_by_name(weight)
            except (OSError, ValueError):
                pass
            return f
    sys.exit(f"no font for {kind}: install Noto fonts")


def sheet(photo, dark):
    bg, fg = ((0, 0, 0), (255, 255, 255)) if dark else ((255, 255, 255), (0, 0, 0))
    img = Image.new("RGB", (W, H), bg)
    d = ImageDraw.Draw(img)
    m = round(5 / 25.4 * 300)                               # 5 mm page margin
    y = m
    d.text((m, y), "Kore Ink test sheet" + (" (dark)" if dark else ""), font=font("latin", 13, "Bold"), fill=fg)
    y += round(13 * PT * 1.6)
    for size in (8, 10, 12):
        d.text((m, y), f"{size} pt: Reading on e-ink should be crisp, calm and easy.", font=font("serif", size), fill=fg)
        y += round(size * PT * 1.5)
    d.text((m, y), "Gray body text #777777 dithers and looks rough (docs/04).", font=font("latin", 10), fill=(119, 119, 119))
    y += round(10 * PT * 1.6)
    for kind, text, direction in LINES:
        f = font(kind, 10)
        kw = {}
        if direction == "rtl":
            kw = dict(direction="rtl", anchor="ra")
            d.text((W - m, y), text, font=f, fill=fg, **kw)
        elif direction in ("ja", "zh-Hans"):
            d.text((m, y), text, font=f, fill=fg, language=direction)
        else:
            d.text((m, y), text, font=f, fill=fg)
        y += round(10 * PT * 1.6)

    # Photo, right half; swatches, left half.
    top = y + m // 2
    half = (W - 3 * m) // 2
    cols = 5
    size = half // cols
    block = size * ((len(SWATCHES) + cols - 1) // cols)
    if photo:
        p = Image.open(photo).convert("RGB")
        scale = max(half / p.width, block / p.height)
        p = p.resize((round(p.width * scale), round(p.height * scale)), Image.LANCZOS)
        left, upper = (p.width - half) // 2, (p.height - block) // 2
        img.paste(p.crop((left, upper, left + half, upper + block)), (2 * m + half, top))
    label = font("latin", 5)
    for i, (name, hexcolor) in enumerate(SWATCHES):
        x0, y0 = m + (i % cols) * size, top + (i // cols) * size
        d.rectangle((x0 + 3, y0 + 3, x0 + size - 4, y0 + size - 4), fill=hexcolor, outline=fg, width=2)
        r, g, b = Image.new("RGB", (1, 1), hexcolor).getpixel((0, 0))
        text_color = (0, 0, 0) if 0.2126 * r + 0.7152 * g + 0.0722 * b > 140 else (255, 255, 255)
        d.text((x0 + 8, y0 + size - 8), name, font=label, fill=text_color, anchor="ld")
    y = top + block + m // 2

    # Gradients: gray, hues at full and pastel strength, navy to white, skin to white.
    bar = 44
    ramps = [
        lambda t: (round(255 * t),) * 3,
        lambda t: tuple(round(255 * c) for c in colorsys.hsv_to_rgb(t, 1, 1)),
        lambda t: tuple(round(255 * c) for c in colorsys.hsv_to_rgb(t, 0.35, 0.95)),
        lambda t: tuple(round(c + (255 - c) * t) for c in (0x1f, 0x3a, 0x5f)),
        lambda t: tuple(round(c + (255 - c) * t) for c in (0xe0, 0xac, 0x69)),
    ]
    for ramp in ramps:
        for x in range(W - 2 * m):
            d.line((m + x, y, m + x, y + bar - 6), fill=ramp(x / (W - 2 * m - 1)))
        y += bar
    # Fine lines and a checkerboard, then white on black and black on white text.
    for i, width in enumerate((1, 2, 3, 4)):
        d.line((m, y + i * 12, W // 2, y + i * 12), fill=fg, width=width)
    for cy in range(0, 48, 2):
        for cx in range(0, 200, 2):
            if (cx // 2 + cy // 2) % 2 == 0:
                d.point((W // 2 + m + cx, y + cy), fill=fg)
    y += 64
    d.rectangle((m, y, W - m, y + round(10 * PT * 2)), fill=fg)
    d.text((2 * m, y + round(10 * PT * 0.4)), "Inverted text: selected rows and pressed buttons", font=font("latin", 10), fill=bg)
    return img


def main():
    a = argparse.ArgumentParser()
    a.add_argument("out")
    a.add_argument("--photo")
    args = a.parse_args()
    if not features.check("raqm"):
        sys.exit("Pillow needs raqm for Hebrew, Arabic and Thai")
    photo = args.photo or next((p for p in PHOTOS if pathlib.Path(p).exists()), None)
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    for dark in (False, True):
        path = out / ("sheet-dark.png" if dark else "sheet-light.png")
        sheet(photo, dark).save(path)
        print(path)


if __name__ == "__main__":
    main()
