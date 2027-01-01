# 真实 Steam 启动采样

这些工具测量真实客户端，并保留每轮原始 JSONL、构建身份和配置指纹。它们不会安装产物、关闭客户端、更改配置或刷新文件缓存。启动窗口门控规则及超时保持不变。

1. 固定 Steam build、登录状态、插件/主题及配置。使用本轮带埋点的 Release；每组都启用相同埋点，交替采集基线/候选版本。安装前关闭 Steam，并保留原安装产物以便恢复。
2. 关闭 Steam 及 `steamwebhelper`。从 PowerShell 7.4 或更新版本执行一轮采集（脚本会拒绝已有进程）：

   ```powershell
   ./scripts/benchmarks/startup-capture.ps1 `
     -SteamExecutable 'D:/Games/steam/steam.exe' `
     -OutputDirectory './build-debug/perf-artifacts/startup-baseline' `
     -Label baseline -Revision '<git-commit>' -CacheState warm -Warmup
   ```

3. 第一轮标记 `-Warmup`；后续移除该参数，至少保留 7 个测量样本。每轮采集后正常退出 Steam，再启动下一轮。未控制的磁盘缓存应写 `uncontrolled`；只有通过外部步骤实际控制冷缓存时才写 `cold`，并另行记录步骤。不要把退出并重新启动等同于冷启动。
4. 生成包含中位数/P95 和所有失败样本的报告：

   ```powershell
   bun scripts/benchmarks/startup-report.ts ./build-debug/perf-artifacts/startup-baseline
   bun test scripts/benchmarks/startup-report.test.ts
   ```

原生埋点通过 `MILLENNIUM_STARTUP_TRACE=<新的绝对路径.jsonl>` 启用；变量缺失时不打开文件。每轮必须使用新路径；采集脚本自动生成不重复的文件名，并仅为被启动的 Steam 设置环境变量。捕获持续到后端 settled、SDK JS 完成及原生接收、主题注入完成和门控释放都出现后再排空 500 ms；60 秒未完成记录为失败。脚本留下 Steam 正常运行，退出由操作者负责。

`platform_attach_started` 是 Millennium 平台接入函数开始，不包含 DLL 映射及 C++ 静态初始化。`engine_constructor_ms` 从构造函数主体开始，成员初始化在其前面。`backends_dispatch_ms` 只表示启动派发；`backends_ready_ms` 来自真实后端 settled，失败项会单独标记并排除成功统计。SDK 就绪是已有 API 装配完成及原生 binding 接收，主题完成包含资源等待；资源错误或超时不会被当作成功。

原生阶段使用 `steady_clock`，前端阶段使用所在 SharedJSContext 的 `performance.now()`。进程起点来自 OS `StartTime`；跨进程端点使用 `system_clock` / `performance.timeOrigin + now` 对齐。报告保留 CDP 接收延迟；未外部校准的时钟偏差应与原始数据一起解释，不能将 CDP 队列延迟算作前端工作。不同页面重载的 context 不相互拼接，缺失阶段不会用启动派发或 MEP 重放补足。

报告按版本标签、revision、缓存状态、配置 SHA-256、DLL SHA-256、Steam build/manifest 分组；配置内容变化、SDK 缺失、后端失败、资源失败、门控超时及不完整样本都保留但不进入成功中位数/P95。原始文件可能包含本机路径和插件名称，分享前核对。

CPU/内存来自 100 ms 轮询的 Steam 与 webhelper 进程和：内存峰值是采样下界，CPU 不包含已经退出的 helper。采样自身及同步 JSONL flush 有额外开销；它们适合相同设置的 A/B 对比，不能声称等同于无埋点的用户体验。
