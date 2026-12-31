"""Draws the logo: site/logo.svg, site/hero.svg and site/icon.svg.

    python3 site-src/logo.py        # from the project folder

Edit the numbers here, never the .svg files. All shapes share one coordinate
system of about 850 units. Afterwards, run site-src/icon.py for the icon of the
program.
"""

INK = "#1b1a22"

# Legs, then arms: the points of each, and how thick it is.
LIMBS = [
    ([(300, 528), (282, 660), (215, 806)], 47),
    ([(353, 528), (375, 660), (375, 808)], 47),
    ([(290, 326), (226, 428), (211, 537)], 35),
    ([(358, 323), (458, 304), (543, 243)], 35),
]
TORSO = "M291 322H363L356 520H296Z"

# The crown stands on (0, 0) and is moved onto the head in figure().
CROWN = "M-45 0Q0 12 45 0L58 -60 28 -34 0 -80 -28 -34 -58 -60Z"
CROWN_BAND = "M-45 0Q0 12 45 0L49 -17Q0 -5 -49 -17Z"
CROWN_TIPS = [(-58, -62), (0, -84), (58, -62)]
ON_THE_HEAD = "translate(322 198) rotate(-13)"

# The four panes that are thrown away.
WINDOW = (
    "M687 266 751 324 692 388 629 331ZM761 333 825 391 767 456 702 398Z"
    "M620 341 683 399 626 463 561 405ZM693 407 757 465 698 530 635 472Z"
)
PANES = (
    '<path fill="#0675d5" stroke="#0675d5" stroke-width="3"'
    f' stroke-linejoin="round" d="{WINDOW}"/>'
)

# From back to front: body, light side, shadow, ribs, rim, and the opening.
BIN = (
    '<path fill="#2e3136" d="M562 566H824L798 812A105 32 0 0 1 588 812Z"/>'
    '<path fill="#3b3f46" d="M562 566H604L622 834A105 32 0 0 1 588 812Z"/>'
    '<path fill="#191c21" d="M562 566H824L822 582A131 24 0 0 1 564 582Z"/>\n'
    '<path fill="none" stroke="#191c21" stroke-width="11" stroke-linecap="round"'
    ' d="M596 622 612 796M642 630 651 808M693 632V812M744 630 735 808M790 622 774 796"/>'
    '<path fill="#343941" d="M550 528A143 37 0 0 1 836 528V558A143 37 0 0 1 550 558Z"/>'
    '<ellipse cx="693" cy="528" rx="143" ry="37" fill="#5e6973"/>'
    '<ellipse cx="693" cy="528" rx="128" ry="29" fill="#12141a"/>'
)

# Three lines that show the movement.
SWISH = (
    f'<path fill="none" stroke="{INK}" stroke-width="6" stroke-linecap="round"'
    ' d="M603 255Q626 264 643 282M582 267Q608 273 627 291M552 288Q586 291 609 316"/>'
)

# The window is thrown once, when the page opens.
ANIMATION = """<style>
.w{transform-box:fill-box;transform-origin:center;animation:toss 1.1s .35s cubic-bezier(.3,.1,.4,1) backwards}
.s{animation:swish .5s 1s ease-out backwards}
@keyframes toss{0%{transform:translate(-150px,-118px) rotate(-200deg) scale(.62)}38%{transform:translate(-52px,-140px) rotate(-120deg) scale(.86)}82%{transform:translate(0,14px) rotate(6deg)}100%{transform:none}}
@keyframes swish{from{opacity:0}}
@media (prefers-reduced-motion:reduce){.w,.s{animation:none}}
</style>"""


def line(points, width, color):
    """A limb: a line with a width, so that every joint is round."""
    path = " ".join(f"{x} {y}" for x, y in points)
    return (
        f'<path fill="none" stroke="{color}" stroke-width="{width}"'
        f' stroke-linecap="round" stroke-linejoin="round" d="M{path}"/>'
    )


def torso(width, color):
    """The body, which is filled and then widened by its outline."""
    return (
        f'<path fill="{color}" stroke="{color}" stroke-width="{width}"'
        f' stroke-linejoin="round" d="{TORSO}"/>'
    )


def crown(outline, scale):
    """The crown, worn at an angle."""
    tips = "".join(
        f'<circle cx="{x}" cy="{y}" r="9.5" fill="#ffc832"/>' for x, y in CROWN_TIPS
    )
    return (
        f'<g transform="{ON_THE_HEAD} scale({scale})" stroke="{INK}"'
        f' stroke-width="{min(outline * 0.95, 11):.1f}" stroke-linejoin="round">'
        f'<path fill="#d34516" d="{CROWN}"/><path fill="#9c3310" d="{CROWN_BAND}"/>{tips}'
        '<g stroke="none"><circle cx="0" cy="-2.5" r="5.5" fill="#ffc832"/>'
        '<circle cx="-26" cy="-5" r="4" fill="#fff"/>'
        '<circle cx="26" cy="-5" r="4" fill="#fff"/></g></g>'
    )


def figure(outline, crown_scale=1.0):
    """The king. A wide dark body under a narrower white one makes the outline."""
    dark = "".join(line(p, w + outline, INK) for p, w in LIMBS) + torso(36 + outline, INK)
    white = "".join(line(p, w - outline, "#fff") for p, w in LIMBS)
    white += torso(36 - outline, "#fff")
    head = (
        f'<circle cx="333" cy="233" r="49.5" fill="#fff" stroke="{INK}"'
        f' stroke-width="{outline}"/>'
    )
    return dark + white + head + crown(outline, crown_scale)


def halo():
    """A white edge around everything, so that the icon works in dark tabs."""
    return (
        "".join(line(p, w + 58, "#fff") for p, w in LIMBS)
        + torso(94, "#fff")
        + '<circle cx="333" cy="233" r="84" fill="#fff"/>'
        + f'<path transform="{ON_THE_HEAD} scale(1.25)" fill="#fff" stroke="#fff"'
        f' stroke-width="62" stroke-linejoin="round" d="{CROWN}"/>'
        '<path fill="#fff" stroke="#fff" stroke-width="50" stroke-linejoin="round"'
        ' d="M693 270 822 392 760 470H836V570H824L798 812A105 32 0 0 1 588 812'
        'L562 570H550V480L560 405Z"/>'
    )


def write(name, view, body, style=""):
    """Writes one file into site/."""
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}">'
        f"<title>ditch-windows</title>{style}\n{body}\n</svg>\n"
    )
    with open(f"site/{name}", "w", encoding="utf-8", newline="\n") as file:
        file.write(svg)


write("logo.svg", "176 100 666 750", figure(9.5) + SWISH + BIN + PANES)
write(
    "hero.svg",
    "176 60 666 790",
    figure(9.5) + f'<g class="s">{SWISH}</g>' + BIN + f'<g class="w">{PANES}</g>',
    ANIMATION,
)
# Small sizes get bolder lines and a bigger crown.
write("icon.svg", "124 56 768 818", halo() + figure(19, 1.25) + BIN + PANES)
