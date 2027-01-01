# 性能分析与 Rust 迁移

本轮以保留 Fork 的启动门控、更新源、插件依赖规则和既有 Rust 模块为前提，处理源码中可确认的重复扫描、分配、序列化和持锁工作。下列微基准只测量指定操作，不代表 Steam 总启动时间或界面帧率。

## 已完成的优化

| 范围 | 原有开销 | 当前实现 |
| --- | --- | --- |
| 插件依赖 | 反复遍历插件集合，逐次查询启用状态；查询缺失依赖重复获取插件列表 | 将运行时依赖判断迁入 `plugin-resolver-rs`，借用字符串和数组传入 C ABI；反向依赖图和工作队列只重新检查受影响的节点；每次操作获取一次启用集合 |
| 主题发现 | 先拼接字符串指纹，发生任一变化后重读并解析所有主题 | `engine-rs` 维护结构化指纹和增量缓存；无变化时不读取 `skin.json`，单文件变化只重读该文件；C++ 移动复用未变化的有序 JSON |
| MEP 请求 | 请求 ID、方法、参数产生中间副本，连接反复分配缓冲区 | 使用借用请求视图和单次结构扫描，复用每个连接的接收与响应缓冲区 |
| MessagePack 验证 | 递归处理嵌套容器，Windows Debug 下深层输入可能耗尽调用栈 | 使用迭代扫描器，常见深度使用内联栈，深层容器才分配；保留长度、深度、截断及尾随数据验证 |
| MEP 路由 | C++ 管理注册表与同步逻辑 | 迁入 `mep-rs` 的 `RwLock<HashMap>`；C++ 仅保留回调、JSON 和异常适配，替换回调时在锁外析构旧对象 |
| MEP 事件记录 | 读取记录时在锁内克隆较大的事件数据，结束的线程句柄保留至服务器停止 | 使用 `Arc` 快照，在锁外编码；后续 accept 或停止时回收已结束线程句柄 |
| URL 策略 | C++ 多次 FFI 查询并重复解析、分配字符串 | Rust 一次分析返回小写 scheme/host 和策略位，使用调用方缓冲区；C++ 缓存并复用判断结果 |
| 版本与 ZIP 路径 | semver 解析和路径组件收集产生临时分配 | Rust 使用借用版本组件和单次路径规范化 |
| 插件设置列表 | 循环中对象展开导致二次方累积；插件和日志串行获取；指标刷新反复排序 | 单次遍历建立索引，并行 FFI，复用 `Set`/映射和 `Intl.Collator`；按依赖缓存排序结果；合并并发指标请求并跳过相同状态更新 |
| 窗口和 SDK | 重复编译正则、扫描 DOM 集合，配置 stringify/parse 往返；同步桥接失败遗留 pending 项 | 有上限的 JavaScript 正则缓存、直接 DOM 查询、直接使用 FFI 解析结果；同步异常清理 pending 请求 |
| 构建 | 配置阶段抓取没有任何消费者的 RE2 仓库 | 删除未使用的下载和配置步骤 |

线程池检查还修复了一个重入死锁：关闭时先在锁内取出待处理队列，再在锁外释放任务，允许 C++ 捕获对象的析构函数重新进入任务接口。测试计数器也改为每个测试独立，避免并行测试互相干扰。主题文件的暂时读取失败不会被缓存成永久缺失，即使指纹不变也会在后续扫描重试。

## 兼容性边界

- 插件依赖保留原有从左到右的移除与报告顺序、重名插件、首个启用版本、宽松版本解析、禁用插件和软依赖规则。测试将工作队列与旧扫描算法在 1000 组确定性图上逐一比较。启动延后规则继续保留核心插件与被依赖插件的阻塞行为。
- 主题目录保留 Windows UTF-16 顺序和 Unix 原生字节顺序，路径通过 UTF-8 ABI 传递。`skin.json` 的成员顺序仍由 C++ `ordered_json` 保留。缓存使用文件大小和修改时间，保持原有指纹模型；外部工具若同时保留两者，内容变化仍需后续指纹变化才能发现。
- MEP 路由的回调仍然每次 dispatch 复制，保留可变值捕获的原有语义。保留请求未知字段、重复字段最后生效、错误响应及帧限制。Rust 注册表只持有引用，不持锁执行回调。
- C ABI 头由 cbindgen 0.29.4 生成，仍只链接 `m-native` / `m-luavm` 聚合静态库，保留 `panic = "unwind"`。

## 可复现的微基准

从仓库根目录运行前端基准：

```powershell
bun scripts/benchmarks/frontend.ts
```

脚本先比较旧实现和新实现的结果，再预热 2 次，报告 7 次操作的中位数。本机 Bun 1.5.0 的一次结果如下（毫秒/次）：

| 合成输入 | 原实现 | 当前实现 |
| --- | ---: | ---: |
| 5000 个插件的勾选索引 | 248.6800 | 0.0108 |
| 1000 个插件按名称排序 | 6.0456 | 0.6689 |

MEP 借用视图与保留的 owned 兼容 API 比较：

```powershell
cd src/rust
cargo run -p mep-json --example request_decode_bench --release --locked
```

该基准使用相同扫描器比较返回值所有权带来的复制成本，不能当作完整旧版解码器与新版的端到端对比。二进制参数越大，避免复制的收益越明显；它不涵盖 socket、JSON 转换、处理器或 UI 渲染。

| 参数大小 | 循环次数 | owned 总毫秒 | borrowed 总毫秒 |
| --- | ---: | ---: | ---: |
| 0 B | 500000 | 82.861 | 29.499 |
| 1 KiB | 233016 | 41.976 | 13.643 |
| 64 KiB | 4088 | 3.571 | 0.234 |
| 1 MiB | 1000 | 155.441 | 0.058 |

运行时间会随工具链、机器负载和输入变化。主题测试额外统计文件读取次数：首次读取全部文件，缓存命中为零，单文件变化仅增加一次读取；这比把磁盘缓存影响混入一个固定耗时数字更容易验证。

## 保留的运行时与后续测量

C++ 继续承载注入入口、CEF/V8、LuaJIT、系统钩子、平台窗口、HTTP/解压库适配，以及已有的 C++ JSON 调用方。React、DOM、JavaScript 正则和启动窗口逻辑继续留在 TypeScript/CEF；跨进程迁移这些操作会新增数据传输，还需要改变宿主接口。已将可独立调用和测试的本轮计算、缓存、注册表模块迁到 Rust，未进行缺少兼容验证的整仓重写。

下一轮应先采样真实场景，再决定是否改变以下架构：

1. **插件目录元数据检查。** 第二轮已加入不可变共享快照，内部读取不再深拷贝插件 JSON；热扫描仍需检查目录元数据。先采样这部分的实际占比，再决定是否引入目录变更通知；外部修改、丢失通知和插件重载需要保留一致的失效规则。
2. **MEP 连接规模。** 活跃连接仍然每连接一个线程，缓冲区保留历史峰值容量。先记录并发连接数、消息大小和空闲时间，再选择连接上限、缓冲区收缩或异步 I/O；线程回收已在本轮完成。
3. **宿主序列化与同步 FFI。** Rust 依赖输入使用借用视图，C++ 仍构造元数据并解析小型结果 JSON；MEP 处理器也保留 JSON 边界。应测量实际载荷后再批量化接口，避免为很小的调用增加复杂度。
4. **真实启动门控。** 分别记录冷/热磁盘缓存、插件数量、主题数量和客户端版本，使用现有就绪耗时、门控耗时及 P95 对比。微基准没有证明整体启动加速，不调整原有超时和依赖等待规则。

完整验证命令见 [构建说明](BUILDING.md) 和仓库根目录 `AGENTS.md`。本轮新增测试覆盖主题 ABI/缓存、路由生命周期与重入、依赖图等价性、深层 MessagePack，以及前端排序、配置和窗口匹配。

## 第一轮验证结果

- Windows Debug 完整构建通过，包含 `millennium.dll`、Lua 宿主与 hook helper；配置 `MILLENNIUM_BUILD_TO_STEAM_PATH=OFF`，产物留在 `build-debug/`。
- CTest 158/158 通过，包含 C++、Lua、生命周期和 FFI 契约目标。本地套接字测试在沙箱外执行；沙箱内无法创建所需套接字。
- 原生 Rust workspace 单元测试 163/163 通过，`cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 通过。
- SDK 与前端构建、前端类型检查通过；FFI 契约套件 21 项测试、667 个断言通过。
- 全部 Rust ABI 头与 cbindgen 0.29.4 生成结果一致，`git diff --check` 通过。
- 后续 Windows Release 完整构建及 CTest 158/158 通过。发行配置验证发现 LuaJIT 在缺少 POSIX libunwind 的 Windows 上误开启内部展开；现已改用系统 SEH，原有 JSON 错误捕获用例由崩溃恢复为通过。

本机没有验证 Linux/macOS 构建和 sanitizer，也没有启动真实 Steam 做端到端性能采样。

## 第二轮：共享快照、主题计算与字节缓冲

第二轮以 `9cd72434` 为起点，继续保持插件 API、`Core_*` 路由、配置文件、网络协议与启动门控。所有验证均离线进行，Debug/Release 都关闭向 Steam 路径输出；验收阶段不安装产物，不启动或重启 Steam。

| 范围 | 实现与边界 |
| --- | --- |
| 插件发现 | `engine-rs` 按根目录、文件种类、大小与修改时间缓存 loose/STAR；STAR 复用 `star-codec`，loose JSON 仍由 C++ 解析。目录枚举先完整成功再发布；临时读取失败会重试，确定性坏格式按文件指纹缓存 |
| 插件读取 | C++ 发布不可变快照，条目为 `shared_ptr<const plugin_t>`。未变条目复用，旧快照持续有效；loader、设置列表、MEP、依赖与资源权限读者共享条目。旧 vector 接口继续保留，调用它仍会复制插件数据 |
| 派生状态 | metadata 与有效 enabled 集合分开计数。依赖排序随 metadata 缓存，启用/可运行/后端/延后前端及查询结果按两个代际缓存；重复启停、重复名称或配置列表重排不改变有效启用集合 |
| 主题计算 | 一次 rebuild 共享同一目录快照。Rust 计算条件默认值、slider CSS 与条件补丁，C++ 保留 CONFIG、正则和 hook 发布。默认值批量比较更新，冲突重算，防止旧计算覆盖用户修改；保留 `skipPropagation` 和插件 hook 归属 |
| RootColors | Rust 按路径、大小与修改时间复用 `css-parser-rs` 解析结果。条件改变仍检查元数据，但不重读/重解析未变 CSS；颜色代际未变时不把全部颜色元数据重新传回 C++ |
| CSS 类发现 | 生产路径直接传入 Steam UI 目录，在 Rust 首次初始化时完成目录遍历、读取、token 扫描及映射目标命中统计。旧 callback 与扫描辅助 API 保留；两条路径都保持每个 handle 只初始化一次 |
| CDP | `ipc-framing-rs` 使用扫描/消费游标增量处理 NUL 帧；原始字节只检查一次，批量消费后再整理后缀。C++ 一次构造字符串并移动入队；保留空帧忽略、顺序、背压与关闭唤醒 |
| RPC | 同一 crate 校验 4 字节小端长度头，socket 直接读入持久缓冲。保留已初始化的高水位区域，避免消息缩短再增长时反复清零；保留 MessagePack 解析器，并在嵌套 handler 前构造拥有数据的 JSON |
| MEP | Rust 编码结果在现有 `emit` 调用内同步发送，去掉 C++ 中间 vector 与 Rust 响应收集缓冲。保留编码回退、未 emit 的错误响应、连接写锁、断连与 shutdown 行为 |
| SDK | 通过已有 raw FFI 并行预取系统颜色与 Quick CSS；按颜色、Quick CSS、插件标记、脚本的顺序应用。颜色失败继续中止，Quick CSS 失败继续作为可选项处理 |

Rust 分帧 crate 只依赖 `m-ffi`，分别接入 `m-native` 和 `m-luavm`，没有增加独立链接的静态库。RPC 上限仍为 16 MiB，MEP 上限仍为 4 MiB，CDP 不增加新上限。扫描行必须在下一次刷新前消费；分帧返回的指针必须在该对象下一次操作前消费。新增 ABI 初始化错误输出并拦截 panic，C++ callback 拦截异常。头文件继续用 cbindgen 0.29.4 生成。

插件与主题缓存仍采用大小/修改时间指纹；若外部工具同时保留两者，内容变化无法由该指纹识别。CSS 类扫描保留精确的 `type="module"` 入口判断、区分大小写的 `.css` 筛选、文件链接与目录链接规则、权限处理以及非 UTF-8 内容扫描。

### IPC 与 SDK 固定输入基准

从 `src/rust` 运行（21 轮，报告中位数/P95，Release）：

```powershell
cargo run -p ipc-framing-rs --example framing_bench --features bench-metrics --release --locked --offline
cargo run -p mep-rs --example response_copy_bench --release --locked --offline
```

| 合成输入 | 原路径中位数/P95 | 当前中位数/P95 | 可确定的工作量变化 |
| --- | ---: | ---: | --- |
| CDP 短帧批次 | 0.565 / 0.568 ms | 0.308 / 0.311 ms | 显式后缀搬移 40,287,232 → 0 B |
| CDP 1 MiB 分片消息 | 26.290 / 28.022 ms | 0.534 / 0.567 ms | 扫描 135,790,593 → 1,048,577 B |
| RPC 256 个混合大小帧 | 0.166 / 0.169 ms | 0.120 / 0.120 ms | 扩容 256 → 3 次；模拟接收写入同为 11,796,480 B |
| MEP 64 KiB 响应，单次 | 48.137 / 60.159 μs | 27.619 / 38.484 μs | 32 次响应的两次显式复制 4,196,160 → 0 B |
| MEP 1 MiB 响应，单次 | 700.641 / 752.484 μs | 369.241 / 378.494 μs | 32 次响应的两次显式复制 67,110,720 → 0 B |

分帧基准重现 HEAD 的旧扫描/擦除与逐消息缓冲方式；MEP 使用同一编码器隔离响应所有权带来的复制成本。MEP 两组的额外 payload 分配均从 64 次降为零，编码器自身的分配仍存在。计数只描述代码中的显式复制/搬移，不包括分配器、操作系统或 socket 内部复制，也不是网络吞吐量或端到端请求延迟。计数功能仅在测试/基准启用，正常构建没有逐字节统计开销。

从仓库根目录运行 SDK 基准：

```powershell
bun src/typescript/tests/harness/benchmarks/browser-startup.ts
```

两次预热、15 轮，模拟每次桥接 2 ms 延迟，先比较 DOM 输出一致性。串行旧路径中位数/P95 为 4.9805 / 5.2015 ms，并行 raw 路径为 2.4787 / 2.7916 ms；两者均发出两次请求，额外响应 JSON 序列化从 69,815 B 降为零。这是模拟桥接与 DOM 微基准，不能据此声称真实 Steam 启动时间减少相同比例。

### 插件扫描与共享读取基准

从 `src/rust` 运行：

```powershell
cargo run -p engine-rs --example plugin_scan_bench --release --locked --offline
```

固定 50% loose / 50% unsigned STAR，loose 包含 1 KiB 描述，使用热 OS 文件缓存、31 轮。参考路径每次重新读文件并解析全部条目，是 Rust 层的工作量参考，不包含旧 C++ loader 或 Steam。以下为中位数/P95（ms）：

| 插件数 | 全量读取解析参考 | 新 scanner 首次读取 | scanner 缓存命中 | 单 loose manifest 更新 |
| --- | ---: | ---: | ---: | ---: |
| 10 | 0.4582 / 0.5728 | 0.4808 / 0.5647 | 0.1863 / 0.2346 | 0.2358 / 0.2929 |
| 100 | 4.1345 / 4.5094 | 4.2109 / 4.3212 | 1.4740 / 1.5290 | 1.5378 / 1.5753 |
| 1000 | 41.3899 / 44.3331 | 41.5495 / 44.4798 | 14.8193 / 15.3324 | 15.1016 / 20.9095 |

每组 31/31 热扫描均复用快照，文件内容读取与 STAR 解析均为零；31 次单项更新合计只读 31 个 loose 文件，未重解析 STAR。目录/文件元数据检查仍随条目数增长；首次扫描没有加速承诺。

Windows C++ 隐藏基准比较当前共享读取与保留的 vector 兼容接口，并测量 metadata/启用派生缓存：

```powershell
./build-release/millennium_cpp_tests.exe "[plugin_benchmark]"
```

同一夹具的 31 轮 Release 结果如下，中位数/P95（μs）。共享读取与 vector 接口均包含目录元数据检查，因此时间主要受扫描影响；不能把派生缓存的命中耗时当作整个插件列表请求耗时。

| 插件数 | 共享快照读取 | vector 兼容读取 | 已有 metadata 的派生缓存命中 | 单项更新后的共享条目复用 |
| --- | ---: | ---: | ---: | --- |
| 10 | 199.9 / 231.7 | 201.4 / 234.3 | 0.1 / 0.1 | 279 / 279 |
| 100 | 1536.1 / 2412.5 | 1573.9 / 2487.3 | 0.2 / 0.5 | 3069 / 3069 |
| 1000 | 14515.1 / 16782.4 | 14882.0 / 15544.9 | 0.3 / 0.9 | 30969 / 30969 |

### 主题规划与类扫描初始化基准

从 `src/rust` 运行：

```powershell
cargo test -p engine-rs -p class-remapper-rs --release --locked --offline benchmark_ -- --ignored --nocapture
```

| 固定输入 | 参考中位数/P95 | 当前中位数/P95 | 工作量 |
| --- | ---: | ---: | --- |
| 128 个 CSS 文件，类映射初始化，51 轮 | 逐文件 ABI 集合路径 16.791 / 18.800 ms | 原生路径 4.601 / 5.095 ms | 文件读取均 129 次、CSS 扫描均 128 次；token blob 从 128 → 0，输出 token 33,024 → 0，callback 集合条目 32,770 → 0；目标命中均 2/2 |
| 128 个主题，完整规划，101 轮 | 新 scanner 首次规划 11.683 / 13.632 ms | 缓存命中规划 4.253 / 5.092 ms | 首次 skin 读取/定义解析/CSS 解析各 128 次；热规划额外均为零，颜色元数据 ABI payload 为 null |

主题比较是当前实现冷/热路径的对比，不等同于旧 C++ 全流程时延；类初始化参考由 Rust 测试宿主重现旧的逐文件 C ABI、集合/CString 与 callback 传输，当前路径调用生产构造和惰性初始化。两者保留相同结果检查。类映射的收益发生在 handle 首次初始化，原 callback 实现也只初始化一次，不表示每个页面请求都省下一次目录扫描。

### 兼容性修复与验收覆盖

配置监听命中插件键后读取 CONFIG 当前值，避免同步重入的旧事件覆盖新启用集合。`set_all` 对被删除的顶层键补发旧值到 null 的通知，保留原有新键通知顺序和 `skipPropagation`。主题默认值通过整个 themes 子树的比较更新一次提交，冲突重新计算；新 rebuild 开始后旧 ticket 不再发布 hook、颜色或 slider 状态。主题条件修改保留插件 hook，每次操作最多同步保存一次。

主题解析保留重复键最后生效、BOM 与有效 Unicode/数值语义。普通输入沿用 serde 快路径；有效深树触及默认解析深度时，完成语法和标量校验后迭代组装容器，避免无关的深层扩展让正常颜色、patch 或配置丢失。插件原生文件名无法通过 UTF-8 接口传递时逐项跳过，不阻断其余插件发现。

MEP 大响应和并发事件回归暴露了 Windows AF_UNIX socket 的阻塞问题：创建时仅设置 `WSA_FLAG_NO_HANDLE_INHERIT`，会使一个线程的阻塞接收妨碍其他线程发送。增加 `WSA_FLAG_OVERLAPPED` 后，保留同步读写与每连接一线程模型；回归持续验证 1 MiB 响应、8 个 128 KiB 并发事件、worker 空闲等待接收期间的事件推送，以及断连和 shutdown。

### 第二轮验证结果

- Windows Debug、Release 完整构建通过，两者最终 CTest 均为 172/172 通过，覆盖 C++、Lua、CDP shutdown、CONFIG 比较更新、主题并发发布和 FFI。两套配置均为 `MILLENNIUM_BUILD_TO_STEAM_PATH=OFF`、`MILLENNIUM_RUN_TESTS_ON_BUILD=OFF`，测试单独运行；本地 socket 测试在沙箱外执行。
- 原生 Rust workspace 的 `cargo test --workspace --all-targets --all-features --locked --offline` 为 189 项通过，两个基准默认忽略；上述基准已另行以 Release 执行。`cargo fmt --all --check` 与 `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` 通过。
- SDK、前端构建及前端类型检查通过；FFI 契约与 SDK 启动回归为 27 项通过、693 个断言。
- 12 份 ABI 头与 cbindgen 0.29.4 输出一致；`git diff --check` 通过。CMake 继续只链接两个原生聚合静态库，保留 `panic = "unwind"`。
- 离线验收后按用户要求重新编译 Release，直接覆盖安装到本机 Steam，未创建备份；5 个安装文件的 SHA-256 均与构建产物一致。安装时 Steam 已关闭，未启动客户端。
- 未验证 Linux/macOS 构建、Unix 专用文件名回归和 sanitizer，也未采样真实 Steam。本轮收益限于本文离线输入，整体启动与交互收益仍需下列采样确认。

复现最终构建和测试（Windows Developer PowerShell）：

```powershell
cmake --preset windows-debug -DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF -DMILLENNIUM_RUN_TESTS_ON_BUILD=OFF
cmake --build build-debug --parallel 8
ctest --test-dir build-debug --output-on-failure --timeout 30
cmake --preset windows-release -DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF -DMILLENNIUM_RUN_TESTS_ON_BUILD=OFF
cmake --build build-release --parallel 8
ctest --test-dir build-release --output-on-failure --timeout 30
```

### 真实 Steam 采样步骤（本轮未执行）

1. 固定 Steam build、插件/主题集合和配置，分别准备基线 `9cd72434` 与本轮 Release 产物。取得运行采样授权后再安装和启动客户端。
2. 分开记录冷/热文件缓存场景，交替测试两个版本并排除预热轮；保存系统负载、插件数量、主题数量与每轮原始数据。
3. 采集现有 SDK 就绪/启动门控耗时、扫描与重建耗时、CPU 与内存峰值；同一主题重复修改条件，并验证插件、颜色、CSS 层叠与阻塞插件行为。
4. 分别报告中位数/P95 与失败样本，确认局部读取/解析/复制减少是否转化成整体收益；不由本文微基准推算真实启动加速。

## 第三轮：真实采样与局部优化验收（2027-01-01）

本轮接续第二轮结果，以带相同启动埋点的 `2cde3440` 为 A/B 基线，已集成的优化截至 `ce068beb`。没有调整 IPC 协议、启动门控、构建 profile、插件 API 或配置格式。原始采样数据和报告保存在本机 `.agent-work/artifacts/perf-artifacts/`，构建与测试日志保存在 `.agent-work/logs/perf-artifacts/`，本轮复核结果分别集中在其 `acceptance-20270101/` 子目录。

### 已集成的三项局部改动

1. 主题颜色 CSS 的字符串生成迁入 `engine-rs`，C++ 继续负责 CONFIG 和 JSON 适配，按原顺序保留字符串颜色值、空值过滤及输出格式。
2. 同一颜色请求的 CONFIG 快照由两次减少为一次。它与 Rust 字符串生成一起测量，下面的颜色收益是二者合计，不能分别归因。
3. SDK 类查找复用已注册的 presence Proxy，保留首次匹配顺序、缺失属性可见性和动态值；每轮 30 个查询额外创建的 Proxy 由 6,489 个降为零。

颜色基准调用真实 CONFIG accessor，包含递归锁、JSON 快照、C ABI 参数整理、Rust 分配、C++ 复制/释放和 JSON 字符串构造；共同的主题名互斥锁/复制未计入。5 次预热后交替测量 31 个批次，以下为集成后复核的中位数/P95（微秒/次，P95 是批次均值的分位数）：

| 保存颜色数 | 原 C++ 路径 | Rust 生成 + 一次快照 |
| --- | ---: | ---: |
| 0 | 0.3520 / 0.3661 | 0.2576 / 0.2835 |
| 8 | 3.5407 / 3.7562 | 1.3518 / 1.3989 |
| 128 | 46.456 / 47.011 | 16.442 / 17.632 |
| 1024 | 371.156 / 380.767 | 125.702 / 128.986 |

源码与首轮完整数据见 `scripts/benchmarks/theme-colors.cc` 和 `scripts/benchmarks/results/theme-colors-2027-01-01.txt`；上述集成复核原始值为 `.agent-work/artifacts/perf-artifacts/theme-colors-integrated.txt`。在 Release 构建后运行：

```powershell
cmake --build build-release --target millennium_theme_colors_benchmark
./build-release/millennium_theme_colors_benchmark.exe
bun src/typescript/tests/harness/benchmarks/class-lookup.ts
```

SDK 使用仓库的 581 个类模块和 30 个真实启动查询，检查返回对象相同后预热 10 次、交替测量 101 轮。独立车道的中位数/P95 为 0.2990 / 1.0458 → 0.1919 / 0.2333 ms；集成复核为 0.4742 / 1.2324 → 0.2348 / 0.3631 ms。两组原始数据分别为 `.agent-work/artifacts/cleanup-audit-20270101/retained-data/class-lookup-samples.txt` 和 `.agent-work/artifacts/perf-artifacts/class-lookup-integrated.txt`。它们是不同运行，不能混合取改前/改后；都排除 CSSOM、类映射初始化和真实 Steam 启动。

### 默认配置合并：评估后不迁移

现有 C++ 默认值合并中位数/P95 为 1.9481 / 2.0248 μs；仅为 JSON ABI 序列化两份输入就需要 3.3909 / 3.4331 μs，还未包括 Rust 解析、合并和返回。因传输下界已超过现实现，保留 C++。这项迁移没有实施，也没有实施后回滚的优化。

### 原安装恢复与 SDK 健康检查

继续工作前先核验 `installed-before.json` 中五个备份的大小、SHA-256 和恢复目标，再执行 `restore-installed.ps1` 正常退出 Steam、恢复原文件并启动。五个安装文件的哈希均回到备份值，配置 SHA-256 仍为 `7f364dab067b1ff255336df67ab6618da7a02c81f105e2ad0667b5ba20246e90`；用户已确认 Steam 与 Millennium 正常。证据为 `acceptance-20270101/initial-restoration.json`。

旧三轮采样均缺少 `ControlsList`，不能作为健康启动。Steam build `1797911173` 的当前 ESM 组件已内联 CSS hash，原查找器依赖的 `ControlsListChild/ControlsListOuterPanel` 属性名不再出现；这属于 SDK 组件发现失效，既不是采样埋点导致，也不是等待时序或健康条件过严。兼容修复 `2ea9101a` 保留旧签名，并用三个布局默认值、preferred-child 导航和 `Children.map` 识别 Steam 的原生组件。本机当前 ESM 源码的顶层函数扫描唯一命中 `chunk~1fa4b8f2ff.js` 中的 `cc`；没有替换组件实现或放宽缺失 API 检查。

报告修正 `f87b75d9` 已无冲突合入：使用前端自身时钟排序，只分析首个门控区间，将同窗口重叠注入报告为最早开始至最晚结束的跨度，并校验采样 PID。后续窗口事件仍保留在原始记录中。16 项报告/埋点测试、57 个断言通过；重放旧三轮仍全部因 SDK 缺失排除，第一轮还保留原 `capture_error`。旧数据重放结果为 `acceptance-20270101/prior-captures-report.json`。

### 真实启动复核：SDK 已恢复，正式 A/B 受既有门控缺口阻塞

A 侧为 `8b8d08c3`（原基线加相同 SDK 兼容修复），B 侧为 `596b515a`（三项优化加相同 SDK 修复与报告修正）。两侧使用既有 Release profile，五个产物均记录大小与 SHA-256，安装后再次核验。Steam build 固定为 `1797911173`，Windows 10.0.26300.0 x64、16 个逻辑处理器，插件目录 5 个、主题目录 2 个；配置哈希始终相同。文件缓存标记为 `uncontrolled`，未清空或验证 OS 缓存。采样期间暂停构建与压力测试。

先后保存 3 次预检启动（A 两次、B 一次），随后固定执行 3 对 A→B 诊断，不按是否成功追加抽样。SDK 在这 9 次启动中的前端检查及原生接收检查均为 `api_missing=[]`；5 次通过完整健康检查，4 次在首门控释放时仍未完成主题注入。固定诊断中 A 为 1/3 通过、B 为 2/3 通过；这只是小样本诊断计数，不能作为总体失败率或版本优劣判断。

| 被排除的启动 | 主窗口最后一次主题完成晚于门控释放 |
| --- | ---: |
| B 预检 `171015-837` | 997.5 ms |
| A 诊断 `171508-811` | 71.0 ms |
| A 诊断 `171535-987` | 1106.0 ms |
| B 诊断 `171545-922` | 444.9 ms |

根因在既有 `hasThemeApplied()`：除了真正的 `data-millennium-theme-ready=true`，它也接受启动窗口的 breadcrumb class；但 patcher 在等待 CSS/JS 注入完成之前就添加该 class。最后一个插件先就绪时，门控可能提前以 `ready` 释放。历史 `9cd72434` 已有相同顺序，`2cde3440` 到 `ce068beb` 没有修改这两处逻辑；两侧真实复现也证明该缺口不由本轮报告修正引入。本轮遵守不调整启动门控的约束，保留此行为与失败记录。

报告另以 `e1f11338` 加固逐窗口检查：首门控期间已经开始的每个 `SP Desktop_uid*` / `SP DesktopLoginWindow*` 注入尝试都必须完成，登录窗口或重叠注入的一次完成不能掩盖未完成的主窗口；门控后新开始的窗口和无关菜单不影响首轮验收。这修复了合成反例中的潜在假健康，现有 9 次实采重放仍为 5 次有效、4 次失败。报告与埋点测试合计 21 项、72 个断言通过，没有放宽健康标准。

**正式 7+7 A/B 未开始，端到端加速结论仍然缺失。** 上述 9 次全部标记为预热/诊断并排除在性能比较外，没有挑选健康子集计算中位数或 P95，也没有用颜色或类查找微基准替代启动结论。逐次阶段端点、两版产物指纹、逐窗口完成关系和恢复验证见 [结构化验收记录](../../scripts/benchmarks/results/startup-acceptance-2027-01-01.json)；完整原始数据为 `acceptance-20270101/startup-ab/` 与 `startup-diagnostic/`。

临时采样结束后均已恢复原安装，固定诊断脚本在 `finally` 中执行恢复。最终五个文件的大小、SHA-256 逐一匹配初次恢复记录，配置哈希未变；Steam 进程已加载安装目录中的原 `millennium.dll`，4 个 Lua 宿主进程正常存在。最终核验记录为 `acceptance-20270101/final-installation-verification.json`，最初恢复另有用户明确确认。用户随后手动清理了原始备份目录、清单及恢复脚本，最终复核使用已留存的初次恢复记录，未重建这些已删除文件；后续如需再次临时安装采样，应先重新建立并核验备份与恢复脚本。

### Release MEP 超时根因

原 Release CTest 的 `mep_server: dispatches requests, rejects malformed frames and handles oversized frames` 并非稳定通过：先连续运行 100 次通过，随后重复验证在第 62 次超时；另一次捕获到超过 7 分钟的挂起，最后成功断言是发送 oversized 长度头。主线程阻塞在 WinSock `recv`，接受线程停在 `accept`，已无该连接的服务 worker。

SDK 集成前 `1ed853f1` 与集成后 `ce068beb` 的 MEP C++、Rust 及该测试 Git blob 完全相同。独立、不链接 Rust 或 SDK 的 AF_UNIX WinSock 最小程序也复现：每种 10,000 个连接，服务端 `SD_BOTH + close` 为 61 次接收超时，`SD_SEND + close` 为 58 次，仅 `close` 为 20 次。客户端先排入接收再发送，或发送后先结束发送方向，均为 10,000/10,000 正常 EOF。结合挂起堆栈，根因是本机 Windows AF_UNIX 在对端快速关闭、客户端稍后进入接收时的 EOF 通知竞态，与 SDK 集成没有原生代码回归关系。

修正限于测试客户端：malformed 与 invalid-msgpack 终止请求结束发送方向后，仍严格核对完整错误响应及最终 `recv == 0`；oversized 保持发送方向开放，在发送非法长度头之前预排单字节 overlapped 接收，要求 2 秒内以零字节完成，继续验证服务端不必等客户端 EOF 就立即拒绝。超时必须使测试失败，取消的接收完成后才释放事件与栈缓冲区。生产服务端、协议、shutdown 逻辑和线程模型均未改动。原始超时日志保存在 `.agent-work/logs/perf-artifacts/mep-timeout/`，堆栈和报告在 `.agent-work/artifacts/perf-artifacts/mep-timeout/`，最小复现源码在 `.agent-work/scratch/perf-artifacts/mep-timeout/`。

测试修正提交为 `1636833b`。格式化后的 Release 定向测试连续 10,000/10,000 次通过（135.81 秒，每次仍保留 5 秒测试上限），完整 MEP 的 3 个 case、55 个断言重复 100/100 次通过。1,000 轮资源探针的进程句柄为 112 → 112；故意不发送 body 的负面探针在 2354 ms 按预期失败，状态为 `WSA_WAIT_TIMEOUT` / `ERROR_OPERATION_ABORTED`，证明确实执行 deadline 而未把取消或超时计作 EOF。

### 第三轮最终验证

- 集成 SDK、报告与 MEP 测试修正后，Windows Debug 和 Release 的完整构建均通过，全量 CTest 分别为 177/177（8.25 秒）和 177/177（4.79 秒）。两套配置继续使用 `MILLENNIUM_BUILD_TO_STEAM_PATH=OFF`、`MILLENNIUM_RUN_TESTS_ON_BUILD=OFF`，socket 测试在沙箱外单独执行。最终日志为 `acceptance-20270101/final-debug-build.txt`、`debug-ctest.txt`、`final-release-build.txt` 和 `release-ctest.txt`。
- 原生 Rust workspace 的 `cargo test --workspace --all-targets --all-features --locked --offline` 为 191 项通过、0 失败、两个基准默认忽略；`cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` 均通过，12 份 ABI 头与 cbindgen 输出一致。原生 profile 继续保留 `panic = "unwind"`，此次接续验收未再变更 ABI。
- SDK 与前端构建、前端 typecheck 通过；FFI 契约与 SDK 回归为 33 项通过、725 个断言。报告与埋点为 21 项通过、72 个断言，9 次新采样和 3 次旧采样均已重放。`git diff --check` 通过。
- Starlight 格式检查与 19 项测试通过；Clippy 复核仍有 25 条现存告警，严格零告警验收未通过，保持单独处理，没有混入本轮代码。此机器的 `CC` 使用绝对路径时，依赖 blake3 1.8.5 会误选 GNU 汇编；测试进程将 `CC`、`CC_x86_64_pc_windows_msvc` 和 `CC_x86_64-pc-windows-msvc` 设为同一编译器的短名 `cl.exe` 后通过，未修改依赖或构建 profile。

当时还复现了跨配置生成物复用问题：Debug 与 Release 共用源码目录下的 `virtfs.h`，切换配置时 Ninja 可能复用另一配置生成的文件，Release 首次因此编译失败。该轮通过仓库生成器顺序重建各配置资产后完成验收，未手工编辑生成文件。第四轮后续已隔离生成物；当前路径和手动生成参数见 [构建说明](BUILDING.md#各配置的生成物)，不再使用旧的源码目录输出命令。

### Starlight Clippy 后续清理（2027-01-01）

在第三轮验收提交后单独处理 Starlight 的历史告警，同一 Windows 工具链下，`cargo clippy --all-targets --locked --offline -- -D warnings` 由 25 条告警导致失败变为零告警通过。将 JS 打包和包装参数归入借用数据的选项结构体，为 Lua/TS 扫描的复杂类型添加别名，按 Clippy 建议简化循环、模式匹配、可选值判断和多余借用；没有新增 lint 豁免，也没有修改依赖、构建 profile、插件 API 或产物格式。Starlight 的 CI Clippy 步骤同步启用 `-D warnings`。

`cargo fmt --check`、`cargo test --all-targets --locked --offline`（19/19）及 `git diff --check` 均通过。继续仅在验证进程中使用上述 `CC` 短名设置。前后 Clippy、格式检查和测试日志位于 `.agent-work/logs/perf-artifacts/starlight-clippy-cleanup/`；Linux/macOS 未在本机复验。本次为等价重构，没有新增性能测量或改变正式 A/B 仍受阻塞的结论。

### 剩余热点与验收边界

- 首先应在另行允许调整门控的任务中修复 breadcrumb 被误当作主题完成的问题，再按固定插件、主题、配置和 Steam build 重新采集完整 A/B；当前不能宣称 Steam 整体启动加速。
- 继续分解 CDP 连接、SharedJSContext 就绪、SDK 组件发现与主题 CSS/JS 资源等待；同一启动窗口的重叠注入在本次记录中实际出现，应先确认必要性与顺序语义再优化。SDK 类查找微基准没有覆盖这些阶段。
- 插件/主题冷扫描仍包含目录与文件元数据检查，随条目数增长；热缓存结果不能代替冷启动。默认配置合并的 JSON ABI 成本已高于 C++ 实现，维持不迁移决定。
- Linux、macOS 和 sanitizer 本轮仍未验证；本机 Windows AF_UNIX 的诊断结果也不能直接推广到其他 Windows 版本。

## 第四轮接续：正式 7+7 启动对比（2027-01-01）

启动 breadcrumb 判定已由 `725ddff8` 修正并合入 `e7d2903f`；本节继续使用该语义，没有再修改门控、插件 API 或配置格式。A 为 `b1fdd3a6`（优化前基线加相同 SDK 兼容和门控修正），B 为 `e7d2903f`（三项局部优化加相同修正）。两侧五个 Release 文件的大小和 SHA-256 已逐一核验，Steam build、manifest、插件、主题和配置指纹保持一致；两侧完整指纹、逐次阶段值及排除记录见 [结构化结果](../../scripts/benchmarks/results/startup-followup-2027-01-01.json)。

采样独占 Steam，暂停本地构建、压力测试和批量外链检查。固定 A→B 交替，预先限定每侧最多 14 次、取前 7 次健康启动；实际新批次恰好 7 对全部健康，无需补采。沿用原健康报告，不把预热或失败启动混入统计；磁盘缓存仍为 `uncontrolled`。配置 SHA-256 继续为 `7f364dab067b1ff255336df67ab6618da7a02c81f105e2ad0667b5ba20246e90`，插件目录 5 个、主题目录 2 个。SDK 前端及原生接收检查的 `api_missing` 均为空。

| 阶段（毫秒，中位数 / P95） | A：优化前 | B：优化后 |
| --- | ---: | ---: |
| 进程启动 → 平台接入 | 1143.9 / 1152.2 | 1148.3 / 1158.2 |
| 引擎构造函数主体 | 5.782 / 6.118 | 5.689 / 6.873 |
| 后端派发 → 全部就绪 | 76.248 / 80.157 | 74.360 / 77.474 |
| CDP 连接 → SharedJSContext 附加 | 392.581 / 423.131 | 394.947 / 410.958 |
| shim 注册 | 0.627 / 0.878 | 0.630 / 0.849 |
| 进程启动 → SDK 前端就绪 | 3153.0 / 3285.7 | 3143.6 / 3392.4 |
| 启动窗口主题注入跨度 | 116.6 / 1080.8 | 110.6 / 1030.2 |
| SDK 门控开启 → 释放 | 2902.9 / 6833.0 | 3284.1 / 3907.5 |
| **进程启动 → 门控释放** | **4547.2 / 8548.7** | **4968.2 / 5565.7** |

主题跨度取每次启动窗口的最长跨度，重叠注入按最早开始到最晚完成计算；各行存在重叠，不能相加。7 个样本的 nearest-rank P95 就是最大值，不代表稳定的尾部延迟估计。进程到门控的逐次值如下（按采集顺序，毫秒）：

- A：3913.7、8548.7、4047.3、5741.3、4547.2、4959.0、4458.0。
- B：5015.9、4968.2、4752.6、5565.7、4939.5、4592.8、5239.9。

**本次没有观察到整体启动加速。** B 的中位数比 A 慢 421.0 ms（9.26%）；B 的本批最大值较小，但不能据此宣称整体或稳定尾延迟改善。两组仅各 7 次，未控制 OS 缓存和 Steam 在线服务耗时，没有统计显著性结论。局部微基准收益仍限于其测量范围，不能替代这一真实启动结果。

### 失败样本与独立缺陷

此前首个正式 A 样本 `190754-071` 中，`achievement-groups` 与 `extendium` 都在插件入口等待 `App.WaitForServicesInitialized()`。相同时间的 Steam 连接日志显示客户端始终停在 `Connecting`、未完成登录；这解释了前端 8 秒超时，属于当次采样的在线连接问题，未修改插件或放宽超时。日志证据为 `.agent-work/logs/followup-20270101/startup-ab/failed-formal-network-evidence.txt`。

本次恢复后的第一个 A 尝试 `193850-642` 另外暴露真实窗口回调缺陷：`patchDocumentContext` 收到没有 `window` 的上下文，报 `Cannot set properties of undefined (setting 'HAS_INJECTED_THEME')`；`finally` 仍调用 `notifyStartupThemeReady(undefined)`，将已解析窗口加入完成集合。轨迹记录 `theme_attribute=false`，门控比主窗口两次注入完成早约 203.1 ms。该路径绕过完成属性检查，与已修复的 breadcrumb 分支不同。A/B 对应源码相同，本轮按不再修改门控语义的约束保留它，单独报告；该启动严格排除，不计入 7+7。完整轨迹及错误证据分别在上述原始数据目录和 `theme-callback-failure.txt`。

迁移前采样辅助脚本还有一个进程管道问题：Steam 继承捕获进程输出句柄，父 PowerShell 在捕获进程退出后仍等待管道关闭。仅将辅助进程的 stdout/stderr 重定向到任务日志文件，随后批次连续完成；没有改变仓库采集器的埋点或健康规则。

最终正常结束采样后恢复五个原安装文件，逐个 SHA-256 均与备份一致，配置哈希不变；恢复时间为 2027-01-01 19:46:48（Asia/Shanghai）。原始数据、两侧二进制指纹、预定采样方案及恢复记录保存在 `.agent-work/artifacts/followup-20270101/`，日志在对应 `.agent-work/logs/followup-20270101/`。用户随后要求停止反复启停 Steam，本任务后续不再启动、关闭客户端或改写安装文件。

### 本项集成验证

Windows Debug / Release 完整构建通过，全量 CTest 分别 177/177（8.70 s）和 177/177（4.78 s）。原生 Rust workspace 191 项通过、两个基准忽略；Starlight 19/19；两者 fmt 和严格 Clippy 均通过，loopback fmt / Clippy 通过。前端 typecheck、FFI 36 项 / 757 断言、启动报告 21 项 / 72 断言通过。日志在 `.agent-work/logs/followup-20270101/formal-ab/`。旧构建流程再次只改写两份 LuaJIT CMake 文件的行尾，确认无内容差异后恢复；这属于下一项生成物隔离的已知问题。既有 CDP 偶发超时本次未复现；上轮一次超时、随后定向 1200/1200 通过的记录继续保留，原因仍未确认。Linux、macOS、sanitizer 仍待最终集成后的远端验证。

## 第四轮接续：各配置生成物隔离（2027-01-01）

接续独立 worktree 中的既有实现，将 virtfs、Windows 资源脚本、TypeScript workspace / 产物和 LuaJIT 配置补丁全部移入各配置的构建目录，路径见 [构建说明](BUILDING.md#各配置的生成物)。Debug 读取自己的 JS 资源，Release 嵌入自己的资源；维护源码中的旧生成文件不会遮蔽当前配置。输入新增、编辑、删除及关键生成文件缺失会触发相应重建，Nix 仍可使用外部预构建 TS 输入。FFI CTest 也安装并运行于私有 workspace，同时显式传入源码根目录供 Rust manifest 依赖检查使用。未改变运行时门控、插件 API、配置或 Rust panic profile。

两套 Windows 配置均关闭 Steam 输出与自动测试，以各 4 路编译并行完成完整构建。Debug / Release 全量 CTest 分别 177/177（8.81 s）和 177/177（5.11 s）。随后按 Debug→Release→Debug 交替增量构建，295 个 virtfs、RC、TTC、SDK/chunks 与前端产物的 SHA-256 和修改时间全部不变；路径检查确认两侧不交叉引用。另有 34 项轻量 CMake/Ninja 检查覆盖输入新增/删除、locale 删除、最高 class map 删除、缺失 BYPRODUCT 重建、无变化 manifest mtime 和 Nix 预构建输入。真实构建和轻量检查分别记录，未把合成检查当作平台构建。

原生 Rust 191 项通过、两个基准忽略；Starlight 19/19；两者 fmt / 严格 Clippy 及 loopback fmt / Clippy 通过。前端 typecheck、FFI 36 项 / 757 断言、启动报告 21 项 / 72 断言及 `git diff --check` 通过。验证日志位于 `.agent-work/logs/followup-20270101/build-isolation/`，隔离指纹及轻量检查记录位于 `.agent-work/artifacts/generated-build-isolation-20270101/`。构建未再改写 vendored LuaJIT 文件。既有 CDP 偶发超时在本项两套完整 CTest 中未复现，原因仍未确认；Linux/macOS/sanitizer 继续等待最终集成后的远端验证。本项未启停 Steam，未修改安装文件。

## 第四轮接续：完整外链复核（2027-01-01）

接续独立 worktree 的检查脚本，对原始 666 个去重 URL 完成限流 HTTP 分类：662 个可达、4 个确认 404，其余分类为零。四个失效目标均经多次 GET 和独立客户端复核；修复后 663 个去重 URL 全部可达。初始直连超时保留为网络诊断，复用已有进程代理后完成检查，未因超时或反爬误删链接。工具用法、修复上下文、网络抽查与证据目录见 [外链检查报告](EXTERNAL_LINKS.md)。脚本保留在仓库，没有添加 CI 门禁。

集成后 Windows Debug / Release 完整构建及 CTest 分别 177/177（8.39 s）和 177/177（5.79 s）。原生 Rust 191 项通过、两个基准忽略，Starlight 19/19；Rust fmt / 严格 Clippy、loopback fmt / Clippy、前端 typecheck、FFI 36 项 / 757 断言、启动报告 21 项 / 72 断言通过。外链工具离线回归 8 项 / 23 断言，Prettier 3.4.2 和 `git diff --check` 通过。日志为 `.agent-work/logs/followup-20270101/link-audit/`。本项未启停 Steam；既有 CDP 偶发超时未复现，原因仍未确认。跨平台结果仍待最终代码 SHA 的远端验证。

## 第四轮接续：跨平台验证尝试与阻塞（2027-01-01）

完成前三项集成和逐项验收后，将专用分支 `verify/cross-platform` 快进并推送至 `1dd5164d6fd6f441cedc657ce7966e101cde1bcb`；远端 SHA 已精确复核，未推送或覆盖远端 main。分别请求 `test.yml`（`sanitizer_only=false`）与 `ci.yml`（`release_artifacts=false`、`publish_packages=false`）。截至 2027-01-01 12:15:03 UTC，两次 dispatch 都被 GitHub 以 HTTP 422 拒绝，原文为 `Actions has been disabled for this repository.`，专用分支运行记录为零，没有可核验的 run/job/step。

只读权限接口同时报告 `enabled=true`、`allowed_actions=all`，两个工作流均为 active，当前身份具有 push/admin 权限。因此只能确认 GitHub dispatch 端拒绝，不能据此断言可见仓库开关已关闭，也无法确定更深层原因；本轮未修改任何 Actions 设置。请求输入、精确 SHA 与分类见 [结构化跨平台记录](../../scripts/benchmarks/results/cross-platform-followup-2027-01-01.json)，原始权限和拒绝响应保存在 `.agent-work/artifacts/cross-platform-20270101/`。

| 要求的实际执行 | 本轮结果 |
| --- | --- |
| Linux Debug 构建与完整 CTest | **未执行，平台阻塞** |
| Linux ASan/UBSan C++ 与 Lua 测试 | **未执行，平台阻塞** |
| macOS arm64 Release 构建与 CTest（macos-26） | **未执行，平台阻塞** |
| macOS x86_64 Release 构建与 CTest（macos-15-intel） | **未执行，平台阻塞** |

后续需要 GitHub 恢复该仓库的 dispatch 执行能力及相应 Linux/macOS runner，或提供具备工作流依赖的原生 Linux/macOS 环境。重试时仍须核验目标 SHA，并逐项读取 macOS 构建和测试步骤；它们的 `continue-on-error: true` 可能让失败被总状态掩盖。在实际 job 完成前，以上项目均不能标为通过。远端验证分支保留用于重试。

本项另完成 Windows Debug / Release 完整构建，CTest 分别 177/177（8.32 s）和 177/177（4.90 s）；原生 Rust 191 项通过、两个基准忽略，Starlight 19/19，fmt / 严格 Clippy、loopback fmt / Clippy、前端 typecheck、FFI 36 项 / 757 断言、启动报告 21 项 / 72 断言通过，日志在 `.agent-work/logs/followup-20270101/cross-platform-local/`。这些 Windows 结果不能替代跨平台验证。CDP 偶发超时在本轮各项全量 CTest 中均未再现；保留此前一次超时及随后定向 1200/1200 通过、原因未明的记录。所有后续工作均未启停 Steam 或修改安装文件。
