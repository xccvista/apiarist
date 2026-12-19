## apiarist Rust 派卡规则（rust-best-practices）

- AGENTS.md 优先于上游示例。core、CLI、GUI 统一 anyhow::Result，错误给中文上下文，用 ? 或显式分支。禁止引入 thiserror、env_logger，沿用 core 的 logging。
- 生产代码禁用 unwrap()、expect()、panic!、todo!、unimplemented!，不新增 unsafe。不用 let _ = 或 .ok() 静默丢弃错误。容忍的次要失败用 LogErr 的 .ignore_with_log("中文说明")，对端消失例外按 AGENTS.md 写注释。
- SQLite 只走 Store::conn()，锁恢复只走 sync_ext。优先借用，避免无意义 clone。单文件少于 300 行，创建或落库方法达到 7 参数改具名输入结构。
- 复用 run_turn，不复制 worker 循环，不加整轮硬超时，常规单轮 max_tokens 固定 32768。保留既有 RPC、JSON、UI 行为和工作区修改。
- 测试先按 apiarist-test-case-design 列用例，再按 docs/design/rust-test-authoring-spec.md 实现。单卡定向验证，批末全量回归由协调者执行。遵守卡片交付格式，未运行的检查不得报通过。
