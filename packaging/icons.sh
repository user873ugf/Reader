#!/usr/bin/env bash
# Regenerate the app icons from assets/app-icon/myapp.svg and the Windows PDF file icon
# from assets/app-icon/myapp-document.svg. Both are master vectors.
#
# Needs: resvg (brew install resvg / cargo install resvg) and python3 (stdlib only, for the .ico and .icns).
# The outputs are committed, so building and packaging never need these tools. After running it, update the sha256 values in ATTRIBUTION.toml, then
# `cargo xtask assets --write`.
#
#   packaging/icons.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="$ROOT/assets/app-icon"
SVG="$DIR/myapp.svg"
ID="com.example.myapp"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

command -v resvg >/dev/null || { echo "error: resvg not found (brew install resvg)" >&2; exit 1; }

# The master is a full-bleed 512 square: right for Windows and Linux. macOS icons follow Apple's grid
# instead: an 824 px body with round corners, centred on a transparent 1024 canvas.
on_apple_grid() {
  echo '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 1024 1024">'
  echo '<clipPath id="body"><rect x="100" y="100" width="824" height="824" rx="185"/></clipPath>'
  echo '<image clip-path="url(#body)" x="100" y="100" width="824" height="824" xlink:href="'"$1"'"/>'
  echo '</svg>'
}
MAC="$TMP/macos.svg"
on_apple_grid "$SVG" >"$MAC"
# The nightly channel has the same logo on a grey ground.
NIGHTLY="$TMP/myapp-nightly.svg"
sed 's/#000000/#3f3f46/' "$SVG" >"$NIGHTLY"
NIGHTLY_MAC="$TMP/macos-nightly.svg"
on_apple_grid "$NIGHTLY" >"$NIGHTLY_MAC"

render() {
  local src="$1" size="$2" out="$3"
  resvg -w "$size" -h "$size" "$src" "$out" </dev/null
}

# 1024 px PNG on Apple's grid (also the runtime Dock icon on macOS, see apps/myapp/src/main.rs).
render "$MAC" 1024 "$DIR/myapp-1024.png"
render "$NIGHTLY_MAC" 1024 "$DIR/myapp-nightly-1024.png"
render "$NIGHTLY" 256 "$DIR/myapp-nightly.png"

# Linux hicolor theme (full bleed; hicolor/256x256 is also the runtime icon on Windows and Linux).
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "$DIR/hicolor/${s}x${s}/apps"
  render "$SVG" "$s" "$DIR/hicolor/${s}x${s}/apps/$ID.png"
done
mkdir -p "$DIR/hicolor/scalable/apps"
cp "$SVG" "$DIR/hicolor/scalable/apps/$ID.svg"
cp "$SVG" "$DIR/myapp-small.svg"

# Windows .ico: PNG-compressed entries, 16-256 px. The document icon has its own resource
# in myapp.exe; the app icon remains the first/default icon.
for name in myapp myapp-nightly myapp-document; do
  MASTER="$DIR/$name.svg"
  [[ $name == myapp-nightly ]] && MASTER="$NIGHTLY"
  ICO_PNGS=()
  for s in 16 20 24 32 40 48 64 128 256; do
    render "$MASTER" "$s" "$TMP/$name-$s.png"
    ICO_PNGS+=("$TMP/$name-$s.png")
  done
  python3 - "$DIR/$name.ico" "${ICO_PNGS[@]}" <<'PY'
import struct, sys
out, pngs = sys.argv[1], sys.argv[2:]
blobs = [open(p, "rb").read() for p in pngs]
head = struct.pack("<HHH", 0, 1, len(blobs))
entries, data, offset = b"", b"", 6 + 16 * len(blobs)
for b in blobs:
    w, h = struct.unpack(">II", b[16:24])  # IHDR
    entries += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(b), offset)
    data += b
    offset += len(b)
open(out, "wb").write(head + entries + data)
PY
done

# macOS .icns: PNG entries, as iconutil packs them.
for name in myapp myapp-nightly; do
  MASTER="$MAC"
  [[ $name == myapp-nightly ]] && MASTER="$NIGHTLY_MAC"
  ENTRIES=()
  for e in icp4:16 icp5:32 icp6:64 ic07:128 ic08:256 ic09:512 ic10:1024; do
    render "$MASTER" "${e#*:}" "$TMP/$name-${e%:*}.png"
    ENTRIES+=("${e%:*}" "$TMP/$name-${e%:*}.png")
  done
  python3 - "$DIR/$name.icns" "${ENTRIES[@]}" <<'PY'
import struct, sys
out, rest = sys.argv[1], sys.argv[2:]
data = b""
for kind, path in zip(rest[::2], rest[1::2]):
    png = open(path, "rb").read()
    data += kind.encode() + struct.pack(">I", len(png) + 8) + png
open(out, "wb").write(b"icns" + struct.pack(">I", len(data) + 8) + data)
PY
done
echo "icons written to $DIR"
