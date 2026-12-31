"""Draws the posters and screenshots in media/ with Chrome.

    python3 media/make.py preview.html /path/to/chrome

preview.html is the `website-preview` artifact of a CI run. It holds the real
screens of the program, so posters never show something that does not exist.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FONTS = (ROOT / "site/fonts").as_uri()
LOGO = (ROOT / "site/logo.svg").read_text("utf-8")

HEADLINE = "Ditch Windows.<br>Keep your stuff."
PITCH = "Pack your apps, Wi-Fi, fonts, theme and files on Windows. Unpack them on Linux."
NEWS = "Version 1.0 is out now."
ADDRESS = "mithun-srinivasan.github.io/ditch-windows"

# Everything is placed by hand, because each poster has a fixed size.
STYLE = f"""
@font-face {{ font-family: Anybody; src: url({FONTS}/anybody.woff2); font-weight: 100 900; font-stretch: 50% 150%; }}
@font-face {{ font-family: Atkinson; src: url({FONTS}/atkinson.woff2); font-weight: 200 800; }}
* {{ margin: 0; box-sizing: border-box; }}
body {{ background: #ffc832; color: #2e2459; font-family: Atkinson; position: relative; overflow: hidden; }}
h1 {{ font: 850 1em/.96 Anybody; font-stretch: 105%; letter-spacing: -.03em; position: absolute; white-space: nowrap; }}
p {{ position: absolute; font-weight: 500; line-height: 1.35; }}
.logo {{ position: absolute; }}
.logo svg {{ display: block; height: 100%; }}
.terminal {{ position: absolute; background: #2e2459; color: #fff; border-radius: 14px; overflow: hidden; border: 4px solid #2e2459; }}
pre {{ font-family: Consolas, monospace; line-height: 1.32; margin: 0; }}
pre span {{ padding-block: .2em; }}
.bar {{ position: absolute; left: 0; right: 0; bottom: 0; background: #2e2459; color: #fff; display: flex; align-items: center; justify-content: space-between; font-weight: 750; }}
.bar b {{ color: #ffc832; }}
"""


def terminal_width(font_size):
    """How wide a terminal gets: 82 characters and the border."""
    return 82 * font_size * 0.5498 + 8


def headline(left, top, size):
    """The two big lines."""
    return f'<h1 style="left:{left:.0f}px;top:{top}px;font-size:{size}px">{HEADLINE}</h1>'


def text(words, left, top, size, width, more=""):
    """A paragraph. `more` is extra CSS."""
    place = f"left:{left:.0f}px;top:{top}px;font-size:{size}px;width:{width}px;{more}"
    return f'<p style="{place}">{words}</p>'


def logo(height, top, side):
    """The logo. `side` says where it is, such as `right:20px`."""
    return f'<div class="logo" style="height:{height}px;top:{top}px;{side}">{LOGO}</div>'


def terminal(screen, left, top, font_size):
    """A window with one of the screens."""
    return (
        f'<div class="terminal" style="left:{left:.0f}px;top:{top}px">'
        f'<pre style="font-size:{font_size}px">{screen}</pre></div>'
    )


def bar(height, font_size, margin):
    """The address, along the bottom."""
    return (
        f'<div class="bar" style="height:{height}px;padding:0 {margin}px;font-size:{font_size}px">'
        f"<span>{ADDRESS}</span><b>Free. Open source.</b></div>"
    )


def render(name, width, height, body, scale=1):
    """Lets Chrome turn some HTML into media/NAME.png."""
    size = f"body {{ width: {width}px; height: {height}px; }}"
    html = f"<!doctype html><meta charset=utf-8><style>{STYLE}{size}</style>{body}"
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        page = Path(folder) / "page.html"
        page.write_text(html, "utf-8")
        options = [
            "--headless=new",
            "--disable-gpu",
            "--hide-scrollbars",
            "--allow-file-access-from-files",
            f"--user-data-dir={folder}/profile",
            f"--force-device-scale-factor={scale}",
            "--virtual-time-budget=3000",
            f"--window-size={width},{height}",
            f"--screenshot={ROOT / 'media' / name}.png",
        ]
        subprocess.run([sys.argv[2], *options, page.as_uri()], capture_output=True, timeout=40)


def main():
    """Draws all five pictures."""
    preview = Path(sys.argv[1]).read_text("utf-8")
    home, restore = re.findall(r"(?s)<pre[^>]*>(.*?)</pre>", preview)

    # The terminal decides the margin of the tall posters.
    margin = (1080 - terminal_width(21)) / 2
    bold = "font-weight:750"

    # Instagram and LinkedIn
    render(
        "poster-portrait",
        1080,
        1350,
        headline(margin - 4, 54, 102)
        + text(PITCH, margin, 312, 38, 440)
        + text(NEWS, margin, 592, 30, 440, bold)
        + logo(490, 266, f"right:{margin + 8:.0f}px")
        + terminal(restore, margin, 752, 21)
        + bar(96, 28, round(margin)),
    )

    # X, Reddit and link previews
    render(
        "poster-landscape",
        1600,
        900,
        headline(60, 58, 112)
        + text(PITCH, 64, 316, 36, 520)
        + text(NEWS, 64, 600, 30, 520, bold)
        + logo(375, 20, "left:1166px")
        + terminal(restore, 1600 - 64 - terminal_width(19.5), 392, 19.5)
        + bar(92, 30, 64),
    )

    # Stories
    render(
        "poster-story",
        1080,
        1920,
        headline(margin - 4, 236, 102)
        + text(PITCH, margin, 520, 40, 420)
        + text(NEWS, margin, 860, 32, 430, bold)
        + logo(560, 462, f"right:{margin - 6:.0f}px")
        + terminal(restore, margin, 1018, 21)
        + text(ADDRESS, 0, 1706, 40, 1080, bold + ";text-align:center"),
    )

    # The screens on their own, at twice the size
    width, height = round(terminal_width(20)), round(23 * 20 * 1.32 + 24)
    plain = "<style>body { background: #2e2459; } .terminal { border-radius: 0; }</style>"
    for name, screen in (("tui-home", home), ("tui-restore", restore)):
        render(name, width, height, plain + terminal(screen, 0, 0, 20), scale=2)


main()
