#!/usr/bin/env python3
"""Generate 2x variants of the art used enlarged (plan: sharp card faces).

A skill stand-in card draws its art at up to 420 design px before the stage
zoom -- ~840-1000 device px at DPR 2. The extracted character stand (582x910)
and the band logos (~400 px) have no more pixels than that, so the browser
upscales them 2-3x when the card detail opens. This tool resamples those
sources once with Lanczos plus a light unsharp pass, at twice their size:

  img/char/stand_<id>.webp -> img/char/stand_<id>@2x.webp
  img/band/<logo>.webp     -> img/band/<logo>@2x.webp

and records them under `personas.<id>.stand2x` / `groups2x.<band>`, so the
manifest stays the single source of paths. Upscaling adds no detail, but it
removes most of the browser's soft bilinear pass (it only downscales or mildly
upscales from there) and the pre-sharpening keeps the edges crisp. Only the
enlarged surfaces reference these (`CardPreview`, the card detail art); the
small card faces and grids keep the native stand.

extract.py's manifest writer calls build() after the img export, so a full
re-extract keeps the keys; this script is the fast standalone path.

Usage:
  python hires.py             # generate what is missing/stale + patch manifest
  python hires.py --force     # regenerate everything
  python hires.py --no-manifest   # only write the files
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

try:
    from PIL import Image, ImageFilter
except ImportError:
    sys.exit("Pillow is required:  python -m pip install Pillow")

WEB = Path(__file__).resolve().parents[2]
OUT_DEFAULT = WEB / "webui" / "public" / "assets"

FACTOR = 2
QUALITY = 85
# Light enough that the resample does not ring on the hair / outline edges the
# stands have; it is a de-blur of the Lanczos pass, not a sharpening filter.
SHARPEN = ImageFilter.UnsharpMask(radius=1.2, percent=60, threshold=2)


def two_x(rel: str) -> str:
    """`img/char/stand_001.webp` -> `img/char/stand_001@2x.webp` (same dir)."""
    p = Path(rel)
    return str(p.with_name(p.stem + "@2x" + p.suffix)).replace("\\", "/")


def make(src: Path, dest: Path) -> int:
    """Write `dest` as a 2x, lightly sharpened WebP (alpha kept). Returns bytes."""
    with Image.open(src) as im:
        im = im.convert("RGBA")
        size = (im.width * FACTOR, im.height * FACTOR)
        im = im.resize(size, Image.LANCZOS).filter(SHARPEN)
        tmp = dest.with_suffix(".tmp")
        im.save(tmp, "WEBP", quality=QUALITY, method=4)
    os.replace(tmp, dest)
    return dest.stat().st_size


def _one(out: Path, src_rel: str, force: bool) -> str | None:
    """Generate one 2x file; returns the new rel path (None when the source is
    missing). Up-to-date outputs are kept as they are."""
    if not src_rel:
        return None
    src = out / src_rel
    if not src.exists():
        print(f"   2x: missing source {src_rel}", file=sys.stderr)
        return None
    dest_rel = two_x(src_rel)
    dest = out / dest_rel
    if dest.exists() and not force and dest.stat().st_mtime >= src.stat().st_mtime:
        return dest_rel
    try:
        make(src, dest)
    except Exception as e:  # noqa: BLE001
        print(f"   2x: {dest_rel}: {e}", file=sys.stderr)
        return None
    return dest_rel


def build(out: Path, personas: dict, groups: dict, force: bool = False, quiet: bool = False) -> tuple[dict[str, dict[str, str]], dict[str, str]]:
    """Generate the 2x variants of every stand and band logo.

    `personas` is manifest["personas"] and `groups` manifest["groups"]; both
    are only read. Returns ({id: {manifest key: rel}}, {band: rel}).
    """
    char_extra: dict[str, dict[str, str]] = {}
    band_extra: dict[str, str] = {}
    made = skipped = 0
    for cid, art in personas.items():
        if not isinstance(art, dict):
            continue
        rel = art.get("stand")
        if not rel:
            continue
        before = (out / two_x(rel)).exists()
        dest = _one(out, rel, force)
        if dest:
            char_extra[cid] = {"stand2x": dest}
            made += not before
            skipped += before
    for band, rel in groups.items():
        if not rel:
            continue
        before = (out / two_x(rel)).exists()
        dest = _one(out, rel, force)
        if dest:
            band_extra[band] = dest
            made += not before
            skipped += before
    if not quiet:
        print(f"== 2x: {made} written, {skipped} up to date")
    return char_extra, band_extra


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", type=Path, default=OUT_DEFAULT)
    ap.add_argument("--force", action="store_true", help="regenerate even if up to date")
    ap.add_argument("--no-manifest", action="store_true", help="do not patch manifest.json")
    args = ap.parse_args()
    out: Path = args.out
    mf = out / "manifest.json"
    if not mf.exists():
        sys.exit(f"no manifest at {mf} -- run extract.py first")
    manifest = json.loads(mf.read_text(encoding="utf-8"))
    chars = manifest.get("personas") or {}
    bands = manifest.get("groups") or {}
    char_extra, band_extra = build(out, chars, bands, force=args.force)
    if not args.no_manifest:
        for cid, e in char_extra.items():
            chars.setdefault(cid, {}).update(e)
        manifest["personas"] = chars
        manifest["groups2x"] = band_extra
        mf.write_text(json.dumps(manifest, ensure_ascii=False, indent=1), encoding="utf-8")
        print(f"   manifest patched: {len(char_extra)} stand2x, {len(band_extra)} group 2x paths")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
