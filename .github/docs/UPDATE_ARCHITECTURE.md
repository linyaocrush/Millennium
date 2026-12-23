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
- **ViewModel**：`view_model.rs` 将一页发布记录转换为分页决定和更新快照。前端 `*ViewModel.ts` 协调更新命令，`updateStore.ts` 保存跨页面的插件和主题操作状态，`useUpdateContext.tsx` 负责 React 订阅与解绑。
- **View**：卡片接收展示数据并调用命令。安装进度由前端入口注册，各卡片无需加载安装对话框。操作编号 `0` 留给核心更新。
- **宿主**：C++ 保留网络、文件、线程、锁和 IPC。管理器持有安装器，安装器只接收回调，回调通过弱引用访问管理器。Rust 返回的缓冲区使用配套释放函数回收。

## 兼容行为

发布列表为空或最后一页无匹配时清空快照；空响应和非数组响应保留上次快照；解析或比较失败清空快照。安装前仍核对快照内的下载 URL 和校验文件。主题按本地顺序与首个同名仓库匹配，未匹配时不读取本地提交。只向远端发送 `owner` 和 `repo`。

## 验证

分别在 `src/rust/{m-semver,plugin-resolver-rs,update-release-rs}` 下运行 `cargo test --locked`。修改 ABI 后在对应 crate 中用 `cbindgen` 重新生成头文件。前端运行 `bun run typecheck`，在 `src/typescript/tests/ffi` 运行 `bun test` 检查进度重放和直接依赖。重建原生库和测试程序后执行 `ctest --test-dir build-debug --output-on-failure`。
