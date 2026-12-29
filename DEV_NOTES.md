# Dev notes

This repository is a `cargo` workspace. The library lives in `crates/sokoban-elements`;
`crates/manyban-engine` is an unpublished game engine built on top of it. Every command below is run
from the workspace root.

Formatting the code of this crate requires `nightly`:

```sh
cargo +nightly fmt
```

It can be useful to build docs with warnings:

```sh
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --package sokoban-elements
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --package manyban-engine
```

Linting requires `--all-targets` and `--all-features` so that it lints both, the code using optional
crate features and the code for tests:

```sh
cargo check --workspace --all-targets --all-features
cargo clippy --no-deps --workspace --all-targets --all-features
```

`clippy` skips re-linting files unchanged since the last build (incremental cache). To get a fresh
lint of all local source without recompiling dependencies use:

```sh
cargo clean --package sokoban-elements --package manyban-engine
cargo clippy --no-deps --workspace --all-targets --all-features
```

Running tests requires `--all-features` so that tests using optional crate features are also ran:

```sh
cargo test --all-features
```

There are `cargo` aliases set up for most of these commands in `./.cargo/config.toml`:

```sh
cargo chk
cargo clp
cargo docs
cargo tests
cargo nextests
cargo self-clean
```

Two grammar files are generated and must not be edited by hand:
`crates/sokoban-elements/src/rle/grammar.rs` and
`crates/sokoban-elements/src/saved_game/grammar.rs`. Edit the `grammar.peg` beside them and
regenerate; the commands, including the ones for the railroad diagram SVGs used in the docs, are
recorded at the top of the matching `parser.rs`.

`README.md` and `crates/sokoban-elements/src/lib.rs.md` (the included crate documentation) share a
prefix: everything from the title down to and including the `## Examples` heading is byte-identical in
both, and they diverge deliberately below it. Nothing enforces that, so after editing either file
above that heading, check that this prints nothing:

```sh
diff <(sed '/^## Examples/q' README.md) <(sed '/^## Examples/q' crates/sokoban-elements/src/lib.rs.md)
```

## Doc images

Doc comments link images by absolute URL to `doc/img/` on `main`:

```text
https://raw.githubusercontent.com/tadams42/sokoban-elements/main/crates/sokoban-elements/doc/img/<name>
```

This is the only mechanism docs.rs supports. Shipping images inside the crate does not work: docs.rs
rewrites rustdoc's own assets to a global `/-/rustdoc.static/` path and does not serve a crate's
`static.files/` directory at all, so relative links to bundled images 404 once published, however
correct they look locally.

Images are committed at full size and served as-is - there is no derived or resized copy, and no
build step. `doc/img/**` is `exclude`d from the published crate, since nothing reads it from there;
that is what keeps the package at 244KiB rather than 6.4MiB.

**Never rename or delete a file in `doc/img/`.** Those names are live URLs in the documentation of
every published version. Replacing a file's contents is fine, and is the point of linking `main`.

This is enforced - `scripts/check_doc_images.py`, run by the `doc image links` CI job:

```sh
python3 scripts/check_doc_images.py
```

It checks that every linked URL has the expected shape (a link pinned to a tag or pointing at the
wrong directory would work today and rot later), that every linked file exists, and that no filename
present in a `v*` tag has disappeared. That last one is the point: renaming the file *and* the doc
comment together leaves the tree self-consistent while breaking every published page, so an
existence check alone would pass. The published names come from the tags, so there is no manifest to
keep up to date - which is also why CI checks out with `fetch-depth: 0`.

It is offline and needs no toolchain, so it cannot tell you whether a *pushed* URL resolves. The
`curl` sweep below still has that job.

### Changing an existing image

1. Replace the file in `doc/img/`, keeping the **same filename**.
2. Commit and push:

   ```sh
   git add crates/sokoban-elements/doc/img
   git commit -m "docs: updated <name> diagram"
   git push origin main
   ```

That is the whole procedure. No release is needed - docs.rs pages fetch images when a reader opens
them, so every published version picks up the new file, including versions already built. A rename
or a delete breaks published pages silently instead: nothing builds, nothing fails, the image is
simply gone.

### Adding a new image

Add the file to `doc/img/` and link it from a doc comment with the URL form above. Then push, and
only then sweep the URLs - they point at `main`, so a new one 404s until it is pushed:

```sh
grep -rhoE 'https://raw\.githubusercontent\.com/[^ )"]+' crates/ --include='*.rs' | sort -u \
  | xargs -I{} sh -c 'printf "%s %s\n" "$(curl -sS -o /dev/null -w "%{http_code}" "{}")" "{}"' \
  | grep -v '^200 ' || echo "all image URLs OK"
```

`cargo doc` will not catch a broken image URL - rustdoc validates intra-doc links, not images - so
this sweep is the check.

## Releasing

Only `sokoban-elements` is published; `manyban-engine` is `publish = false` and stays unpublished.
Both crates share one version and move in lockstep, and the release is cut from `main` - there is no
release branch.

Changes are recorded by hand in `CHANGELOG.md`, under `## unreleased`, as they are made.

To release, run this in Claude Code:

```text
/release          # version chosen from the changelog
/release 0.4.0    # or patch, minor, major
```

It checks the tree, completes the changelog, bumps, tags, pushes `main`, waits for CI, pushes
the tag and confirms the release, without asking for confirmation. The steps are in
`.claude/skills/release/SKILL.md`, and all of them can also be run by hand.

**Pushing a `v*` tag is what releases.** It starts `.github/workflows/publish.yml`, which uploads
the crate to crates.io and then creates the GitHub release, with the version's section of
`CHANGELOG.md` as the notes. The workflow does not check CI, so when releasing by hand, push `main`
first and push the tag only after CI has passed.

`cargo release` itself never uploads or pushes, because `[workspace.metadata.release]` in the root
`Cargo.toml` sets `publish = false` and `push = false`. The workflow uses
[trusted publishing](https://crates.io/docs/trusted-publishing) - a short-lived OIDC token, no API
token stored in the repository. It refuses to publish if the tag does not match the version in
`Cargo.toml`, or if `CHANGELOG.md` has no entries for that version.

`workflow_dispatch` on `publish.yml` runs the whole path as a dry run, which is the way to check
the crates.io side without publishing anything.

Trusted publishing is configured on crates.io against **this repository and this workflow's
filename**, so renaming `.github/workflows/publish.yml` breaks publishing until the crates.io
settings are updated to match.
