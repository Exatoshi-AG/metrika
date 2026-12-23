#!/usr/bin/env bash
# ==============================================================================
# Metrika — Linux x86_64 (.deb + .AppImage) Builder via Docker/OrbStack
# Builds from `git archive HEAD` inside ubuntu:22.04 (linux/amd64, glibc 2.35)
# Bundled sidecars: official Typst v0.15.1 (musl) + metrika-mcp + metrika CLI.
# ==============================================================================
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TYPST_VERSION="0.15.1"
OUT_DIR="$ROOT/private-dist/linux"
mkdir -p "$OUT_DIR"

if ! docker info >/dev/null 2>&1; then
  echo "ERROR: Docker/OrbStack daemon is not running." >&2
  exit 1
fi

TMP_ARCHIVE="$(mktemp -d /tmp/metrika_src.XXXXXX)/src.tar"
trap 'rm -rf "$(dirname "$TMP_ARCHIVE")"' EXIT
(cd "$ROOT" && git archive --format=tar HEAD -o "$TMP_ARCHIVE")

echo "==> Running ubuntu:22.04 (linux/amd64) build container..."
docker run --rm \
  --platform linux/amd64 \
  -e TYPST_VERSION="$TYPST_VERSION" \
  -e DEBIAN_FRONTEND=noninteractive \
  -e NO_STRIP=true \
  -e APPIMAGE_EXTRACT_AND_RUN=1 \
  -v "$TMP_ARCHIVE:/src.tar:ro" \
  -v "$OUT_DIR:/out" \
  ubuntu:22.04 \
  bash -euxo pipefail -c '
    apt-get update
    apt-get install -y --no-install-recommends \
      ca-certificates curl wget xz-utils file git pkg-config build-essential \
      libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf \
      libssl-dev libgtk-3-dev libfuse2 squashfs-tools desktop-file-utils xdg-utils gnupg

    # Node.js 20 LTS
    curl -fsSL https://deb.nodesource.com/setup_20.x | bash -
    apt-get install -y --no-install-recommends nodejs

    # Rust stable
    curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
    export PATH="$HOME/.cargo/bin:$PATH"
    rustc --version
    node --version

    # Unpack source snapshot
    mkdir -p /build
    tar -xf /src.tar -C /build
    cd /build

    # Build CLI + MCP server
    cargo build --release -p metrika-cli -p metrika-mcp

    # Download official static musl Typst x86_64
    mkdir -p apps/desktop/src-tauri/binaries
    curl -sSL "https://github.com/typst/typst/releases/download/v${TYPST_VERSION}/typst-x86_64-unknown-linux-musl.tar.xz" -o /tmp/typst.tar.xz
    tar -xf /tmp/typst.tar.xz -C /tmp
    cp -f /tmp/typst-x86_64-unknown-linux-musl/typst apps/desktop/src-tauri/binaries/typst-x86_64-unknown-linux-gnu
    cp -f target/release/metrika-mcp apps/desktop/src-tauri/binaries/metrika-mcp-x86_64-unknown-linux-gnu
    cp -f target/release/metrika apps/desktop/src-tauri/binaries/metrika-x86_64-unknown-linux-gnu
    chmod +x apps/desktop/src-tauri/binaries/*

    file apps/desktop/src-tauri/binaries/*

    cat > apps/desktop/src-tauri/tauri.ci.conf.json <<JSON
{
  "bundle": {
    "externalBin": [
      "binaries/typst",
      "binaries/metrika-mcp",
      "binaries/metrika"
    ]
  }
}
JSON

    cd apps/desktop
    npm ci
    npx tauri build --bundles deb,appimage --config src-tauri/tauri.ci.conf.json

    echo "=== Auditing Linux .deb contents ==="
    DEB_FILE="$(ls src-tauri/target/release/bundle/deb/*.deb | head -n 1)"
    APPIMAGE_FILE="$(ls src-tauri/target/release/bundle/appimage/*.AppImage | head -n 1)"
    dpkg-deb -I "$DEB_FILE"
    dpkg-deb -c "$DEB_FILE" | grep -E "(bin/|desktop)"
    if dpkg-deb -c "$DEB_FILE" | grep -iE "\.db|\.crbx|seed"; then
      echo "FAIL: unexpected private payload in .deb!" >&2
      exit 1
    fi

    rm -f /out/*.deb /out/*.AppImage
    cp -f "$DEB_FILE" /out/
    cp -f "$APPIMAGE_FILE" /out/
    chmod +x /out/*.AppImage
    ls -lh /out/
  '

echo "==> Copying Linux installers to Desktop"
cp -f "$OUT_DIR"/*.deb "$HOME/Desktop/"
cp -f "$OUT_DIR"/*.AppImage "$HOME/Desktop/"
ls -lh "$OUT_DIR"/
