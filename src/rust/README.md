# Millennium Rust 迁移手册

## 当前集成状态

| 模块 | Rust crate | 生产构建状态 |
| --- | --- | --- |
| M1 STAR | `star-codec` | 已接入。`parse_star_file` 和签名/哈希验证继续使用 C++ |
| M2 CSS | `css-parser-rs` | 已接入。线性字节扫描替代正则，公共签名保持一致 |
| M3 类名重映射 | `class-remapper-rs` | 已接入。每实例 OnceLock，C++ pImpl 与回调 trampoline |
| M4 Lua JSON | 无 | 保留 `src/lua_host/api/json.c`；原 Rust 实验实现因 Release 宿主崩溃已删除 |
| M5 MEP | `mep-json` | 帧头及请求/响应外层 MessagePack 已接入，公共 JSON 边界保留 C++ |

M6 跨平台、体积和完整性能验收仍未通过，详见 `MIGRATION_REPORT.md`。生产构建中只有真正生效的 Rust 实现被保留，必要的 C++ 公共头与 FFI shim 仍保留用于 ABI 兼容。

## 目录和产物

- `m-ffi`：共享 rlib，提供状态码、错误缓冲和 panic guard。
- `m-json`：共享 rlib，包装 serde_json。
- `star-codec`、`css-parser-rs`、`class-remapper-rs`、`mep-json`：同时提供 staticlib 和 rlib，可独立运行 Cargo 单元测试并生成 C ABI 头。
- `m-native`：聚合 STAR、CSS、重映射与 MEP 的 rlib，供主库和 C++ 测试链接。
- `m-luavm`：为 Lua 宿主提供 STAR staticlib。
- Corrosion 在 `src/CMakeLists.txt` 导入两个聚合库，避免多个开启 LTO 的 Rust staticlib 重复定义 Rust std 符号。
- `src/instrumentation/loopback` 保持独立；Linux i686 主库构建时 renderer helper 使用 hostbuild，保持 x64 架构。
- crate 名不得使用已被 loopback 占用的 `millennium`。

## C ABI 与内存约定

所有生产 Rust 入口使用 `#[no_mangle] pub unsafe extern "C" fn`。边界参数仅包含 C 标量、指针、长度与不透明句柄。

- 常规返回值为共享状态码，错误详情写入调用方 `char* err_buf` 和容量。
- 使用 `m_ffi::guard_ffi` 捕获 Rust panic，release 保持 `panic = "unwind"`。
- 字符串/字节输出由 Rust 分配，由对应 crate 的 `m_*_free(ptr, exact_len)` 释放；C++ 侧禁止跨 CRT 堆释放。
- 句柄由 Rust create/destroy 管理。
- M3 C++ loader trampoline 捕获 C++ 异常；Rust 侧 OnceLock 初始化后数据不可变，rewrite 可并发调用。
- 不要对会触发 LuaJIT longjmp 的路径直接套用普通 C ABI 的 panic guard；Lua 实现需要专门的展开边界设计。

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

共享 rlib 使用最终构建根 crate 的 profile。新增依赖需检查二进制体积和 i686 兼容性；禁止无条件强制 AVX2。

## cbindgen

每个模块维护 `cbindgen.toml`，C 头文件提交至 `src/include/rust/`，不要手工编辑。生成方式：

```powershell
cbindgen src/rust/star-codec --config src/rust/star-codec/cbindgen.toml --crate star-codec --output src/include/rust/star_codec.h
```

当前使用 cbindgen 0.29.4，配置设置 `usize_is_size_t = true`、C/C++ 兼容模式和 include guard。

## Parity 流程

先用迁移前 C++ 实现生成固定输入的黄金输出，再替换实现。夹具位于 `tests/fixtures/rust_parity/<module>/`，`.gitattributes` 禁用夹具换行转换。

- Catch2 通过公共 C++ 入口验证 STAR、CSS、M3、MEP，并包含 M3 并发初始化与 rewrite 测试。
- 字节输出和 stats 精确比较；错误文本允许实现差异时检查相同失败分支。
- 64MB STAR 大输出使用长度与 FNV 摘要辅助校验，较小输入逐字节比较。
- CSS 简单语法使用线性扫描，保持 ASCII 字符类、贪婪 root 捕获和注释元数据语义。
- Lua CJSON 未纳入 Rust parity，当前继续使用已验证的 C 实现。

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

Release 输出会安装到 Steam。FFI contract 由 CTest 执行，也可在 `src/typescript/tests/ffi` 运行 `bun test`。Linux i686 主库需安装 `i686-unknown-linux-gnu` Rust target 和 32 位依赖，并使用独立 `build32` 目录；当前未验证 Linux/i686/macOS 原生构建。
