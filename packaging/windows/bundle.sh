#!/usr/bin/env bash
# Đóng gói bản Windows chạy ngay (không cần cài GTK/Rust trên máy dùng).
# Chạy trong shell MSYS2 UCRT64 sau khi đã build:
#   pacman -S mingw-w64-ucrt-x86_64-{gtk4,rust,pkgconf,gcc} zip
#   cargo build --release --locked
#   bash packaging/windows/bundle.sh
#
# Kết quả: dist/quickshot-<ver>-windows-x86_64.zip, cấu trúc:
#   QuickShot/bin/quickshot.exe + các DLL của GTK
#   QuickShot/lib/gdk-pixbuf-2.0   (đọc ảnh/icon)
#   QuickShot/share/{glib-2.0/schemas, icons}
#   QuickShot/install.cmd, uninstall.cmd, README-Windows.txt
# GLib tự tìm lib/ và share/ cạnh thư mục bin/ nên giải nén ở đâu cũng chạy được.
set -euo pipefail
cd "$(dirname "$0")/../.."

VER=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
PREFIX=${MINGW_PREFIX:-/ucrt64}
EXE=target/release/quickshot.exe
OUT=dist/QuickShot
rm -rf dist
mkdir -p "$OUT/bin" "$OUT/lib" "$OUT/share/glib-2.0/schemas" "$OUT/share/icons"

cp "$EXE" "$OUT/bin/"

# DLL: lấy đệ quy mọi DLL nằm trong $PREFIX/bin mà file thực thi cần.
copy_deps() {
  # DLL lá không cần DLL nào khác của MSYS2: grep không khớp thì không phải lỗi.
  { ldd "$1" | awk '{print $3}' | grep -i "^$PREFIX/bin/" || true; } | while read -r dll; do
    base=$(basename "$dll")
    if [ ! -f "$OUT/bin/$base" ]; then
      cp "$dll" "$OUT/bin/"
      copy_deps "$dll"
    fi
  done
}
copy_deps "$EXE"

# gdk-pixbuf: loader PNG/SVG... cho icon, kèm cache (đường dẫn tương đối).
cp -r "$PREFIX/lib/gdk-pixbuf-2.0" "$OUT/lib/"
for so in "$OUT"/lib/gdk-pixbuf-2.0/2.10.0/loaders/*.dll; do copy_deps "$so"; done

# Schema: hộp thoại "Lưu thành..." của GTK cần org.gtk.gtk4.Settings.FileChooser.
cp "$PREFIX/share/glib-2.0/schemas/gschemas.compiled" "$OUT/share/glib-2.0/schemas/"

# Icon theme: Adwaita (icon biểu tượng trong hộp thoại) + hicolor + icon của app.
cp -r "$PREFIX/share/icons/Adwaita" "$PREFIX/share/icons/hicolor" "$OUT/share/icons/"
rm -rf "$OUT/share/icons/Adwaita/cursors" # Windows dùng con trỏ hệ thống
mkdir -p "$OUT/share/icons/hicolor/scalable/apps"
cp packaging/dev.quickshot.QuickShot.svg "$OUT/share/icons/hicolor/scalable/apps/"
cp packaging/dev.quickshot.QuickShot.svg "$OUT/quickshot.svg"
gtk4-update-icon-cache -q -t -f "$OUT/share/icons/hicolor" 2>/dev/null || true

cp packaging/windows/install.cmd packaging/windows/install.ps1 \
  packaging/windows/uninstall.cmd packaging/windows/uninstall.ps1 \
  packaging/windows/README-Windows.txt "$OUT/"

ZIP="quickshot-$VER-windows-x86_64.zip"
(cd dist && zip -qr "$ZIP" QuickShot)
echo "dist/$ZIP"
du -sh "$OUT" "dist/$ZIP"
