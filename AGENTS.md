# AGENTS.md

This is a personal fork of [SteamClientHomebrew/Millennium](https://github.com/SteamClientHomebrew/Millennium), a C++/TypeScript mod framework injected into the Steam client. Fork-only changes (Chinese docs, split Windows build dirs, updater pointing at `linyaocrush/Millennium` releases, startup gating) are listed in `.github/docs/FORK_DIFFERENCES.md`.

## Architecture

- `src/` builds the C++23 `Millennium` shared library (entry `src/millennium.cc`). It is loaded into Steam by separate bootstrap shims in `src/bootstrap/` (Windows proxy is installed as `wsock32.dll`, Linux as a `libXtst.so.6` proxy, macOS a wrapper) — independent binaries, not part of `Millennium`.
- `src/lua_host/` builds `millennium.luavm*`, one LuaJIT sandbox process per plugin backend, talking to the parent over AF_UNIX RPC. Plugin Lua API implementations are in `src/lua_host/api/*.cc`; LuaCATS stubs in `src/lua_host/api/types/*.lua`.
- `src/typescript/` is a Bun workspace:
  - `ttc` — custom compiler/bundler for Millennium plugins.
  - `sdk` (`@steambrew/sdk`) — injected into Steam's CEF UI.
  - `frontend` — core Millennium UI/patcher, compiled by `ttc` into `<build-dir>/src/typescript/.frontend.bin` during CMake builds.
  - `tests/harness`, `tests/ffi` — FFI contract test harness/suite.
- `src/typescript/frontend/utils/ffi.ts` is the frontend↔C++ FFI endpoint table; the C++ side lives in `src/bindings/` and `src/engine/`. `src/mep/` is the MEP server/router.
- `src/rust/` holds native crates. Crates with a `cbindgen.toml` expose C ABI headers generated into `src/include/rust/*.h`; regenerate them after changing an `extern "C"` surface instead of hand-editing. `plugin-resolver-rs` owns runtime dependency rules; `engine-rs` owns incremental plugin/theme discovery, theme configuration plans, color caches, and native services; `class-remapper-rs` owns CSS discovery and remapping; `ipc-framing-rs` owns byte framing/buffers shared by the parent and Lua host; `mep-rs` owns transport, routing registries, and event stores. C++ retains host callbacks, configuration persistence, regex execution, and JSON adaptation. CMake links only the aggregate staticlibs `m-native` (main library + C++ tests) and `m-luavm` (Lua host), which exist to keep Rust std symbols from being linked twice under LTO. Keep `panic = "unwind"` in every crate profile.
- `src/instrumentation/loopback/` is the Rust `hhx64` hook helper, built through Corrosion — Rust is required for the normal CMake build.
- `src/class_maps/<steam-build-id>.json`: the highest numeric file is embedded into `<build-dir>/src/include/millennium/virtfs.h` along with the TS bundles/chunks. CMake stages TS inputs and outputs under `<build-dir>/src/typescript/`, generates the Windows resource script at `<build-dir>/src/resources.rc`, and applies LuaJIT configure-time patches only to `<build-dir>/src/dependencies/luajit-src/`. Generated assets must never be edited by hand. Debug reads its own build tree's TS assets and the maintained source class map; Release/RelWithDebInfo embed assets. Separate build directories can build concurrently without sharing generated files.
- `starlight/` is a standalone Rust plugin compiler built by Cargo, not CMake.
- `thirdparty/` holds vendored tarballs/sources that CMake fetches at configure time.

## Build and verify

Prerequisites: CMake >= 3.21, Ninja, Bun, Rust, and the platform C++ toolchain.

- Windows (run from **Developer PowerShell for VS**; presets use `cl.exe` + Ninja):
  ```powershell
  cmake --preset windows-debug   # -> build-debug/
  cmake --build build-debug
  ```
  `MILLENNIUM_BUILD_TO_STEAM_PATH` defaults to **ON for Debug and OFF for Release**. When ON, binaries are written straight into `<Steam>/millennium/{lib,bin}` (Steam path read from the registry), so pass `-DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF` if you do not want a debug build touching the Steam install. To install a release build, build `windows-release` into `build-release/` and run `scripts\install.bat [build_dir]` with Steam closed.
- Linux (default targets the 64-bit SteamRT3 client):
  ```bash
  cmake --preset linux-debug   # or linux-release; outputs to build/
  cmake --build build
  ```
  The 32-bit client uses separate dirs: `linux-release-x86` -> `build32`, `linux-debug-x86` -> `build32-debug`. A build dir configured for 32-bit cannot be reconfigured as 64-bit; delete it and start fresh. `Millennium` compiles with `-Wall -Wextra -Wpedantic -Werror` on Linux, so any warning fails the build.
  Dev install: `./scripts/linux/setup_devenv.sh [build_dir]` symlinks build outputs into Steam once; rebuilds are picked up on the next Steam restart. Undo with `scripts/linux/destroy_devenv.sh`.
- macOS presets: `osx-debug` / `osx-release` (outputs in `build/osx-*`).
- `-DMILLENNIUM_COMPILER_LAUNCHER=sccache` (or `ccache`) enables a compiler cache.
- CMake drives the TypeScript build itself (`ts_install` -> `ts_ttc` -> `ts_sdk` -> `ts_core` -> `virtfs_header`) inside each configuration's private workspace. To run individual packages there after configuring:
  ```bash
  cmake --build build-debug --target ts_install
  cd build-debug/src/typescript
  (cd ttc && bun run build)            # must finish before sdk/frontend
  (cd sdk && bun run build)
  (cd frontend && bun run build && bun run typecheck)
  ```
- Tests run automatically after every build (`run_all_tests`). Disable with `-DMILLENNIUM_RUN_TESTS_ON_BUILD=OFF`.
  - All: `ctest --test-dir <build-dir> --output-on-failure`
  - Focused: `ctest --test-dir <build-dir> -R <regex> --output-on-failure`
  - By tag or section, run the Catch2 binaries directly: `build/millennium_cpp_tests "[tag]"`, `build/millennium_lua_tests`.
  - FFI contract: `cd src/typescript && bun test --preload ./tests/harness/setup.ts ./tests/ffi` (needs the workspace `bun install`; explicit preload also works with Bun versions that resolve bare preload paths differently).
- C++/Lua tests stub Steam and need no running client. The exception is the `sdk_health` binary, which launches a real Steam client; it is built but is not registered as a CTest test.
- Documentation links: `bun scripts/check-external-links.mjs` saves an HTTP classification report under `.agent-work/artifacts/external-link-audit/`; see `.github/docs/EXTERNAL_LINKS.md` for inventory, resume and network settings. Run `bun test scripts/check-external-links.test.mjs` for offline checks. This diagnostic is not a CI gate.

## Agent 工作文件存放规则

- 所有 Agent 工作文件统一放在仓库根目录的 `.agent-work/` 下，按类型放入子目录，禁止在 `.agent-work/` 根下散放文件。
- 子代理的 Git worktree 一律建在 `.agent-work/worktrees/<分支名>`（分支名中的 `/` 对应子目录），使用 `git worktree add/move/remove` 管理；禁止建在 `build-debug/`、`build-release/` 等构建目录下。迁移前检查未提交修改，迁移后逐个检查 `git status`。
- 采样数据、性能报告和 A/B 原始数据放 `.agent-work/artifacts/`；临时备份、恢复脚本和原文件备份放 `.agent-work/backups/`；一次性脚本、临时输出和下载的中间文件放 `.agent-work/scratch/`；运行、构建和测试日志放 `.agent-work/logs/`。每类下可按任务细分目录。
- 构建目录只放构建系统产生的文件；删除构建目录不应丢失任何工作文件。手工指定的日志、报告和诊断脚本输出必须写到上述对应目录。
- `.agent-work/` 整体被 Git 忽略，不要把需要提交的源码、配置、文档或其他文件放进去；其中 worktree 自身需要提交的文件由各自的 Git 工作区管理。目录结构说明维护在本节，不提交占位文件。
- 任务结束时清理自己创建的临时文件和已合并且不再使用的 worktree，不遗留垃圾；有保留价值的数据应注明日期和用途，清理他人的未完成工作前先确认。
- 脚本、配置和文档的路径引用使用仓库相对路径或由脚本位置、参数、环境变量计算的路径，不硬编码本机绝对路径。

## Change-specific conventions

- New C++ test files must be added to `TEST_SOURCES` in `tests/cpp/CMakeLists.txt`; tests compile the engine sources they cover directly rather than linking `Millennium`, so add any newly required `.cc` there too. The only exception is `tests/cpp/rust_parity_*_test.cc`, which is globbed automatically. Test-only stubs live in `tests/cpp/stubs/`, which is put ahead of `src/include` on the include path.
- Lua test cases in `tests/lua/cases/*.lua` are auto-discovered — no registration needed. A Lua API implementation used by tests must also be listed in `tests/lua/CMakeLists.txt`.
- Adding or changing an FFI endpoint: update `frontend/utils/ffi.ts`, the C++ binding, and `src/typescript/tests/ffi/backend.fixtures.ts`; the contract suite checks every declared endpoint round-trips.
- Changing the Lua plugin API: implement in `src/lua_host/api/*.cc`, update the stub in `src/lua_host/api/types/*.lua`, and add a case in `tests/lua/cases/`.
- Locales: only official Steam languages may be added. Base the new file on `src/locales/english.json`, name it `<api-language-code>.json`, and register it in `localizationFiles` in `src/typescript/frontend/utils/localization-manager.ts`. English is the only maintained source locale; keep keys, `{0}`-style placeholders, and links intact. Missing keys fall back to English.
- Generated files: `<build-dir>/src/include/millennium/virtfs.h`, `<build-dir>/src/resources.rc`, the private `<build-dir>/src/typescript/` package outputs, and `src/include/rust/*.h`. Legacy source-tree assets may remain from explicit standalone Bun/Starlight development workflows; CMake never consumes them except Nix's explicitly prebuilt TS input path.
- Formatting: C++ follows `src/.clang-format` (4 spaces, 180 columns); TS/JS follows `src/typescript/.prettierrc` (tabs, single quotes, width 175). There is no repo-wide lint target.
  - Use **clang-format 18.1.8** (`uv tool run --from clang-format==18.1.8 clang-format`); explicitly pass `--style=file:src/.clang-format` for files outside `src/`.
  - Use **Prettier 3.4.2** (`bun x --package prettier@3.4.2 prettier`); pass `--config src/typescript/.prettierrc` for scripts outside that directory. Do not introduce ESLint without a separate decision.
  - Use `cargo fmt` for the native workspace, Starlight and loopback. Starlight CI runs `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
  - Exclude vendored sources, generated files, byte-exact fixtures and compact `src/typescript/sdk/src/sharedjscontext/class-map-data.ts` data from bulk formatting. Git keeps maintained text LF and Windows scripts CRLF; vendored sources and parity fixtures retain their original bytes.
- Versioning: the root version comes from `scripts/version` (read by CMake); releases use semantic-release (`scripts/.releaserc`; branches `main`, `next` = beta, `staging` = alpha) and update `.github/CHANGELOG.md` and `packages/arch/PKGBUILD`. Starlight has its own version in `starlight/Cargo.toml`, kept in sync with `starlight/npm/package.json`.
- Docs and README are written in Chinese; code and comments are English. Commit messages are mostly English conventional-commit style (`feat(rust): ...`, `perf(css): ...`), with some Chinese.

## Starlight

- Build with `cd starlight && cargo build`, or stage the full npm package with `bun starlight/build.ts [--debug] [--types-only]` from the repo root (rebuilds SDK declarations, regenerates type zips under `starlight/npm/bin/millennium/types/`, copies the binary to `starlight/npm/binaries/`, syncs `npm/package.json` version from `Cargo.toml`).
- `starlight/npm/bin/starlight.js` prefers the packaged platform binary and falls back to `starlight/target/debug/starlight(.exe)`.

## CI

- `.github/workflows/test.yml` runs on PRs, pushes to `main`/`next`/`staging`, and manually: Windows and Linux C++ tests (`ctest`, with `MILLENNIUM_RUN_TESTS_ON_BUILD=OFF`), Linux ASan/UBSan runs, the TypeScript build + typecheck + FFI contract suite, and Starlight fmt/clippy/test.
- `.github/workflows/ci.yml` is the manual (`workflow_dispatch`) release build (`windows-release` into `build-release`, Linux x86/x64, and macOS arm64/x86_64 Release with CTest) using `GITHUB_ACTION_BUILD=ON`. The macOS jobs use `continue-on-error: true`; inspect their actual build/test steps instead of relying on the workflow's overall conclusion. It signs via SignPath only when `SIGNPATH_API_TOKEN` is set.
- `i18n-coverage.yml` regenerates the README coverage SVGs on push to `main` (`node scripts/i18n-coverage.ts`).
