# Millennium Rust 迁移手册

本目录存放 Millennium 从 C++ 逐步迁移到 Rust 的基础 crate。目标是保持行为（输出字节、成功/失败分支、错误语义）与原有 C++ 实现完全一致；性能优化不是首要目标。Rust 只通过 C ABI 暴露函数，由 `cbindgen` 生成 C 头文件，再由对应的 C++ shim 调用。

> 所有 Cargo package 使用 kebab-case，`[lib] name` 使用 snake_case。**禁止**将任何 crate 命名为 `millennium`（已有 `src/instrumentation/loopback` 使用该名称），也禁止把所有 crate 合并成一个 Cargo workspace；每个 crate 都是独立的 Cargo 项目。

## 目录结构

```text
src/rust/
  README.md                  # 本手册
  m-ffi/                     # rlib：共享状态码、错误缓冲、panic guard、分配/释放工具
    Cargo.toml
    src/lib.rs
  m-json/                    # rlib：serde_json 包装（供后续 M3/M5 复用）
    Cargo.toml
    src/lib.rs
  star-codec/                # staticlib：star_decompress / JS / asset index
    Cargo.toml
    cbindgen.toml
    src/lib.rs
    src/decompress.rs
    src/format.rs
  css-parser-rs/             # 后续模块
  class-remapper-rs/         # 后续模块
  lua-cjson-rs/              # 后续模块
  mep-json/                  # 后续模块

src/include/rust/
  star_codec.h               # 由 cbindgen 生成，请勿手改

tests/fixtures/rust_parity/star/
  decompress/                # star_decompress 的二进制输入与期望输出
  files/                     # STAR 文件与 JS/asset index 的期望输出

tests/cpp/
  rust_parity_star_test.cc   # 由 CMake 自动 glob（rust_parity_*_test.cc）
```

## Crate 列表与状态

| crate | 类型 | 状态 | 职责 |
| --- | --- | --- | --- |
| `m-ffi` | `rlib` | 已完成 | 共享状态码 `M_OK/M_ERR_*`、`MError`、`write_err`、`guard_ffi`、`try_alloc_zeroed`、`leak_bytes`/`free_bytes`/`write_output`。无外部依赖。 |
| `m-json` | `rlib` | 已完成 | 包装 `serde_json` 的解析/序列化/文件读写小 API，统一映射到 `MError`。依赖 `serde`（`derive`）、`serde_json`、`m-ffi`。 |
| `star-codec` | `staticlib` | 已完成 | 导出 `m_star_decompress`、`m_star_read_javascript`、`m_star_read_asset_index`、`m_star_free`；覆盖 bounded layout 读取、XOR 去混淆、parity 剥离、LZ4-variant 解压、sub-entry 与 asset index 解析。 |
| `css-parser-rs` | `staticlib` | 规划中 | CSS parser 迁移。 |
| `class-remapper-rs` | `staticlib` | 规划中 | theme class remapper 迁移。 |
| `lua-cjson-rs` | `staticlib` | 规划中 | lua_host JSON（`lua_cjson`）迁移；存在时替换 `api/json.c`。 |
| `mep-json` | `staticlib` | 规划中 | MEP JSON 相关迁移。 |

### M1（`star-codec`）与 C++ 的边界

- 保留在 C++：`parse_star_file()`（返回 `plugin_manager::plugin_t`）、所有签名/哈希校验分支（Windows BCrypt / OpenSSL EVP、shim FNV hash）、metadata 的 msgpack 解码。
- 迁移到 Rust：`star_decompress`、`star_read_javascript`、`star_read_asset_index`，以及它们依赖的 bounded 文件布局解析、XOR、parity、解压、sub-entry、asset index 解析。
- `src/include/millennium/star_parser.h` 中的 `star_decompress` 现在只是薄内联包装：调用 `m_star_decompress`，把结果复制进 `std::vector<uint8_t>`，用 `m_star_free` 释放 Rust 缓冲区，失败时抛出 `std::runtime_error`。`src/lua_host/main.cc` 与 `src/lua_host/api/millennium.cc` 继续复用该头文件。
- `src/engine/star_parser.cc` 中的 `star_read_javascript` 与 `star_read_asset_index` 保留原函数签名，内部调用 Rust C ABI。路径统一用 `path.u8string()` 转成 UTF-8 传给 Rust，Rust 通过 `std::fs` 打开文件。

## Cargo 模板与 profile

每个新的 staticlib crate 使用独立 `Cargo.toml`，模板如下（替换 crate 名）：

```toml
[package]
name = "my-codec"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
name = "my_codec"
path = "src/lib.rs"
crate-type = ["staticlib"]

[dependencies]
m-ffi = { path = "../m-ffi" }
# 需要 JSON 时：m-json = { path = "../m-json" }

[profile.dev.package."*"]
opt-level = 3

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
strip = true
panic = "unwind"
```

说明：

- `rlib` crate（`m-ffi`、`m-json`）不需要 `crate-type = ["staticlib"]`，也不需要在自身 `Cargo.toml` 复制 release profile；它们作为依赖被 staticlib crate 构建时会继承根 crate（即 staticlib crate）的 profile 设置。
- `panic = "unwind"` 必须保留，否则 `std::panic::catch_unwind` 无法工作。
- `[profile.dev.package."*"] opt-level = 3` 让 debug 构建下的依赖也以较高优化级别编译（复制自 `src/instrumentation/loopback/Cargo.toml` 的结构）。
- 每个 staticlib crate 必须有 `cbindgen.toml`。
- 依赖只使用纯 Rust / `memchr` 一类无 AVX2 强制要求的库，保证 32 位目标可用。

## C ABI 与 FFI 规则

### 导出函数

- Rust 侧使用 `#[no_mangle] pub unsafe extern "C" fn m_<name>(...)` 导出。
- 绝不跨 FFI 传递 Rust 类型、STL 类型或异常；只使用 C 基础类型、裸指针、`size_t`/`uintptr_t`、整数状态码。
- C 头文件由 `cbindgen` 生成到 `src/include/rust/<crate>.h`，由 C++ shim `#include "rust/<crate>.h"`。保持 Rust 签名与头文件同步。
- 每个输入裸指针在 Rust 侧都先做 null/长度检查；输出指针先初始化为 `null`/`0`。

### 内存所有权

- 输出缓冲区由 Rust 分配，通过 `out_data`/`out_len` 返回；C++ 侧复制进 `std::vector`/`std::string` 后，必须调用该 crate 导出的 `m_<name>_free(ptr, len)` 释放，且 `len` 必须与返回时完全一致。
- 严禁用 C/C++ 的 `free`/`delete` 或另一套 CRT 堆释放 Rust 缓冲区（Windows 上跨 CRT 堆释放会崩溃）。
- 空输出返回 `nullptr` + `0`；`m_<name>_free(nullptr, 0)` 是安全的 no-op。
- 共享实现位于 `m-ffi`：`leak_bytes`（把 `Vec<u8>` 转为 `Box<[u8]>` 所有权的裸指针）、`free_bytes`（按精确 `len` 重建 `Box<[u8]>` 并释放）、`write_output`。

### 错误与 panic

- 共享状态码（定义在 `m-ffi`）：

```text
M_OK               =  0
M_ERR_INVALID_INPUT = -1
M_ERR_IO            = -2
M_ERR_NOMEM         = -3
M_ERR_INTERNAL      = -4
```

- 每个 FFI 函数都接受调用方提供的 `char* err_buf, size_t err_cap`；失败时写入 NUL 结尾的错误详情（超长截断，`cap == 0` 或 `err_buf == nullptr` 时忽略）。
- 所有 `extern "C"` 入口通过 `m_ffi::guard_ffi(err_buf, err_cap, || { ... })` 包裹；内部用 `std::panic::catch_unwind(AssertUnwindSafe(...))` 捕获 panic，转换成 `M_ERR_INTERNAL` 并写入 `panic: ...`。**不允许任何 panic 逃出 C ABI**。
- 大块输出分配使用 `m_ffi::try_alloc_zeroed`（内部 `try_reserve_exact`）把分配失败映射为 `M_ERR_NOMEM`，避免直接 OOM abort。
- C++ shim 负责把非零状态码翻译回原有语义：
  - 原本抛异常的接口（例如 `star_decompress`）：抛出 `std::runtime_error`，错误信息取 `err_buf`。
  - 原本吞掉错误并返回空值的接口（`star_read_javascript`、`star_read_asset_index`）：返回空字符串/空 map；需要时用 `LOG_ERROR` 记录 `err_buf`。
- 错误/成功分支必须与原 C++ 一致；错误文本尽量保持一致（例如 `star_decompress` 的所有错误文本已逐字对齐）。

### 线程安全

- `m-ffi` 无任何全局可变状态。
- `m-json` 函数都是纯函数/局部文件操作，无共享状态。
- `star-codec` 函数是纯函数、可重入：无静态可变状态、无共享缓存，每次调用独立分配输出。多线程并发调用是安全的，前提是：每次调用传入独立的输出指针与错误缓冲，并且输入缓冲区在调用期间保持有效且不被修改；任一线程分配的结果可由任意线程调用 `m_star_free` 释放。
- 新增 crate 时必须在该 crate 的 crate-level 文档（`//!`）中写明线程安全保证，并遵循相同约束。

## cbindgen 用法

`cbindgen` 位于 `C:\Users\linyao\.cargo\bin\cbindgen.exe`（默认不在 PATH，可直接用完整路径或先把 `C:\Users\linyao\.cargo\bin` 加到 PATH）。当前使用版本 0.29.4。

`star-codec` 的配置在 `src/rust/star-codec/cbindgen.toml`：

```toml
language = "C"
cpp_compat = true
include_guard = "MILLENNIUM_RUST_STAR_CODEC_H"
autogen_warning = "/* Warning: this file is auto-generated by cbindgen from src/rust/star-codec. Do not modify manually. */"
documentation_style = "c99"
usize_is_size_t = true
```

生成头文件（在仓库根目录执行）：

```powershell
$env:Path = "C:\Users\linyao\.cargo\bin;$env:Path"
cbindgen src/rust/star-codec --config src/rust/star-codec/cbindgen.toml --crate star-codec --output src/include/rust/star_codec.h --quiet
```

注意：`--crate` 参数是 Cargo **package 名**（kebab-case，如 `star-codec`），不是 `[lib] name`（`star_codec`）。头文件位置固定为 `src/include/rust/<crate>.h`；修改 Rust FFI 签名后必须重新生成并提交头文件。`usize_is_size_t = true` 让 Rust 的 `usize` 映射为 C 的 `size_t`，与 C++ 侧 `size_t` 直接匹配。

## CMake / Corrosion 集成

- `src/CMakeLists.txt` 中维护 `MILLENNIUM_RUST_CRATES` 列表（当前包含 `star-codec`、`css-parser-rs`、`class-remapper-rs`、`lua-cjson-rs`、`mep-json`）。每个 crate 是**条件导入**：只有存在 `src/rust/<crate>/Cargo.toml` 时才调用 `corrosion_import_crate(MANIFEST_PATH ... CRATE_TYPES staticlib)`，并将连字符替换为下划线后的 target 名加入 `MILLENNIUM_RUST_TARGETS`，最终链接进 `Millennium`。
- `src/lua_host/CMakeLists.txt`：若存在 `star_codec` target 则链接到 `millennium.luavm64`（因为 `lua_host/main.cc` 与 `api/millennium.cc` 通过 `star_parser.h` 使用 `star_decompress`）；若存在 `lua_cjson_rs` target 则替代 `api/json.c`。
- `tests/cpp/CMakeLists.txt`：自动 `file(GLOB CONFIGURE_DEPENDS rust_parity_*_test.cc)` 并链接所有已导入的 Rust crate target。
- `tests/lua/CMakeLists.txt`：当 `lua_cjson_rs` 存在时链接它并移除 `api/json.c`。
- Linux 32 位：根 `CMakeLists.txt` 在 `UNIX AND NOT APPLE AND NOT MILLENNIUM_LINUX_X64` 时设置 `Rust_CARGO_TARGET=i686-unknown-linux-gnu`，保证 `-m32` 主库链接 32 位 Rust staticlib。需要提前安装对应 Rust target，并保持依赖无 AVX2 强制要求。
- 迁移模块的 crate 创建后无需手改这些 CMake 文件即可被识别；不要在本迁移任务中随意改动 CMake 集成逻辑，如遇集成问题应先反馈协调者。

## Parity fixture 工作流

**原则：先产出 golden，再替换 C++ 实现。**

1. 在替换任何 C++ 实现之前，用一个临时 Catch2 生成器（或等价工具）调用**现有 C++ 实现**，把输入和期望输出写入 `tests/fixtures/rust_parity/<module>/`。生成器只用于一次性产出 fixture，生成后应删除，不要留在测试目标里。
2. fixture 必须逐字节可比较：二进制输入 + 二进制期望输出文件；对于不能直接存放大输出的情况（如 64 MB 展开测试），保存 `.meta`（长度 + 哈希）。
3. 为模块添加永久 Catch2 测试 `tests/cpp/rust_parity_<module>_test.cc`，测试名使用 `TEST_CASE("rust_parity/<module>", ...)`；该文件由 `tests/cpp/CMakeLists.txt` 自动 glob 发现。测试通过 C++ 公共 API（此时已由 Rust 实现）加载 fixture 并逐字节比较。
4. fixture 同时用于验证错误分支（抛出/返回空值/部分结果）；错误信息能对齐就对齐。
5. 现有 `tests/cpp/star_parser_test.cc` 必须保持通过。

当前 `star` 模块 fixture：

- `tests/fixtures/rust_parity/star/decompress/*.in`：输入流；配套 `.out`（成功输出）、`.err`（期望异常文本）、`.meta`（`len=` 与 `fnv1a64=`，用于 64 MB 展开边界）。
- `tests/fixtures/rust_parity/star/files/star_*.star`：STAR 文件；配套 `.frontend`/`.webkit`（`star_read_javascript` 原始字节期望）与 `.assets`（`star_read_asset_index` 规范化文本：按名称排序，每行 `hex(name)\tfile_offset\tcompressed_length\tuncompressed_length`）。
- 覆盖：literal/back-reference/overlap/extended length、64 MB 边界（声明 >64MB 报错；恰好 64MB 可接受）、截断输入、零 offset、越界 match offset、literal/match overflow、metadata + frontend/webkit sub-entries、raw/compressed/obfuscated/parity 组合 section、shim 前缀、asset index 及截断表的部分条目。

## 构建与测试命令

Windows（Developer PowerShell for VS；如 `cmake`/`ninja` 不在 PATH，需先加入对应工具目录）：

```powershell
# 配置与构建（创建 Cargo.toml 后需重新 configure）
cmake --preset windows-debug -DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF
cmake --build build-debug

# 全部测试
ctest --test-dir build-debug --output-on-failure

# 只跑 parity / star_parser 测试（Catch2 过滤器）
.\build-debug\millennium_cpp_tests.exe "rust_parity/star" --reporter compact
.\build-debug\millennium_cpp_tests.exe "[star_parser]" --reporter compact

# 快速迭代时可只构建目标
cmake --build build-debug --target millennium_cpp_tests
```

Rust 单元测试（在仓库根目录）：

```powershell
cargo test --manifest-path src/rust/m-ffi/Cargo.toml
cargo test --manifest-path src/rust/m-json/Cargo.toml
cargo test --manifest-path src/rust/star-codec/Cargo.toml
```

Linux 交叉/32 位注意：32 位使用独立 build 目录（`linux-release-x86` → `build32`，`linux-debug-x86` → `build32-debug`），不要将 32 位缓存标志混入 64 位 configure；Linux 下 C++ 编译开启 `-Wall -Wextra -Wpedantic -Werror`，Rust shim 代码不得产生未使用符号/参数警告。

## 32 位与可移植性注意

- `star-codec` 的解压、parity、sub-entry、asset index 解析中所有涉及 `size_t` 宽度的转换都使用 `usize`（对应 C++ `size_t`），并在 32 位和 64 位上保持相同的截断/溢出守卫语义。
- 不使用 AVX2 强制依赖；仅使用纯 Rust（必要时 `memchr`），不引入带平台 SIMD 要求的第三方 crate。
- `m-ffi` 与 `star-codec` 无外部依赖；`m-json` 仅依赖 `serde`/`serde_json`/`m-ffi`。
- 新 crate 的单元测试应覆盖错误分支、边界尺寸（含 32 位可能影响的长度转换）以及空输入/截断输入。
