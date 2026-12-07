#!/usr/bin/env bash
# Existing verified Clang cross recipe; native Windows QA remains separate.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${STEMPILOT_REAL_CLANG:?Set the absolute Clang 22 path}"
: "${XWIN_CACHE_DIR:?Set the prepared cargo-xwin cache directory}"
chmod +x scripts/cross-clang/clang
export PATH="$PWD/scripts/cross-clang:$(dirname "$STEMPILOT_REAL_CLANG"):$PATH"
if [ "$(command -v clang)" != "$PWD/scripts/cross-clang/clang" ]; then
  echo 'The Clang header wrapper must be executable and first on PATH.' >&2
  exit 1
fi
export XWIN_CROSS_COMPILER=clang
export CXXFLAGS="-nostdinc -I$XWIN_CACHE_DIR/windows-msvc-sysroot/windows-msvc-sysroot/include/c++/msvcstl"
node scripts/release-version.mjs
npm run build
XWIN_ARCH=x86_64 cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p stempilot-ai-studio
npm run tauri -- bundle --target x86_64-pc-windows-msvc --bundles nsis
