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
