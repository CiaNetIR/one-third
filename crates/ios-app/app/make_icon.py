"""Draws the app icon: a fighter climbing on full afterburner over the coast.

Usage: python3 make_icon.py <folder>    (needs Pillow)
Writes icon-1024.png and the sizes that iOS reads directly from an app.
"""

import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

SIZE = 2048
SIZES = {
    "AppIcon60x60@2x.png": 120,
    "AppIcon60x60@3x.png": 180,
    "AppIcon76x76@2x~ipad.png": 152,
    "AppIcon83.5x83.5@2x~ipad.png": 167,
}


def mix(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def gradient(stops):
    """Vertical gradient from (position, colour) pairs."""
    column = Image.new("RGB", (1, SIZE))
    for y in range(SIZE):
        t = y / (SIZE - 1)
        for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
            if t0 <= t <= t1:
                column.putpixel((0, y), mix(c0, c1, (t - t0) / (t1 - t0)))
    return column.resize((SIZE, SIZE))


def points(shape, side=1):
    """Shape in thousandths of the icon, relative to the centre line."""
    return [(SIZE * (0.5 + side * x / 1000), SIZE * y / 1000) for x, y in shape]


def glow(picture, shape, color, blur):
    layer = Image.new("RGB", picture.size)
    draw = ImageDraw.Draw(layer)
    for side in (-1, 1):
        draw.polygon(points(shape, side), fill=color)
    layer = layer.filter(ImageFilter.GaussianBlur(blur))
    return ImageChops.add(picture, layer)


def main(folder):
    folder.mkdir(parents=True, exist_ok=True)
    picture = gradient(
        [(0, (8, 20, 48)), (0.45, (22, 78, 138)), (0.74, (244, 150, 84)), (1, (92, 34, 52))]
    )
    # Afterburner: wide glow, flame, white core.
    picture = glow(picture, [(14, 700), (92, 700), (70, 1000), (30, 1000)], (150, 62, 16), 90)
    picture = glow(picture, [(20, 700), (80, 700), (58, 940), (44, 940)], (255, 140, 40), 22)
    picture = glow(picture, [(32, 700), (68, 700), (52, 850), (48, 850)], (255, 235, 190), 9)

    draw = ImageDraw.Draw(picture)
    light, dark = (226, 234, 242), (150, 164, 180)
    parts = [
        [(46, 560), (212, 716), (212, 762), (44, 716)],  # tailplane
        [(40, 330), (120, 400), (392, 600), (392, 652), (60, 640)],  # wing and strake
        [(0, 96), (20, 150), (34, 250), (52, 380), (90, 440), (96, 700), (0, 700)],  # body
    ]
    for shape in parts:
        draw.polygon(points(shape, -1), fill=light)
        draw.polygon(points(shape, 1), fill=dark)
    for side, color in ((-1, (190, 202, 214)), (1, (112, 126, 144))):
        draw.polygon(points([(66, 560), (112, 690), (112, 730), (78, 712)], side), fill=color)
        draw.polygon(points([(16, 696), (90, 696), (82, 722), (24, 722)], side), fill=(52, 58, 68))
    canopy = [(0, 196), (17, 236), (19, 300), (0, 352)]
    draw.polygon(points(canopy, -1), fill=(44, 82, 122))
    draw.polygon(points(canopy, 1), fill=(20, 44, 74))

    picture.resize((1024, 1024), Image.LANCZOS).save(folder / "icon-1024.png")
    for name, size in SIZES.items():
        picture.resize((size, size), Image.LANCZOS).save(folder / name)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
