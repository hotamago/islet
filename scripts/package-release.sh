#!/usr/bin/env bash
# Đóng gói bản phát hành Islet vào dist/: tarball, zip extension GNOME Shell, .deb, .AppImage và SHA256SUMS.
#
# Dùng: scripts/package-release.sh [VERSION] [--no-appimage]
#   VERSION mặc định lấy từ Cargo.toml gốc. Truyền VERSION khác version trong Cargo.toml thì lỗi,
#   để tag phát hành luôn khớp bản dựng.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

manifest_version() {
    awk '
        /^\[workspace\.package\]/ { section = "workspace"; next }
        /^\[package\]/ { section = "package"; next }
        /^\[/ { section = "" }
        section != "" && /^version[[:space:]]*=/ {
            sub(/^[^"]*"/, "")
            sub(/".*$/, "")
            print
            exit
        }
    ' Cargo.toml
}

WANT=$(manifest_version)
if [ -z "$WANT" ]; then
    echo "không đọc được version từ Cargo.toml" >&2
    exit 1
fi

VERSION=""
WITH_APPIMAGE=1
for a in "$@"; do
    case "$a" in
        --no-appimage) WITH_APPIMAGE=0 ;;
        -h|--help) sed -n '2,7p' "$0"; exit 0 ;;
        -*) echo "đối số lạ: $a" >&2; exit 2 ;;
        *) VERSION=$a ;;
    esac
done
VERSION=${VERSION:-$WANT}
if [ "$VERSION" != "$WANT" ]; then
    echo "VERSION $VERSION không khớp version $WANT trong Cargo.toml" >&2
    exit 1
fi

echo "== build release"
cargo build --release -p islet --locked

DIST=$ROOT/dist
NAME=islet-$VERSION
STAGE=$DIST/$NAME
rm -rf "$DIST"
mkdir -p "$STAGE/bin" "$STAGE/scripts"

echo "== gom file vào $NAME/"
install -m755 target/release/islet "$STAGE/bin/islet"
cp -a data "$STAGE/data"
cp -a extension "$STAGE/extension"
rm -f "$STAGE/extension/schemas/gschemas.compiled"
cp -a packaging "$STAGE/packaging"
install -m755 scripts/install.sh scripts/uninstall.sh scripts/install-extension.sh scripts/fetch-models.sh \
    scripts/setup-tts.sh scripts/install-all.sh "$STAGE/scripts/"
install -m644 LICENSE README.md "$STAGE/"

echo "== tar"
tar -C "$DIST" -czf "$DIST/$NAME-x86_64-linux.tar.gz" "$NAME"
rm -rf "$STAGE"

echo "== zip extension"
# Đóng gói đủ extension kể cả trang cài đặt prefs.js và prefs/.
(cd extension && zip -r -X "$DIST/islet@hotamago.github.io.shell-extension.zip" \
    metadata.json extension.js prefs.js icon.svg stylesheet.css lib prefs schemas -x 'schemas/gschemas.compiled')

echo "== gói .deb"
"$ROOT/scripts/package-deb.sh" "$VERSION"

FILES=("$NAME-x86_64-linux.tar.gz" "islet@hotamago.github.io.shell-extension.zip" "islet_${VERSION}_amd64.deb")
if [ "$WITH_APPIMAGE" = 1 ]; then
    echo "== gói .AppImage"
    "$ROOT/scripts/package-appimage.sh" "$VERSION"
    FILES+=("Islet-${VERSION}-x86_64.AppImage")
fi

echo "== SHA256SUMS"
(cd "$DIST" && sha256sum "${FILES[@]}" > SHA256SUMS)

echo "== xong: $DIST"
ls -lh "$DIST"
