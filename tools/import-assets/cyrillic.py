# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow>=12"]
# ///
"""Draws what the fonts of the C++ project lack: Cyrillic letters in the same style and sizes, and
the digits of the flip clock.

usage: uv run tools/import-assets/cyrillic.py <directory with the DejaVu fonts> crates/ui/assets

Writes *-cyrillic.yof and flip*.yof; the layout is described in crates/ui/src/font.rs. The Latin letters are
drawn too and compared with the imported fonts, so a wrong font is noticed.
"""

import struct
import sys
from pathlib import Path

from PIL import ImageFont

FONTS = [
    ("DejaVuSans.ttf", 14, "sans14"),
    ("DejaVuSans.ttf", 19, "sans19"),
    ("DejaVuSans.ttf", 22, "sans22"),
    ("DejaVuSans-Bold.ttf", 14, "bold14"),
    ("DejaVuSans-Bold.ttf", 20, "bold20"),
    ("DejaVuSans-Bold.ttf", 24, "bold24"),
    ("DejaVuSans-Bold.ttf", 27, "bold27"),
]
DIGIT_FONTS = [
    ("DejaVuSans-Bold.ttf", 75, "flip75"),
    ("DejaVuSans-Bold.ttf", 39, "flip39"),
]
ASCII = (0x20, 0x7E)
DIGITS = (0x30, 0x39)
CYRILLIC = (0x400, 0x491)


# The size at which one pixel is one unit of the font.
UNITS = 2048


def load(path, points):
    """The font at this size and at the size of its units."""
    basic = ImageFont.Layout.BASIC
    return [ImageFont.truetype(path, size, layout_engine=basic) for size in (points * 96 / 72, UNITS)]


def draw(fonts, letter):
    """Width, height, advance, x, y and the bits of the ink."""
    font, units = fonts
    # The advance of the small font itself is adjusted to its pixels; FreeType counts in 1/64.
    advance = round(round(units.getlength(letter) * round(font.size * 64) / UNITS) / 64)
    mask, (x, y) = font.getmask2(letter, mode="1", anchor="ls")
    box = mask.getbbox() if all(mask.size) else None
    if box is None:
        return (0, 0, advance, 0, 0), b""
    left, top, right, bottom = box
    bits = [mask.getpixel((i, j)) != 0 for j in range(top, bottom) for i in range(left, right)]
    bits += [False] * (-len(bits) % 8)
    packed = bytes(
        sum(bit << (7 - i) for i, bit in enumerate(bits[at : at + 8])) for at in range(0, len(bits), 8)
    )
    return (right - left, bottom - top, advance, x + left, y + top), packed


def build(fonts, first, last):
    height = sum(fonts[0].getmetrics())
    table, bitmaps = b"", b""
    for code in range(first, last + 1):
        metrics, bits = draw(fonts, chr(code))
        table += struct.pack("<HBBBbb", len(bitmaps), *metrics)
        bitmaps += bits
    return b"YOF1" + struct.pack("<HHH", first, last, height) + table + bitmaps


def shapes(data, first, last):
    """The ink of every glyph of a file. Without the advance, which may be rounded differently."""
    start, end, _ = struct.unpack_from("<HHH", data, 4)
    bitmaps = 10 + (end - start + 1) * 7
    for code in range(first, last + 1):
        offset, width, height, _, x, y = struct.unpack_from("<HBBBbb", data, 10 + (code - start) * 7)
        size = (width * height + 7) // 8
        yield (width, height, x, y), data[bitmaps + offset :][:size]


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    source, target = map(Path, sys.argv[1:])
    for file, points, name in FONTS:
        fonts = load(source / file, points)
        imported = (target / f"{name}.yof").read_bytes()
        if list(shapes(build(fonts, *ASCII), *ASCII)) != list(shapes(imported, *ASCII)):
            sys.exit(f"{file} at {points} pt does not look like {name}.yof")
        (target / f"{name}-cyrillic.yof").write_bytes(build(fonts, *CYRILLIC))
    for file, points, name in DIGIT_FONTS:
        (target / f"{name}.yof").write_bytes(build(load(source / file, points), *DIGITS))


if __name__ == "__main__":
    main()
