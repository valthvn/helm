#!/usr/bin/env python3
"""Draws Nemo, Helm's captain, into ui/assets/nemo/faces.png: one grey drawing
for each face, side by side. The sea is drawn over it live, in waves as thick
as the drawing is light (ui/ds/captain.luau). Needs rsvg-convert.

  tools/nemo_portrait.py
"""

import os
import subprocess

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "ui", "assets", "nemo")
SIDE = 384

ids = []


def grey(v):
    return f"rgb({v},{v},{v})"


def fade(a, b, x0=26, x1=72):
    ids.append(
        f'<linearGradient id="g{len(ids)}" gradientUnits="userSpaceOnUse" x1="{x0}" x2="{x1}" y1="0" y2="0">'
        f'<stop offset="0" stop-color="{grey(a)}"/><stop offset="1" stop-color="{grey(b)}"/></linearGradient>'
    )
    return f"url(#g{len(ids) - 1})"


def fill(paint, d):
    return f'<path fill="{paint}" d="{d}"/>'


def line(v, w, d):
    return f'<path fill="none" stroke="{grey(v)}" stroke-width="{w}" d="{d}"/>'


BACK = [
    # coat
    fill(fade(105, 40, 6, 90), "M2 100Q6 82 30 76H66Q90 82 94 100Z"),
    line(0, 2, "M36 76L46 100M60 76L50 100"),
    fill(grey(230), "M20 88h4v4h-4zM72 88h4v4h-4z"),
    # ears, face
    fill(fade(200, 110), "M25 42q-6-1-4 7t7 7zM71 42q6-1 4 7t-7 7z"),
    fill(fade(215, 125), "M27 34H69V56Q66 72 48 74 30 72 27 56Z"),
    # beard
    fill(fade(255, 185), "M25 46Q29 57 37 58H59Q67 57 71 46 75 66 65 80 57 90 48 91 39 90 31 80 21 66 25 46Z"),
    line(60, 1.1, "M31 66Q33 75 38 81M39 71Q40 79 44 86M57 71Q56 79 52 86M65 66Q63 75 58 81"),
]
NOSE = [
    # nose
    fill(grey(245), "M46 43H49.5L52.5 54Q48 57.5 43.5 54Z"),
    fill(grey(50), "M49.5 43L53.5 54.5 49 56.5 51 53Z"),
]
CAP = [
    # cap
    fill(fade(255, 205, 14, 82), "M20 25Q10 11 30 8 48 3 66 8 86 11 76 25Z"),
    line(90, 1, "M22 21Q48 14 74 21"),
    fill(grey(0), "M23 24Q48 20 73 24V35Q48 31 23 35Z"),
    fill(fade(90, 25), "M22 34Q48 28 74 34 76 41 69 41 48 33 27 41 20 41 22 34Z"),
    line(235, 1.2, "M23 39.5Q48 29.5 73 39.5"),
    # anchor
    line(255, 1.7, "M48 13V27M44.5 17H51.5M42 22Q43 28 48 28 53 28 54 22"),
]


def brow(x, up, tilt=0):
    """An eyebrow from x, raised by `up`, its right end `tilt` higher than its left."""
    a, b, m = 40.5 - up, 40.5 - up - tilt, 36.5 - up - tilt / 2
    return fill(grey(255), f"M{x} {a}Q{x + 7} {m} {x + 14.5} {b}V{b + 3}Q{x + 7} {m + 4} {x} {a + 3}Z")


def eye(x, open_, look=(0, 0), size=3.2):
    """An eye from x, `open_` high on either side of its line, the light in it moved by `look`."""
    cx, cy = x + 6.5 + look[0], 47.2 + look[1]
    lid = f"M{x} 47.5Q{x + 6.5} {47.5 - open_} {x + 13} 47.5 {x + 6.5} {47.5 + open_ * 0.9} {x} 47.5Z"
    return fill(grey(0), lid) + fill(grey(255), f"M{cx - size / 2} {cy - size / 2}h{size}v{size}h-{size}z")


def mouth(open_):
    """The mouth under the moustache; it takes the beard down with it."""
    low = 68.5 + open_
    return (
        (fill(grey(255), f"M36 64Q48 {low + 9} 60 64Z") if open_ else "")
        + fill(grey(0), f"M{41 - open_ / 4} 64.5Q48 62 {55 + open_ / 4} 64.5 {54 + open_ / 5} {low} 48 {low + 0.4} {42 - open_ / 5} {low} {41 - open_ / 4} 64.5Z")
        + fill(grey(255), "M48 57Q40 55 33 63 41 67 48 62.5 55 67 63 63 56 55 48 57Z")
        + line(70, 0.9, "M48 58V62")
    )


# In the order ui/ds/captain.luau counts them.
FACES = [
    # idle
    [mouth(0), *NOSE, brow(30, 0), brow(51.5, 0), eye(31, 5), eye(52, 5)],
    # listening: eyes wide open, brows up
    [mouth(0), *NOSE, brow(30, 3.2), brow(51.5, 3.2), eye(31, 9, size=4.6), eye(52, 9, size=4.6)],
    # thinking: a look up and aside, one brow raised
    [mouth(0), *NOSE, brow(30, 0.4), brow(51.5, 3.4, 2), eye(31, 7.5, (2.6, -1)), eye(52, 8.5, (2.8, -1.4))],
    # speaking: the mouth half open, then open
    [mouth(5), *NOSE, brow(30, 0.8), brow(51.5, 0.8), eye(31, 5), eye(52, 5)],
    [mouth(10), *NOSE, brow(30, 1.6), brow(51.5, 1.6), eye(31, 4.4), eye(52, 4.4)],
]

os.makedirs(OUT, exist_ok=True)
faces = "".join(
    f'<svg x="{i * 96}" width="96" height="96" viewBox="0 0 96 96">'
    f'<path fill="#000" d="M0 0h96v96H0z"/>{"".join(BACK + face + CAP)}</svg>'
    for i, face in enumerate(FACES)
)
width = 96 * len(FACES)
svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} 96"><defs>{"".join(ids)}</defs>{faces}</svg>'
with open(os.path.join(OUT, "faces.png"), "wb") as f:
    f.write(
        subprocess.run(
            ["rsvg-convert", "-w", str(SIDE * len(FACES)), "-h", str(SIDE)], input=svg.encode(), capture_output=True, check=True
        ).stdout
    )
