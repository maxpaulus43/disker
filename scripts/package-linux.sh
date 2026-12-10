#!/usr/bin/env bash
set -euo pipefail

BINARY="${1:-target/release/disker}"
OUT="${2:-target/release/linux}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
NAME="disker-${VERSION}-linux-x64"
ID="io.github.maxpaulus43.disker"
ROOT="$OUT/$NAME"

rm -rf "$ROOT"
install -Dm755 "$BINARY" "$ROOT/bin/disker"
strip "$ROOT/bin/disker"
install -Dm644 "assets/linux/$ID.desktop" "$ROOT/share/applications/$ID.desktop"
install -Dm644 "assets/linux/$ID.png" "$ROOT/share/icons/hicolor/256x256/apps/$ID.png"
install -Dm644 LICENSE "$ROOT/share/licenses/disker/LICENSE"
install -Dm644 THIRD_PARTY_NOTICES.md "$ROOT/share/licenses/disker/THIRD_PARTY_NOTICES.md"

tar -C "$ROOT" -czf "$OUT/$NAME.tar.gz" bin share
SUM="$(sha256sum "$OUT/$NAME.tar.gz" | cut -d' ' -f1)"

sed -e "s/@VERSION@/$VERSION/" -e "s/@SHA256@/$SUM/" packaging/aur/PKGBUILD.in > "$OUT/PKGBUILD"
cat > "$OUT/.SRCINFO" <<EOF
pkgbase = disker-bin
	pkgdesc = A disk-space visualizer: see what fills your disks on a sunburst map, then clear it out in one go
	pkgver = $VERSION
	pkgrel = 1
	url = https://github.com/maxpaulus43/disker
	arch = x86_64
	license = MIT
	depends = glibc
	depends = gcc-libs
	depends = wayland
	depends = libxkbcommon
	depends = fontconfig
	depends = vulkan-icd-loader
	depends = vulkan-driver
	optdepends = libx11: run under X11
	optdepends = libxcursor: run under X11
	optdepends = libxi: run under X11
	optdepends = libxkbcommon-x11: run under X11
	optdepends = curl: check for updates
	optdepends = zenity: show a dialog when Disker crashes
	provides = disker
	conflicts = disker
	source = $NAME.tar.gz::https://github.com/maxpaulus43/disker/releases/download/v$VERSION/$NAME.tar.gz
	sha256sums = $SUM

pkgname = disker-bin
EOF

echo "Packaged $OUT/$NAME.tar.gz and $OUT/PKGBUILD (version $VERSION)"
