# 更新模块的依赖与验证

依赖箭头指向被调用方。前端使用 MVVM，原生层按业务规则、宿主适配和 ABI 分工。

```text
更新页面与卡片 → 各功能 ViewModel → 更新状态 / 安装进度 / 前端 FFI
React Context → updateStore → 前端 FFI
前端入口 → 注册 InstallerMessageEmitter → 安装进度

library_updater → plugin_installer / theme_installer → 进度回调
millennium_updater / theme_installer → update_release.cc → update-release-rs → m-semver → m-ffi
plugin-resolver-rs → m-semver
```

- **Model**：`settings/updates/model.ts` 定义数据和操作接口。Rust 的 `logic.rs`、`themes.rs`、`progress.rs` 分别负责发布包筛选、主题匹配和进度限流。通用版本规则只在 `m-semver` 中维护。
- **ViewModel**：`view_model.rs` 将一页发布记录转换为分页决定和更新快照。前端 `*ViewModel.ts` 协调更新命令，`tasks.ts` 处理请求顺序、批量安装和恢复。`updateStore.ts` 保存跨页面的操作状态，`useUpdateContext.tsx` 负责 React 订阅与解绑。`progressStore.ts` 按类型和名称分发进度，合并 16 毫秒内的变化。
- **View**：卡片接收展示数据并调用命令。安装进度由前端入口注册，各卡片无需加载安装对话框。操作编号 `0` 留给核心更新。
- **宿主**：C++ 保留网络、文件、线程、锁和 IPC。管理器持有安装器，安装器只接收回调，回调通过弱引用访问管理器。Rust 返回的缓冲区使用配套释放函数回收。

## 兼容行为

本体更新检查在后台启动。启动配置中的 `checking` 表示检查仍在进行，前端使用 `Core_CheckMillenniumUpdate("status")` 读取快照，间隔从 250 毫秒增加到 2 秒，完成后停止。指定 `stable` 或 `beta` 会重新请求。前端合并连续重复请求，原生层和前端均忽略过期结果。每次新检查清空旧快照，出错时返回 `error` 代码，避免跨通道复用旧版本。

`update-<channel>.cache` 仅存储本体版本和上一次确认无更新的时间，6 小时内跳过自动检查。手动刷新绕过缓存，仍遵循禁用本体更新检查的设置。安装只采用本次进程从发布服务获取的快照，核对下载 URL、大小和校验文件。退出时取消网络传输，已进入文件替换的任务等待完成。

插件批量更新只查询一次启用列表，单个任务失败时继续处理其余任务，最后一次性请求恢复已停止的插件。插件和主题操作连续 120 秒未收到进度时释放前端监听器并报告超时；超时本身不能取消已提交的原生操作。主题按本地顺序与首个同名仓库匹配，未匹配时不读取本地提交。只向远端发送 `owner` 和 `repo`。

## 验证

在 `src/rust` 下运行 `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 和 `cargo test --workspace --locked`。修改 ABI 后在对应 crate 中用 `cbindgen` 重新生成头文件，在仓库根目录用 `python scripts/check-rust-headers.py` 验证（CI 使用 cbindgen 0.29.4）。前端运行 `bun run typecheck`，在 `src/typescript/tests/ffi` 运行 `bun test` 检查进度重放、通道切换、部分失败和直接依赖。重建原生库和测试程序后执行 `ctest --test-dir build-debug --output-on-failure`。
