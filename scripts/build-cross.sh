#!/usr/bin/env bash
# Cross build for the Windows installer. Requires cargo-xwin, Clang 22+ (MSVC STL), LLD and NSIS.
# Windows SDK/CRT licensing is handled by cargo-xwin. A native Windows QA pass is still required.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ ! -x scripts/cross-clang/clang ]; then
  echo "Restore executable mode: chmod +x scripts/cross-clang/clang" >&2
  exit 66
fi
: "${STEMPILOT_REAL_CLANG:?Configure Clang 22 and the sysroot as described in docs/REBUILD.md}"
export PATH="$PWD/scripts/cross-clang:$PATH"
export XWIN_CROSS_COMPILER=clang
STEMPILOT_RELEASE_VERSION="$(node scripts/release-version.mjs)"
STEMPILOT_BUNDLE_NAME="$(node scripts/release-version.mjs --bundle)"
printf '%s  %s\n' '72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064' 'models/ggml-model-htdemucs-4s-f16.bin' | sha256sum --check --status
npm ci
npm run build
node --test scripts/test-workspace-layout.mjs scripts/test-visual-mix.mjs scripts/test-spectrum.mjs
cargo test --locked --release -p stempilot-core -p stempilot-separation
XWIN_ARCH=x86_64 cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p stempilot-ai-studio
# Keep packaging separate: tauri build's static-vcruntime flags conflict with cargo-xwin's CRT setup.
npm run tauri -- bundle --target x86_64-pc-windows-msvc --bundles nsis
mkdir -p release
cp "target/x86_64-pc-windows-msvc/release/bundle/nsis/${STEMPILOT_BUNDLE_NAME}-setup.exe" "release/StemPilot-AI-Studio-v${STEMPILOT_RELEASE_VERSION}-Setup.exe"
sha256sum "release/StemPilot-AI-Studio-v${STEMPILOT_RELEASE_VERSION}-Setup.exe"
