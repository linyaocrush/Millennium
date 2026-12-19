# Rust 迁移集成报告

## 验收结论

本次迁移尚未达到最终验收标准。生产构建已接入 M1、M2、M3 与 M5 外层 wire codec。M4 保留 C 实现，Rust crate 作为实验代码保留。Windows Debug/Release 的已启用 125 项 CTest 通过，其中包含 FFI contract。

尚未通过的门槛包括完整 Lua parity、全平台矩阵、主库体积、全部基准无回退，以及 M5 路径完全移除 nlohmann。

## 文件与架构

| 模块 | 主要文件 | 状态 |
| --- | --- | --- |
| 基础 | `src/rust/m-ffi`、`src/rust/m-json` | 共享状态码、panic guard、JSON helpers |
| M1 | `src/rust/star-codec`、`src/include/rust/star_codec.h`、`src/engine/star_parser.cc`、`src/include/millennium/star_parser.h` | 解压、JS 提取和 asset index 迁至 Rust |
| M2 | `src/rust/css-parser-rs`、`src/include/rust/css_parser_rs.h`、`src/bindings/css_parser.cc` | 保留公共签名，shim 只在 JSON 返回边界解析一次 |
| M3 | `src/rust/class-remapper-rs`、`src/include/rust/class_remapper_rs.h`、`src/engine/theme_class_remapper.cc`、对应头文件 | pImpl、OnceLock、不可变重写表、并发 smoke |
| M4 | `src/rust/lua-cjson-rs`、`src/include/rust/lua_cjson_rs.h` | 实验实现，不参与生产链接 |
| M5 | `src/rust/mep-json`、`src/include/rust/mep_json_rs.h`、`src/mep/mep_server.cc` | 长度前缀帧头、请求/响应外层 MessagePack |
| 集成 | `src/rust/m-native`、`src/rust/m-luavm`、根与子目录 CMake、`.gitattributes` | 每个最终二进制只链接一个 Rust 聚合 staticlib |
| 回归 | `tests/cpp/rust_parity_*_test.cc`、`tests/fixtures/rust_parity` | STAR/CSS/M3/MEP 黄金测试 |

模块同时产出 staticlib/rlib。增加聚合 crate 是对最初逐 staticlib 直接链接方案的调整，原因是 release LTO 在 Windows 产生 `rust_eh_personality` 和 Rust std 全局符号重复定义。

## 构建和测试

| 平台 | 结果 |
| --- | --- |
| Windows Debug | 主库、Lua 宿主和测试目标构建通过，125/125 CTest 通过 |
| Windows Release | 主库、Lua 宿主和测试目标构建通过，125/125 CTest 通过 |
| FFI contract | Windows 两种配置的 CTest 均通过 |
| Linux x64 | 未执行，本机无可用 WSL Linux 发行版 |
| Linux i686 | 未执行，只有 CMake target/hostbuild 配置检查 |
| macOS | 未执行 |

最终 Release 配置使用 `MILLENNIUM_BUILD_TO_STEAM_PATH=ON`，主库和 Lua 宿主输出到 `D:/Games/Steam/millennium/{lib,bin}`。早期诊断构建曾使用 OFF，最终构建已按仓库约定安装。

Rust 子代理单元测试结果分别为 m-ffi 6、m-json 4、STAR 15、CSS 22、M3 22、实验 Lua 10、MEP 10 项通过。总控在线性 CSS/STAR 优化后重跑 STAR 15、CSS 22 和全部 Windows CTest。Rust 单侧 Lua 测试不代表真实 LuaJIT 运行时通过。

## 保留 C/C++ 的决定

- M1 的 `parse_star_file`、Windows BCrypt/OpenSSL 签名校验与现有哈希验证继续使用 C++，符合第一阶段范围。
- M4 在真实 Windows Release 测试中发生访问异常。独立小 harness 通过不能复现完整测试宿主行为。扩展 Lua 探针在原 C 实现的清理阶段也出现异常，根因尚未定位，因此不能归因于某一条 Rust ABI 约定。生产继续编译原 `src/lua_host/api/json.c`。探针移至 `tests/fixtures/rust_parity/lua/json_parity.lua`，不再由 Lua 测试自动发现。最终 125 项通过不包含该扩展 Lua parity。
- M5 公共 `request_t`/`response_t` 和 CDP future/callback 使用 nlohmann DOM。文本桥接实验使 10k 次转换从约 33.6ms 变为 118ms，因此保留 C++ 边界。params/result 与事件的 nlohmann MessagePack 转换也继续保留，以维持 binary、非有限浮点、任意字符串字节语义。M5 完全去除 nlohmann 的验收项未满足。
- M3 live-loader 抛异常时当前被转换为 inactive 状态，原实现会向调用方传播并允许后续 call_once 重试。这是尚未修复的行为差异，不能宣称 100% 等价。

## 性能测量

本机 Windows x64、MSVC C++23 `/O2` 独立 harness，Rust release 使用 `opt-level=z`、LTO、单 codegen unit。基线来自迁移前 `0334b2c3` 的临时源码副本。STAR 30 次、CSS rewrite 20 次、MEP 10k 次。下表为代表性本机测量，尚未形成跨平台、统计学稳定的性能保证。

| 项目 | 迁移前 | 当前 | 结论 |
| --- | --- | --- | --- |
| STAR 8MiB 重叠匹配解压 | 22.84ms | 8.86ms | 约 2.58 倍加速，包含 C++ 输出复制 |
| M3 class map 加载建表 | 30.64ms | 25.69ms | 约 1.19 倍，未达到预期 3–10 倍 |
| M3 约 200KB CSS rewrite | 3.30ms | 2.98ms | 约 1.11 倍，仍有表查找和边界复制开销 |
| MEP 10k 次 wire request/response | 183.20ms | 110.07ms | 约 1.66 倍，保留 params/result DOM 转换 |
| MEP 公共 JSON 转换加 dump | 58.41ms | 73.30ms | 约 25.5% 回退，超过门槛，原因待查 |
| Lua JSON round-trip | 2,147,781 字节样本约 45.19ms | 未提供合格迁移后数据 | M4 保留 C，且样本超出要求的 1MB |

M3 和 M5 解析重负载未达到 3–10 倍。当前采用逐 token 等价移植与公共 DOM 边界，尚未引入后续 aho-corasick 等独立优化。MEP 公共转换路径代码基本保留，但独立链接 harness 存在显著差异，需要进一步控制链接布局、预热与输入并定位回退，不能用 wire 指标替代这个未通过项。

## 二进制体积

| 产物 | 迁移前字节 | 当前字节 | 增量 |
| --- | --- | --- | --- |
| 主 `millennium.dll` | 5,495,296 | 5,805,056 | +309,760，约 +5.64% |
| Lua 宿主 | 2,616,320 | 2,742,784 | +126,464，约 +4.83% |

主库阈值为 `min(5% × 5,495,296, 800KB)`，约 274,765 字节。当前超出约 34,995 字节，体积验收未通过。移除 CSS 正则运行时已将中间产物从 6,483,968 字节降至当前体积。仍保持 `panic=unwind`，没有通过 abort 改变宿主崩溃语义来换取体积。

## 尚待完成

1. 定位并修复 Lua 扩展探针清理阶段问题，设计可验证的 LuaJIT 错误展开边界后接入 M4，并恢复自动 parity。
2. 恢复 M3 live-loader 异常传播与重试语义，覆盖非 ASCII/嵌入 NUL loader 数据边界。
3. 完成 Linux x64/i686/macOS 的完整构建、CTest、FFI 契约与架构检查。
4. 将主库体积压至阈值，修复 MEP 公共转换回退并完成要求的 1MB Lua 基准。
5. 把 cbindgen 验证、Rust 单测与平台矩阵集成到 CI。目前没有提交 CI 修改，也没有创建或发布 PR。

因此当前提交是可构建的部分迁移结果，不能标记为全部验收完成。
