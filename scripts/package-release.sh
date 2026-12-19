#!/usr/bin/env bash
# Đóng gói bản phát hành Islet vào dist/: tarball, zip extension GNOME Shell và SHA256SUMS.
#
# Dùng: scripts/package-release.sh [VERSION]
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
VERSION=${1:-$WANT}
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
install -m755 scripts/install.sh scripts/install-extension.sh scripts/fetch-models.sh "$STAGE/scripts/"
install -m644 LICENSE README.md "$STAGE/"

echo "== tar"
tar -C "$DIST" -czf "$DIST/$NAME-x86_64-linux.tar.gz" "$NAME"
rm -rf "$STAGE"

echo "== zip extension"
# Cùng danh sách file như scripts/install-extension.sh --pack-only, nhưng đóng bằng zip để chạy được
# trên runner không có gnome-extensions.
(cd extension && zip -r -X "$DIST/islet@hotamago.github.io.shell-extension.zip" \
    metadata.json extension.js stylesheet.css lib schemas -x 'schemas/gschemas.compiled')

echo "== SHA256SUMS"
(cd "$DIST" && sha256sum "$NAME-x86_64-linux.tar.gz" islet@hotamago.github.io.shell-extension.zip > SHA256SUMS)

echo "== xong: $DIST"
ls -l "$DIST"
