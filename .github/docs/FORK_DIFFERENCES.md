# 本仓库与原版 Millennium 的区别

本仓库是 [SteamClientHomebrew/Millennium](https://github.com/SteamClientHomebrew/Millennium) 的个人修改版（Fork），已同步上游 `main` 至 `ec0c74e6`（v3.10.0 发布后的安装修复）。本分支独立发布，版本号仍为 1.1.0。

- 本仓库**不是**官方仓库，问题和功能请求请优先向上游反馈。
- README 中的[主页](https://steambrew.app/)、[Discord](https://steambrew.app/discord) 和[文档](https://docs.steambrew.app/) 均为**官方**链接，内容对应原版项目。
- 除下列改动外，本仓库的功能、界面与上游基本保持一致。

## 内置主题与插件商店

- Millennium 设置通过内部导航新增「商店」，主题和插件沿用现有配色、配置与安装接口。官方目录由后端读取 `steambrew.app`，缓存五分钟并限制超时与重试；支持搜索、排序、标签和安装状态筛选，安装成功沿用官方下载计数。
- 详情使用受限 Markdown 渲染表格、列表、代码块、图片和折叠区，不执行 README 原始 HTML。图片仅允许受信 HTTPS 来源的栅格格式，并禁止发送 Referer；外链经协议与来源校验后交给 Steam 打开。
- 卡片每两秒同步本地扫描结果，卸载后恢复安装入口。已安装主题沿用现有重载提示，插件沿用依赖检查与启用流程；安装完成通知可关闭。
- 支持以 GitHub 链接或 `owner/repo` 安装未经审核的来源：主题要求默认分支最新提交含 `skin.json`，插件使用最新可用 Release 的 `.star` 或 `.zip` 资产。可为本地非官方插件关联仓库；打开分区或手动刷新时检查更新，支持预发布版本开关，更新完成重载 Steam UI。来源后来进入官方目录时自动在官方列表显示。
- 下载与解包统一在后端完成，验证来源、大小、资产摘要（GitHub 提供时）、ZIP CRC 与实际输出字节数，拒绝路径穿越、链接、特殊文件与保留名称。安装先暂存验证，再替换并保留失败回滚；各平台共用内置 ZIP 库。来源记录独立保存在运行时配置目录，设置保存不会覆盖记录。
- 中英文及繁体中文文案完整，其余语言回退英文。商店使用独立的安装操作编号和更新缓存，不改变插件排序、启动门控或本体更新源。

## 同步上游安装修复

- 安装脚本使用 `mktemp -d` 创建独立临时目录，退出时清理；下载或解压失败立即停止，避免继续安装不完整的文件。保留本分支默认发布源及 `MILLENNIUM_REPO` 覆盖方式。
- 上游删除的 `sdk-health.yml` 在本分支中已移除；现有测试与发布工作流保持不变。本次更新不涉及 Rust 模块。

## 性能优化与 Rust 扩展

- 第二轮将插件增量扫描、主题配置计算与颜色缓存、CSS 类文件扫描及共享 IPC 分帧迁入 Rust。内部插件读者使用不可变共享快照，MEP 直接发送编码结果，SDK 并行预取系统颜色与 Quick CSS；插件 API、配置格式和网络协议保持兼容。
- 插件运行时依赖判断、主题增量扫描与 MEP 路由注册表迁入 Rust；继续使用 C ABI 和现有聚合静态库，保留启动门控及依赖顺序。
- 优化 MEP 借用解码、缓冲区与事件快照、URL 策略分析、版本和 ZIP 路径处理，以及前端列表、窗口匹配、DOM 与配置读取。修复线程池关闭时释放任务可能引起的重入死锁。
- 删除构建配置中未使用的 RE2 下载。
- Windows LuaJIT 始终使用系统 SEH 异常展开，不再因找不到 POSIX libunwind 而开启内部展开；修复 Release 下捕获原生 Lua 模块错误后可能损坏寄存器、随后崩溃的问题。

## 同步上游 v3.10.0

- `url-policy-rs` 负责判断 WebKit 调用来源、网页可用的 IPC 方法、前端属性路径和单个文件名，并处理虚拟路径编解码与下载参数转义。C++ 负责读取 CEF 上下文、查询已启用插件和按平台路径限制文件访问范围。
- 主题选项变更时一次性发布新的只读钩子列表，保留插件样式优先级。磁盘文件在读取缓存前先检查访问范围。
- Windows 使用 UTF-8 传递主题和套接字路径，`mep-rs` 通过 Rust 标准库清理套接字。Release 预设移除了 `/GL` 和 `/LTCG`，已有构建目录需重新运行 `cmake --preset windows-release`。
- 网页调用、插件下载来源和压缩包路径遵循上游的访问限制。内置更新器继续使用本分支的发布源、后台检查、进度通知和校验流程。

## 1.1.0 启动与更新优化

- 默认继续等待所有插件前端和启动窗口的主题。声明 `"startup": { "blocking": false }` 的插件前端可延后至窗口显示后再加载。核心插件及被其他插件声明为依赖的插件保留原有启动顺序。不同窗口独立等待各自的主题资源。
- 控制台记录插件就绪时间、主题资源耗时和启动门控耗时；本地仅保存最近 10 次门控耗时，用于对比上次、均值与 P95。这段时间从 SDK 启动门控开启算起，不包含 Steam 进程启动前后的全部工作。
- 本体更新检查移入后台，按版本与通道缓存无更新结果。
- `src/rust/` 新增 `engine-rs` 与 `mep-rs` crate，继续按 C ABI + C++ 薄封装的方式收拢引擎与 MEP 逻辑：
  - `engine-rs`：认证 token 生成与常量时间比较、平台命令行参数查询、线程池、WebKit 脚本存储（`auth.cc`、`cmdline_api.cc`、`thread_pool.cc`、`plugin_webkit_store.cc` 改为 FFI 调用）。
  - `mep-rs`：MEP socket 服务器（AF_UNIX 监听、连接线程、帧校验与 MessagePack 请求/响应编解码）、`ffi_recorder`、`patch_stream_recorder`、`crash_event_bus`、`sdk_ready_bus`、`log_normalize` 与 `mep_message` 请求/响应转换（`mep_server.cc` 等改为 FFI 调用），并附带 Rust 单元测试覆盖环形缓冲区、监听器过滤与重放行为。
  - 独立测试目标（`cdp_shutdown`、`child_shutdown`、`posix_lifecycle`）改为链接聚合的 `m_native` 静态库。
- 原生 Rust crate 共用 `src/rust/Cargo.toml` 和 `Cargo.lock`。CI 检查格式、Clippy、单元测试与生成的 ABI 头文件。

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
- **生成物隔离**：CMake 在每个构建目录内生成 virtfs、Windows 资源脚本和 TypeScript 产物；LuaJIT 的配置补丁也只修改私有源码副本。不同配置不再共用源码目录中的生成文件；具体路径与并行构建方式见 [构建说明](BUILDING.md#各配置的生成物)。
- **开发者指南**：新增 `AGENTS.md`，记录仓库架构、构建与验证方式、变更约定和 CI 现状。

### 3. Fork 更新源与版本发布

- Millennium 本体版本重置为 `1.0.0`（`scripts/version`、`packages/arch/PKGBUILD`）。
- 本体更新检查指向 `linyaocrush/Millennium` 的 GitHub Releases，并分页查找 Stable/Beta 通道；插件与主题更新仍使用官方 `steambrew.app` 接口。
- 更新下载仅接受当前 Release 对应的平台资产，强制核对大小与配套 SHA-256 文件；校验或解压失败时恢复已移动的锁定文件。
- Windows CI 仅在提供 `SIGNPATH_API_TOKEN` 时调用 SignPath 签名，否则发布未签名构建；首次发布前校验 `scripts/version` 与 semantic-release 计算的版本一致。
- Linux 更新脚本改从本仓库 `scripts/install.sh` 下载本仓库 Releases。

### 4. 下载与解压安全

- ZIP 解压前验证所有条目路径，拒绝绝对路径、盘符、`../` 与反斜杠穿越，并验证解压父目录未跳出目标目录；任一条目失败时返回失败而不是成功。
- HTTP GET/POST 将非 2xx 状态视为错误；下载检查 HTTP 状态、连接/低速超时和预期文件大小。
- 新增 Release 选择、资产定位、SHA-256 解析/文件摘要、ZIP 路径穿越与解压失败的 C++ 单元测试。

### 5. 启动阶段主题与插件加载门控

- 新增前端启动门控 `src/typescript/sdk/src/sharedjscontext/startup-gate.ts`：
  - 启动时隐藏 Steam 的启动窗口，覆盖登录窗口 `SP DesktopLoginWindow_*` 与主窗口 `SP Desktop_uid*`，避免先显示原版 Steam/原版登录界面再切换为主题。
  - 等待所有已启用插件的前端完成加载，并等待当前启动窗口完成主题 CSS/JS 注入后再恢复显示。
  - 支持超时回退（单个主题资源 5 秒、插件前端 8 秒、整体 20 秒），防止异常主题或插件导致窗口一直空白。
  - SharedJSContext 重载时若当前启动窗口已完成主题注入，则跳过门控，避免切换插件时重复隐藏。
- `src/engine/plugin_loader.cc` / `plugin_loader.h` 在生成启动脚本时将启用的插件名称列表一并传给前端，用于准确追踪插件加载完成状态。
- SDK 启动流程与插件状态上报（`src/typescript/sdk/src/index.ts`、`millennium-api.ts`）：
  - 启动时启用启动门控，并在插件脚本加载失败时跳过等待。
  - 插件前端上报 `FRONT_END_LOADED` 时通知门控，全部预期插件完成后才允许显示窗口。
- 前端主题注入（`src/typescript/frontend/patcher/Dispatch.ts`、`patcher/index.ts`）：
  - 注入主题 `<link rel="stylesheet">` 与 `<script type="module">` 后等待加载完成或超时，再标记窗口主题就绪。
  - 主题应用完成时在窗口根元素设置 `data-millennium-theme-ready="true"`，并通知启动门控。
  - 为登录窗口添加 `MillenniumWindow_DesktopLoginWindow` 面包屑 class，便于主题定位启动登录界面。
- `src/typescript/frontend/index.tsx` 同步适配异步窗口补丁流程。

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
