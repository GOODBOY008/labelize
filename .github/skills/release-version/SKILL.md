---
name: release-version
description: Prepare, publish or verify a Labelize version, or synchronize its CHANGELOG.md entry and GitHub Release notes. Use for version bumps, release tags, publication recovery and release documentation.
---

# Release Labelize

Use the requested version or bump. Start at the root of the intended release
checkout, based on remote `main`. Preserve unrelated work, using a separate
worktree when needed. For an existing release, check its remote tag, release
body, artifacts and workflow runs first. Complete only the requested steps.
Keep documentation-only work separate from version bumps and publication.

## Write the user-facing changes once

Follow [Release notes and API compatibility](../../../AGENTS.md#release-notes-and-api-compatibility).
Compare the candidate with the previous published tag. Review the actual
diff and test representative inputs against both versions.
Write one English entry in [CHANGELOG.md](../../../CHANGELOG.md) immediately
after the `## [Unreleased]` section, headed `## [X.Y.Z] - YYYY-MM-DD`. Keep
unrelated unreleased work in place. Use 1.16.1 on main as a writing example.
Base every claim and measurement on the version being released.

- **Start with the upgrade decision.** Check existing CLI commands,
  `POST /convert` requests and affected Rust, WASM and Android calls. Compare
  signatures, flags, defaults, response formats and status or exit codes.
  State which callers can upgrade unchanged. If a call must change, show the
  old and new forms. List new opt-in capabilities separately.
- **Show what renders differently.** Use the same job and options. Identify the
  command and observable change to dimensions, pages, layout or missing fields.
  For barcode fixes, show decoded before/after values and distinguish raw jobs
  from template data. A corrected check digit can change a scan while the
  rendering API remains compatible. Scope measurements to the tested samples.
- **Scope Rust compatibility to affected consumers.** Check public type changes
  with downstream builds, including struct literals, exhaustive matches and
  persisted enum values where relevant. Link field-level details from a short
  note for those callers. Internal refactors alone need no migration advice.

Apply SemVer to the public API, including low-level Rust types. Flag any
conflict with the requested bump before publishing. Never infer that all
rendering clients need edits from a low-level compatibility finding.

## Preview the release body

The version entry is the source of truth. Use `###` for subsections and
`[title](docs/path.md#section)` for documentation. Use absolute URLs for
other links. The [renderer](scripts/release_notes.py) preserves the entry's
examples and tables, pins documentation links to the tag and turns a
reciprocal `[GitHub release]` link into a link back to the changelog.

Run the renderer from the release checkout with Python 3.11 or newer. If
needed, substitute `uv run --no-project --python 3.11 python` for `python3`.
Set `TAG` to the requested version including the `v` prefix.

```sh
TAG=vX.Y.Z
NOTES=.github/skills/release-version/scripts/release_notes.py
python3 "$NOTES" "$TAG" --draft
```

Review the text, links, examples and upgrade advice. Edit the changelog and
regenerate to fix discrepancies. For a draft only, stop here. The `--draft`
flag lets you preview or compare a future entry before bumping the crate.

## Validate and publish

1. For a new version, update the root `Cargo.toml`, the package version and
   both `labelize` dependencies in `e2e/sdk/Cargo.toml`. Refresh the root,
   `wasm/` and `android/` lockfiles. Check for unrelated dependency upgrades.
   Run `python3 "$NOTES" "$TAG"` without draft mode to verify the version.
2. Run `cargo build --locked` and the [applicable checks](../../../AGENTS.md#checks-by-change),
   including unit, golden and CLI/HTTP tests. Ensure the release diff contains
   only intended changes. Submit through the repository's PR process.
3. After review and CI, verify the merged commit on remote `main`. Rerun the
   preview from that commit. If a release commit already exists, verify it
   and reuse it. With publication authorization, check that the tag and
   release are absent, then tag the verified SHA and push only that tag.
   Never move a published tag or republish a registry version.
4. The [release workflow](../../workflows/release.yml) renders the same entry
   from the tagged checkout. Follow the Release and Docker runs. Avoid a
   second release or a separately written GitHub summary.

## Verify the published notes and artifacts

Run from the same source revision and compare the published body with the
preview. Use the release repository explicitly.

```sh
REPO=GOODBOY008/labelize
gh api "repos/$REPO/releases/tags/$TAG" --jq .body |
  python3 "$NOTES" "$TAG" --check
```

Investigate differences before reporting success. For authorized corrections,
update the version entry first. Replace `--draft` with `--revision SHA` in
the preview and add `--revision SHA` to the check, using the full reviewed
commit ID. Compare with the current body and preserve unrelated edits.
Update only the release body, then read it back and check again. Keep the
tag, assets and release status intact. A registry retry does not require
rewriting published notes.

For a full release, verify the remote tag and SHA, six archives and
`checksums.txt`, plus the published container tags. For stable versions check
the crates.io package, npm `@goodboy008/labelize-wasm` version and provenance,
and the Homebrew formula. Distinguish a pending registry refresh from a
failed publication. Use the workflow's verified resume path only for the
missing distribution steps it supports.
