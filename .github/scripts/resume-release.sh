#!/usr/bin/env bash
# Run on main. Select a tagged commit that has already reached main and
# verify the complete public release before handing it to registry jobs.
set -euo pipefail
export LC_ALL=C

fail() {
  echo "$1" >&2
  exit 1
}

[[ "$GITHUB_REF" == refs/heads/main && "$GITHUB_EVENT_NAME" == workflow_dispatch ]] || fail "Dispatch on main only"
[[ "$RELEASE_TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Expected a stable vX.Y.Z tag"
[[ "$CHECKSUMS_SHA256" =~ ^[0-9a-f]{64}$ ]] || fail "Invalid checksums.txt digest"
commit="$(git rev-parse --verify "refs/tags/$RELEASE_TAG^{commit}")"
git merge-base --is-ancestor "$commit" "$GITHUB_SHA" || fail "Tag is outside main"
version="$(git show "$commit:Cargo.toml" | python3 -c 'import sys,tomllib; print(tomllib.load(sys.stdin.buffer)["package"]["version"])')"
[[ "$RELEASE_TAG" == "v$version" ]] || fail "Tag and crate version differ"
[[ "$(gh api "repos/$GITHUB_REPOSITORY/releases/latest" --jq '.tag_name')" == "$RELEASE_TAG" ]] || fail "Expected the latest stable GitHub release"

mkdir verified-release
gh release download "$RELEASE_TAG" -R "$GITHUB_REPOSITORY" -D verified-release
cd verified-release
printf '%s  checksums.txt\n' "$CHECKSUMS_SHA256" | sha256sum -c -
# Generate the manifest from the expected names rather than reading
# arbitrary paths from downloaded text.
files=(
  labelize-aarch64-apple-darwin.tar.gz
  labelize-android-aar.zip
  labelize-wasm-wasm32.zip
  labelize-x86_64-apple-darwin.tar.gz
  labelize-x86_64-pc-windows-msvc.zip
  labelize-x86_64-unknown-linux-gnu.tar.gz
)
[[ "$(find . -mindepth 1 | wc -l)" -eq 7 ]] || fail "Expected six archives and checksums.txt"
sha256sum "${files[@]}" | cmp - checksums.txt
printf 'commit=%s\n' "$commit" >> "$GITHUB_OUTPUT"
