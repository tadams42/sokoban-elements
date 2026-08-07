#!/usr/bin/env python3
"""Guard the doc image URLs in `///` comments. Run by `.github/workflows/ci.yml`.

Doc comments link images by absolute URL into `doc/img/` on `main`, because docs.rs cannot serve a
crate's own image files. That makes **filenames in `doc/img/` a public URL surface**: the docs of
every already-published version fetch them by name, from `main`, at the moment a reader opens the
page. Replacing a file's contents is the point of the design. Renaming or deleting one breaks
published pages silently - nothing builds, nothing fails, the image is just gone.

Three checks, all offline:

1. **Every linked URL has the expected shape.** A link pointing at a tag, a fork, or the wrong
   directory would work today and rot later, invisibly.

2. **Every linked file exists** in `doc/img/`. Catches a link typo, and catches deleting an image
   while a doc comment still references it.

3. **No filename that a released version links has disappeared.** This is the one that matters and
   the one a plain existence check cannot do: rename the file *and* the doc comment together, and
   checks 1 and 2 both pass while the docs of every published version break. The set of published
   names is taken from the `v*` tags rather than from a manifest that would have to be maintained
   by hand.

Check 3 needs tags and history, so CI must check out with `fetch-depth: 0`. Without them it reports
that it was skipped rather than passing quietly.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
IMG_DIR = REPO_ROOT / "crates" / "sokoban-elements" / "doc" / "img"
IMG_DIR_IN_REPO = "crates/sokoban-elements/doc/img"

EXPECTED_PREFIX = (
    "https://raw.githubusercontent.com/tadams42/sokoban-elements/main/"
    f"{IMG_DIR_IN_REPO}/"
)

ANY_RAW_URL = re.compile(r"https://raw\.githubusercontent\.com/[^\s)\"'>]+")


def linked_urls() -> dict[str, list[Path]]:
    """Every `raw.githubusercontent.com` URL in the crates' Rust sources, to where it appears."""

    found: dict[str, list[Path]] = {}

    for source in sorted((REPO_ROOT / "crates").rglob("*.rs")):
        for url in ANY_RAW_URL.findall(source.read_text()):
            found.setdefault(url.rstrip("."), []).append(source.relative_to(REPO_ROOT))

    return found


def released_image_names() -> tuple[set[str], list[str]]:
    """Image filenames referenced by any `v*` tag, and the tags they came from."""

    tags = subprocess.run(
        ["git", "tag", "--list", "v*"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.split()

    names: set[str] = set()

    for tag in tags:
        listing = subprocess.run(
            ["git", "ls-tree", "--name-only", f"{tag}:{IMG_DIR_IN_REPO}"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
        )
        if listing.returncode == 0:
            names.update(listing.stdout.split())

    return names, tags


def main() -> int:
    if not IMG_DIR.is_dir():
        print(f"error: no such directory: {IMG_DIR}", file=sys.stderr)
        return 1

    failures: list[str] = []
    urls = linked_urls()

    # 1 + 2: shape, then existence.
    for url, sources in sorted(urls.items()):
        where = ", ".join(str(s) for s in sorted(set(sources)))

        if not url.startswith(EXPECTED_PREFIX):
            failures.append(
                f"unexpected image URL, in {where}:\n"
                f"      {url}\n"
                f"    every doc image URL must start with\n"
                f"      {EXPECTED_PREFIX}"
            )
            continue

        name = url[len(EXPECTED_PREFIX) :]
        if not (IMG_DIR / name).is_file():
            failures.append(f"linked image does not exist: {IMG_DIR_IN_REPO}/{name}  (in {where})")

    # 3: append-only against what released versions link.
    published, tags = released_image_names()

    if not tags:
        print(
            "note: no v* tags found, so the append-only check was skipped.\n"
            "      CI must check out with fetch-depth: 0 for it to run.",
            file=sys.stderr,
        )
    else:
        for name in sorted(published):
            if not (IMG_DIR / name).is_file():
                failures.append(
                    f"image removed or renamed: {IMG_DIR_IN_REPO}/{name}\n"
                    f"    it exists in a released tag, so the docs of that published version link\n"
                    f"    it by name from `main`. Restore the filename - the contents may change\n"
                    f"    freely, but the name may not."
                )

    if failures:
        print(f"\n{len(failures)} problem(s) with doc images:\n", file=sys.stderr)
        for failure in failures:
            print(f"  - {failure}", file=sys.stderr)
        print(
            "\nSee the doc images section of DEV_NOTES.md for why these names are load-bearing.",
            file=sys.stderr,
        )
        return 1

    linked = {u[len(EXPECTED_PREFIX) :] for u in urls}
    on_disk = {p.name for p in IMG_DIR.iterdir() if p.is_file()}
    print(
        f"doc images OK: {len(urls)} distinct URLs over {len(linked)} files, "
        f"{len(published)} published name(s) across {len(tags)} tag(s) intact"
    )
    if unused := sorted(on_disk - linked):
        print(f"note: {len(unused)} image(s) in {IMG_DIR_IN_REPO} are not linked: {', '.join(unused)}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
