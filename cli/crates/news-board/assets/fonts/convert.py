"""Makes Board's TTFs from the site's self-hosted WOFF2 files (egui reads TTF/OTF, not WOFF2).

Run from the repo root after `bun run --cwd site sync-fonts` (fills the git-ignored site/public/fonts/):
    python -I cli/crates/news-board/assets/fonts/convert.py
Needs fontTools and brotli. Nothing is downloaded: the sources are site/public/fonts/.

- Fira Sans 400, 500, 600 (Latin): tabular figures are frozen into the cmap, since egui cannot turn on
  OpenType features (design/typography.md asks for tabular numerals in tables and aligned figures).
- Literata (Latin, variable opsz/wght): two static instances, 400 at opsz 16 (reading text) and 700 at
  opsz 18 (headings and the wordmark at Board's heading size). Two static files are smaller than the
  variable one and need no per-face axis settings in egui.
"""

import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

SRC = Path("site/public/fonts")
OUT = Path(__file__).resolve().parent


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
    f.save(OUT / name)


def literata(wght, opsz, name):
    f = TTFont(SRC / "literata-latin-opsz-normal.woff2")
    f = instancer.instantiateVariableFont(f, {"wght": wght, "opsz": opsz})
    f.flavor = None
    f.save(OUT / name)


def main():
    if not SRC.is_dir():
        sys.exit(f"{SRC} not found: run from the repo root")
    fira(400, "FiraSans-Regular.ttf")
    fira(500, "FiraSans-Medium.ttf")
    fira(600, "FiraSans-SemiBold.ttf")
    literata(400, 16, "Literata-Regular.ttf")
    literata(700, 18, "Literata-Bold.ttf")


if __name__ == "__main__":
    main()
