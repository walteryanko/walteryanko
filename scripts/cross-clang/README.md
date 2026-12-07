# Clang header adapter for the Windows cross-build

The tested toolchain is Rust 1.94.0, cargo-xwin 0.23.1, Clang/LLD 22.1.8 and NSIS 3.09. The pinned MSVC sysroot is the upstream `2026-09-11` release:

https://github.com/trcrsired/windows-msvc-sysroot/releases/download/2026-09-11/windows-msvc-sysroot.tar.xz

SHA-256: `c229d285c85fa7260372ffec18dceffcc1ba46faa8c166f80490044c388e4a34`.

This snapshot names its C++ standard library directory `include/c++/msvcstl`, and its STL requires Clang 22 or newer. The wrapper also puts the selected compiler's own intrinsic headers ahead of the MSVC intrinsic declarations supplied by cargo-xwin. It keeps SIMD enabled and does not alter the SDK or DSP sources.

Example from the repository root, with LLVM 22 installed under `/usr/lib/llvm-22`:

```sh
chmod +x scripts/cross-clang/clang
export STEMPILOT_REAL_CLANG=/usr/lib/llvm-22/bin/clang
export PATH="$PWD/scripts/cross-clang:/usr/lib/llvm-22/bin:$PATH"
export XWIN_CROSS_COMPILER=clang
export XWIN_MSVC_SYSROOT_DOWNLOAD_URL=https://github.com/trcrsired/windows-msvc-sysroot/releases/download/2026-09-11/windows-msvc-sysroot.tar.xz
cargo xwin cache windows-msvc-sysroot
export CXXFLAGS="-nostdinc -I${XWIN_CACHE_DIR:-$HOME/.cache/cargo-xwin}/windows-msvc-sysroot/windows-msvc-sysroot/include/c++/msvcstl"
npm ci
npm run build
cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p stempilot-ai-studio
npm run tauri -- bundle --target x86_64-pc-windows-msvc --bundles nsis
```

Adjust the compiler installation path and, if desired, set `XWIN_CACHE_DIR` before cache/build. Use the same cache value for both commands. The archive's Microsoft license remains included in the extracted sysroot. Verify the published asset digest when obtaining the toolchain; see the release evidence for the exact files and checks used.

Do not run simultaneous preparations against one SDK cache. No cache completion marker should be created by hand. Windows-native GUI QA remains a separate gate; cross-compilation is not a native Windows test.
