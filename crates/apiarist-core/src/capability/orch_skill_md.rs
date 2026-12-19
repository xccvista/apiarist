//! 内置编排 skill 的 SKILL.md 全文与版本号。
//!
//! 单独成片的原因：这份正文本身就有 90 多行，和落盘 / 版本比较的逻辑挤在一个文件里
//! 会把 300 行门禁吃光——改一个字都要动门禁豁免。正文是**内容**，这里是**机制**。
//!
//! `## 摘要` 段会被提取进 system prompt 常驻注入；改这段即改模型每轮看到的提示。
//! 完整裁定与实测依据在 `docs/design/orch-task-granularity-spec.md`。

/// 版本号（内置资产随内核发布）。
pub const ORCH_SKILL_VERSION: &str = "1.6.0";

/// SKILL.md 全文：仓库内的真相源，首次启动写入 data_dir（之后以文件为准，用户可改）。
pub const ORCH_SKILL_MD: &str = r#"# 编排（orchestration）

## 摘要
你拥有编排工具（orch_create / orch_status / orch_cancel）。当用户目标能拆成多个可独立执行的子任务时，用 orch_create 创建编排交给调度器并行或串行执行；子任务到终态后会话会自动收到进度通知，也可用 orch_status 主动查询。子任务有三种执行方式：kind=llm（模型补全，默认）、kind=command（直接执行 shell 命令/工具，如 curl 下载文件）与 kind=human（需要用户拍板的决策节点：ask 给问题、选项与各选项的后续任务，用户作答后自动在下游派生），执行模型可按子任务指定。编排不替代你的分析：先拆分、再创建，一个子任务只承载一个边界清晰的目标。

## 何时编排
- 目标复杂，能明确拆成 2–5 个相互独立（或依赖很短）的子目标。
- 每个子任务都能独立完成，且结果可验证。
- 用户明确要求并行 / 串行，或任务明显大到一次做不完。

## 何时不编排
- 单一简单操作（读文件、跑命令、回答问题）——直接做。
- 子任务强顺序依赖、必须串行——用 update_plan 维护清单即可。
- 会话未绑定项目或项目已归档——orch_create 会被拒绝。

## 如何拆分
1. 先用 update_plan 列出完整计划，让用户看到全貌。
2. 调 orch_create：name 概括目标，tasks 是各子目标（一句话，含验收标准）。
3. 选 mode：fanout=扇出并行、pipeline=串行流水、copilot=主副驾、custom=自定义；选 joinSemantics：all / any / quorum。
4. 创建后调度器自动派发；子任务到终态时本会话会收到进度通知。

## 参数边界
- maxTasks / concurrency：1–5；tasks 条数上限 5。
- budgetMs：5000–60000（单任务进度预算，默认 18000）。
- mode：fanout / pipeline / copilot / custom；joinSemantics：all / any / quorum。

## 子任务执行方式与模型
- tasks 每项可以是字符串（只有标题，默认 kind=llm），或对象 {"title", "kind", "command", "model", "role", "deps", "ask"}。
- kind=llm：模型补全，产出可核对的交付正文；model 可指定执行模型，未指定时按「角色绑定模型 → 父会话模型 → 默认端点首个模型」解析（见角色绑定节）。
- kind=command：直接执行 shell 命令 / 工具（如 curl -fsSL -o out.bin <url>），command 必填、在项目根目录执行。
- kind=human：人工决策节点（单编排最多 2 个）。ask 必填：question（决策问题）、options（选项文案）、branches（选项文案 → 后续任务模板数组，作答后物化为新子任务）；可选 multi（多选）、default_choice + human_timeout_ms（到点按默认选项放行派生；未配则一直等，不判失败）。
- 决策节点到 ready 后进入「待用户」（awaiting_input）：问题卡冒泡到收件箱与本会话，调度器不派 worker，其余并行分支照常执行；用户作答（或超时放行）后在决策节点下游派生后续节点，已执行节点不变。
- 命令结果被抽象为：退出码 + 耗时 + 输出头尾摘录 + 字节数；全量输出不会整体入库或进事件。
- 命令退出码非零或超时（上限 600s）时子任务记为失败，结果摘要里带命令与原因摘录。
- 命令子任务免交互确认，但每次执行都写审计（orch.command），用户可在审计里追溯。

## 任务粒度（拆多大才算一张卡）
- 一张卡的活应当**恰好一次输出能写完**。单次输出预算是 32K token；写 120 行 Rust 实测就吃掉 28K（其中 94% 是思考），所以「一个函数」已经接近上限，「一个模块」几乎一定超。
- 一卡一目标，只碰一个文件。要改三个文件就是三张卡，用 deps 串起来。
- 任务说明里**内联**worker 需要的上下文（相关代码片段、接口约定、验收标准），不要写「先读 docs/x.md 再动手」——让它去读大文件既烧预算又读不全。
- 别让 worker 自己去读它交付不了的输入。你（主会话）已经知道的东西，写进任务说明比让它自己找便宜得多。
- 判断标准：如果你没法在一张卡里说清「做到什么程度算完成」，这张卡就该再拆。
- worker 被输出预算截断时内核会替它说一声「继续」，最多三十次；上限放宽是因为委派任务经常撞限额失败，但**卡太大仍是首要失败原因**——写不完就拆得更细，别指望靠续跑次数堆出一张巨型卡。

## 进度与回调
- 子任务到终态（verified / failed / cancelled）或编排收敛（done / failed）时，内核会把进度写进本会话，你在下一轮即可读到。
- 主动查询进度用 orch_status；带 scopeId 可看子任务明细。
- 调整计划用 orch_cancel：取消单个子任务，或停止整个编排。

## 依赖图与模式边
- mode 决定边语义：fanout 扇出并行，不生成边；pipeline 串行流水，按声明顺序自动成链；copilot 主副驾，副任务无依赖；custom 自定义，靠 tasks[].deps 声明显式边。
- deps 是非负整数下标数组（0 起），引用本组内其他任务的位置；写标题字符串会被内核以契约错误拒绝。
- deps 成环或越界、自引用会在创建期被拒绝，并返回中文报错。
- 调度按依赖门控：上游未到终态时，下游保持 pending，不派发。
- 上游失败或跳过时，依赖传递不可达的下游会在同一事务置 skipped；skipped 是终态，计入收敛判定。
- orch_create 的 tasks[].deps 示例：
```json
{
  "name": "改写官网",
  "mode": "custom",
  "tasks": [
    {"title": "收集素材"},
    {"title": "写初稿", "deps": [0]},
    {"title": "排版发布", "deps": [1]}
  ]
}
```

## 角色绑定
- tasks[] 项可带可选字段 role，值为角色绑定键。
- 内置四档：research 调研、implement 实现、review 审查、refactor 重构。
- 用户可在设置 orch.roleBindings 里改每档的执行模型与角色 prompt。
- worker 解析链：任务指定模型 → 角色绑定模型 → 会话模型 → 默认端点首个模型（显式 model 优先于角色绑定；未指定 model 时角色绑定可生效）。
- 绑定里写了不存在的模型名时告警回落，不报错。
- 角色命中时，角色 prompt 注入 worker 首条消息（「角色要求：…」）。

## worker 审计与通知边界
- worker 会话的工具调用不经主会话审批门，免确认，但每次调用都写审计事件 orch.worker.tool。
- command 子任务执行写审计 orch.command，用户可在审计中心追溯。
- 进度通知是拉模式，不是推送：内核把进度写进父会话消息流，会话下一轮才读到。
- 只在子任务终态（verified / failed / cancelled / skipped）或编排收敛（done / failed）时写，不报每次状态变化。
- 摘要给计数（含跳过 / 待启动）与最多 3 条终态明细（标题 + 中文状态）。
- 编排没有父会话就不通知，只能 orch_status 自查。
- 内核重启后按已有终态建基线，不回补旧通知。
<!-- apiarist-orch-skill: 1.6.0 -->
"#;
