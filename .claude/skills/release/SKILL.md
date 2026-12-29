---
name: release
description: Release sokoban-elements. Check the tree, finish the changelog, bump, tag, push, create the GitHub release and confirm the crates.io upload.
argument-hint: "patch | minor | major | X.Y.Z (default: chosen from CHANGELOG.md)"
disable-model-invocation: true
allowed-tools: Bash(cargo release *), Bash(cargo publish --dry-run *), Bash(gh run list *), Bash(gh run watch *), Bash(gh run view *), Bash(gh release view *), Bash(gh release create *), Bash(typos), Bash(python3 scripts/check_doc_images.py)
---

Release `sokoban-elements`. Argument: `$ARGUMENTS`

Do the steps in order, from the workspace root. Running this command is the go-ahead for all of
them, including `git push` and the crates.io upload, so don't ask for confirmation. Stop and report
only where a step says **stop**.

Step 6 can't be undone: a version on crates.io can be yanked but never replaced. Everything that can
fail is checked before it.

## 1. Pre-flight

- `git branch --show-current` must be `main`, otherwise **stop**.
- `git fetch origin --tags`. If `main` is behind `origin/main` or has diverged, **stop**. Being
  ahead is normal: those commits are part of the release.
- `git status --short` must be empty. Commit changes that clearly belong to the release as their own
  commits. If any look unrelated or unfinished, **stop** and list them.

## 2. Changelog and version

`CHANGELOG.md` is written by hand. Compare its `## unreleased` section with
`git log --format='%h %s%n%b' <last tag>..HEAD`, and read the diff where a subject isn't enough.

- Add an entry for every change a user of `sokoban-elements` would notice and that has none. Remove
  or correct entries that no longer match the code. Follow "Changelog" in `CLAUDE.md`.
- Leave out docs, CI, refactoring and dependency updates that don't affect users, and all
  `manyban-engine` work.
- If you changed anything, commit it as `docs: updated CHANGELOG.md`.
- If the section is still empty, **stop**: there is nothing to release.

Choose the version. While it is `0.x`, a `### Breaking changes` subsection means `minor`, and
anything else means `patch`. From `1.0.0` on, breaking is `major`, `### Added` is `minor`, and the
rest is `patch`. An argument overrides this, but **stop** if it is a smaller bump than the changelog
requires. Going to `1.0.0` needs an explicit argument.

The tag `vX.Y.Z` must not exist locally or on `origin` (`git ls-remote --tags origin`), otherwise
**stop**.

## 3. Verify

```sh
cargo +nightly fmt --all --check
cargo clippy --no-deps --workspace --all-targets --all-features --locked -- -D warnings
cargo tests --locked
cargo docs --locked
python3 scripts/check_doc_images.py
typos
diff <(sed '/^## Examples/q' README.md) <(sed '/^## Examples/q' crates/sokoban-elements/src/lib.rs.md)
cargo publish --dry-run --package sokoban-elements --locked
```

`diff` must print nothing. The last command must not warn about a yanked dependency. If it does,
run `cargo update --package <name>`, commit it as `build: updated <name> to replace yanked version`
and verify again.

Fix a failure when its cause is clear and the fix is small, in its own commit. Otherwise **stop**.

## 4. Bump, commit and tag

```sh
cargo release X.Y.Z --workspace                                                  # dry run
cargo release X.Y.Z --workspace --execute --no-confirm --no-publish --no-push
```

This bumps both crates, puts the `## vX.Y.Z (date)` heading under `## unreleased` in `CHANGELOG.md`,
updates the version in `src/lib.rs.md`, commits `build: bumped version to vX.Y.Z` and creates the
lightweight tag `vX.Y.Z`.

`git show --stat HEAD` must list exactly these files: `CHANGELOG.md`, `Cargo.lock`, `Cargo.toml`,
`crates/manyban-engine/Cargo.toml` and `crates/sokoban-elements/src/lib.rs.md`. If it doesn't,
**stop**. Nothing is pushed yet, so the commit and tag can be redone.

## 5. Push `main`, wait for CI, push the tag

```sh
git push origin main
gh run list --workflow ci.yml --commit "$(git rev-parse HEAD)" --json databaseId,status,conclusion
gh run watch <databaseId> --exit-status
```

The run can take a few seconds to appear in the list. CodeQL is a separate workflow. Don't wait for
it.

If CI fails, fix it in a new commit on top, because `main` is already public. Move the local tag
with `git tag -f vX.Y.Z`, push `main` and wait for CI again. If the cause isn't clear, **stop**. The
tag isn't pushed yet, so nothing is released.

When CI passes, sweep the doc image URLs with the `curl` command from `DEV_NOTES.md`, "Adding a new
image". It must print `all image URLs OK`. Then:

```sh
git push origin vX.Y.Z
```

Push the tag by name. `--follow-tags` skips lightweight tags. Never use `--force` or `--tags`.

## 6. Create the GitHub release

The notes are the changelog section, with its headings moved up one level:

```sh
version=X.Y.Z
awk -v h="## v$version (" 'index($0, h) == 1 { on = 1; next } /^## / { on = 0 } on' CHANGELOG.md \
  | sed 's/^###/##/' > target/release-notes.md
cat target/release-notes.md
gh release create "v$version" --verify-tag --title "v$version" --notes-file target/release-notes.md
```

Read the notes before running the last line. If they are empty or have entries from another version,
fix the extraction first.

This starts `.github/workflows/publish.yml`, which uploads the crate to crates.io.

## 7. Confirm the upload

```sh
gh run list --workflow publish.yml --event release --limit 1 --json databaseId,headBranch,status
gh run watch <databaseId> --exit-status
curl -sS https://index.crates.io/so/ko/sokoban-elements | jq -r .vers | tail -1
```

`headBranch` must be `vX.Y.Z`, and the last command must print `X.Y.Z`. The index can lag by a
minute.

If the workflow fails before the upload for a temporary reason, use `gh run rerun <databaseId>`.
Otherwise **stop** and report the log. Don't upload from this machine.

Don't wait for docs.rs. Its build queue can take days, and step 3 already built the docs.

## 8. Report

Give the old and new version, the release commit, links to the GitHub release and the crates.io
page, and any changelog entries you added in step 2.

`sokoban-skins` depends on this crate. Don't update it unless asked.
