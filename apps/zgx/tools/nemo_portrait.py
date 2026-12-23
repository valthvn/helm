#!/usr/bin/env python3
"""Draws Nemo, Helm's captain, into ui/assets/nemo: a grey drawing, then the
sea drawn over it as rows of white waves, each as thick as the drawing is
light there. The small one has fewer, bolder waves. Needs rsvg-convert.

  tools/nemo_portrait.py
"""

import math
import os
import struct
import subprocess
import zlib

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "ui", "assets", "nemo")
INK, PAPER = "#0a0d0f", "#f2f4f3"
# name: pixels a side, waves down it, their height and length on a 96 unit drawing
SIZES = {"small": (156, 26, 0.6, 12), "large": (480, 38, 0.55, 11)}
SAMPLES = 480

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


SHAPES = [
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
    # mouth, moustache
    fill(grey(0), "M41 64.5Q48 63 55 64.5 53 68 48 68.5 43 68 41 64.5Z"),
    fill(grey(255), "M48 57Q40 55 33 63 41 67 48 62.5 55 67 63 63 56 55 48 57Z"),
    line(70, 0.9, "M48 58V62"),
    # nose
    fill(grey(245), "M46 43H49.5L52.5 54Q48 57.5 43.5 54Z"),
    fill(grey(50), "M49.5 43L53.5 54.5 49 56.5 51 53Z"),
    # brows and eyes
    fill(grey(255), "M30 40.5Q37 36.5 44.5 40.5V43.5Q37 40.5 30 43.5ZM51.5 40.5Q59 36.5 66 40.5V43.5Q59 40.5 51.5 43.5Z"),
    fill(grey(0), "M31 47.5Q37.5 42.5 44 47.5 37.5 52 31 47.5ZM52 47.5Q58.5 42.5 65 47.5 58.5 52 52 47.5Z"),
    fill(grey(255), "M36 45.6h3.2v3.2h-3.2zM57 45.6h3.2v3.2h-3.2z"),
    # cap
    fill(fade(255, 205, 14, 82), "M20 25Q10 11 30 8 48 3 66 8 86 11 76 25Z"),
    line(90, 1, "M22 21Q48 14 74 21"),
    fill(grey(0), "M23 24Q48 20 73 24V35Q48 31 23 35Z"),
    fill(fade(90, 25), "M22 34Q48 28 74 34 76 41 69 41 48 33 27 41 20 41 22 34Z"),
    line(235, 1.2, "M23 39.5Q48 29.5 73 39.5"),
    # anchor
    line(255, 1.7, "M48 13V27M44.5 17H51.5M42 22Q43 28 48 28 53 28 54 22"),
]


def pixels(png):
    """The first channel of an 8-bit PNG, row by row."""
    at, data = 8, b""
    while at < len(png):
        size, kind = struct.unpack(">I4s", png[at : at + 8])
        body = png[at + 8 : at + 8 + size]
        if kind == b"IHDR":
            w, h, depth, colour = struct.unpack(">IIBB", body[:10])
            assert depth == 8, "expected 8 bits a channel"
            step = {0: 1, 2: 3, 4: 2, 6: 4}[colour]
        elif kind == b"IDAT":
            data += body
        at += 12 + size
    raw, stride, before, rows = zlib.decompress(data), w * step, bytearray(w * step), []
    for y in range(h):
        kind = raw[y * (stride + 1)]
        row = bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        for i in range(stride):
            a, b, c = row[i - step] if i >= step else 0, before[i], before[i - step] if i >= step else 0
            p = a + b - c
            near = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
            row[i] = (row[i] + [0, a, b, (a + b) // 2, near][kind]) & 255
        rows.append(list(row[::step]))
        before = row
    return rows


def waves(rows, count, height, length):
    """The drawing's light as rows of waves, thick where it is bright."""
    pitch, k, out = 96 / count, SAMPLES / 96, []

    def light(x, y):
        spots = [(x + dx, y + dy * pitch) for dx in (-0.4, 0.4) for dy in (-0.35, 0, 0.35)]
        at = [rows[max(0, min(SAMPLES - 1, int(b * k)))][max(0, min(SAMPLES - 1, int(a * k)))] for a, b in spots]
        return sum(at) / len(at) / 255

    for row in range(-1, count + 1):
        top, bottom = [], []
        for step in range(193):
            x = step / 2
            y = (row + 0.5) * pitch + height * math.sin(2 * math.pi * x / length + row * 0.9)
            v = light(x, y)
            half = pitch * (0.04 + 0.92 * v**1.05) / 2 if v > 0.03 else 0
            top.append(f"{x} {y - half:.2f}")
            bottom.append(f"{x} {y + half:.2f}")
        out.append(fill(PAPER, "M" + "L".join(top + bottom[::-1]) + "Z"))
    return fill(INK, "M0 0H96V96H0Z") + "".join(out)


def draw(svg, side):
    return subprocess.run(
        ["rsvg-convert", "-w", str(side), "-h", str(side)], input=svg.encode(), capture_output=True, check=True
    ).stdout


HEAD = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96">'
drawing = pixels(
    draw(f'{HEAD}<defs>{"".join(ids)}</defs><path fill="#000" d="M0 0h96v96H0z"/>{"".join(SHAPES)}</svg>', SAMPLES)
)
os.makedirs(OUT, exist_ok=True)
for name, (side, count, height, length) in SIZES.items():
    with open(os.path.join(OUT, f"{name}.png"), "wb") as f:
        f.write(draw(f"{HEAD}{waves(drawing, count, height, length)}</svg>", side))
