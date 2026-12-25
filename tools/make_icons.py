#!/usr/bin/env python3
"""Writes the Lucide icons into web/index.html (between the marks) and the app icon as web/icon.svg and web/icon.png.

    python3 tools/make_icons.py [path to a lucide-react package]

The icons come from lucide-react (default: ../guru-web/node_modules/lucide-react). icon.png needs Pillow (pip3 install pillow).
"""
import re
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
LUCIDE = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT.parent / "guru-web/node_modules/lucide-react"
ICONS = ["camera", "chevron-left", "chevron-right", "image", "log-out", "pencil", "plus", "receipt-text", "refresh-cw", "search", "trash-2", "x"]
INK, PAPER = "#3d3831", "#faf1e2"


def lucide(name: str) -> str:
    source = (LUCIDE / f"dist/esm/icons/{name}.mjs").read_text()
    if alias := re.search(r"from ['\"]\./([\w-]+)\.mjs['\"]", source):
        return lucide(alias[1])
    shapes = re.findall(r'\[\s*"(\w+)",\s*\{(.*?)\}\s*\]', source, re.S)
    if not shapes:
        raise SystemExit(f"no shapes in {name}")
    return "".join(f"<{tag} " + " ".join(f'{k}="{v}"' for k, v in re.findall(r'(\w+): "([^"]*)"', attrs) if k != "key") + "/>" for tag, attrs in shapes)


page = ROOT / "web/index.html"
symbols = "\n".join(f'  <symbol id="{name}" viewBox="0 0 24 24">{lucide(name)}</symbol>' for name in ICONS)
page.write_text(re.sub(r"(<!-- icons: tools/make_icons.py -->\n).*?(\n\s*<!-- /icons -->)", lambda m: m[1] + symbols + m[2], page.read_text(), flags=re.S))

(ROOT / "web/icon.svg").write_text(
    f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><rect width="48" height="48" rx="11" fill="{INK}"/>'
    f'<g transform="translate(12 12)" fill="none" stroke="{PAPER}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{lucide("receipt-text")}</g></svg>\n')


def picture(size: int, share: float) -> Image.Image:
    """The receipt drawn by hand: a sheet with a zigzag at the bottom and three lines. Four times as big first, for smooth edges."""
    big = size * 4
    image, u = Image.new("RGB", (big, big), INK), big * share / 24
    pen, at = ImageDraw.Draw(image), lambda x, y: (big / 2 + (x - 12) * u, big / 2 + (y - 12) * u)
    lines = [[(4, 22), (4, 2), (6, 3), (8, 2), (10, 3), (12, 2), (14, 3), (16, 2), (18, 3), (20, 2), (20, 22), (18, 21), (16, 22), (14, 21), (12, 22), (10, 21), (8, 22), (6, 21), (4, 22), (4, 2)],
             [(8, 8), (14, 8)], [(8, 12), (16, 12)], [(8, 16), (13, 16)]]
    for line in lines:
        points = [at(*p) for p in line]
        pen.line(points, fill=PAPER, width=round(2 * u), joint="curve")
        for x, y in points:
            pen.ellipse([x - u, y - u, x + u, y + u], fill=PAPER)
    return image.resize((size, size), Image.LANCZOS)


picture(512, 0.5).save(ROOT / "web/icon.png", optimize=True)
print(f"wrote {len(ICONS)} icons and the app icon")
