# 本仓库与原版 Millennium 的区别

本仓库是 [SteamClientHomebrew/Millennium](https://github.com/SteamClientHomebrew/Millennium) 的个人修改版（Fork），基于上游 `main` 分支（截至上游提交 `bade7795`，约 v3.7.0 版本）。

- 本仓库**不是**官方仓库，问题和功能请求请优先向上游反馈。
- README 中的[主页](https://steambrew.app/)、[Discord](https://steambrew.app/discord) 和[文档](https://docs.steambrew.app/) 均为**官方**链接，内容对应原版项目。
- 除下列改动外，本仓库的功能、界面与上游基本保持一致。

## 已提交的改动

### 1. 中文文档翻译（`36500ea4`）

将以下文档翻译为中文，仅修改文档内容，不改变代码逻辑与程序界面语言：

- `README.md`
- `.github/CHANGELOG.md`
- `.github/CODE_OF_CONDUCT.md`
- `.github/SECURITY.md`
- `.github/docs/BUILDING.md`
- `.github/docs/BUILDING_STARLIGHT.md`
- `packages/README.md`
- `src/bindings/README.md`
- `src/bootstrap/README.md`
- `src/typescript/sdk/README.md`
- `starlight/README.md`

### 2. 构建配置调整（`449351db`）

- **分离 Windows 构建目录**：`CMakePresets.json` 中 `windows-*` / `windows-clang-*` 的 Debug 预设输出到 `build-debug`，Release 预设输出到 `build-release`，避免不同配置共用同一 CMake 缓存目录。
- **编译选项**：
  - `CMakeLists.txt` 在 MSVC 下为 C/C++ 添加 `/utf-8`，避免中文文档/源码触发 C4819 代码页警告。
  - 新增可选缓存变量 `MILLENNIUM_COMPILER_LAUNCHER`（默认关闭），可传入 `sccache` 或 `ccache` 启用编译缓存。
- **LuaJIT CMake 兼容性**：`thirdparty/forks/luajit/LuaJIT.cmake` 将 CMake ≥ 4.1 的 `CMP0194` 策略设为 `OLD` 以消除 MSVC 启用 ASM 的警告，并将已弃用的 `make_directory` 替换为 `file(MAKE_DIRECTORY)`。
- **CI 路径同步**：`.github/workflows/ci.yml` 中 Windows 产物与 PDB 收集路径由 `build` 更新为 `build-release`。
- **忽略构建目录**：`.gitignore` 新增 `**/build-debug` 与 `**/build-release`。
- **构建文档**：`.github/docs/BUILDING.md` 更新 Windows 构建说明，补充 `MILLENNIUM_BUILD_TO_STEAM_PATH` 的默认值说明及 `sccache`/`ccache` 用法。
- **开发者指南**：新增 `AGENTS.md`，记录仓库架构、构建与验证方式、变更约定和 CI 现状。

### 1. 安全与稳定性加固

- **认证 Token 生成**（`src/engine/auth.cc`、`src/include/millennium/auth.h`）：
  - `build_random_string` 由 `std::mt19937` 改为操作系统密码学安全随机源（Windows `BCryptGenRandom`、Linux `getrandom`/`/dev/urandom`、BSD/macOS `arc4random_buf`），并使用拒绝采样避免取模偏差。
  - 新增常量时间比较函数 `ConstantTimeEquals`。
- **本地 IPC 安全**（新增 `src/include/millennium/ipc_security.h`，修改 `src/engine/child_process.cc`、`src/mep/mep_server.cc`）：
  - 插件与 MEP 的 AF_UNIX 套接字限制为仅当前用户可访问（Unix `chmod 0600`，Windows 使用仅属主可访问的受保护 DACL）。
  - 接受连接时校验对端与当前用户一致；插件进程连接时额外校验对端 PID 与启动的子进程一致，校验失败则终止子进程并清理套接字。
  - Windows 额外链接 `advapi32`。
- **MEP 路由并发**（`src/mep/mep_router.cc`、`src/include/mep/mep_router.h`）：
  - 读写锁改为 `std::shared_mutex`，查找处理器时使用共享锁。
  - 处理器调用不再持有路由器锁，避免阻塞型处理器阻塞其他方法分发或处理器注册。

### 2. 测试与 CI

- 新增 C++ 单元测试：`auth_test.cc`、`mep_router_test.cc`、`mep_server_test.cc`、`plugin_manager_test.cc`、`rpc_test.cc`、`star_parser_test.cc`，以及 `tests/cpp/stubs/` 下的测试桩；更新 `tests/cpp/CMakeLists.txt` 的源文件、包含路径与链接库。
- 新增 `.github/workflows/test.yml`：在 PR、push（`main`/`next`/`staging`）和手动触发时运行：
  - Windows / Linux C++ 测试；
  - Linux ASan/UBSan 测试；
  - TypeScript 构建、类型检查与 FFI 契约测试；
  - Starlight 的 `cargo fmt --check`、`cargo clippy` 与测试。
