# AGENTS.md

## Architecture (what is where)

- `src/` builds the C++23 `Millennium` shared library (main entry `src/millennium.cc`). It is injected into Steam by independent bootstrap shims in `src/bootstrap/` (Windows `wsock32.dll`, Linux `libXtst.so.6` proxy, macOS wrapper) — these are separate binaries, not part of `Millennium`.
- `src/lua_host/` builds `millennium.luavm*`, one LuaJIT sandbox process per plugin backend, talking to the parent over AF_UNIX RPC. Plugin Lua API implementations live in `src/lua_host/api/*.cc`; LuaCATS stubs live in `src/lua_host/api/types/*.lua` (also packaged into starlight's Lua types).
- `src/typescript/` is a Bun workspace:
  - `ttc` — custom compiler/bundler for Millennium plugins.
  - `sdk` (`@steambrew/sdk`) — injected into Steam's CEF UI.
  - `frontend` — core Millennium UI/patcher, compiled with `ttc` into `src/typescript/.frontend.bin`.
  - `tests/harness`, `tests/ffi` — FFI contract test harness/suite.
- `src/typescript/frontend/utils/ffi.ts` is the frontend↔C++ FFI endpoint table; C++ implementation is in `src/bindings/` and `src/engine/`. `src/mep/` is the MEP server/router.
- `src/instrumentation/loopback/` is a Rust crate (`hhx64` hook helper) built via Corrosion; Rust is required for the normal CMake build.
- `src/class_maps/<numeric-steam-build-id>.json`: the highest numeric file is embedded into the generated `src/include/millennium/virtfs.h` together with TS bundles/chunks. `virtfs.h`, `scripts/resources.rc`, and `.frontend.bin` are generated — do not edit by hand.
- Debug builds (`MILLENNIUM_DEBUG=1`) load frontend/SDK/class-map assets from the source tree; Release/RelWithDebInfo embed them into the binary.
- `starlight/` is a standalone Rust plugin compiler (built by Cargo, not CMake).
- `thirdparty/` contains vendored tarballs/sources fetched by CMake during configure.

- `src/rust/` contains the native migration crates. `m-ffi` and `m-json` are shared rlibs. `star-codec`, `css-parser-rs`, `class-remapper-rs`, and `mep-json` expose cbindgen-generated C ABI headers under `src/include/rust/`.
- CMake imports the Corrosion aggregate staticlibs `m-native` (main library/C++ tests) and `m-luavm` (STAR support in the Lua host), avoiding duplicate Rust std symbols from independently LTO-built staticlibs. Module crates also expose rlibs. Keep `panic = "unwind"` and regenerate headers after FFI changes.
- Native migration status: M1 STAR integrated with `parse_star_file` and verification retained in C++, M2 CSS integrated, M3 remapper integrated with known loader-exception parity gap, M4 Lua JSON remains in C (`api/json.c`); the experimental Rust implementation was removed after release-host failures, M5 outer MEP wire codec integrated with C++ DOM/CDP boundaries retained. M6 cross-platform/size/performance acceptance remains incomplete. See `src/rust/README.md` and `src/rust/MIGRATION_REPORT.md`.

## Build and verify

Prerequisites: CMake >= 3.21, Ninja, Bun, Rust, and the platform C++ toolchain.

- Windows (run from **Developer PowerShell for VS**, because presets use `cl.exe` + Ninja):
  ```powershell
  cmake --preset windows-debug -DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF
  cmake --build build-debug
  ```
  **Release builds must auto-install directly to Steam** using the built-in CMake option (`MILLENNIUM_BUILD_TO_STEAM_PATH=ON`), which writes outputs into `<Steam>/millennium/{lib,bin}` resolved from the registry:
  ```powershell
  cmake --preset windows-release -DMILLENNIUM_BUILD_TO_STEAM_PATH=ON
  cmake --build build-release
  ```
  Debug builds do not need to be installed to Steam; keep `MILLENNIUM_BUILD_TO_STEAM_PATH=OFF` for `windows-debug`.
- Linux:
  ```bash
  cmake --preset linux-debug       # or linux-release; x64 SteamRT3 in build/
  cmake --build build
  ```
  32-bit client uses separate dirs: `linux-release-x86` → `build32`, `linux-debug-x86` → `build32-debug`. Mixing cached 32-bit flags into a 64-bit configure aborts; delete and reconfigure the build dir. Linux compiles `Millennium` with `-Wall -Wextra -Wpedantic -Werror`, so warnings fail the build.
  Dev install: `./scripts/linux/setup_devenv.sh [build_dir]` symlinks build outputs into Steam once; rebuilds are picked up on Steam restart. Undo with `scripts/linux/destroy_devenv.sh`.
- macOS presets: `osx-debug` / `osx-release` in `build/osx-*`.
- CMake drives TypeScript automatically (`ts_install` → `ts_ttc` → `ts_sdk` → `ts_core` → `virtfs_header`). For standalone TS builds/typechecks:
  ```bash
  cd src/typescript && bun install --frozen-lockfile
  cd ttc && bun run build          # must precede sdk/frontend
  cd ../sdk && bun run build       # rollup + tsc API declarations
  cd ../frontend && bun run build
  cd ../frontend && bun run typecheck
  ```
- Tests run automatically after every build via `run_all_tests` unless disabled with `-DMILLENNIUM_RUN_TESTS_ON_BUILD=OFF` (CI disables it).
  - All: `ctest --test-dir build --output-on-failure`
  - Focused: `ctest --test-dir build -R <regex> --output-on-failure`
  - Catch2 binaries directly: `build/millennium_cpp_tests` and `build/millennium_lua_tests` (tags/sections supported).
  - FFI contract: `cd src/typescript/tests/ffi && bun test` (preloads `../harness/setup.ts`; requires workspace `bun install`). CTest also exposes `ffi_install` + `ffi_contract`.
  - Lua cases in `tests/lua/cases/*.lua` are auto-discovered; adding a file needs no registration.
  - Most C++/Lua tests stub Steam and need no running client. `sdk_health` is a live-Steam CI-only check.
- No repo-wide lint target exists. Formatting: C++ `src/.clang-format` (4 spaces, 180 columns); TS/Prettier `src/typescript/.prettierrc` (tabs, single quotes, width 175).

## Change-specific conventions

- Adding/changing an FFI endpoint: update `frontend/utils/ffi.ts`, C++ bindings, and `src/typescript/tests/ffi/backend.fixtures.ts`; the contract suite verifies every declared endpoint round-trips.
- Changing the Lua plugin API: implement in `src/lua_host/api/*.cc`, update stubs in `src/lua_host/api/types/*.lua`, add/extend a case in `tests/lua/cases/`.
- Adding a locale: must be an official Steam language; base on `src/locales/english.json`, name `<api-code>.json`, and register it in `localizationFiles` in `src/typescript/frontend/utils/localization-manager.ts`. English is the only maintained source locale; keep keys and `{0}`/links intact. Locale changes regenerate coverage SVGs via `node scripts/i18n-coverage.ts`.
- Versioning: root version is read from `scripts/version` by CMake; releases use semantic-release (`scripts/.releaserc`, branches `main`, `next` beta, `staging` alpha) and update `.github/CHANGELOG.md` plus `packages/arch/PKGBUILD`. Starlight has its own version in `starlight/Cargo.toml`, synced to `starlight/npm/package.json`.

## Starlight notes

- Build with `cd starlight && cargo build` or, for the full npm package staging, `bun starlight/build.ts [--debug] [--types-only]` (from repo root). This compiles/reuses the SDK declarations, regenerates type zips under `starlight/npm/bin/millennium/types/`, copies the binary to `starlight/npm/binaries/`, and syncs `npm/package.json` version from `Cargo.toml`.
- `starlight/npm/bin/starlight.js` prefers the packaged platform binary and otherwise falls back to `starlight/target/debug/starlight(.exe)`.
- `release-starlight.yml` bumps the patch version if the `Cargo.toml` version is already on npm, committing both `Cargo.toml` and `npm/package.json`.

## CI reality

- `.github/workflows/ci.yml` is manual `workflow_dispatch` only (no PR/push CI for the main build). It builds with `GITHUB_ACTION_BUILD=ON -DMILLENNIUM_RUN_TESTS_ON_BUILD=OFF`. Run the local build/tests above before claiming a change works.
- Root README/docs are in Chinese, but code, comments, and commit messages are English.
