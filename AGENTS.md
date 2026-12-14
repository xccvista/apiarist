# apiarist — agent 工作约定

> 面向所有进入本仓库的 agent（含本地模型派发的任务卡）。**动 Rust 代码前先读本文件。**

## 0. 强制：加载 rust-best-practices skill

任何 Rust 代码的**新写、重构、review**，第一步都调用 `rust-best-practices` skill
（`~/.workbuddy/skills/rust-best-practices/`）并按其工作流执行。这是默认技能，
不需要用户显式点名，也不允许以「改动很小」为由跳过。

该 skill 的核心红线（违反任意一条即不得交付）：

- 生产代码零 `unwrap()` / `expect()` / `panic!` / `todo!` / `unimplemented!`（测试内允许）
- 零 `unsafe`；确需保留时逐条写 `// SAFETY:` 注释并向用户单独说明
- 所有 `Result` 显式处理，禁止 `let _ =` 丢弃 must_use 值
- `cargo fmt --all` + `cargo clippy --all-targets -- -D warnings` + `cargo test` 全绿

### 测试用例编写的默认要求

Rust 代码写完、进入补测试 / 写测试环节时，**默认**按下面两样执行，不需要用户显式点名，
也不允许以「改动很小」为由跳过：

1. `apiarist-test-case-design` skill —— 先出用例清单、再落自动化，结论必须有证据；
   不允许跳过清单直接堆用例。
2. [docs/design/rust-test-authoring-spec.md](docs/design/rust-test-authoring-spec.md) ——
   分层落点、命名（裸描述句、无 `test_` 前缀）、AAA 结构、断言、夹具、依赖替身、
   反模式与交付前自查表（T1–T13）。

两者互补：skill 管「用例怎么设计」，spec 管「代码怎么写得合本仓」。
门禁与基线口径仍以 §1、§3 为准（测试要求是准确可靠地覆盖功能，见 §3）。

## 1. 门禁：提交即验证，不靠自觉

`git config core.hooksPath .githooks` 已在本仓启用（**clone 后需重新执行一次**）。
pre-commit 会自动跑下面五条，任一失败即阻断提交：

```bash
cargo test --workspace                                  # 当前基线 1005 passed
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings   # 零警告
bash scripts/check_rs_lines.sh                          # 单文件 < 300 行
python3 scripts/unwrap_scan.py --gate                   # 生产 panic 点 = 0
python3 scripts/perf_gate.py --gate                     # 性能回归预算（B7；仅 Cargo/内核源码改动时由 pre-commit 触发）
```

- agent **不得**用 `git commit --no-verify` 绕过门禁，除非用户明确要求。
- 门禁失败一律先修代码。不要把「稍后处理 lint」当作交付状态。
- **全量回归的运行时机制（2026-12-09 用户裁定）**：开发迭代与单卡验收只跑定向检查
  （`cargo test -p <crate> --lib <模块路径>`、fmt/clippy 限受影响 crate、卡内断言）；
  **`cargo test --workspace` 全量回归在每个编排批次最后一个任务结束后统一跑一次**，
  对发现的问题再修复。本条不改变 pre-commit 钩子：代码提交仍触发五条全量门禁。

## 2. 本仓对 skill 的三处覆盖（冲突时以本节为准）

skill 是通用规范，本仓有三处已经做出不同的技术决定。**照抄 skill 会把它们改回去。**

| skill 的建议 | 本仓的实际做法 | 理由 |
|---|---|---|
| 错误处理用 `thiserror` 枚举 | 统一 `anyhow::Result`；**`thiserror` 依赖已删除，不要加回来** | 内核/CLI/GUI 三端共用，错误以「面向用户的中文文案」直接呈现，不需要按变体分支处理。曾评估过引入结构化错误枚举，结论是收益不及成本。 |
| 零 `unsafe` | 保留 **8 处**平台 FFI（`client/job.rs`、`client/guard.rs`、`client/ensure.rs`、`runtime/mod.rs`、`view/ui/lifecycle.rs`），全部带 `// SAFETY:` 论证 | 进程组/Job Object 回收是 ADR 0014 D6 的实现依赖，无法用 safe API 替代。新增 unsafe 必须向用户单独说明。 |
| 日志用 `env_logger` | core 自带零依赖 stderr logger（`apiarist_core::logging`），两个二进制入口 `init_stderr()` | core 是 lib，不希望为日志引入额外依赖树。级别用 `RUST_LOG` 控制。 |

## 3. 本仓自定编码惯例（skill 未覆盖，易写错）

- **「跑一轮 agent」只有一份实现**：`crates/apiarist-core/src/agent/turn.rs::run_turn`。
  主会话（`endpoint::prompt`）与编排 worker（`worker::loop_chat`）都是适配层。
  **禁止再抄第二份循环 / 收集器 / 工具批**——历史上 worker 那份就是从主会话抄的，
  抄漏了 `finish` 与 `interrupted`，于是 worker 无从知道「这轮被 `max_tokens` 截断」。
  两条路径的差异一律写成 `TurnPolicy` / `TurnSampling` / `TurnRequest` 的字段，
  循环体内**不得出现 `if worker`**。裁定与理由见 [ADR 0020](docs/decisions/0020-agent-execution-api.md)。
- **不要给 worker 加回整轮超时**。判活看「有没有输出」不看「有没有跑完」：
  停摆由 provider 的**空闲**超时兜（每读到数据就重置），空转由 `agent/liveness.rs`
  的循环输出判定拦。120s 硬超时掐死过合法生成（实测一轮写代码 210s，94% 是思考）。
- **单轮输出预算（max_tokens）一律 32768，禁止调低**（2026-12-09 用户裁定）：
  32K 是本地模型（Qwen3.8-27b 等）单轮输出的甜点，**含思考链**；超过它输出质量
  下降，但预算用不完没有代价——真正有害的是更小的预算截断输出：MC3 实测收尾轮
  reasoning 吃满 8192/8192 被截断，三次「继续」续跑同死，交付声明缺失被语义核对
  判 failed。既有落点：`worker/loop_chat` `MAX_TOKENS`、`worker/impl_backend`
  verify/verify_window、`AppConfig::default().max_tokens`、strata 档
  `min_max_tokens()`；新增模型调用同样不得低于该值（唯一例外：意图识别、压缩摘要
  这类显式 effort=low 压思考的小 JSON 调用）。
- **取 SQLite 连接只走 `Store::conn()`**。禁止再写 `self.conn.lock().unwrap()`。
- **锁毒化策略只写在 `sync_ext`**：`MutexExt::lock_recover` / `RwLockExt::read_recover` /
  `write_recover`。不要在业务代码里手写 `unwrap_or_else(|e| e.into_inner())`。
- **可容忍的次要失败**用 `.ignore_with_log("中文短句说明丢了什么")`（`crate::logging::LogErr`），
  不要用 `let _ =` 静默吞掉。失败语义即「对端已消失」（如 `out_tx.send`）时保留 `let _ =`
  并写一行注释说明为何静默。主流程错误仍必须 `?` / 显式分支。
- **创建/落库类方法 ≥7 参数**改具名入参结构体（见 `state/types_inputs.rs` 的 `*Input`），
  函数体首行解构。单列更新（`set_xxx` / `mark_xxx`）与 ≤6 参数保持位置参数。
  **新代码禁止再加 `#[allow(clippy::too_many_arguments)]`**，除非注释写明字段集为何不重合。
- **单文件 < 300 行**。超限按职责拆目录模块（`X/mod.rs` + 职责文件 + `X/tests/`）；
  目录模块下子模块可直接读祖先私有字段，**不需要**批量升 `pub(crate)`。
- 命名：文件按**职责/表归属**命名，禁止 `misc.rs`、`helpers.rs`、`utils.rs` 这类杂物间，
  更禁止 `xxx_1.rs` 这类编号名（P2 已清零，不得回退）。
- **颜色必须先入语义 token 表，新代码禁止再写 `rgb(常量)`**（对标 Zed 声明式主题，见
  `docs/research/agent-ux-benchmarks.md` §4）。token 层落地前，「切换主题/配色方案」
  不进命令面板——只换一半比不换更糟。
- **测试的唯一要求是准确可靠地覆盖 apiarist 各项功能**（2026-12-11 用户裁定；
  此前「只增不减」表述系臆造，作废）。零断言、名不副实、无法甄别回归的用例
  必须修正或删除；不可靠用例比没有用例更糟。基线数字只作观测，以实跑为准。
  基线沿革（最近口径，2026-12-12 会话页 markdown 排版修复波，全量回归实测：
  1098 passed / 0 failed / 2 ignored。本波 = 方案 B：新增 pulldown-cmark 0.13
  依赖（纯 Rust、无 FFI、default 特性关闭），旧 `parse_rich` 最小富文本被
  `ui/markdown` 模块取代（块级 + 行内两级解析，用户气泡保持纯文本）；
  净增 +25 —— markdown 模块单测 24（块级 19：标题 / 围栏与缩进代码原文 /
  嵌套列表 / 任务列表 / 表格 / 引用 / HTML / 图片 / 参考链接 + 行内拍平切行 5）
  + 视图层 3（assistant 全谱渲染冒烟 / 用户气泡 / 流式未闭合片段不崩），
  同波删除 tests_parse.rs 旧 rich_lines 用例 2 条。测试期间实测修正两个
  pulldown 事件流事实：紧凑列表项内容无 Paragraph 包装（不隐式补段会丢字）、
  表头单元格无 TableRow 包装。两版之间另有此前未逐波登记的工作区改动
  （含会话视图空文档区守卫 +2 等），差值以实跑为准。
  再往前一版是 1059（2026-12-11 内联测试全量评审收口波，全量回归实测：
  1059 passed / 0 failed / 2 ignored。相对 1027 的增量含本波 P3 补测 +4
  （config resolved_api_key/config_candidates、settings_roles find/set 审计）；
  同波完成手动清理夹具向 crate 级 RAII 守卫（src/testkit）收敛 + 裸 is_err 断文案修正，
  纯质量修复不改计数。再往前一版是 1027（2026-12-11 三域完整度缺口修复波收口）。
  三域缺口修复（aggregate 10 缺口，+12）：
  #1 覆盖前快照（assets text，+2）：update_text 旧内容快照进回收区 + 写意图冲突拒绝；
  #8 move_file 跨设备回退（assets，+2）：复制走 .part 临时名 + 失败清理不留双份；
  #2 asset/delete 强制审批（dispatch asset，+2）：默认重定向 request-delete / force 旁路写审计；
  #3+#4 客户端自报身份标注（dispatch inbox/settings，+3）：by_source/author_source 入审计 /
  decide_batch Err 分支补审计 / allPending 取满上限显式拒绝；
  #5 settings 多键事务（settings，+1）：settings_set_many 单事务落库；
  #9 apiarist.toml 字段级校验（config，+1）：name/base_url/context_window/阈值越界入口拒绝。
  #10 orch roles CLI 子命令为零测试计数（纯 RPC 透传 + 展示）。
  同波 settings.rs 测试拆到 settings/tests.rs（300 行门禁），纯搬移不计增减。
  再往前一版是 1015（2026-12-10 编排缺陷 E1–E4 修复波收口口径，全量回归实测：
  1015 passed / 0 failed / 2 ignored。相对 1005 净增 10——
  E1 交付目录并发撞号（workspace_dir，+1）：ALLOC_LOCK 串行化扫编号与占坑，
  8 线程同秒不同 slug 并发占坑编号唯一连续；
  E2 模板拒绝误判「模型不存在」（sse，+2）：TemplateRefusal 标记分类命中 / unknown model 回归守卫；
  E3 模板拒绝进降级链（overflow，+1）：degradable 判定（超窗与模板拒绝放行、限流/鉴权拒）；
  E4 硬上限清零已完成的活（loop_chat，+6）：empty_delivery_reason 单测 4 + partial_delivery
  集成 2（provider 错误有文件 → 部分交付 succeeded 交语义核对 / 零产出 → 上抛）。
  同波 MAX_ROUNDS_CAP 24→40（放宽限制裁定），两处 cap 断言同步修订、不计净增。
  台账 §8 四卡已标已修。再往前一版是 1005（2026-12-10 verdict 假阴性修复收口口径，
  全量回归实测：1005 passed / 0 failed / 2 ignored。相对 1000 净增 5——
  verdict 假阴性修复（merge e670378，+5）：delivered_files 核对输入改紧凑渲染
  （worker/verify_input.rs 新模块：存在性清单全量不截断 + 正文摘录 8K 预算 + 缺省注记），
  根因 = verify_artifacts 对单产物 8K 硬截断、清单尾部 ?? 新建文件必被截掉致核对器
  误判「新文件未落盘」（批次 6 教训排查收口，台账 §11 详录）。
  再往前一版是 1000（2026-12-10 批次 6（D3 /rewind + /fork）收口口径，全量回归实测：
  1000 passed / 0 failed / 2 ignored。相对 984 净增 16——
  D3-REWIND 会话回滚（merge d00e5ab，+11）：state 6（删后缀保前缀 / 快照锚定当前
  revision / 边界清单 / compact 清快照 / 回滚切割同事务清台账 / 删会话防孤儿）+
  endpoint 5（文件还原 / 快照缺失跳过 / 新建文件报告 / 预览截断 / 清单与报告文案）；
  D3-FORK 会话分叉（merge 1be37b7，+5）：前缀复制 4（全量一致 / uptoRevision 截断 /
  分叉后写独立 / dedup_key 不复制）+ 报告文案 1。两卡零读取组装卡（双向自检），
  worker 交付与预验证逐字节一致（verdict 假阴性，按 B2FU2 零差异先例验收，台账 §11 详录）。
  再往前一版是 984（2026-12-10 批次 5（B2FU2 + D2）收口口径，全量回归实测：
  984 passed / 0 failed / 2 ignored。相对 973 净增 11——
  B2FU2 system 布局不变量（merge dbdf843，+2）：末位贡献点稳定前缀逐字节一致 /
  不同贡献点间稳定前缀一致；worker verified，交付 3426b86 与预验证 f0355fd 零差异；
  D2 工作态账本 MVP（c65c6a0，+9）：Store append/list/close/supersede 状态机与词表 4 +
  worker 注入 2 + orchestration/ledger RPC 3；worker 零交付（400 tokens 残片不可编译），
  用户裁定按预验证 581d7d1 口径人工合并（台账 §11 详录）。
  再往前一版是 973（2026-12-10 B2FU1 收口口径，全量回归实测：
  973 passed / 0 failed / 2 ignored。相对 967 净增 6——
  B2FU1 窗口内被移除工具的专属 unavailable 文案（690ce13，+6）：window.rs 单测 4
  （移除替换 / 成功与取消不替换 / 重加剔除移除集 / 无快照与从未进窗口不替换）
  + 工具批集成 2（被移除工具硬调得专属文案 / 幻觉名保持泛化文案）；
  worker 轮次预算耗尽零交付，用户裁定按预验证 f0f6fd2 口径人工合并（台账 §11 详录）。
  再往前一版是 967（2026-12-10 mcode 吸收波 4 收口口径，全量回归实测：
  967 passed / 0 failed / 2 ignored。相对 951 净增 16——
  B5 apiarist-cli 结构化输出（358c188，+9）：输出格式解析（含未知值拒绝）/ 渲染分流 /
  NDJSON 单行信封与字段 / schema 加载拒绝与接受 / 校验通过与违规前缀；
  D7 trash 护栏（cc98b4b，+7）：受保护祖先判定 6（系统目录 / 根本身 / 边界不误判 /
  词法折叠防绕道 / home 敏感目录 / HOME 缺失跳过）+ run_script 删除引导契约 1。
  D6 为纯文本技能资产（a5c7bb5），零测试计数。
  再往前一版是 951（2026-12-10 mcode 吸收波 3 收口口径，全量回归实测：
  951 passed / 0 failed。相对 904 净增 47——
  B1 MCP 延迟披露（017703e，+16）：双阈值判定 / 目录分组与保底集 / 关键词检索打分 /
  代理工具参数文案 / invoke 未知工具路径；
  B6 工具描述契约（9a98ab9，+7）：描述实质性 / 授权语义声明 / 免授权显式声明 /
  参数 description 全覆盖 / edit_file 反模式引导 / 检索分页协议 / grep 禁绕道；
  C1 能力租约（f0e4197，+9）：acquire/release 往返 / drop 归还 / 代际推进不影响在租 /
  状态机迁移表 / 解析往返；
  C2 历史提交版本号（6c9f1e4，+5）：per-session revision 单调 / 增量回读与全量一致 /
  压缩摘要 revision=1 / 幂等命中不占号 / v30 迁移回填；
  C3 轮次围栏（7a6ecb4，+5）：活跃轮受理 / 关缝拒绝 / 重复裁定 / 会话级关缝 /
  worker 取消关缝 + 反查；
  C4 消费确认（2aa681c，+3）：receipt 事件与幂等键 / 同代际重复收敛幂等 /
  task_event_exists；
  C5 轮次边界（290f15d，+3）：终态聚合报告 / 非终态不计入 / 水位推进不重放。
  再往前一版是 904（2026-12-10 mcode 吸收波 2 收口口径，全量回归实测：
  904 passed / 0 failed。相对 887 净增 17——
  new_string 对称剥离（378c29b，+3）：双侧误粘 / 精确命中路径 / 混合形态守卫；
  B4 压缩候选阶梯（016ff07，+7）：截断判定 / 取消语义 / 降级-耗尽决策矩阵 / 三档契约；
  B2 前缀窗口冻结（b92bdce，+5）：快照冻结 / 清除重规划 / 通知去重 / 会话隔离；
  B3 准入尺寸诊断（59141ce，+2）：诊断数字与来源 / 恢复动作。
  再往前一版是 887（2026-12-09 mcode 吸收波 1 卡2–4 收口口径，全量回归实测：
  887 passed / 0 failed / 2 ignored。相对 849 净增 38——A1 provider 统一重试预算
  （2bf9265，+17）：重试判定/等待头解析单测 10 + 真 HTTP 集成 7；
  A3+A8 超限归档 + 结构化续读（643f1d1，+11）：归档 8 + 归档接线 2 + 续读话术 1
  （overflow 3 例为既有改造适配、不计净增）；A5 卡2 只读段并行
  （e3ccc21，+10）：段切分 5 + 批处理 5。
  再往前一版是 849（2026-12-09 worker 轮次预算自适应收口口径，全量回归实测：
  849 passed / 0 failed / 2 ignored。相对 839 净增 10——轮次预算按卡片规模自适应
  （438aed0）：loop_chat 单测 8 + worker_tool_loop 集成 2（大卡端到端跑满 / 无卡基线不变）；
  再往前 839 = 相对 835 净增 4——T3 只读元数据登记
  （cb8baca）：5 只读判定 + 写侧判定 + fail-closed + 防漂移契约各 1；
  再往前 835 = 相对 784 净增 51——MC5a/b messages+atomic
  （f8eb6fd，+14）、T2-SEARCH grep/glob 检索核心（6e9597f，+16）、
  MC5c edit_file 主入口与 defs/dispatch 接线（2e05afd，+21）；
  再往前 784 = 相对 752 净增 32——MC4 模糊回退梯
  （bddb32d）：归一化视图 8 + 守卫 6 + 模糊梯 13 + 应用/写回风格 5；
  再往前 752 = 相对 715 净增 37：视觉走查实战修复波 +5（e33a6af）、worker 交付目录
  结构化 +14（7f02b5f）、终态 scope 重试死锁修复 +5（4797a8e）、MC2 read_file 行号
  前缀 +2（6fdb899）、MC3 edit 匹配纯函数层 +11（dd21eac 9 + 验收修复 f05009f 2）；
  T2-DEPS 依赖卡零测试。
  全量回归的跑法见 §1：迭代与单卡验收只跑定向检查，批次末统一跑全量。
  再往前一版是 715（2026-12-09 知识真值裁决 W1 波后口径：
  T1–T6 六卡净增 32——T1 迁移 1 + T2 store 6 + T3 provenance 4 +
  T4 纯函数 12（verdict 10 + provenance 2）+ T5 门面 6 + T6 RPC 3。
  同波新增 `kn_verdicts` / `kn_provenance` 两表（v29）、
  `knowledge/projection/` 纯函数层、RPC `knowledge/verdict/decide|list`。
  再往前一版是 683（2026-12-09 知识投影 claim 计数波后口径：
  core 单测 398 + 集成 7 + 2 + 5 + 4 + 4 + 2 + 2 + 1 + 5 + view 251 + doctest 2，
  另有 2 条 ignored。相对上一版 682 净增 1：
  `state/test_knowledge.rs`：快照 confirmed / total 计数往返 1。
  再往前一版是 682（2026-12-08 agent 执行统一波后口径：
  core 单测 397 + 集成 7 + 2 + 5 + 4 + 4 + 2 + 2 + 1 + 5 + view 251 + doctest 2，
  另有 2 条 ignored。相对上一版 670 净增 12：刀⑤ 活性判定 6
  （`agent/liveness.rs` 单测 5 + `worker_tool_loop` 循环输出停轮 1）、
  刀⑧ 截断续跑 1、刀⑥ 会话出身往返 1，其余 4 条来自刀①-④ 期间未单独登记的用例。
  再往前一版是 670（同日知识投影快照区 G1/G5 落地，净增 2：
  `knowledge_render/kn_time.rs`：毫秒时间戳格式化 2）。
  同波新增 JSON 场景 27（快照动作态 C）。
  再往前一版是 668（同日 worktree 收尾钩子抗性补丁净增 1：`orch_worktree_commit`
  仓库配了会失败的 pre-commit 钩子时内核记账提交仍要落地 1）。
  再往前是 667（2026-12-08 编排 worktree 隔离波收口，净增 3：
  state：isolation 落库往返与取值校验 1；worker_tool_loop：拒发起合并 1；
  `orch_worktree_commit`：真 git 上取证 + 提交 + 不合主线 1），
  此前的 2026-12-07 worktree 隔离波收口后口径为 661（core 单测 383 + 集成 7 + 2 + 5 + 4 + 4 + 2 + 2 + 1 + view 249 + doctest 2；
  v26 上下文增强波净增 9（worker prompts 3（含 pipeline 上游注入 1）+ context_guard 2 + worker cancel 2 + notify 重启补投 1 + 端点删除解绑 1），
  其中 worktree 隔离波净增 16（模块单测 15 + 真 git 集成 1），
  C16 补充波净增 7（context 回灌四路分支 5 + parse_tool 图像元数据透传 2），
  此前的 C16 净增 10（multimodal 7 + provider parts 2 + read_file 图片 1），
  浏览器扩展桥接波净增 4（mcp 配置预设 3 + apiarist.toml `[browser]` 解析 1），
  此前的 C5c 净增 3（view：deps 解析 2 + 逗号切分 1，场景 24 不新增用例数）、
  web_fetch 波净增 9（tools/web：HTML 清洗 4 + fetch 5），
  web_search 波净增 17（tools/web：provider 选择 3 + JSON 解析 3 + DDG 提取 2 + 清洗解码 2 + 格式化 2 + 参数 1 + 注册契约 1 + 缓存 3），
  D9b 净增 2（state 1 + schedule 1，v25 schedules 收件人补列），
  industry-brief 波 lib 净增 4（2026-12-07 随五条门禁全量复核确认，含此前暂红的
  `ind_pack_detail.rs` clippy lint 已绿），D9 净增 11（state 5 + 编排 2 + 集成 4），此前 C8+D6 净增 4、D5 净增 5、D8 净增 8、D7 净增 20）。
  计数以 `cargo test --workspace` 为准，**不要**用 `grep -c "#\[test\]"`——本仓还有 `#[gpui::test]`。
- **无头 UI 测试走 `crates/apiarist-view/src/ui/tests_harness/` 基座**：渲染真实 `ApiaristView`
  + 假内核（`KernelClient`），不要新写影子 `Harness`。可交互元素的 `.debug_selector()`
  必须同时登记进 `ui/test_selectors.rs` 契约表（kebab-case、只用稳定键、禁用中文文案）；
  模型可读写的 JSON 场景放 `crates/apiarist-view/tests/ui/scenarios/`，
  资产盘点用 `bash scripts/ui_test_inventory.sh --gate`。

## 4. 改动纪律

- 搬移类改动（拆文件、挪函数）必须做到**纯搬移**：用 `git show HEAD:<旧文件>` 抽函数体
  逐行比对，确认「丢失 0 / 内容变化 0」，再跑门禁。
- 批量文本转换脚本必须能处理 rustfmt 的尾随逗号与跨行调用；转换后**以编译器
  `E0061` 等报错定位漏网**，不信任脚本自述。脚本把文件改坏了就回滚重跑，不要在损坏文件上打补丁。
  ⚠️ **回滚目标必须是「跑前快照」而不是 HEAD**：本仓常年脏（多波改动不 commit），
  `git checkout --` 等于抹掉未提交成果（见 `session-tab-fix-plan-for-local-model.md` §17.3 的事故）；
  改文件前先把它抄到 `target/`，失败按快照还原。
- **等审批通道自身的超时必须严格大于内核 `permission::ask::APPROVAL_TIMEOUT_SECS`（300s）**。
  判定权在内核：客户端的 fetch / 心跳 / 轮次超时若更短，会先把仍在等待的请求渲染成假终态
  （卡片显示已判否、内核还在等）。新增任何一条覆盖审批等待的超时都要复核这个排序
  （`docs/research/agent-ux-benchmarks.md` §1.2、§5）。
- 不改 RPC 方法名 / JSON 字段 / UI 行为。
- **依赖按需要引入**（2026-12-05 用户改判，原「不引入新依赖或改动依赖版本，除非用户明确要求」
  一条作废）。缺能力就加，不为「零新增依赖」牺牲功能。引入时必须在交付说明里写清 crate 名、
  版本、用途，以及它带来的新构建面——平台相关 crate（FFI、系统对话框、 portal）要单独点出
  来并说明降级行为。不顺手升级无关依赖的版本。
- 工作分支 `git checkout -b refactor/<卡号>`，保持 `git status` 干净。

## 5. 进一步阅读

- `rust-best-practices/references/checklist.md` — 交付前逐条自查表（结论以表格附在回复末尾）
- `docs/design/refactor-tasks-for-local-model.md` — 重构任务台账、门禁豁免登记、`*Input` 包装守则
- `README.md` 的「本地模型任务派发」一节 — 内网模型端点、能力上限、派发方法
- `docs/integration/README.md` — 对外集成指南：第三方工具 / agent IDE 读取和调用
  apiarist 的统一入口（编排 RPC 时序、线协议接入、任务卡派发协议、文档与 skill 索引；
  机器可读清单 `docs/integration/manifest.json` 由 `scripts/gen_integration_manifest.py` 生成）
- worktree 隔离分**两层，互不替代**，别引错依据：
  - **开发工作流层**（在 apiarist 之外派任务卡给人 / 本地模型）：
    `docs/design/git-worktree-isolation-spec.md` + `apiarist-worktree-isolation` skill —
    worktree 落 `<repo>/.worktrees/`，编排者手工合并，禁止并发时共写主线工作区。
  - **产品运行时层**（apiarist 内核给用户的并发 agent 任务开隔离区）：
    `docs/decisions/0019-worktree-multi-agent-collaboration.md`（裁定）+
    `docs/design/worktree-collab-spec.md`（实现契约）—
    worktree 落 `<data_dir>/worktrees/<projectId>/`，合并走审批收件箱人工批准。
    两层只共享「一任务一分支一 worktree、合并是显式事件」这条原则，路径与裁定通道全部不同。
