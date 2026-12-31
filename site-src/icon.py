"""Draws assets/icon.ico, the icon of ditch-windows.exe, from site/icon.svg.

    python3 site-src/icon.py /path/to/chrome        # from the project folder

Chrome draws each size on its own, which is sharper than shrinking one picture.
Small sizes are stored as bitmaps and the largest as PNG, as Windows expects.
"""

import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

SIZES = [16, 20, 24, 32, 48, 64, 256]


def screenshot(chrome, svg, size, folder):
    """Lets Chrome draw the logo, and returns the PNG file."""
    page, picture = folder / f"{size}.html", folder / f"{size}.png"
    sized = svg.replace("<svg", f'<svg width="{size}" height="{size}"', 1)
    page.write_text(f"<style>*{{margin:0}}svg{{display:block}}</style>{sized}", "utf-8")
    options = [
        "--headless=new",
        "--disable-gpu",
        "--hide-scrollbars",
        "--default-background-color=00000000",
        f"--user-data-dir={folder / 'profile'}",
        "--window-size=600,600",
        f"--screenshot={picture}",
    ]
    subprocess.run([chrome, *options, page.as_uri()], capture_output=True, timeout=30)
    return picture.read_bytes()


def paeth(left, above, corner):
    """The guess that PNG's fifth filter makes: the closest of three neighbors."""
    guess = left + above - corner
    return min((left, above, corner), key=lambda value: abs(guess - value))


def pixels(png, size):
    """Unpacks a PNG file into rows of RGBA bytes, cut to size by size pixels."""
    width, _, depth, kind = struct.unpack(">IIBB", png[16:26])
    assert (depth, kind) == (8, 6), "expected 8 bits each of red, green, blue, alpha"

    # The picture is spread over the IDAT parts of the file.
    packed, position = b"", 8
    while position < len(png):
        (length,) = struct.unpack(">I", png[position : position + 4])
        if png[position + 4 : position + 8] == b"IDAT":
            packed += png[position + 8 : position + 8 + length]
        position += 12 + length
    data = zlib.decompress(packed)

    # Each row starts with a filter: what was subtracted from every byte.
    stride = width * 4
    above, rows = bytearray(stride), []
    for y in range(size):
        start = y * (stride + 1)
        kind, row = data[start], bytearray(data[start + 1 : start + 1 + stride])
        for i in range(stride):
            left = row[i - 4] if i > 3 else 0
            corner = above[i - 4] if i > 3 else 0
            guess = [0, left, above[i], (left + above[i]) // 2, paeth(left, above[i], corner)]
            row[i] = (row[i] + guess[kind]) & 255
        above = row
        rows.append(bytes(row[: size * 4]))
    return rows


def as_png(rows, size):
    """Packs rows into a PNG file."""

    def part(name, data):
        check = zlib.crc32(name + data)
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", check)

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    data = zlib.compress(b"".join(b"\0" + row for row in rows), 9)
    signature = b"\x89PNG\r\n\x1a\n"
    return signature + part(b"IHDR", header) + part(b"IDAT", data) + part(b"IEND", b"")


def as_bitmap(rows, size):
    """Packs rows into a bitmap: upside down, and blue before red."""
    data = bytearray()
    for row in reversed(rows):
        for i in range(0, size * 4, 4):
            red, green, blue, alpha = row[i : i + 4]
            data += bytes((blue, green, red, alpha))
    # The height counts double, because an old-style mask follows the picture.
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(data), 0, 0, 0, 0)
    mask = bytes((size + 31) // 32 * 4 * size)
    return header + bytes(data) + mask


def main():
    """Draws every size and puts them into one file."""
    svg = Path("site/icon.svg").read_text("utf-8")
    pictures = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        for size in SIZES:
            rows = pixels(screenshot(sys.argv[1], svg, size, Path(folder)), size)
            pictures.append(as_png(rows, size) if size == 256 else as_bitmap(rows, size))

    # A list of contents comes first: the size of each picture and where it is.
    contents = struct.pack("<HHH", 0, 1, len(SIZES))
    offset = len(contents) + 16 * len(SIZES)
    for size, picture in zip(SIZES, pictures):
        # A size of 256 is written as 0.
        side = size % 256
        contents += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(picture), offset)
        offset += len(picture)
    Path("assets/icon.ico").write_bytes(contents + b"".join(pictures))


main()
