# 编排 worker 交付目录结构化（isolation=none）

## Context

视觉走查 r1–r6 多轮派发实证：非代码类任务（isolation=none）的 worker 交付目录是
`~/.apiarist/workspaces/<session-uuid>/`——不透明 UUID，主会话无法按轮次追溯产物
（本会话就多次需要「猜」哪个 uuid 对应哪个任务）。代码类任务已有结构化路径
`<data_dir>/worktrees/<projectId>/wt-<n>`（ADR 0019）。用户裁定：非代码类任务的
交付目录改为「项目 workspace 目录下、执行时间+任务编号命名」，与 worktree 风格对齐，
`ls` 即按时间序看到每轮产物。

## 设计

目录模板：`<data_dir>/workspaces/<projectId>/<YYYYMMDD-HHMMSS>-t<NNN>-<slug>/`
（NNN 三位补零；slug 由任务标题安全化，char 截断 24，清洗后为空则省略后缀）。

- **注入点**：`orchestrator/dispatch.rs` 在 `isolation::prepare` 成功后、
  `task.kind != "command"` 且无 worktree 时分配目录并 `create_dir_all`，
  作为 `create_session` 第 4 参传入（与 worktree 分支对称，:69 处二选一）。
  `worker/loop_chat/tool_run.rs::ensure_session_dir` 懒分配兜底**不动**
  （主会话/普通会话仍用 uuid 目录）。`ExecCtx.work_dir` 不动（只服务 command cwd）。
- **编号**：项目内单调，扫 `workspaces/<pid>/` 下 `-t<数字>` 段取整数 max+1
  （仿 `worktree/naming.rs:28` 整数口径）。**占坑用 `fs::create_dir`（AlreadyExists
  即撞号重扫，上限 8 次）**，不用 `create_dir_all`（对已存在目录静默成功，同秒并发
  会让两任务共享目录且无感知）。耗尽按执行失败处理，不静默回落 uuid 目录
  （与 dispatch.rs:44 注释「回落会让没改到代码看起来像成功」同口径）。
- **时间戳**：`chrono::Local`（core 已有 chrono clock 依赖，`schedule/cron.rs` 先例，零新依赖）。
- **审计**：分配成功后 `audit::record`（projectId/taskId/path，对齐 worktree.add 审计先例）。
- **重试语义**：epoch 2 新建会话→新时间戳新编号新目录，每轮一目录即需求本身；
  失败轮目录保留部分产物供取证，不算孤儿。
- **兼容**：存量 `workspaces/<uuid>` 不动；`tools/mod.rs:93` 与 `endpoint/session.rs:123`
  的 legacy 形状保护不受影响；写边界已核实嵌套仍正确（本会话目录被
  `covers_path(target, env.working_dir)` 先行放行，兄弟轮次目录被 workspaces 根
  第一分支拒绝）；worktree 分支零改动；不动 RPC/CLI/JSON 字段。
  主会话追溯 = `ls ~/.apiarist/workspaces/<projectId>/` 时间序 + 任务卡 [交付目录] 自动显示新路径。

## 改动文件

1. **新增 `crates/apiarist-core/src/orchestrator/workspace_dir.rs`**（含 `#[cfg(test)]`，<300 行）：
   纯函数 `round_dir_name` / `slug_from_title`（去路径分隔符与控制字符、空白折叠为 `-`、
   char 截断、空则省后缀）/ `next_round_index`（整数 max+1，忽略异形名）；
   组合函数 `allocate(store, project_id, task_id, title) -> Result<PathBuf>`
   （建根 → 有界占坑循环 → audit 记录）。
2. **`orchestrator/mod.rs`**：注册 `mod workspace_dir;`。
3. **`orchestrator/dispatch.rs`**（现 282 行，逼近 300 上限）：isolation=none 且非 command
   时调 `allocate`，失败走与 prepare 失败同款终态（abort 心跳、摘 executing、fail_execution）；
   `create_session` 第 4 参改为 worktree/delivery 二选一；`.ok()` 失败分支补删已建的空目录
   （`ignore_with_log`）。**若超 300 行**：按 AGENTS §4 纯搬移把 :95-144 claim/evidence
   收尾块抽成 `orchestrator/settle.rs`（`git show HEAD:` 逐行比对后再跑门禁）。
4. **不动**：`tool_run.rs`、`prompts.rs`（[交付目录] 经 display() 自动更新）、
   `gate.rs`/`paths.rs`/`write.rs`、legacy 形状、CLI/RPC、worktree 分支。

## 测试（只增不减，基线 715）

1. `workspace_dir.rs` 单测 ~7：编号扫描（空=1、t003/t012 取整数 max、忽略异形名）、
   slug 清洗（分隔符/控制字符/空白/空/截断）、目录名格式（固定 stamp）、
   占坑循环（预置撞名目录→编号递增）、父目录创建。
2. `tools/fs/tests/write_scope.rs` +2：嵌套轮次目录写本会话放行；
   同项目兄弟轮次目录写拒绝（Denied 且不发授权请求）。
3. 新集成 `tests/orch_delivery_dir.rs`（照 `orch_worktree_commit.rs` 的 APIARIST_DATA_DIR +
   DATA_DIR_LOCK 模式，注入假 WorkerBackend）：① isolation=none llm 任务派发后
   `sessions.working_dir` 匹配 `workspaces/<pid>/…-t001-` 且目录存在；② 第二次派发得 t002；
   ③ command 任务不产生交付目录。

## 执行与验证

1. 先加载 `rust-best-practices` skill（AGENTS.md §0 强制），工作分支
   `git checkout -b refactor/worker-delivery-dir`。
2. 实现后跑五条门禁：`cargo fmt --all` → `cargo clippy --workspace --all-targets -- -D warnings`
   → `bash scripts/check_rs_lines.sh`（盯 dispatch.rs）→ `python3 scripts/unwrap_scan.py --gate`
   → `cargo test --workspace`，交付说明登记新测试基线数。
3. 实战验证：重启内核后 `apiarist orch scope new` + `task new` 派发一个小任务，
   确认 `~/.apiarist/workspaces/<pid>/` 下出现时间戳目录且任务卡 [交付目录] 指向它。
4. 不 commit（除非用户要求）；本工作区另有 6 处未提交内核修复与场景文件改动，分开对待。