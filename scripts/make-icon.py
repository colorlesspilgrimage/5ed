#!/usr/bin/env python3
import math
import struct
import sys
import zlib
from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
TILE_TOP = (36, 41, 51)
TILE_BOTTOM = (18, 21, 27)
EDGE = (64, 72, 88)
GREEN = (74, 222, 128)
AMBER = (255, 184, 76)


def tile_mask(size, inset, radius):
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle((inset, inset, size - 1 - inset, size - 1 - inset), radius=radius, fill=255)
    return mask


def gradient(size, top, bottom):
    image = Image.new("RGBA", (size, size))
    pixels = image.load()
    for y in range(size):
        t = y / (size - 1)
        color = tuple(round(a + (b - a) * t) for a, b in zip(top, bottom)) + (255,)
        for x in range(size):
            pixels[x, y] = color
    return image


def stroke_line(draw, a, b, width, color):
    draw.line((a, b), fill=color, width=width)
    for x, y in (a, b):
        draw.ellipse((x - width / 2, y - width / 2, x + width / 2, y + width / 2), fill=color)


def stroke_arc(draw, center, radius, start, end, width, color):
    cx, cy = center
    outer = radius + width / 2
    draw.arc((cx - outer, cy - outer, cx + outer, cy + outer), start=start, end=end, fill=color, width=width)
    for angle in (start, end):
        x = cx + radius * math.cos(math.radians(angle))
        y = cy + radius * math.sin(math.radians(angle))
        draw.ellipse((x - width / 2, y - width / 2, x + width / 2, y + width / 2), fill=color)


def draw_icon():
    inset, radius = 64, 200
    icon = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    icon.paste(gradient(SIZE, TILE_TOP, TILE_BOTTOM), (0, 0), tile_mask(SIZE, inset, radius))
    edge = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    ImageDraw.Draw(edge).rounded_rectangle((inset, inset, SIZE - 1 - inset, SIZE - 1 - inset),
                                           radius=radius, outline=EDGE + (255,), width=10)
    icon = Image.alpha_composite(icon, edge)

    glyph = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    draw = ImageDraw.Draw(glyph)
    w = 104
    left, top, right = 300, 262, 614
    center, r = (450, 628), 176
    stem_end_angle = 218
    stem_bottom = (center[0] + r * math.cos(math.radians(stem_end_angle)),
                   center[1] + r * math.sin(math.radians(stem_end_angle)))
    stroke_line(draw, (left, top), (right, top), w, GREEN + (255,))
    stroke_line(draw, (left, top), (left, stem_bottom[1]), w, GREEN + (255,))
    stroke_line(draw, (left, stem_bottom[1]), stem_bottom, w, GREEN + (255,))
    stroke_arc(draw, center, r, stem_end_angle, 495, w, GREEN + (255,))
    draw.rounded_rectangle((722, 556, 800, 812), radius=20, fill=AMBER + (255,))
    return Image.alpha_composite(icon, glyph)


def png_uncompressed(image):
    width, height = image.size
    raw = b"".join(b"\x00" + image.tobytes()[y * width * 4:(y + 1) * width * 4] for y in range(height))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff)

    return (b"\x89PNG\r\n\x1a\n" +
            chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) +
            chunk(b"IDAT", zlib.compress(raw, 0)) +
            chunk(b"IEND", b""))


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "packaging"
    icon = draw_icon()
    for size in (128, 256):
        icon.resize((size, size), Image.LANCZOS).save(out / f"icon-{size}.png", optimize=True)
    (out / "5ed.png").write_bytes(png_uncompressed(icon.resize((48, 48), Image.LANCZOS)))


if __name__ == "__main__":
    main()
