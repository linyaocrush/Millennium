# AGENTS.md

## 文件与提交纪律（硬性规则）
- 禁止新建任何报告、审查、审计、总结类文档。
  结论只在对话中汇报；有长期价值的沉淀进现有维护文档
  （PERFORMANCE.md / FORK_DIFFERENCES.md），不新建文件。
- 禁止把过程产物提交进 git：基准测试结果、A/B 采样数据、启动 trace、
  构建/测试/运行日志、JSON/TXT/CSV 输出、临时脚本和中间结果，
  无论扩展名、存放目录或是否曾被跟踪，一律不得提交，也不得用 git add -f 绕过忽略规则。
  日志只放 .agent-work/logs/，采样与结果只放 .agent-work/artifacts/，
  其他临时产物按下文分类放入 .agent-work/，任务结束清理。
- 禁止重新建立 scripts/benchmarks/results/ 保存结果；发现其他目录中遗留的
  日志和结果文件时直接清理，不迁入源码或维护文档。
- 日志相关源码、正式配置和测试固定夹具属于源文件，
  不得仅因文件名包含 log/result 或扩展名为 .json/.txt/.out 就删除或忽略。
- 新建任何文件前先自问：这是源代码/维护文档/配置吗？
  不是就不许建在仓库目录里。
- 提交前必须 git status 自查：逐个文件说明为什么提交，
  说不清的移出暂存区。禁止 git add . / git add -A，
  只能逐文件 add。
- 一次提交只含一个主题的源代码/文档变更，
  过程文件混入即视为不合格，撤销重提。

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
- Documentation links: `bun scripts/check-external-links.mjs` saves HTTP classification data under `.agent-work/artifacts/external-link-audit/`. Run `bun test scripts/check-external-links.test.mjs` for offline checks. This diagnostic is not a CI gate.

## Agent 工作文件存放规则

- 所有 Agent 工作文件统一放在仓库根目录的 `.agent-work/` 下，按类型放入子目录，禁止在 `.agent-work/` 根下散放文件。
- 子代理的 Git worktree 一律建在 `.agent-work/worktrees/<分支名>`（分支名中的 `/` 对应子目录），使用 `git worktree add/move/remove` 管理；禁止建在 `build-debug/`、`build-release/` 等构建目录下。迁移前检查未提交修改，迁移后逐个检查 `git status`。
- 采样数据和 A/B 原始数据放 `.agent-work/artifacts/`；临时备份、恢复脚本和原文件备份放 `.agent-work/backups/`；一次性脚本、临时输出和下载的中间文件放 `.agent-work/scratch/`；运行、构建和测试日志放 `.agent-work/logs/`。每类下可按任务细分目录。
- 构建目录只放构建系统产生的文件；删除构建目录不应丢失任何工作文件。手工指定的日志和诊断脚本输出必须写到上述对应目录。
- `.agent-work/` 整体被 Git 忽略，不要把需要提交的源码、配置、文档或其他文件放进去；其中 worktree 自身需要提交的文件由各自的 Git 工作区管理。目录结构说明维护在本节，不提交占位文件。
- 任务结束时清理自己创建的临时文件和已合并且不再使用的 worktree，不遗留垃圾；有保留价值的数据应注明日期和用途，清理他人的未完成工作前先确认。
- 脚本、配置和文档的路径引用使用仓库相对路径或由脚本位置、参数、环境变量计算的路径，不硬编码本机绝对路径。

## 文档维护规则

- `.github/docs/` 只放长期维护的文档，禁止写入报告、审查、审计、阶段总结等一次性文件。
- 过程性报告只在对话中汇报；确需落盘的原始数据放 `.agent-work/artifacts/`，任务结束后清理，不进仓库。
- 清理报告时直接删除，不把报告结论、审查记录或阶段总结转写到维护文档。
- 新建文档前先确认没有现有文档可承载所需维护内容，避免文档不断积累。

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

## GitHub 发行版打包规则

当我要求打包 GitHub 发行版时，流程固定如下，不要自作主张扩大范围：

1. 版本号读 `scripts/version`，不改版本号、不改任何源代码和配置文件。
2. 编译 Release（用现有 `build-release` 增量构建即可，不新建构建目录、不干净重编，除非构建失败）。
3. 在仓库根目录生成且只生成这 3 个文件：
   - `millennium-v<版本号>-windows-x86_64.zip`
   - `millennium-v<版本号>-windows-x86_64.sha256`
   - `millennium-v<版本号>-windows-x86_64.installsize`

   zip 内容固定为 6 个文件，路径不变：

   ```text
   wsock32.dll
   millennium/lib/millennium.dll
   millennium/lib/millennium.hhx64.dll
   millennium/bin/millennium.luavm64.exe
   millennium/bin/millennium.crashhandler64.exe
   millennium/LICENSE.md
   ```

   `.sha256` 和 `.installsize` 的格式照上一版同名文件。
4. 在对话中给出发布标题和说明，格式照上一版 Release：

   标题：Millennium v<版本号> 正式版｜<本版主题概括>

   说明含主要更新/架构优化/安全性与稳定性/安装方法/版本信息/致谢，内容来自上一版本 tag 以来的真实提交。标题和说明只在对话中输出，不写成文件。
5. 打包全程禁止：
   - 跑任何测试（ctest、Rust、前端、FFI 等一律不跑，我发布前已自行测试完毕）
   - 修改任何文件（源代码、配置、`.gitignore` 都不许动）
   - 提交 git、推送、创建 tag、发布 GitHub Release
   - 启动/重启 Steam、改 Steam 安装文件
   - 弹 UAC、改系统设置
   - 新建报告/总结/验证类文档或脚本
   - 额外的完整性审计、逐文件校验、更新器模拟验证
6. 完成后只在对话中报告：3 个文件的路径和大小、标题、完整说明。不要汇报其他内容。
7. 构建失败或缺文件时停下在对话中说明原因，不要自行改代码修复，等我指示。
