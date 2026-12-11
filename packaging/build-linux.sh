#!/usr/bin/env bash
# Dựng bản cài sẵn cho Linux (x86_64) vào dist/:
#   dist/quickshot-<ver>-linux-x86_64.tar.gz   giải nén rồi chạy ./install.sh --no-deps (không cần Rust, không cần sudo)
#   dist/quickshot_<ver>_amd64.deb             sudo apt install ./quickshot_<ver>_amd64.deb (apt tự cài phần còn thiếu)
#
# Cần: Rust >= 1.85, libgtk-4-dev, pkg-config, dpkg-dev (dpkg-deb, dpkg-shlibdeps).
# Bản dựng chạy được trên máy có glibc >= bản glibc của máy dựng (dựng trên Ubuntu 24.04 → chạy trên 24.04 trở lên).
set -euo pipefail
cd "$(dirname "$0")/.."

VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ID="dev.quickshot.QuickShot"
DIST=dist
rm -rf "$DIST"
mkdir -p "$DIST"

cargo build --release --locked
BIN=target/release/quickshot

# ------------------------------------------------------------ bản nén (tar.gz)
NAME="quickshot-$VER-linux-x86_64"
STAGE="$DIST/$NAME"
mkdir -p "$STAGE/bin" "$STAGE/packaging"
install -m 755 "$BIN" "$STAGE/bin/quickshot"
install -m 755 install.sh uninstall.sh "$STAGE/"
install -m 644 README.md "$STAGE/"
install -m 644 "packaging/$ID.desktop.txt" "packaging/$ID.svg" "$STAGE/packaging/"
tar -C "$DIST" -czf "$DIST/$NAME.tar.gz" "$NAME"
rm -rf "$STAGE"

# ------------------------------------------------------------------------ .deb
PKG="$DIST/deb"
mkdir -p "$PKG/DEBIAN" "$PKG/usr/bin" "$PKG/usr/share/applications" \
  "$PKG/usr/share/icons/hicolor/scalable/apps" "$PKG/usr/share/doc/quickshot"
install -m 755 "$BIN" "$PKG/usr/bin/quickshot"
install -m 644 "packaging/$ID.desktop.txt" "$PKG/usr/share/applications/$ID.desktop"
install -m 644 "packaging/$ID.svg" "$PKG/usr/share/icons/hicolor/scalable/apps/$ID.svg"
install -m 644 README.md "$PKG/usr/share/doc/quickshot/README.md"

# Thư viện cần cho file thực thi (libgtk-4-1, libc6...) do dpkg-shlibdeps tự tính.
mkdir -p "$DIST/shlib/debian"
cat >"$DIST/shlib/debian/control" <<EOF
Source: quickshot

Package: quickshot
Architecture: amd64
EOF
SHLIBS=$(cd "$DIST/shlib" && dpkg-shlibdeps -O "$OLDPWD/$PKG/usr/bin/quickshot" 2>/dev/null |
  sed -n 's/^shlibs:Depends=//p')
rm -rf "$DIST/shlib"

cat >"$PKG/DEBIAN/control" <<EOF
Package: quickshot
Version: $VER
Section: graphics
Priority: optional
Architecture: amd64
Maintainer: QuickShot <quickshot@localhost>
Depends: $SHLIBS, xdg-desktop-portal, procps, libglib2.0-bin
Recommends: xdg-desktop-portal-gnome | xdg-desktop-portal-backend, xclip, wl-clipboard, libnotify-bin, libgtk-3-bin
Description: Chụp màn hình & chú thích kiểu Flameshot, nhiều màn hình, Wayland
 Chọn vùng qua nhiều màn hình, vẽ mũi tên/khung/chữ/làm mờ rồi copy hoặc lưu.
 Gán phím Print: chạy "quickshot hotkey --key Print" (mỗi người dùng một lần).
EOF
cat >"$PKG/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
update-desktop-database -q /usr/share/applications 2>/dev/null || true
gtk-update-icon-cache -q /usr/share/icons/hicolor 2>/dev/null || true
EOF
chmod 755 "$PKG/DEBIAN/postinst"
dpkg-deb --root-owner-group --build "$PKG" "$DIST/quickshot_${VER}_amd64.deb" >/dev/null
rm -rf "$PKG"

ls -la "$DIST"
