#!/usr/bin/env python3
"""Draw every Helm icon from one mark, a ship's wheel. Needs rsvg-convert."""

import math
import struct
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INK, IVORY = "#141418", "#F4F1EA"


def wheel(colour, thick=1.0):
    """The mark, drawn in a 100 x 100 box."""
    spokes = "".join(
        f"M{50 + 9 * x:.2f} {50 + 9 * y:.2f}L{50 + 43 * x:.2f} {50 + 43 * y:.2f}"
        for x, y in ((math.cos(math.pi * i / 4), math.sin(math.pi * i / 4)) for i in range(8))
    )
    return (
        f'<g fill="none" stroke="{colour}" stroke-linecap="round">'
        f'<circle cx="50" cy="50" r="27" stroke-width="{7 * thick:g}"/>'
        f'<path d="{spokes}" stroke-width="{6 * thick:g}"/></g>'
        f'<circle cx="50" cy="50" r="10" fill="{colour}"/>'
    )


def mark(colour):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">{wheel(colour)}</svg>\n'


def tile(inset=0, thick=1.0):
    side = 100 - 2 * inset
    at, scale = inset + side * 0.16, side * 0.68 / 100
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 100 100">'
        f'<rect x="{inset}" y="{inset}" width="{side}" height="{side}" rx="{side * 0.225:g}" fill="{INK}"/>'
        f'<g transform="translate({at:g} {at:g}) scale({scale:g})">{wheel(IVORY, thick)}</g></svg>\n'
    )


def png(svg, size):
    return subprocess.run(
        ["rsvg-convert", "-w", str(size), "-h", str(size)], input=svg.encode(), capture_output=True, check=True
    ).stdout


def ico(sizes):
    frames = [png(tile(thick=1.35 if size < 48 else 1.0), size) for size in sizes]
    head, at = struct.pack("<HHH", 0, 1, len(frames)), 6 + 16 * len(frames)
    for size, data in zip(sizes, frames):
        head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
        at += len(data)
    return head + b"".join(frames)


def main():
    icons = ROOT / "apps/zgx/ui/assets"
    (ROOT / "assets/icon.svg").write_text(tile())
    (ROOT / "dist/helm-ade.svg").write_text(tile(6))
    (ROOT / "dist/helm-ade.png").write_bytes(png(tile(6), 1024))
    (ROOT / "dist/macos/icon-1024.png").write_bytes(png(tile(10), 1024))
    (ROOT / "dist/macos/Helm.icon/Assets/mark.svg").write_text(mark(INK))
    (ROOT / "dist/windows/helm-ade.ico").write_bytes(ico((16, 24, 32, 48, 64, 128, 256)))
    (icons / "icons/zeron-mark.svg").write_text(mark(INK))
    (icons / "icons/ui/zeron-logo.svg").write_text(mark("currentColor"))
    (ROOT / "assets/icons/zeron-logo.svg").write_text(mark("currentColor"))
    (icons / "favicons/zeron.png").write_bytes(png(tile(3), 64))


if __name__ == "__main__":
    main()
