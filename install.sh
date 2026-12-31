#!/usr/bin/env bash
# install.sh: one-command installer for the sumo-ddx research UI.
#
#   curl -fsSL https://raw.githubusercontent.com/apease/sumo-ddx/main/install.sh | bash
#
# 1. Downloads the latest sumo-ddx GitHub release for this computer: the server
#    and example cases, and the findings matrix, and checks their SHA-256 sums.
# 2. Installs them in one folder (macOS: ~/Library/Application Support/sumo-ddx;
#    Linux: ~/.local/share/sumo-ddx). No administrator password is needed.
# 3. macOS: signs the server for this Mac (an ad-hoc signature, which Apple
#    Silicon requires) and makes two apps in ~/Applications: "sumo-ddx", which
#    starts the server and opens the page, and "Stop sumo-ddx".
#    Linux: makes the command ~/.local/bin/sumo-ddx and a desktop entry.
#
# Running it again updates the installation. To remove it:
#   "$HOME/Library/Application Support/sumo-ddx/sumo-ddx" uninstall   (macOS)
#   ~/.local/bin/sumo-ddx uninstall                                     (Linux)
#
# Env overrides:
#   SUMO_DDX_VERSION   a release tag to install, e.g. v0.1.0 (default: the latest)
#   SUMO_DDX_HOME      the install folder
#   SUMO_DDX_BASE_URL  where the release files are (default: the GitHub release);
#                      for testing a release before it is published
#
# macOS (Apple Silicon and Intel) and Linux (x86_64, glibc) only.
#
# Research use only: sumo-ddx is not a medical device, gives no medical advice,
# and must not be used to diagnose or treat anyone, or with real patient data.
set -euo pipefail

REPO="apease/sumo-ddx"

info() { printf '==> %s\n' "$*"; }
die()  { printf 'error: %s\n' "$*" >&2; exit 1; }

detect_label() {
  case "$(uname -s)/$(uname -m)" in
    Darwin/arm64|Darwin/aarch64) echo darwin-arm64 ;;
    Darwin/x86_64)               echo darwin-x64 ;;
    Linux/x86_64)                echo linux-x64-gnu ;;
    *) die "this installer supports macOS and Linux x86_64, not $(uname -s) $(uname -m); build from source instead (see README.md)" ;;
  esac
}

resolve_tag() {
  if [ -n "${SUMO_DDX_VERSION:-}" ]; then
    printf '%s\n' "$SUMO_DDX_VERSION"
    return
  fi
  local tag
  tag="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
    | grep -o '"tag_name": *"[^"]*"' | head -n1 | sed -E 's/.*"([^"]+)"$/\1/')" \
    || die "could not reach GitHub to find the latest release"
  [ -n "$tag" ] || die "no release found at https://github.com/$REPO/releases"
  printf '%s\n' "$tag"
}

# Download FILE from the release into DIR, with FILE.sha256, and check the sum.
fetch() {
  local base="$1" file="$2" dir="$3"
  curl -fsSL -o "$dir/$file" "$base/$file" || die "download failed: $base/$file"
  curl -fsSL -o "$dir/$file.sha256" "$base/$file.sha256" || die "download failed: $base/$file.sha256"
  (
    cd "$dir"
    if command -v shasum >/dev/null 2>&1; then
      shasum -a 256 -c "$file.sha256" >/dev/null
    else
      sha256sum -c "$file.sha256" >/dev/null
    fi
  ) || die "$file does not match its checksum: the download may be damaged; try again"
}

# A launcher app in ~/Applications that runs `sumo-ddx COMMAND`. It is written
# here, on this Mac, so macOS does not treat it as downloaded.
make_app() {
  local name="$1" command="$2" app="$HOME/Applications/$1.app"
  rm -rf "$app"
  mkdir -p "$app/Contents/MacOS"
  cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>io.github.apease.sumo-ddx.$command</string>
  <key>CFBundleExecutable</key><string>launch</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
EOF
  cat > "$app/Contents/MacOS/launch" <<EOF
#!/bin/bash
exec "$DEST/sumo-ddx" $command
EOF
  chmod +x "$app/Contents/MacOS/launch"
}

# The whole download runs only once this script has arrived in full.
main() {
  LABEL="$(detect_label)"
  TAG="$(resolve_tag)"
  VERSION="${TAG#v}"
  if [ "$(uname -s)" = Darwin ]; then
    DEST="${SUMO_DDX_HOME:-$HOME/Library/Application Support/sumo-ddx}"
  else
    DEST="${SUMO_DDX_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/sumo-ddx}"
  fi
  case "$DEST" in */sumo-ddx) ;; *) die "SUMO_DDX_HOME must end in /sumo-ddx" ;; esac
  BASE="${SUMO_DDX_BASE_URL:-https://github.com/$REPO/releases/download/$TAG}"
  ARCHIVE="sumo-ddx-${VERSION}-${LABEL}.tar.gz"
  MATRIX="sumo-ddx-${VERSION}-matrix.json.gz"

  printf '\nsumo-ddx %s: research use only. It is not a medical device, gives no\n' "$VERSION"
  printf 'medical advice, and must not be used to diagnose or treat anyone.\n\n'

  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT

  info "Downloading $ARCHIVE"
  fetch "$BASE" "$ARCHIVE" "$TMP"
  info "Downloading the findings matrix"
  fetch "$BASE" "$MATRIX" "$TMP"

  tar -xzf "$TMP/$ARCHIVE" -C "$TMP"
  STAGE="$TMP/sumo-ddx-${VERSION}-${LABEL}"
  [ -x "$STAGE/ddx-server" ] || die "$ARCHIVE does not contain the server"

  local was_running=false
  if [ -x "$DEST/sumo-ddx" ]; then
    "$DEST/sumo-ddx" status 2>/dev/null | grep -q "is running" && was_running=true
    "$DEST/sumo-ddx" stop >/dev/null 2>&1 || true
  fi
  info "Installing in $DEST"
  mkdir -p "$DEST/bin" "$DEST/data"
  rm -rf "$DEST/corpus"
  cp "$STAGE/ddx-server" "$DEST/bin/ddx-server"
  cp -R "$STAGE/corpus" "$DEST/corpus"
  cp "$STAGE/sumo-ddx" "$DEST/sumo-ddx"
  cp "$STAGE/LICENSE" "$STAGE/README.md" "$DEST/"
  gunzip -c "$TMP/$MATRIX" > "$DEST/data/matrix.json"
  chmod +x "$DEST/bin/ddx-server" "$DEST/sumo-ddx"
  printf '%s\n' "$TAG" > "$DEST/VERSION"

  if [ "$(uname -s)" = Darwin ]; then
    xattr -dr com.apple.quarantine "$DEST" 2>/dev/null || true
    codesign --force --sign - "$DEST/bin/ddx-server" >/dev/null 2>&1 \
      || die "could not sign the server for this Mac (codesign failed)"
    mkdir -p "$HOME/Applications"
    make_app "sumo-ddx" open
    make_app "Stop sumo-ddx" stop
    info "Installed. Open sumo-ddx from Applications in your home folder (Finder > Go > Home > Applications)."
  else
    mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
    ln -sf "$DEST/sumo-ddx" "$HOME/.local/bin/sumo-ddx"
    cat > "$HOME/.local/share/applications/sumo-ddx.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=sumo-ddx
Comment=Differential diagnosis over SUMO (research use only)
Exec="$DEST/sumo-ddx" open
Terminal=false
Categories=Science;Education;
EOF
    info "Installed. Run: sumo-ddx   (or open sumo-ddx from your applications menu)"
  fi
  if [ "$was_running" = true ]; then
    "$DEST/sumo-ddx" start
  fi
}

main "$@"
