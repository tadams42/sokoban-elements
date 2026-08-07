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

1. Bump, commit and tag, with [`cargo-release`](https://github.com/crate-ci/cargo-release):

   ```sh
   cargo release version 0.2.0 --workspace            # dry run, shows what would change
   cargo release version 0.2.0 --workspace --execute  # bumps both manifests
   cargo release replace --workspace --execute        # rewrites the version in the docs
   cargo release commit --execute                     # "build: bumped version to v0.2.0"
   cargo release tag --execute                        # unannotated tag `v0.2.0`
   ```

   `replace` is a separate step and takes no version argument - it reads the version already in
   the manifest, so it has to run *after* `version`. Skipping it leaves the `[dependencies]`
   snippet in `src/lib.rs.md` advertising the previous release.

   `[workspace.metadata.release]` in the root `Cargo.toml` sets `publish = false` and `push =
   false`, so `cargo release` never uploads anything and never pushes. Both remain deliberate
   manual steps.

2. Push the commit and the tag:

   ```sh
   git push origin main
   git push origin v0.2.0
   ```

   **Not `--follow-tags`.** That pushes annotated tags only, and `tag-message = ""` makes
   `cargo release` produce a *lightweight* tag - so `--follow-tags` silently pushes the commit
   and leaves the tag behind, and the GitHub release then has no tag to be created from. Check
   with `git ls-remote --tags origin`.

3. Create the GitHub release from that tag in the GitHub UI.

4. Publishing the GitHub release triggers `.github/workflows/publish.yml`, which uploads
   `sokoban-elements` to crates.io using
   [trusted publishing](https://crates.io/docs/trusted-publishing) - a short-lived OIDC token, no
   API token stored in the repository. The workflow refuses to publish if the tag does not match
   the version in `Cargo.toml`.

`workflow_dispatch` on that workflow runs the whole path as a dry run, which is the way to check
the crates.io side without publishing anything.

Trusted publishing is configured on crates.io against **this repository and this workflow's
filename**, so renaming `.github/workflows/publish.yml` breaks publishing until the crates.io
settings are updated to match.
