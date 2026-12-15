#!/usr/bin/env bash
# Phát hành bản mới lên GitHub Releases.
#
#   ./release.sh 1.0.1        # hỏi lại trước khi đẩy
#   ./release.sh 1.0.1 -y     # không hỏi
#
# Script đổi version trong Cargo.toml/Cargo.lock (nếu cần), commit, gắn tag v1.0.1 rồi
# đẩy nhánh main và tag lên GitHub. CI (.github/workflows/build.yml) thấy tag mới sẽ
# dựng .deb, .tar.gz, .zip Windows và tự tạo Release kèm 3 file đó (mất ~15 phút).
set -euo pipefail
cd "$(dirname "$0")"

die() { echo "release: $*" >&2; exit 1; }

ver=""
yes=0
for a in "$@"; do
  case "$a" in
    -y | --yes) yes=1 ;;
    -h | --help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    v[0-9]* | [0-9]*) ver="${a#v}" ;;
    *) die "tham số lạ: $a (xem ./release.sh --help)" ;;
  esac
done
[[ "$ver" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "cần số phiên bản dạng 1.0.1 (vd: ./release.sh 1.0.1)"
tag="v$ver"

branch=$(git rev-parse --abbrev-ref HEAD)
[ "$branch" = "main" ] || die "phải đứng ở nhánh main (đang ở $branch): git checkout main && git pull"
git diff --quiet && git diff --cached --quiet || die "còn thay đổi chưa commit, commit hoặc stash trước"

echo "Lấy thông tin mới nhất từ GitHub..."
git fetch --quiet --tags origin main
behind=$(git rev-list --count HEAD..origin/main)
[ "$behind" = 0 ] || die "main ở máy đang thiếu $behind commit so với GitHub: git pull trước"
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null || git ls-remote --exit-code --tags origin "$tag" >/dev/null 2>&1; then
  die "tag $tag đã có rồi, chọn số phiên bản khác"
fi

current=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)
bump=0
[ "$current" = "$ver" ] || bump=1

url=$(git remote get-url origin)
repo=$(printf '%s' "$url" | sed -E 's#^(git@|ssh://git@|https://)([^/:]+)[/:]##; s#\.git$##')

echo
echo "  Phiên bản : $current -> $ver"
echo "  Tag       : $tag (trên main, commit $(git rev-parse --short HEAD)$([ $bump = 1 ] && echo ' + commit đổi version'))"
echo "  Repo      : $repo"
echo
if [ "$yes" != 1 ]; then
  read -r -p "Đẩy lên GitHub và tạo Release $tag? [y/N] " ans
  case "$ans" in y | Y | yes | YES) ;; *) die "đã huỷ, chưa thay đổi gì" ;; esac
fi

if [ "$bump" = 1 ]; then
  # sed -i.bak chạy được cả trên Linux, macOS và Git Bash (Windows).
  sed -i.bak "0,/^version = \".*\"$/s//version = \"$ver\"/" Cargo.toml 2>/dev/null ||
    sed -i.bak "1,/^version = /s/^version = \".*\"$/version = \"$ver\"/" Cargo.toml
  sed -i.bak "/^name = \"quickshot\"$/{n;s/^version = \".*\"$/version = \"$ver\"/;}" Cargo.lock
  rm -f Cargo.toml.bak Cargo.lock.bak
  grep -q "^version = \"$ver\"$" Cargo.toml || die "không đổi được version trong Cargo.toml"
  git commit -q -am "chore: phát hành $ver"
  echo "Đã commit đổi version."
fi

git tag -a "$tag" -m "QuickShot $ver"
git push origin main
git push origin "$tag"

echo
echo "Xong. CI đang dựng và sẽ tạo Release $tag kèm 3 file cài (~15 phút):"
echo "  Tiến độ : https://github.com/$repo/actions"
echo "  Release : https://github.com/$repo/releases/tag/$tag"
if command -v gh >/dev/null 2>&1; then
  echo "  (hoặc chạy: gh run watch -R $repo)"
fi
