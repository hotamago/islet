#!/usr/bin/env bash
# Kiểm mã nguồn Islet đúng như CI chạy. Dừng ở lỗi đầu tiên.
#
# Dùng: scripts/check.sh [--quick]
#   --quick  bỏ qua clippy và test (dùng khi phát hành)
#
# Thiếu công cụ (node, shellcheck, glib-compile-schemas, python3) thì in cảnh báo và bỏ bước đó;
# riêng CI=true thì thiếu là lỗi.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

QUICK=0
for a in "$@"; do
    case $a in
        --quick) QUICK=1 ;;
        *) echo "đối số lạ: $a" >&2; exit 2 ;;
    esac
done

step() { printf '\n== %s\n' "$*"; }

# Gọi ở nhánh else của bước: CI=true thì lỗi, còn lại cảnh báo và bỏ bước.
missing() {
    if [ "${CI:-}" = true ]; then
        echo "thiếu $1" >&2
        exit 1
    fi
    echo "cảnh báo: thiếu $1, bỏ bước" >&2
}

step "cargo fmt"
cargo fmt --all --check

if [ "$QUICK" = 0 ]; then
    step "cargo clippy"
    cargo clippy --workspace --all-targets -- -D warnings

    step "cargo test"
    cargo test --workspace
fi

step "glib-compile-schemas"
if command -v glib-compile-schemas >/dev/null 2>&1; then
    glib-compile-schemas --strict --dry-run extension/schemas
else
    missing glib-compile-schemas
fi

step "node --check"
if command -v node >/dev/null 2>&1; then
    while IFS= read -r -d '' f; do
        node --check "$f"
    done < <(find extension tests/extension -name '*.js' -print0)
else
    missing node
fi

step "shellcheck"
if command -v shellcheck >/dev/null 2>&1; then
    shellcheck -S warning scripts/*.sh tests/*.sh tests/extension/*.sh
else
    missing shellcheck
fi

step "test uninstall"
bash tests/uninstall.sh

step "python3 -m py_compile"
if command -v python3 >/dev/null 2>&1; then
    # Ghi bytecode ra thư mục tạm để không để __pycache__ trong repo.
    pycache=$(mktemp -d)
    trap 'rm -rf "$pycache"' EXIT
    pyfiles=()
    while IFS= read -r -d '' f; do
        pyfiles+=("$f")
    done < <(find scripts tests crates/islet-claude/tests -name '*.py' -print0)
    PYTHONPYCACHEPREFIX=$pycache python3 -m py_compile "${pyfiles[@]}"
else
    missing python3
fi

echo "== xong"
