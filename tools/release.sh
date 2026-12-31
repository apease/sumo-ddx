#!/usr/bin/env bash
# release.sh: publish a sumo-ddx release that install.sh can install.
#
# Usage: tools/release.sh vX.Y.Z [MATRIX]
#
# The findings matrix (default build/matrix.json) is built here, with
# ddx-compile and Vampire, because that takes over an hour; this script checks
# that its matrix_version is the one this commit's server reads, and publishes
# the GitHub release vX.Y.Z (and its tag) at the current commit with the matrix
# attached. Publishing starts .github/workflows/release.yml, which builds the
# server for each platform and attaches the archives install.sh fetches.
#
# Run from the root of the repository, on main, with nothing uncommitted and
# main pushed.
set -euo pipefail

die() { printf 'release.sh: %s\n' "$*" >&2; exit 1; }

tag="${1:-}"
matrix="${2:-build/matrix.json}"
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: release.sh vX.Y.Z [MATRIX]"
version="${tag#v}"
[ -f "$matrix" ] || die "no matrix at $matrix: build it with ddx-compile (see README.md)"
[ "$(git rev-parse --abbrev-ref HEAD)" = main ] || die "not on main"
[ -z "$(git status --porcelain --untracked-files=no)" ] || die "there are uncommitted changes"
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || die "main is not the same as origin/main: push or pull first"
git ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null && die "tag $tag exists"

reads="$(sed -n 's/^pub const MATRIX_VERSION: u32 = \([0-9]*\);/\1/p' crates/ddx-engine/src/matrix.rs)"
has="$(sed -n 's/^ *"matrix_version": *\([0-9]*\),*/\1/p' "$matrix" | head -n1)"
[ -n "$reads" ] && [ "$reads" = "$has" ] || die "$matrix is matrix version ${has:-?}, the server reads ${reads:-?}: rebuild it"
revision="$(sed -n 's/^ *"sumo_revision": *"\([^"]*\)".*/\1/p' "$matrix" | head -n1)"

out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
asset="$(tools/package.sh matrix "$version" "$matrix" "$out")"

gh release create "$tag" --target "$(git rev-parse HEAD)" --title "sumo-ddx $tag" --notes "Research use only: sumo-ddx is not a medical device, gives no medical advice, and must not be used to diagnose or treat anyone, or with real patient data.

Install on macOS or Linux:

    curl -fsSL https://raw.githubusercontent.com/apease/sumo-ddx/main/install.sh | bash

The findings matrix is built from SUMO ${revision:-(revision not recorded)}." \
  "$asset" "$asset.sha256"
git fetch -q --tags origin
printf 'released %s; the server archives follow from .github/workflows/release.yml\n' "$tag"
