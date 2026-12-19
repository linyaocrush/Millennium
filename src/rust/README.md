# Millennium Rust 迁移手册

## 当前集成状态

| 模块 | Rust crate | 生产构建状态 |
| --- | --- | --- |
| M1 STAR | `star-codec` | 已接入。`parse_star_file` 和签名/哈希验证继续使用 C++ |
| M2 CSS | `css-parser-rs` | 已接入。线性字节扫描替代正则，公共签名保持一致 |
| M3 类名重映射 | `class-remapper-rs` | 已接入。每实例 OnceLock，C++ pImpl 与回调 trampoline |
| M4 Lua JSON | `lua-cjson-rs` | 实验实现，未接入生产。当前继续编译 `api/json.c` |
| M5 MEP | `mep-json` | 帧头及请求/响应外层 MessagePack 已接入，公共 JSON 边界保留 C++ |
| M6 验证 | 聚合库与回归测试 | Windows 已验证，跨平台、体积和完整性能门槛仍未通过 |

最终验收与测量限制见 `MIGRATION_REPORT.md`。M4 的扩展 Lua 探针保存在 `tests/fixtures/rust_parity/lua/json_parity.lua`，清理阶段崩溃尚未定位，不能作为通过验证的生产替代。

## 目录和产物

- `m-ffi` 是共享 rlib，提供 `M_OK`、`M_ERR_INVALID_INPUT`、`M_ERR_IO`、`M_ERR_NOMEM`、`M_ERR_INTERNAL`、错误缓冲与 panic guard。
- `m-json` 是共享 rlib，包装 serde_json。
- 模块 crate 同时提供 `staticlib` 和 `rlib`，可独立运行 Cargo 单元测试及生成 C ABI 头。
- `m-native` 将 STAR、CSS、重映射与 MEP 的 rlib 聚合成一个 staticlib，供主库和 C++ 测试链接。
- `m-luavm` 为 Lua 宿主提供 STAR staticlib，当前未包含实验 Lua JSON 实现。
- Corrosion 在 `src/CMakeLists.txt` 导入聚合库。每个最终二进制只链接一个聚合库，避免多个开启 LTO 的 Rust staticlib 重复定义 Rust std 符号。
- `src/instrumentation/loopback` 保持独立。Linux i686 主库构建时 renderer helper 使用 hostbuild，保持原有 x64 架构。
- crate 名不得使用已由 loopback 占用的 `millennium`。

## C ABI 与内存约定

所有生产 Rust 入口使用 `#[no_mangle] pub unsafe extern "C" fn`。边界参数仅包含 C 标量、指针、长度与不透明句柄。

- 常规返回值为共享状态码，错误详情写入调用方 `char* err_buf` 和容量。
- 使用 `m_ffi::guard_ffi` 捕获 Rust panic，release 保持 `panic = "unwind"`。
- 字符串/字节输出由 Rust 分配，由对应 crate 的 `m_*_free(ptr, exact_len)` 释放。C++ 使用 RAII 或及时释放，禁止跨 CRT 堆释放。
- 句柄由 Rust create/destroy 管理。销毁时调用方必须保证没有正在进行的访问。
- M3 C++ loader trampoline 捕获 C++ 异常。Rust OnceLock 初始化后数据不可变，rewrite 可并发调用。
- LuaJIT 的错误展开具有单独的 ABI 和资源生命周期约束。实验 M4 不能直接套用普通 C ABI 的 panic guard 约定后宣称安全。

## Cargo 配置

```toml
[lib]
name = "example_codec"
crate-type = ["staticlib", "rlib"]

[dependencies]
m-ffi = { path = "../m-ffi" }

[profile.dev.package."*"]
opt-level = 3

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
strip = true
panic = "unwind"
```

共享 rlib 使用最终构建根 crate 的 profile。新增依赖需检查二进制体积和 i686 兼容性。禁止无条件强制 AVX2。

## cbindgen

每个模块维护 `cbindgen.toml`，C 头文件提交至 `src/include/rust/`。生成头文件不手工编辑。

```powershell
cbindgen src/rust/star-codec --config src/rust/star-codec/cbindgen.toml --crate star-codec --output src/include/rust/star_codec.h
```

本机使用 cbindgen 0.29.4。配置设置 `usize_is_size_t = true`、C/C++ 兼容模式和 include guard。其他模块遵循同一约定。

## Parity 流程

先用迁移前 C++ 实现生成固定输入的黄金输出，再替换实现。夹具位于 `tests/fixtures/rust_parity/<module>/`，`.gitattributes` 禁用夹具换行转换。

- Catch2 通过公共 C++ 入口验证 STAR、CSS、M3、MEP，并包含 M3 并发初始化与 rewrite 测试。
- 字节输出和 stats 精确比较，错误文本允许实现差异时检查相同失败分支。
- 64MB STAR 大输出使用长度与 FNV 摘要辅助校验，较小输入逐字节比较。
- CSS 简单语法使用线性扫描，保持 ASCII 字符类、贪婪 root 捕获和注释元数据语义。
- 实验 Lua 探针目前隔离，不能计入自动 Lua parity 覆盖。

## 构建与验证

```powershell
cmake --preset windows-debug -DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF
cmake --build build-debug
ctest --test-dir build-debug --output-on-failure

cmake --preset windows-release -DMILLENNIUM_BUILD_TO_STEAM_PATH=ON
cmake --build build-release
ctest --test-dir build-release --output-on-failure

cargo test --manifest-path src/rust/star-codec/Cargo.toml
cargo test --manifest-path src/rust/css-parser-rs/Cargo.toml
cargo test --manifest-path src/rust/class-remapper-rs/Cargo.toml
cargo test --manifest-path src/rust/mep-json/Cargo.toml
```

Release 输出会安装到 Steam。FFI contract 由 CTest 执行，也可在 `src/typescript/tests/ffi` 运行 `bun test`。

Linux i686 主库需安装 `i686-unknown-linux-gnu` Rust target 和 32 位 C/C++ 依赖，使用独立 `build32` 目录。当前 Windows 会话未运行 Linux、i686 或 macOS 原生构建，相关目标的链接兼容性仍待验证。
