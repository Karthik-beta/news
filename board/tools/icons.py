"""Draws Board's package icons (direction B, chosen by Karthik 2 Dec 2026): the chart rule and crimson tag every News
chart carries, over a Literata Bold "N" in ink on paper. Colours come from design/tokens/tokens.json.

Run from the repo root: python board/tools/icons.py  (needs Pillow).
"""
import json
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

TOKENS = json.loads(Path("design/tokens/tokens.json").read_text(encoding="utf-8"))["color"]
PAPER, INK, BRAND = (TOKENS[k]["$value"] for k in ("paper", "ink", "brand"))
FONT = Path("board/assets/fonts/Literata-Bold.ttf")
OUT = Path("board/src/NewsBoard.App/Assets")
SS = 8  # draw large, then downsample, so edges stay crisp at 16 px


def mark(size: int) -> Image.Image:
    s = size * SS
    u = s / 48  # the design grid is 48 units
    img = Image.new("RGB", (s, s), PAPER)
    d = ImageDraw.Draw(img)
    if size <= 24:
        # Too small for the hairline: the tag alone, bigger, and a bigger N.
        d.rectangle([4 * u, 4 * u, 21 * u, 11 * u], fill=BRAND)
        f, top = ImageFont.truetype(str(FONT), round(36 * u)), 14 * u
    else:
        d.rectangle([6 * u, 8 * u, 42 * u, 9.6 * u], fill=INK)
        d.rectangle([6 * u, 8 * u, 18 * u, 11.5 * u], fill=BRAND)
        f, top = ImageFont.truetype(str(FONT), round(28 * u)), 15 * u
    l, t, r, b = d.textbbox((0, 0), "N", font=f)
    room = s - top - 5 * u
    d.text(((s - (r - l)) / 2 - l, top + (room - (b - t)) / 2 - t), "N", font=f, fill=INK)
    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    files = {"Square150x150Logo.png": 150, "Square44x44Logo.png": 44, "StoreLogo.png": 50}
    # Taskbar, Start list and Alt+Tab pick these exact sizes; "unplated" stops Windows drawing its own backplate.
    for n in (16, 24, 32, 48, 256):
        files[f"Square44x44Logo.targetsize-{n}_altform-unplated.png"] = n
    for name, size in files.items():
        mark(size).save(OUT / name)
    # Preview strip for review (not packaged).
    sizes = [150, 48, 32, 24, 16]
    strip = Image.new("RGB", (sum(sizes) + 12 * len(sizes), 150), "#808080")
    x = 0
    for n in sizes:
        strip.paste(mark(n), (x, 150 - n)); x += n + 12
    strip.save(Path("board/tools/icon-preview.png"))


if __name__ == "__main__":
    main()
