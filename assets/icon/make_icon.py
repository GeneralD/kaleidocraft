#!/usr/bin/env python3
"""Cuts the drawing `art.png` to a rounded square and writes the app icons.

`art.png` is an original drawing generated with AI (Z-Image-Turbo): an engraving-style
chameleon on one flat colour.

Writes icon.png (256 px, used for the window) and KaleidoCraft.icns next to this file.
Needs rsvg-convert and iconutil.

    python3 -I make_icon.py
"""

import base64
import pathlib
import subprocess
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
# The tile's place on a 1024 canvas, as macOS app icons have it.
MARGIN, SIDE, CORNER = 100, 824, 186


def svg(art):
    data = base64.b64encode(art).decode("ascii")
    tile = f'x="{MARGIN}" y="{MARGIN}" width="{SIDE}" height="{SIDE}"'
    return f"""<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1024" height="1024">
<defs><clipPath id="tile"><rect {tile} rx="{CORNER}"/></clipPath></defs>
<image {tile} clip-path="url(#tile)" xlink:href="data:image/png;base64,{data}"/>
</svg>
"""


def render(source, size, target):
    subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), "-o", str(target), str(source)], check=True)


def main():
    with tempfile.TemporaryDirectory() as tmp:
        source = pathlib.Path(tmp) / "icon.svg"
        source.write_text(svg((HERE / "art.png").read_bytes()), encoding="utf-8")
        render(source, 256, HERE / "icon.png")
        iconset = pathlib.Path(tmp) / "KaleidoCraft.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            render(source, size, iconset / f"icon_{size}x{size}.png")
            render(source, size * 2, iconset / f"icon_{size}x{size}@2x.png")
        subprocess.run(["iconutil", "-c", "icns", "-o", str(HERE / "KaleidoCraft.icns"), str(iconset)], check=True)


if __name__ == "__main__":
    main()
