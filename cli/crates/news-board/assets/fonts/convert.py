"""Makes Board's TTFs from the site's self-hosted WOFF2 files (egui reads TTF/OTF, not WOFF2).

Run from the repo root after `bun run --cwd site sync-fonts` (fills the git-ignored site/public/fonts/):
    python -I cli/crates/news-board/assets/fonts/convert.py
Needs fontTools and brotli. Nothing is downloaded: the sources are site/public/fonts/.

- Fira Sans 400, 500, 600 (Latin): tabular figures are frozen into the cmap, since egui cannot turn on
  OpenType features (design/typography.md asks for tabular numerals in tables and aligned figures).
- Literata (Latin, variable opsz/wght): two static instances, 400 at opsz 16 (reading text) and 700 at
  opsz 18 (headings and the wordmark at Board's heading size). Two static files are smaller than the
  variable one and need no per-face axis settings in egui.
- Names: set_names() gives every file the shared family ("Fira Sans", "Literata") with its own style, weight and
  bold flags. WinUI (DirectWrite) reads the family from the name table; before this the Fira 500/600 files were
  separate families ("Fira Sans Medium") and Literata Bold called itself "Regular". egui reads no names, so the
  egui Board is unaffected. To fix the committed TTFs without the WOFF2 sources, run with --names-only.
"""

import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

SRC = Path("site/public/fonts")
OUT = Path(__file__).resolve().parent


# file -> (family, style). Only Regular and Bold are legacy (ID 1/2) styles; the others keep a legacy family of
# their own for GDI and put the shared family in IDs 16/17 and 21/22.
NAMES = {
    "FiraSans-Regular.ttf": ("Fira Sans", "Regular"),
    "FiraSans-Medium.ttf": ("Fira Sans", "Medium"),
    "FiraSans-SemiBold.ttf": ("Fira Sans", "SemiBold"),
    "Literata-Regular.ttf": ("Literata", "Regular"),
    "Literata-Bold.ttf": ("Literata", "Bold"),
}


def set_names(f, family, style):
    """One family name for every weight, with the style, weight and bold flags that match the file.

    IDs 16/17 (typographic) and 21/22 (WWS) carry the shared family and the weight's own style, which is what
    DirectWrite groups by; IDs 1/2 stay the Regular/Bold-only pair GDI expects ("Fira Sans Medium", "Regular").
    """
    legacy = (family, style) if style in ("Regular", "Bold") else (f"{family} {style}", "Regular")
    names = {
        1: legacy[0],
        2: legacy[1],
        4: family if style == "Regular" else f"{family} {style}",
        6: f"{family.replace(' ', '')}-{style}",
        16: family,
        17: style,
        21: family,
        22: style,
    }
    for i, text in names.items():
        f["name"].removeNames(nameID=i)
        f["name"].setName(text, i, 3, 1, 0x409)
        f["name"].setName(text, i, 1, 0, 0)
    bold = style == "Bold"
    f["OS/2"].fsSelection = (f["OS/2"].fsSelection & ~0b1100000) | (0b100000 if bold else 0b1000000)
    f["head"].macStyle = (f["head"].macStyle & ~1) | int(bold)


def single_subs(gsub, tag):
    """Glyph-to-glyph map of the single substitutions behind one GSUB feature."""
    out = {}
    lookups = gsub.LookupList.Lookup
    for rec in gsub.FeatureList.FeatureRecord:
        if rec.FeatureTag != tag:
            continue
        for i in rec.Feature.LookupListIndex:
            for sub in lookups[i].SubTable:
                if lookups[i].LookupType == 7:
                    sub = sub.ExtSubTable
                if hasattr(sub, "mapping"):
                    out.update(sub.mapping)
    return out


def fira(weight, name):
    f = TTFont(SRC / f"fira-sans-latin-{weight}-normal.woff2")
    tnum = single_subs(f["GSUB"].table, "tnum")
    digits = 0
    for table in f["cmap"].tables:
        if not table.isUnicode():
            continue
        for cp in range(ord("0"), ord("9") + 1):
            if table.cmap.get(cp) in tnum:
                table.cmap[cp] = tnum[table.cmap[cp]]
                digits += 1
    assert digits >= 10, f"Fira Sans {weight}: no tabular figures found"
    widths = {f["hmtx"][f.getBestCmap()[ord(c)]][0] for c in "0123456789"}
    assert len(widths) == 1, f"Fira Sans {weight}: figures are not tabular {widths}"
    f.flavor = None
    set_names(f, *NAMES[name])
    f.save(OUT / name)


def literata(wght, opsz, name):
    f = TTFont(SRC / "literata-latin-opsz-normal.woff2")
    f = instancer.instantiateVariableFont(f, {"wght": wght, "opsz": opsz})
    f.flavor = None
    set_names(f, *NAMES[name])
    f.save(OUT / name)


def main():
    if "--names-only" in sys.argv:
        for name, (family, style) in NAMES.items():
            f = TTFont(OUT / name)
            set_names(f, family, style)
            f.save(OUT / name)
        return
    if not SRC.is_dir():
        sys.exit(f"{SRC} not found: run from the repo root")
    fira(400, "FiraSans-Regular.ttf")
    fira(500, "FiraSans-Medium.ttf")
    fira(600, "FiraSans-SemiBold.ttf")
    literata(400, 16, "Literata-Regular.ttf")
    literata(700, 18, "Literata-Bold.ttf")


if __name__ == "__main__":
    main()
