"""Draws the Undertone chameleon: icon.svg and icon.ico. Needs: pip install pillow resvg_py

The body is one tapering spiral that ends in the tail. Tray sizes get a simpler drawing with a
bigger eye and a more open spiral, because the detailed one turns to mush below 40px.
"""
import io
import math
from pathlib import Path

import resvg_py
from PIL import Image

HERE = Path(__file__).parent
CX, CY, START = 232, 292, math.radians(-62)
STEPS = 200


def points(coords):
    return " ".join(f"{x:.1f},{y:.1f}" for x, y in coords)


def ribbon(pts):
    """A closed shape around a center line of (x, y, width), with a round tip."""
    left, right = [], []
    for i, (x, y, w) in enumerate(pts):
        (ax, ay, _), (bx, by, _) = pts[max(0, i - 1)], pts[min(len(pts) - 1, i + 1)]
        d = math.hypot(bx - ax, by - ay)
        nx, ny = (ay - by) / d * w / 2, (bx - ax) / d * w / 2
        left.append((x + nx, y + ny))
        right.append((x - nx, y - ny))
    x, y, w = pts[-1]
    return f'<polygon points="{points(left + right[::-1])}"/><circle cx="{x:.1f}" cy="{y:.1f}" r="{w / 2:.1f}"/>'


def chameleon(small):
    turns, r_end, w_end, ease = (1.2, 40, 50, 0.86) if small else (1.62, 24, 32, 0.82)
    body = []
    for i in range(STEPS + 1):
        t = i / STEPS
        a, r = START - turns * 2 * math.pi * t, 176 + (r_end - 176) * t**ease
        body.append((CX + r * math.cos(a), CY + r * math.sin(a), 106 + (w_end - 106) * t))

    # The head leaves the back and rejoins the throat along the spiral's own direction: no kinks.
    x, y, w = body[14]
    a = math.atan2(y - CY, x - CX)
    ox, oy, tx, ty = x + w / 2 * math.cos(a), y + w / 2 * math.sin(a), -math.sin(a), math.cos(a)
    x, y, w = body[0]
    ix, iy = x - w / 2 * math.cos(START), y - w / 2 * math.sin(START)
    ux, uy = -math.sin(START), math.cos(START)
    head = (
        f"M{ox:.1f} {oy:.1f} C{ox + 70 * tx:.1f} {oy + 70 * ty:.1f} 282 60 330 22 C352 4 378 14 382 40 "
        f"L388 80 C444 98 490 142 500 186 C506 214 490 230 466 231 L404 234 "
        f"C372 236 {ix + 46 * ux:.1f} {iy + 46 * uy:.1f} {ix:.1f} {iy:.1f} Z"
    )
    if small:
        face = '<circle cx="378" cy="146" r="60" fill="#fff"/><circle cx="386" cy="146" r="36" fill="#0C2227"/>'
    else:
        face = (
            '<path d="M424 199 Q460 204 497 191" fill="none" stroke="#0B5F63" stroke-width="9" '
            'stroke-linecap="round" opacity=".6"/>'
            '<circle cx="376" cy="142" r="60" fill="#0B5F63" opacity=".16"/>'
            '<circle cx="376" cy="142" r="46" fill="#fff"/><circle cx="384" cy="142" r="26" fill="#10262B"/>'
            '<circle cx="393" cy="133" r="7.5" fill="#fff"/>'
        )
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="43 -4 466 466"><defs>'
        '<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="60" y1="60" x2="450" y2="450">'
        '<stop offset="0" stop-color="#B6E34B"/><stop offset=".5" stop-color="#2FC18C"/>'
        '<stop offset="1" stop-color="#1593B8"/></linearGradient></defs>'
        f'<g fill="url(#g)">{ribbon(body)}<path d="{head}"/></g>{face}</svg>'
    )


def render(size):
    png = resvg_py.svg_to_bytes(svg_string=chameleon(size <= 32), width=size, height=size)
    return Image.open(io.BytesIO(bytes(png))).convert("RGBA")


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
images = [render(s) for s in sizes]
images[-1].save(HERE / "icon.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])
(HERE / "icon.svg").write_text(chameleon(False), encoding="utf-8")
