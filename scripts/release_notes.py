#!/usr/bin/env python3
"""Print the release notes of one version, taken from its section in `CHANGELOG.md`.

    python3 scripts/release_notes.py 0.3.0

Headings move up one level, because the notes are a document of their own. Exits with an error if
the section is missing or empty. `.github/workflows/publish.yml` relies on that to refuse a release
without notes before it uploads anything.
"""

import re
import sys
from pathlib import Path

CHANGELOG = Path(__file__).resolve().parent.parent / "CHANGELOG.md"


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: release_notes.py X.Y.Z", file=sys.stderr)
        return 2
    version = sys.argv[1].removeprefix("v")

    # `[preamble, heading, body, heading, body, ...]`
    parts = re.split(r"^## (.+)$", CHANGELOG.read_text(encoding="utf-8"), flags=re.MULTILINE)
    for heading, body in zip(parts[1::2], parts[2::2]):
        if heading.startswith(f"v{version} ("):
            notes = re.sub(r"^###", "##", body, flags=re.MULTILINE).strip()
            if notes:
                print(notes)
                return 0

    print(f"CHANGELOG.md has no entries for v{version}", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
