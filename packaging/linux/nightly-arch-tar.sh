#!/usr/bin/env bash
# Stage the MyApp Nightly-only handoff for the Arch packager.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source_tree="$1"
work="$2"
destination="$3"
basename="$4"
stage="$work/$basename"

mkdir -p "$work"
cp -R "$source_tree" "$stage"
mkdir "$stage/bin/.myapp-nightly"
mv "$stage/bin/myapp" "$stage/bin/.myapp-nightly/myapp"
cp "$here/nightly-arch-launch.sh" "$stage/bin/myapp"
chmod 755 "$stage/bin/myapp"
# Keep OCR models under share/myapp-nightly so the Arch nightly package can install
# side-by-side with stable com.example.myapp without file conflicts on /usr/share/myapp.
if [[ -d "$stage/share/myapp" ]]; then
  mv "$stage/share/myapp" "$stage/share/myapp-nightly"
fi
tar -C "$work" -czf "$destination/$basename.tar.gz" "$basename"
echo "wrote $destination/$basename.tar.gz"
