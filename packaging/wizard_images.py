"""Draw the installer's wizard images from the Retroloom icon (retroloom.svg).

Writes packaging/wizard/large-<w>x<h>.png (Welcome and Finish pages) and
packaging/wizard/small-<n>.png (top-right corner of the other pages) at the
image area sizes Inno Setup 6.6 uses for 100 % to 250 % scaling. Standard
library only. Run it again after changing the icon:

    python3 packaging/wizard_images.py
"""

import os
import struct
import zlib

NAVY = (0x19, 0x2D, 0x3E)
MINT = (0x48, 0xDA, 0xB3)
ORANGE = (0xFF, 0xB3, 0x56)

# The icon's pixel "R" from retroloom.svg as disjoint rectangles (x0, y0, x1, y1),
# in the SVG's 256 x 256 coordinates.
GLYPH = [
    (48, 44, 88, 214),
    (88, 44, 190, 80),
    (190, 64, 208, 132),
    (166, 80, 190, 132),
    (88, 116, 166, 132),
    (88, 132, 188, 152),
    (106, 152, 156, 170),
    (106, 170, 176, 174),
    (126, 174, 176, 188),
    (126, 188, 204, 194),
    (146, 194, 204, 214),
]
ACCENT = (48, 44, 88, 80)
GLYPH_BOX = (48, 44, 208, 214)

LARGE = [(202, 386), (269, 515), (336, 643), (430, 824), (534, 1022)]
SMALL = [58, 77, 97, 124, 159]


def coverage(rect, px, py, scale, ox, oy):
    """Share of pixel (px, py) inside an SVG-space rectangle."""
    x0, x1 = ox + rect[0] * scale, ox + rect[2] * scale
    y0, y1 = oy + rect[1] * scale, oy + rect[3] * scale
    w = max(0.0, min(px + 1, x1) - max(px, x0))
    h = max(0.0, min(py + 1, y1) - max(py, y0))
    return w * h


def in_rounded(x, y):
    """Inside the icon's rounded square: x, y, 4..252, corner radius 50."""
    if not (4 <= x <= 252 and 4 <= y <= 252):
        return False
    cx = min(max(x, 54), 202)
    cy = min(max(y, 54), 202)
    return (x - cx) ** 2 + (y - cy) ** 2 <= 50 ** 2


def rounded_coverage(px, py, scale, ox, oy, n=4):
    hits = 0
    for i in range(n):
        for j in range(n):
            x = (px + (i + 0.5) / n - ox) / scale
            y = (py + (j + 0.5) / n - oy) / scale
            hits += in_rounded(x, y)
    return hits / (n * n)


def over(dst, color, alpha):
    """Composite a colour with coverage alpha over an RGBA pixel."""
    r, g, b, a = dst
    out = alpha + a * (1 - alpha)
    if out == 0:
        return (0, 0, 0, 0)
    mix = lambda c, d: (c * alpha + d * a * (1 - alpha)) / out
    return (mix(color[0], r), mix(color[1], g), mix(color[2], b), out)


def draw(w, h, scale, ox, oy, background, rounded):
    rows = []
    for py in range(h):
        row = bytearray()
        for px in range(w):
            pixel = (*background, 1.0) if background else (0, 0, 0, 0.0)
            if rounded:
                pixel = over(pixel, NAVY, rounded_coverage(px, py, scale, ox, oy))
            mint = sum(coverage(r, px, py, scale, ox, oy) for r in GLYPH)
            pixel = over(pixel, MINT, min(mint, 1.0))
            pixel = over(pixel, ORANGE, coverage(ACCENT, px, py, scale, ox, oy))
            row += bytes(round(c) for c in pixel[:3]) + bytes([round(pixel[3] * 255)])
        rows.append(bytes(row))
    return rows


def png(path, w, h, rows):
    chunk = lambda kind, data: (
        struct.pack(">I", len(data)) + kind + data
        + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    )
    raw = b"".join(b"\0" + r for r in rows)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(raw, 9)))
        f.write(chunk(b"IEND", b""))


def main():
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "wizard")
    os.makedirs(out, exist_ok=True)
    for w, h in LARGE:
        # The glyph alone on the icon's navy, 55 % of the width, above centre.
        gx0, gy0, gx1, gy1 = GLYPH_BOX
        scale = 0.55 * w / (gx1 - gx0)
        ox = w / 2 - (gx0 + gx1) / 2 * scale
        oy = 0.40 * h - (gy0 + gy1) / 2 * scale
        png(os.path.join(out, f"large-{w}x{h}.png"), w, h, draw(w, h, scale, ox, oy, NAVY, False))
    for n in SMALL:
        # The whole icon, transparent outside its rounded square.
        png(os.path.join(out, f"small-{n}.png"), n, n, draw(n, n, n / 256, 0, 0, None, True))


if __name__ == "__main__":
    main()
