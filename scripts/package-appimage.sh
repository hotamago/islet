#!/usr/bin/env bash
# Đóng gói Islet thành AppImage trong dist/Islet-<VERSION>-x86_64.AppImage.
# Dùng: scripts/package-appimage.sh [VERSION]
#   Chạy AppImage không tham số (hoặc --install) sẽ chạy bộ cài install-all.sh cho user.
#   Chạy kèm tham số CLI (ví dụ: Islet.AppImage doctor) sẽ chuyển thẳng cho binary `islet`.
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
VERSION=${1:-$WANT}
if [[ "$VERSION" != "$WANT" ]]; then
    echo "VERSION $VERSION không khớp version $WANT trong Cargo.toml" >&2
    exit 1
fi

if [[ ! -x "$ROOT/target/release/islet" ]]; then
    echo "== build release"
    cargo build --release -p islet --locked
fi

DIST=$ROOT/dist
mkdir -p "$DIST"
WORK=$(mktemp -d -t islet-appimage.XXXXXX)
trap 'rm -rf "$WORK"' EXIT

APPDIR=$WORK/Islet.AppDir
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/islet/data" \
    "$APPDIR/usr/share/islet/extension" "$APPDIR/usr/share/islet/packaging" \
    "$APPDIR/usr/share/islet/scripts"

install -Dm755 "$ROOT/target/release/islet" "$APPDIR/usr/bin/islet"
cp -a "$ROOT/data/." "$APPDIR/usr/share/islet/data/"
cp -a "$ROOT/extension/." "$APPDIR/usr/share/islet/extension/"
rm -f "$APPDIR/usr/share/islet/extension/schemas/gschemas.compiled"
cp -a "$ROOT/packaging/." "$APPDIR/usr/share/islet/packaging/"
install -m755 "$ROOT/scripts/install.sh" "$ROOT/scripts/uninstall.sh" "$ROOT/scripts/install-extension.sh" \
    "$ROOT/scripts/fetch-models.sh" "$ROOT/scripts/setup-tts.sh" "$ROOT/scripts/install-all.sh" \
    "$APPDIR/usr/share/islet/scripts/"

install -Dm644 "$ROOT/docs/assets/logo.svg" "$APPDIR/islet.svg"
cat > "$APPDIR/islet.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Islet
Comment=Trợ lý giọng nói dynamic island cho GNOME 50 Wayland
Exec=AppRun
Icon=islet
Terminal=true
Categories=Utility;AudioVideo;
EOF

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
APPDIR=$(cd "$(dirname "$0")" && pwd)
export ISLET_DATA_DIR="$APPDIR/usr/share/islet/data"
if (($# == 0)) || [[ "$1" == "--install" ]]; then
    exec "$APPDIR/usr/share/islet/scripts/install-all.sh" --from-appdir "$APPDIR" "$@"
fi
exec "$APPDIR/usr/bin/islet" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

if command -v appimagetool >/dev/null 2>&1; then
    TOOL=$(command -v appimagetool)
else
    TOOL=$ROOT/target/tools/appimagetool
    if [[ ! -x "$TOOL" ]]; then
        echo "== tải appimagetool"
        mkdir -p "$(dirname "$TOOL")"
        curl -fsSL --proto '=https' --retry 3 \
            -o "$TOOL" \
            "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
        chmod 755 "$TOOL"
    fi
fi

OUT="$DIST/Islet-${VERSION}-x86_64.AppImage"
rm -f "$OUT"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" "$APPDIR" "$OUT"
chmod 755 "$OUT"
echo "== xong: $OUT"
ls -lh "$OUT"
