# 文档外链检查

从仓库根目录运行 `bun scripts/check-external-links.mjs`，检查 Git 跟踪的 Markdown 文件中的 HTTP(S) Markdown 链接、HTML `href` / `src` 和裸 URL。脚本不检查远端页面锚点、页面内容是否符合上下文、需要登录的内容或徽章图像是否正确渲染。

默认最多 4 路并发，同一 origin 只有 1 个 URL 在检查中，每次请求至少间隔 600 ms；单次请求 10 秒超时，失败最多重试 2 次。先请求 HEAD，对不支持 HEAD、拒绝 HEAD 或疑似失效的地址补发 Range GET，只读取响应头后取消响应体。重试采用指数退避并遵守短 `Retry-After`；服务端要求等待超过 30 秒时，保留分类供稍后复查，不在当前运行中继续请求。

```powershell
# 只提取清单，不联网
bun scripts/check-external-links.mjs --inventory-only --output .agent-work/artifacts/external-link-audit/inventory.json

# 检查完整固定清单，逐项保存状态，默认不设数量上限
bun scripts/check-external-links.mjs --input .agent-work/artifacts/external-link-audit/inventory.json --output .agent-work/artifacts/external-link-audit/results.json

# 保留上次成功结果，重新检查失败及未检查项；使用不同输出保留原始证据
bun scripts/check-external-links.mjs --input .agent-work/artifacts/external-link-audit/inventory.json --resume .agent-work/artifacts/external-link-audit/results.json --output .agent-work/artifacts/external-link-audit/recheck.json

# 无需网络的分类、重试、超时与提取回归
bun test scripts/check-external-links.test.mjs
```

可用 `--concurrency`（1–8）、`--delay-ms`、`--timeout-ms`、`--retries` 和 `--limit` 调整检查；`--root` 指定另一 Git 工作区。所有相对输入和输出路径都相对该工作区。默认输出为 `.agent-work/artifacts/external-link-audit/external-links.json`。

需要代理时，使用 Bun 支持的 `HTTPS_PROXY` / `HTTP_PROXY` 进程环境变量复用已有网络配置；脚本不发现、猜测或更改系统代理。报告仅记录代理环境是否存在，不记录代理地址或凭据。直连与代理检查的原始报告应分别保留。

结果保留 URL、引用文件/行号、各次 HTTP 方法、状态、最终重定向 URL、耗时和网络错误代码：

| 分类 | 判断与处理 |
| --- | --- |
| `reachable` | 最终收到 2xx/3xx。只证明 HTTP 可访问，不证明内容或锚点有效。 |
| `broken` | 最后为 404/410，且至少两次 GET 返回 404/410。人工核对上下文后才替换或删除。 |
| `blocked` | 最后为 403/429。可能是反爬或限流，抽查并保留链接。 |
| `timeout` | 请求 deadline 或连接超时。换时段/环境复核，不视为失效。 |
| `network` | DNS、TLS、连接等网络错误。记录错误代码，不视为失效。 |
| `http-other` | 其余 HTTP 错误，或没有足够 GET 证据的单次 404/410。需要人工复核。 |

脚本按诊断工具运行，收到失败分类不会自动退出失败，未接入 CI 门禁。若以后接入 CI，建议先保存报告作为非阻断任务，保留人工复核、反爬分类和可重复的限流设置。

## 2027-01-01 完整复核

固定使用已恢复的原始清单：41 份 Markdown、1,945 处引用、666 个去重 URL。完整分类为 **662 个可达、4 个 404、0 个 410、0 个 403/429、0 个最终超时或网络错误、0 个其他 HTTP 错误**。4 个 404 都经 HEAD 和 3 次 GET 确认，再用独立的 .NET HttpClient 普通 GET（不带 Range）各复核一次，仍为 404。

| 失效目标（省略协议） | 处理 |
| --- | --- |
| `github.com/linyaocrush/Millennium/stargazers` | README 和 22 份翻译 README 的 Stars 徽章改为指向 fork 首页；替代目标独立 GET 为 200，徽章与文字保持原样。 |
| `github.com/SteamClientHomebrew/Millennium/compare/v2.23.0...v2.23.1-beta.1` | 移除 changelog 版本标题的比较链接，保留版本、日期及各条提交链接。 |
| `github.com/SteamClientHomebrew/Millennium/compare/v2.9.4...v2.9.5` | 对两处历史版本标题采用相同处理，保留原有内容。 |
| `github.com/SteamClientHomebrew/Millennium/issues/168` | 普通 GET 与相应 PR 路径均最终为 404；保留 `#168` 文本和相邻的有效修复提交链接。 |

初始直连诊断在 178 个结果时停止，其中 157 个可达、20 个超时、1 个连接重置；另有一次 curl 对照请求也在 15 秒后超时。这些不是死链证据。确认 Git 已配置的本地代理后，仅为检查进程复用该配置，保留 157 个成功项，重查失败项并完成剩余清单。另用 .NET 对直连失败的 5 个域各抽查 1 项（装饰 SVG、GitHub、原始安装脚本、Discord 跳转、Steam 协议），均为 200。没有更改系统或 Git 代理，也没有据直连失败删除外链。

修复后原有文档为 1,941 处引用、663 个去重 URL；保留原清单中仍使用的 662 个成功结果，并实际检查新增替代 URL，最终 **663/663 可达，其余分类全部为零**。完整原始证据保存在本机 `.agent-work/artifacts/external-link-audit-20270101/`：`external-links-inventory.json`（原清单）、`http-original.json`（直连诊断）、`http-complete.json`（666 项完整结果）、`manual-review.json`（独立客户端复核）和 `post-fix-results.json`（修复后检查）。运行日志在 `.agent-work/logs/external-link-audit-20270101/`。本次只核验 HTTP 状态与重定向，没有核验远端页面锚点、登录后的内容或渲染结果。
