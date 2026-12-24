#!/usr/bin/env python3
"""Draws Nemo, Helm's captain, into ui/assets/nemo/faces.png: one grey drawing
for each face, side by side, clear where there is no Nemo. The window turns it
into dots at the size shown (ui/ds/captain.luau). Needs rsvg-convert.

  tools/nemo_portrait.py
"""

import os
import random
import subprocess

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "ui", "assets", "nemo")
SIDE = 384
# The square of the drawing kept: from the cap to the collar.
VIEW = "-45 70 690 690"

DEFS = """
<filter id="b4"><feGaussianBlur stdDeviation="4"/></filter>
<filter id="b10"><feGaussianBlur stdDeviation="11"/></filter>
<linearGradient id="skin" x1="0" y1="0" x2="1" y2=".25"><stop offset="0" stop-color="#a6a6a6"/><stop offset=".55" stop-color="#707070"/><stop offset="1" stop-color="#262626"/></linearGradient>
<linearGradient id="cap" x1="0" y1="0" x2="1" y2=".3"><stop offset="0" stop-color="#fff"/><stop offset=".6" stop-color="#d8d8d8"/><stop offset="1" stop-color="#666"/></linearGradient>
<linearGradient id="beard" x1="0" y1="0" x2="1" y2=".2"><stop offset="0" stop-color="#fff"/><stop offset=".6" stop-color="#d6d6d6"/><stop offset="1" stop-color="#6a6a6a"/></linearGradient>
<clipPath id="face"><path d="M160 250h280v150c0 110-70 170-140 170s-140-60-140-170z"/></clipPath>
"""


def strands():
    """The beard's hairs, the same in every face."""
    rng = random.Random(4)
    out = []
    for _ in range(230):
        a = rng.uniform(-1, 1)
        x0, y0 = 300 + a * 150, 535 - abs(a) ** 4 * 150 + rng.uniform(0, 50)
        x1, y1 = 300 + a * 120 + rng.uniform(-12, 12), 715 - abs(a) ** 2.4 * 130 + rng.uniform(-34, 14)
        ink = rng.choice(["#fff", "#fff", "#fff", "#eee", "#777"])
        out.append(
            f'<path d="M{x0:.0f} {y0:.0f}Q{300 + a * 175:.0f} {(y0 + y1) / 2:.0f} {x1:.0f} {y1:.0f}" '
            f'stroke="{ink}" stroke-opacity=".6" stroke-width="3.4" fill="none" stroke-linecap="round"/>'
        )
    return "".join(out)


BACK = f"""
<path d="M60 760c10-90 90-130 160-140h160c70 10 150 50 160 140z" fill="#3c3c3c"/>
<path d="M190 625l110 135 110-135" stroke="#aaa" stroke-width="9" fill="none"/>
<ellipse cx="150" cy="385" rx="24" ry="42" fill="#aaa"/><ellipse cx="450" cy="385" rx="24" ry="42" fill="#4c4c4c"/>
<path d="M160 250h280v150c0 110-70 170-140 170s-140-60-140-170z" fill="url(#skin)"/>
<g clip-path="url(#face)">
<rect x="150" y="235" width="300" height="62" fill="#000" opacity=".55" filter="url(#b10)"/>
<ellipse cx="236" cy="362" rx="44" ry="22" fill="#000" opacity=".42" filter="url(#b10)"/>
<ellipse cx="364" cy="362" rx="44" ry="22" fill="#000" opacity=".5" filter="url(#b10)"/>
<ellipse cx="216" cy="428" rx="36" ry="22" fill="#fff" opacity=".75" filter="url(#b10)"/>
<ellipse cx="382" cy="428" rx="32" ry="20" fill="#fff" opacity=".5" filter="url(#b10)"/>
</g>
<path d="M148 392c-24 70-24 160 6 226 28 60 90 102 146 104 56-2 118-44 146-104 30-66 30-156 6-226-4 60-14 90-44 108-34 14-70 6-108 6s-74 8-108-6c-30-18-40-48-44-108z" fill="url(#beard)"/>
{strands()}
"""

FRONT = """
<path d="M300 466c-34-24-98-16-130 34-6 10-16 14-26 12 30 26 104 26 156-12 52 38 126 38 156 12-10 2-20-2-26-12-32-50-96-58-130-34z" fill="#fff"/>
<path d="M300 466v34M270 474c-30 2-60 16-80 36M330 474c30 2 60 16 80 36M286 486c-24 14-50 24-80 28M314 486c24 14 50 24 80 28" stroke="#333" stroke-width="5" fill="none"/>
<path d="M282 350c-4 40-20 62-20 84 0 20 18 28 38 28s38-8 38-28c0-22-16-44-20-84z" fill="#a8a8a8"/>
<path d="M318 350c4 40 20 62 20 84 0 20-18 28-34 28 20-20 14-70 14-112z" fill="#222" filter="url(#b4)"/>
<ellipse cx="288" cy="428" rx="13" ry="15" fill="#fff" filter="url(#b4)"/>
<path d="M186 372l-18-10M186 382l-20 2M414 372l18-10M414 382l20 2" stroke="#333" stroke-width="4"/>
"""

CAP = """
<path d="M150 214h300l8 62c-90 26-226 26-316 0z" fill="#4a4a4a"/>
<path d="M122 276c60-34 296-34 356 0-24 38-100 46-178 46s-154-8-178-46z" fill="#262626"/>
<path d="M124 277c24 37 100 44 176 44s152-7 176-44" stroke="#fff" stroke-width="9" fill="none"/>
<path d="M190 268c60-14 130-14 170-8" stroke="#999" stroke-width="7" fill="none" filter="url(#b4)"/>
<path d="M150 222C84 200 78 130 132 106c54-36 282-36 336 0 54 24 48 94-18 116-90-22-210-22-300 0z" fill="url(#cap)"/>
<path d="M150 208c90-24 210-24 300 0" stroke="#000" stroke-opacity=".45" stroke-width="14" fill="none" filter="url(#b4)"/>
<path d="M380 90c40 30 50 70 40 118 50-10 90-60 48-100-20-10-50-16-88-18z" fill="#000" opacity=".4" filter="url(#b10)"/>
<g stroke="#fff" stroke-width="10" fill="none" stroke-linecap="round"><path d="M300 212v62M282 228h36M270 250c4 20 18 26 30 26s26-6 30-26"/><circle cx="300" cy="204" r="8"/></g>
"""


def mouth(drop=0):
    """The smile under the moustache, `drop` lower for each sound."""
    low = 74 + drop
    return f"""
<path d="M300 490c-34-10-100-6-140 30 40 30 100 26 140-6 40 32 100 36 140 6-40-36-106-40-140-30z" fill="#000" opacity=".75" filter="url(#b4)"/>
<path d="M222 508c{22 - drop / 5:.1f} {low} {134 + drop / 5:.1f} {low} 156 0-34 16-122 16-156 0z" fill="#000"/>
<path d="M244 520c30 20 82 20 112 0-34 7-78 7-112 0z" fill="#fff"/>
"""


def eyes(wide=0, look=(0, 0)):
    out = []
    for cx, ink in ((236, "#fff"), (364, "#eee")):
        l, r, top = cx - 42, cx + 42, 36 + wide
        px, py = cx + 2 + look[0], 364 + look[1]
        out.append(
            f'<path d="M{l} 374c16-{top} 66-{top} 84 0-22 13-60 13-84 0z" fill="{ink}"/>'
            f'<circle cx="{px}" cy="{py}" r="17" fill="#000"/><circle cx="{px - 5}" cy="{py - 6}" r="6" fill="#fff"/>'
            f'<path d="M{l - 2} 372c16-{top + 4} 70-{top + 4} 88 0" stroke="#000" stroke-width="7" fill="none"/>'
            f'<path d="M{l + 18} 390c14 7 34 7 48 0" stroke="#555" stroke-width="4" fill="none"/>'
        )
    return "".join(out)


def brows(left=0, right=0):
    """The eyebrows, each raised by so much."""
    return (
        '<g stroke="#fff" stroke-width="19" fill="none" stroke-linecap="round">'
        f'<path d="M188 {326 - left}c20-26 66-28 90-6"/><path d="M322 {320 - right}c24-22 70-20 90 6"/></g>'
    )


# In the order ui/ds/captain.luau counts them.
FACES = [
    # idle
    (mouth(), eyes(), brows()),
    # listening: eyes wide open, brows up
    (mouth(), eyes(16), brows(16, 16)),
    # thinking: a look up and aside, one brow raised
    (mouth(), eyes(8, (13, -8)), brows(-2, 20)),
    # speaking: the mouth half open, then open
    (mouth(38), eyes(), brows(4, 4)),
    (mouth(76), eyes(), brows(8, 8)),
]


def main():
    os.makedirs(OUT, exist_ok=True)
    faces = "".join(
        f'<svg x="{i * SIDE}" width="{SIDE}" height="{SIDE}" viewBox="{VIEW}">{BACK}{says}{FRONT}{sees}{brow}{CAP}</svg>'
        for i, (says, sees, brow) in enumerate(FACES)
    )
    width = SIDE * len(FACES)
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{SIDE}"><defs>{DEFS}</defs>{faces}</svg>'
    drawn = subprocess.run(["rsvg-convert"], input=svg.encode(), capture_output=True, check=True)
    with open(os.path.join(OUT, "faces.png"), "wb") as f:
        f.write(drawn.stdout)


if __name__ == "__main__":
    main()
