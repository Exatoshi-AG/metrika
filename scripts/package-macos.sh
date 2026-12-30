#!/usr/bin/env bash
# ==============================================================================
# Metrika — Public macOS Packager (.app + .dmg + .pkg)
# Supports both Apple Silicon (aarch64) and Intel Mac (x86_64).
# Optional Apple Developer signing & notarization (eliminates Gatekeeper warnings):
#   APPLE_SIGN_IDENTITY="Developer ID Application: Exatoshi AG (TEAMID)"
#   APPLE_INSTALLER_IDENTITY="Developer ID Installer: Exatoshi AG (TEAMID)"
#   APPLE_NOTARY_PROFILE="metrika-notary"   # created via: xcrun notarytool store-credentials
#   REQUIRE_NOTARIZATION=1                  # fail instead of falling back to ad-hoc
# ZERO copyrighted CRB catalogs · ZERO private client data
#
# Usage:
#   ./scripts/package-macos.sh                 # Apple Silicon (aarch64) + install /Applications
#   ./scripts/package-macos.sh --arch x86_64   # Intel Mac (x86_64) DMG & PKG (keeps local arm64 /Applications)
# ==============================================================================
set -euo pipefail

export COPYFILE_DISABLE=1
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="0.4.1"
ARCH="aarch64"

while [ $# -gt 0 ]; do
  case "$1" in
    --arch)
      ARCH="${2:-aarch64}"
      shift 2
      ;;
    --out-dir)
      OUT_DIR="${2:-}"
      shift 2
      ;;
    --desktop)
      OUT_DIR="$HOME/Desktop"
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [ "$ARCH" = "x86_64" ]; then
  TARGET_TRIPLE="x86_64-apple-darwin"
  BUNDLE_DIR="$ROOT/apps/desktop/src-tauri/target/${TARGET_TRIPLE}/release/bundle"
  WORKSPACE_BIN_DIR="$ROOT/target/${TARGET_TRIPLE}/release"
  TYPST_SRC="$ROOT/private-dist/tools/typst-x86_64"
  INSTALL_LOCAL=0
  ARCH_LABEL="Intel Mac (x86_64)"
else
  ARCH="aarch64"
  TARGET_TRIPLE="aarch64-apple-darwin"
  BUNDLE_DIR="$ROOT/apps/desktop/src-tauri/target/release/bundle"
  if [ ! -d "$BUNDLE_DIR/macos/Metrika.app" ] && [ -d "$ROOT/apps/desktop/src-tauri/target/${TARGET_TRIPLE}/release/bundle/macos/Metrika.app" ]; then
    BUNDLE_DIR="$ROOT/apps/desktop/src-tauri/target/${TARGET_TRIPLE}/release/bundle"
  fi
  WORKSPACE_BIN_DIR="$ROOT/target/release"
  TYPST_SRC="$(realpath "$(command -v typst)")"
  INSTALL_LOCAL=1
  ARCH_LABEL="Apple Silicon (aarch64)"
fi

APP="$BUNDLE_DIR/macos/Metrika.app"
DMG_OUT="$BUNDLE_DIR/dmg/Metrika_${VERSION}_${ARCH}.dmg"
PKG_OUT="$BUNDLE_DIR/dmg/Metrika_${VERSION}_${ARCH}.pkg"
if [ -z "${OUT_DIR:-}" ]; then
  if [ -n "${CI:-}" ]; then
    OUT_DIR="$HOME/Desktop"
  else
    OUT_DIR="$ROOT/dist/releases/v${VERSION}"
  fi
fi
mkdir -p "$OUT_DIR"
DESKTOP_DMG="$OUT_DIR/Metrika_${VERSION}_${ARCH}.dmg"
DESKTOP_PKG="$OUT_DIR/Metrika_${VERSION}_${ARCH}.pkg"
APPLICATIONS_APP="/Applications/Metrika.app"

if [ ! -d "$APP" ]; then
  echo "ERROR: $APP not found. Run 'npx tauri build' for $ARCH first." >&2
  exit 1
fi
if [ ! -x "$TYPST_SRC" ]; then
  echo "ERROR: Typst binary for $ARCH not found at $TYPST_SRC" >&2
  exit 1
fi

echo "==> 1. Embedding self-contained $ARCH_LABEL sidecars (typst, metrika-mcp, metrika CLI)"
cp -f "$TYPST_SRC" "$APP/Contents/MacOS/typst"
chmod +x "$APP/Contents/MacOS/typst"

if [ -x "$WORKSPACE_BIN_DIR/metrika-mcp" ]; then
  cp -f "$WORKSPACE_BIN_DIR/metrika-mcp" "$APP/Contents/MacOS/metrika-mcp"
  chmod +x "$APP/Contents/MacOS/metrika-mcp"
else
  echo "ERROR: $WORKSPACE_BIN_DIR/metrika-mcp missing for $ARCH!" >&2
  exit 1
fi

if [ -x "$WORKSPACE_BIN_DIR/metrika" ]; then
  cp -f "$WORKSPACE_BIN_DIR/metrika" "$APP/Contents/MacOS/metrika"
  chmod +x "$APP/Contents/MacOS/metrika"
else
  echo "ERROR: $WORKSPACE_BIN_DIR/metrika missing for $ARCH!" >&2
  exit 1
fi

echo "==> 1b. Verifying Mach-O CPU architecture ($ARCH) on ALL embedded binaries via lipo"
EXPECT_ARCH="$ARCH"
[ "$ARCH" = "aarch64" ] && EXPECT_ARCH="arm64"
for bin in "$APP/Contents/MacOS/typst" "$APP/Contents/MacOS/metrika-mcp" "$APP/Contents/MacOS/metrika" "$APP/Contents/MacOS/metrika-desktop"; do
  echo "    $(file "$bin")"
  if ! lipo "$bin" -verify_arch "$EXPECT_ARCH"; then
    echo "ERROR: Architecture mismatch on $bin (expected Mach-O $EXPECT_ARCH)!" >&2
    exit 1
  fi
done

ENTITLEMENTS="$ROOT/apps/desktop/src-tauri/entitlements.plist"
SIGN_ID="${APPLE_SIGN_IDENTITY:-}"
INSTALLER_ID="${APPLE_INSTALLER_IDENTITY:-}"
NOTARY_PROFILE="${APPLE_NOTARY_PROFILE:-}"

if [ "${REQUIRE_NOTARIZATION:-0}" = "1" ]; then
  if [ -z "$SIGN_ID" ] || [ -z "$INSTALLER_ID" ] || [ -z "$NOTARY_PROFILE" ]; then
    echo "ERROR: REQUIRE_NOTARIZATION=1 requires APPLE_SIGN_IDENTITY, APPLE_INSTALLER_IDENTITY and APPLE_NOTARY_PROFILE." >&2
    exit 1
  fi
fi

echo "==> 2. Clearing extended attributes & properly sealing macOS code signature"
xattr -cr "$APP" 2>/dev/null || true

if [ -n "$SIGN_ID" ]; then
  echo "    Signing with Developer ID (Hardened Runtime + Timestamp): $SIGN_ID"
  for bin in "$APP/Contents/MacOS/typst" "$APP/Contents/MacOS/metrika-mcp" "$APP/Contents/MacOS/metrika" "$APP/Contents/MacOS/metrika-desktop"; do
    codesign --force --options runtime --timestamp --entitlements "$ENTITLEMENTS" --sign "$SIGN_ID" "$bin"
  done
  codesign --force --options runtime --timestamp --entitlements "$ENTITLEMENTS" --sign "$SIGN_ID" --identifier "ch.exatoshi.metrika" "$APP"
else
  echo "    WARNING: APPLE_SIGN_IDENTITY not set — using local ad-hoc signature (will show Gatekeeper prompt on other Macs)."
  for bin in "$APP/Contents/MacOS/typst" "$APP/Contents/MacOS/metrika-mcp" "$APP/Contents/MacOS/metrika" "$APP/Contents/MacOS/metrika-desktop"; do
    codesign --force --sign - "$bin"
  done
  codesign --force --deep --sign - --identifier "ch.exatoshi.metrika" "$APP"
fi

echo "==> 3. Verifying bundle signature (strict)"
codesign --verify --deep --strict --verbose=2 "$APP"

echo "==> 4. Building verified DMG ($ARCH)"
STAGE="$(mktemp -d /tmp/metrika_dmg_stage.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT
ditto --norsrc --noextattr "$APP" "$STAGE/Metrika.app"
ln -s /Applications "$STAGE/Applications"

mkdir -p "$BUNDLE_DIR/dmg" "$OUT_DIR"
rm -f "$DMG_OUT" "$DESKTOP_DMG" "$PKG_OUT" "$DESKTOP_PKG"

hdiutil create \
  -volname "Metrika ${VERSION} (${ARCH})" \
  -srcfolder "$STAGE" \
  -ov \
  -format UDZO \
  -imagekey zlib-level=9 \
  "$DMG_OUT"

for _try in 1 2 3; do
  sleep 2
  hdiutil verify "$DMG_OUT" && break
  [ "$_try" -eq 3 ] && exit 1
done
if [ -n "$SIGN_ID" ]; then
  echo "==> 4b. Signing DMG with Developer ID"
  codesign --force --timestamp --sign "$SIGN_ID" "$DMG_OUT"
  if [ -n "$NOTARY_PROFILE" ]; then
    echo "==> 4c. Notarizing & stapling DMG via Apple notarytool ($NOTARY_PROFILE)"
    NOTARY_JSON="$(xcrun notarytool submit "$DMG_OUT" --keychain-profile "$NOTARY_PROFILE" --wait --output-format json)"
    echo "$NOTARY_JSON"
    NOTARY_STATUS="$(printf '%s' "$NOTARY_JSON" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("status",""))')"
    NOTARY_ID="$(printf '%s' "$NOTARY_JSON" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("id",""))')"
    if [ "$NOTARY_STATUS" != "Accepted" ]; then
      echo "ERROR: Apple notarization for DMG returned status='$NOTARY_STATUS' (id=$NOTARY_ID)" >&2
      [ -n "$NOTARY_ID" ] && xcrun notarytool log "$NOTARY_ID" --keychain-profile "$NOTARY_PROFILE" >&2 || true
      exit 1
    fi
    xcrun stapler staple "$DMG_OUT"
    xcrun stapler validate "$DMG_OUT"
    spctl -a -t open --context context:primary-signature -v "$DMG_OUT"
  fi
fi
cp -f "$DMG_OUT" "$DESKTOP_DMG"
xattr -cr "$DMG_OUT" "$DESKTOP_DMG" 2>/dev/null || true

echo "==> 5. Building 1-click macOS .pkg Installer ($ARCH, zero CRB/private data)"
PKG_WORK="$STAGE/pkg_work"
mkdir -p "$PKG_WORK/root/Applications" "$PKG_WORK/scripts" "$PKG_WORK/res"
ditto --norsrc --noextattr "$APP" "$PKG_WORK/root/Applications/Metrika.app"
find "$PKG_WORK/root" -name '._*' -delete 2>/dev/null || true

cat > "$PKG_WORK/scripts/postinstall" <<'POSTEOF'
#!/bin/sh
set -e
if [ -d /usr/local/bin ] && [ -w /usr/local/bin ]; then
  ln -sf /Applications/Metrika.app/Contents/MacOS/metrika /usr/local/bin/metrika 2>/dev/null || true
fi
exit 0
POSTEOF
chmod +x "$PKG_WORK/scripts/postinstall"

# Installer pages, one folder per language (macOS picks the user's language).
write_pages() { # lang, intro, local-first line, catalogue line, done title, done text, first-start text
  local dir="$PKG_WORK/res/$1.lproj"
  local css='<style>body{font-family:-apple-system,BlinkMacSystemFont,"SF Pro Text",sans-serif;font-size:13px;color:#0f172a;line-height:1.5}h1{font-size:18px;color:#1d4ed8;margin-bottom:6px}ul{padding-left:18px}</style>'
  mkdir -p "$dir"
  printf '<!DOCTYPE html><html><head><meta charset="utf-8">%s</head><body><h1>Metrika %s — Exatoshi AG (%s)</h1><p>%s</p><ul><li>%s</li><li>%s</li></ul></body></html>' \
    "$css" "$VERSION" "$ARCH_LABEL" "$2" "$3" "$4" > "$dir/welcome.html"
  printf '<!DOCTYPE html><html><head><meta charset="utf-8">%s</head><body><h1>%s</h1><p>%s</p><p>%s</p></body></html>' \
    "$css" "$5" "$6" "$7" > "$dir/conclusion.html"
}
write_pages it "Suite svizzera open source per preventivi, offerte, computi 2D, situazioni di cantiere, SIA 451 / IfA18 CRBX, eCCC-E/eCCC-GC, GAEB e polizze SIX QR-Bill." \
  "<strong>100% locale e offline</strong>, con motore PDF, Catalog Store OpenCatalog CH e server MCP a 63 tool per agenti AI inclusi." \
  "Al primo avvio installi gratis OpenCatalog CH dallo Store DB, importi i tuoi cataloghi ufficiali CRB (<code>.crbx</code>) o un pacchetto <code>.metrikadb</code>, oppure apri il progetto demo." \
  "Installazione completata" "Metrika è pronta in <code>/Applications/Metrika.app</code>." \
  "Da <strong>Setup &amp; DB</strong> colleghi i tuoi agenti AI con 1 clic."
write_pages de "Schweizer Open-Source-Suite für Kalkulation, Offerten, 2D-Ausmass, Teilrechnungen, SIA 451 / IfA18 CRBX, eBKP-H/eBKP-T, GAEB und SIX QR-Rechnungen." \
  "<strong>100% lokal und offline</strong>, PDF-Engine, OpenCatalog CH Store und 63-Tool MCP-Server für KI-Agenten inbegriffen." \
  "Beim ersten Start installieren Sie OpenCatalog CH aus dem Store, importieren Ihre CRB-Kataloge (<code>.crbx</code>) oder ein <code>.metrikadb</code>-Paket, oder öffnen das Demoprojekt." \
  "Installation abgeschlossen" "Metrika ist bereit unter <code>/Applications/Metrika.app</code>." \
  "Unter <strong>Setup &amp; DB</strong> verbinden Sie Ihre KI-Agenten mit 1 Klick."
write_pages fr "Suite suisse open source pour devis, offres, métrés 2D, situations de chantier, SIA 451 / IfA18 CRBX, eCCC-Bât/eCCC-GC, GAEB et QR-factures SIX." \
  "<strong>100% locale et hors ligne</strong>, moteur PDF, Store OpenCatalog CH et serveur MCP à 63 outils pour agents IA inclus." \
  "Au premier démarrage, installez OpenCatalog CH depuis le Store, importez vos catalogues CRB (<code>.crbx</code>) ou un paquet <code>.metrikadb</code>, ou ouvrez le projet de démonstration." \
  "Installation terminée" "Metrika est prête dans <code>/Applications/Metrika.app</code>." \
  "Depuis <strong>Configuration &amp; BD</strong>, connectez vos agents IA en 1 clic."
write_pages en "Swiss open-source suite for estimates, offers, 2D takeoff, progress claims, SIA 451 / IfA18 CRBX, eBKP-H/eCCC-E, GAEB and SIX QR-bills." \
  "<strong>100% local and offline</strong>, with PDF engine, OpenCatalog CH Store and 63-tool MCP server for AI agents included." \
  "On first start, install OpenCatalog CH from the in-app Store, import your CRB catalogues (<code>.crbx</code>) or a <code>.metrikadb</code> package, or open the demo project." \
  "Installation complete" "Metrika is ready in <code>/Applications/Metrika.app</code>." \
  "Connect your AI agents in 1 click from <strong>Setup &amp; DB</strong>."

pkgbuild \
  --root "$PKG_WORK/root" \
  --scripts "$PKG_WORK/scripts" \
  --identifier "ch.exatoshi.metrika.app.${ARCH}" \
  --version "${VERSION}" \
  --install-location "/" \
  "$PKG_WORK/MetrikaApp.pkg"

HOST_ARCH="arm64"
[ "$ARCH" = "x86_64" ] && HOST_ARCH="x86_64"

cat > "$PKG_WORK/distribution.xml" <<XML
<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
  <title>Metrika ${VERSION} — Exatoshi AG (${ARCH_LABEL})</title>
  <welcome file="welcome.html"/>
  <conclusion file="conclusion.html"/>
  <options customize="never" require-scripts="false" hostArchitectures="${HOST_ARCH}"/>
  <choices-outline>
    <line choice="default">
      <line choice="ch.exatoshi.metrika.app.${ARCH}"/>
    </line>
  </choices-outline>
  <choice id="default"/>
  <choice id="ch.exatoshi.metrika.app.${ARCH}" visible="false">
    <pkg-ref id="ch.exatoshi.metrika.app.${ARCH}"/>
  </choice>
  <pkg-ref id="ch.exatoshi.metrika.app.${ARCH}" version="${VERSION}" onConclusion="none">MetrikaApp.pkg</pkg-ref>
</installer-gui-script>
XML

PRODUCTBUILD_ARGS=(
  --distribution "$PKG_WORK/distribution.xml"
  --resources "$PKG_WORK/res"
  --package-path "$PKG_WORK"
)
if [ -n "$INSTALLER_ID" ]; then
  echo "==> 5b. Signing .pkg with Developer ID Installer: $INSTALLER_ID"
  PRODUCTBUILD_ARGS+=(--sign "$INSTALLER_ID" --timestamp)
fi
productbuild "${PRODUCTBUILD_ARGS[@]}" "$PKG_OUT"

if [ -n "$INSTALLER_ID" ] && [ -n "$NOTARY_PROFILE" ]; then
  echo "==> 5c. Notarizing & stapling .pkg via Apple notarytool ($NOTARY_PROFILE)"
  PKG_JSON="$(xcrun notarytool submit "$PKG_OUT" --keychain-profile "$NOTARY_PROFILE" --wait --output-format json)"
  echo "$PKG_JSON"
  PKG_STATUS="$(printf '%s' "$PKG_JSON" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("status",""))')"
  PKG_ID="$(printf '%s' "$PKG_JSON" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("id",""))')"
  if [ "$PKG_STATUS" != "Accepted" ]; then
    echo "ERROR: Apple notarization for PKG returned status='$PKG_STATUS' (id=$PKG_ID)" >&2
    [ -n "$PKG_ID" ] && xcrun notarytool log "$PKG_ID" --keychain-profile "$NOTARY_PROFILE" >&2 || true
    exit 1
  fi
  xcrun stapler staple "$PKG_OUT"
  xcrun stapler validate "$PKG_OUT"
  spctl -a -vv -t install "$PKG_OUT"
fi

cp -f "$PKG_OUT" "$DESKTOP_PKG"

if [ "$INSTALL_LOCAL" -eq 1 ] && [ -z "${CI:-}" ]; then
  echo "==> 6. Installing Apple Silicon build directly into /Applications/Metrika.app"
  if pgrep -x metrika-desktop >/dev/null 2>&1; then
    osascript -e 'tell application "Metrika" to quit' 2>/dev/null || true
    sleep 1
  fi
  rm -rf "$APPLICATIONS_APP"
  ditto "$APP" "$APPLICATIONS_APP"
  xattr -cr "$APPLICATIONS_APP" 2>/dev/null || true
  codesign --verify --deep --strict --verbose=2 "$APPLICATIONS_APP"
else
  echo "==> 6. Skipping local /Applications overwrite (this Mac is Apple Silicon; built $ARCH installer cleanly)"
fi

if [ -n "$SIGN_ID" ] && [ -n "$INSTALLER_ID" ] && [ -n "$NOTARY_PROFILE" ]; then
  echo "==> DONE (Signed & Apple-Notarized Public Release — $ARCH)!"
else
  echo "==> DONE (AD-HOC LOCAL BUILD — NOT SIGNED / NOT NOTARIZED — DO NOT DISTRIBUTE PUBLICLY — $ARCH)!"
fi
ls -lh "$DESKTOP_DMG" "$DESKTOP_PKG"
