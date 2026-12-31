#!/usr/bin/env bash
# package.sh: make the release archives that install.sh downloads.
#
# Usage:
#   tools/package.sh server VERSION LABEL BINARY OUTDIR
#       sumo-ddx-VERSION-LABEL.tar.gz (+ .sha256): the server BINARY, the
#       corpus (the example cases), tools/sumo-ddx.sh as `sumo-ddx`, LICENSE
#       and README.md. LABEL is darwin-arm64, darwin-x64 or linux-x64-gnu.
#   tools/package.sh matrix VERSION MATRIX OUTDIR
#       sumo-ddx-VERSION-matrix.json.gz (+ .sha256) from the compiled MATRIX
#       (build/matrix.json).
#
# Run from the root of the repository. The release workflow runs the first
# form for each platform; tools/release.sh runs the second.
set -euo pipefail

die() { printf 'package.sh: %s\n' "$*" >&2; exit 1; }

sha() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi
}

case "${1:-}" in
  server)
    [ $# -eq 5 ] || die "usage: package.sh server VERSION LABEL BINARY OUTDIR"
    version="$2" label="$3" binary="$4" out="$5"
    [ -x "$binary" ] || die "no server binary at $binary"
    staging="sumo-ddx-${version}-${label}"
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    mkdir -p "$work/$staging" "$out"
    cp "$binary" "$work/$staging/ddx-server"
    cp -R corpus "$work/$staging/corpus"
    cp tools/sumo-ddx.sh "$work/$staging/sumo-ddx"
    chmod +x "$work/$staging/ddx-server" "$work/$staging/sumo-ddx"
    cp LICENSE README.md "$work/$staging/"
    tar -czf "$out/$staging.tar.gz" -C "$work" "$staging"
    (cd "$out" && sha "$staging.tar.gz" > "$staging.tar.gz.sha256")
    printf '%s\n' "$out/$staging.tar.gz"
    ;;
  matrix)
    [ $# -eq 4 ] || die "usage: package.sh matrix VERSION MATRIX OUTDIR"
    version="$2" matrix="$3" out="$4"
    [ -f "$matrix" ] || die "no matrix at $matrix"
    name="sumo-ddx-${version}-matrix.json.gz"
    mkdir -p "$out"
    gzip -9 -c "$matrix" > "$out/$name"
    (cd "$out" && sha "$name" > "$name.sha256")
    printf '%s\n' "$out/$name"
    ;;
  *) die "the first argument is server or matrix (see the comment at the top)" ;;
esac
