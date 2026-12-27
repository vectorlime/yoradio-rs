# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow>=12"]
# ///
"""Draws the digits of the digital clock from the font DSEG7 Modern, https://github.com/keshikan/DSEG.

usage: uv run tools/import-assets/clock.py <DSEG7Modern-Regular.ttf> crates/ui/assets

Writes clock56.yof and clock28.yof; the layout is described in crates/ui/src/font.rs. The digits are
a little narrower than in DSEG, and the 7 has three segments instead of four.
"""

import struct
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont

# Name, line height, box of a digit (x, y from the baseline, width, height), advance of a digit and
# of the colon.
SIZES = [
    ("clock56", 160, (9, -100, 61, 102), 78, 35),
    ("clock28", 80, (4, -49, 31, 51), 39, 16),
]
FIRST, LAST = " ", ":"
# The size of the drawing that is made smaller.
UNITS = 2000


def draw(font, letter):
    image = Image.new("L", (UNITS, 2 * UNITS))
    ImageDraw.Draw(image).text((0, UNITS // 2), letter, font=font, fill=255)
    return image


def ink(font, letter):
    """The letter, cut to the box of the digit 8, which has all segments."""
    return draw(font, letter).crop(draw(font, "8").getbbox())


def digit(font, letter):
    if letter == "7":
        # The 3 lacks the segment at the upper left.
        return ImageChops.darker(ink(font, "7"), ink(font, "3"))
    return ink(font, letter)


def glyph(font, letter, size):
    """Width, height, advance, x, y and the bits of the ink."""
    _, _, (x, y, width, height), advance, narrow = size
    if letter == " ":
        return (0, 0, narrow, 0, 0), b""
    if letter == ":":
        image = draw(font, ":")
        image = image.crop(image.getbbox())
        # The dots stay round.
        scale = height / ink(font, "8").height
        colon = round(image.width * scale), round(image.height * scale)
        x, y = (narrow - colon[0]) // 2, y + (height - colon[1]) // 2
        (width, height), advance = colon, narrow
    elif letter.isdigit():
        image = digit(font, letter)
    else:
        return (0, 0, 0, 0, 0), b""
    image = image.resize((width, height), Image.Resampling.BOX).point(lambda tone: 255 * (tone >= 128))
    left, top, right, bottom = image.getbbox()
    image = image.crop((left, top, right, bottom))
    bits = [tone != 0 for tone in image.tobytes()]
    bits += [False] * (-len(bits) % 8)
    packed = bytes(
        sum(bit << (7 - i) for i, bit in enumerate(bits[at : at + 8])) for at in range(0, len(bits), 8)
    )
    return (image.width, image.height, advance, x + left, y + top), packed


def build(font, size):
    table, bitmaps = b"", b""
    for code in range(ord(FIRST), ord(LAST) + 1):
        metrics, bits = glyph(font, chr(code), size)
        table += struct.pack("<HBBBbb", len(bitmaps), *metrics)
        bitmaps += bits
    return b"YOF1" + struct.pack("<HHH", ord(FIRST), ord(LAST), size[1]) + table + bitmaps


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    source, target = map(Path, sys.argv[1:])
    font = ImageFont.truetype(source, UNITS)
    if font.getname() != ("DSEG7 Modern", "Regular"):
        sys.exit(f"{source} is {font.getname()}")
    for size in SIZES:
        (target / f"{size[0]}.yof").write_bytes(build(font, size))


if __name__ == "__main__":
    main()
