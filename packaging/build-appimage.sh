#!/usr/bin/env bash
# Build a Linux AppImage for Vox Ice from a release build.
# Requires: cargo (release build), and linuxdeploy (on PATH or via
# $LINUXDEPLOY). Download (pinned by the CI log sha256 when set):
#   https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if ! cargo build --release -p vox-app -p vox-cli; then
  echo "cargo release build failed" >&2
  exit 1
fi

LD="${LINUXDEPLOY:-linuxdeploy}"
if ! command -v "$LD" >/dev/null 2>&1; then
  echo "linuxdeploy not found. Install it (see header) or set LINUXDEPLOY=/path/to/linuxdeploy" >&2
  exit 1
fi

export OUTPUT="VoxIce-x86_64.AppImage"
export ARCH=x86_64
rm -rf AppDir
mkdir -p AppDir/usr/bin AppDir/usr/share/applications AppDir/usr/share/icons/hicolor/512x512/apps
cp target/release/vox-app AppDir/usr/bin/vox-ice
cp target/release/vox-cli AppDir/usr/bin/vox-cli
cp packaging/vox-ice.desktop AppDir/usr/share/applications/vox-ice.desktop
cp assets/icon-512.png AppDir/usr/share/icons/hicolor/512x512/apps/vox-ice.png
cp assets/icon-512.png AppDir/.DirIcon
cp packaging/vox-ice.desktop AppDir/vox-ice.desktop
ln -sf usr/bin/vox-ice AppDir/AppRun

"$LD" --appdir AppDir --output appimage
echo "built: $OUTPUT"
