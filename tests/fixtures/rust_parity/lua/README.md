# Lua JSON 待诊断探针

此目录的 json_parity.lua 尚未通过 Windows Release 完整宿主的清理阶段验证，在原 C 与实验 Rust 实现下均观察到异常。它不在 tests/lua/cases 自动发现范围内，不能计入通过的 parity 覆盖。生产继续使用 api/json.c，根因与后续验证要求见 src/rust/MIGRATION_REPORT.md。
