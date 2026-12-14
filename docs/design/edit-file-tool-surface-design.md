# edit_file 工具面设计对照（mcode 编辑内核 × apiarist 现状 × 既有调研）

> 日期：2026-12-09 · 状态：**已裁定（2026-12-09 `USER` 采纳全部建议，见 §8；待实施）**
> 上游证据：[mcode 调研](../research/minimax-mcode-harness-analysis.md) §3.15–3.17（源码基线
> commit `8928e54`）· [文件工具调研](../research/agent-file-tool-context-injection.md)（2026-12-06，
> 其 §8.2 A4/B10/B11 即本设计的前身条目）· [ADR 0006](../decisions/0006-agent-tools-and-permission.md) ·
> [ADR 0008](../decisions/0008-tool-call-profile-strata.md) · [ADR 0013](../decisions/0013-asset-governance-baseline.md)
> 本文不重复上游调研的论证，只做三件事：把 mcode 编辑内核的**实现细节**逐条对照到
> apiarist 代码事实，合并出**可实施的设计契约**，并把剩余分歧显式登记为裁定项。

## 1. 结论先行

1. **apiarist 必须新增 `edit_file`，这是工具面的结构性缺口，不是增强项。** 现状只有
   `write_file` 整覆（[tools/mod.rs:126-137](../../crates/apiarist-core/src/tools/mod.rs#L126-L137)），
   模型改一行代码要重写整个文件：token 成本高、易丢内容、AGENTS.md 里「批量文本转换
   脚本」的事故正是这个缺口的产物。mcode 把编辑内核做成带三重护栏的独立工程，
   93 任务通过率 0.925→0.978（技术报告 §6.3）。
2. **参数契约直接采纳「唯一字符串替换」路线**：`path` + `edits[]`（`old_string`/
   `new_string`）+ `replace_all`。三方证据一致：mcode `LocalEditToolDef`、Claude Code
   `Edit`、既有调研结论 1/2（「消灭行号寻址」「唯一性 + 显式 replace_all 是通用契约，
   没有任何一家取第一个匹配静默放行」）。不采纳 SEARCH/REPLACE 块（aider 路线，对
   apiarist 的内网小模型解析负担更大）与 patch 路线（Codex `apply_patch`，锚点语义对
   32k 输出上限的小模型过重）。
3. **mcode 的三重护栏全部采纳，且都是 fail-closed 语义**——这正是小模型最需要的：
   唯一性校验（多匹配报错 + 给前 3 处行号）、保真守卫（归一化映射回原文后必须复现
   目标文本，防 ligature/配字字符被吞）、膨胀守卫（模糊匹配跨度超阈值拒改）。
4. **失败文案是第二产品**：mcode 的每条失败都带恢复动作（RELOAD_HINT 重读引导、
   多匹配给行号、行号前缀误粘自动剥离重试、replace_all 自计数回显）。apiarist 既有调研
   §4.4 的「禁止只回 failed」原则在此落地为文案矩阵（§5.4）。
5. **写路径 apiarist 可以反超 mcode**：mcode 编辑落盘是裸 `fsWriteFile`；apiarist 已有
   「覆盖前快照 + 前后 sha256」回收区（ADR 0013 D3，
   [fs/write.rs](../../crates/apiarist-core/src/tools/fs/write.rs)），补上既有调研 B11 的
   temp + fsync + rename 原子写即形成完整证据链。
6. **grep/glob 是同波必修项，但实现路线有真实分歧**（独立工具 + 新依赖 vs
   shell 回流管线），登记为裁定项 Q3（§8）。apiarist 当前无 regex/globset/walkdir 依赖。
7. **只读工具并行的收益要先过 ADR 0008 这一关**：本地部署 `radiance` 走
   `qwen3_strata` 档，该档把连续 tool 消息合并进同一块且只读 `content`、忽略
   `tool_call_id`（ADR 0008 §1 隐患 3）——并行化前必须核对档位行为，不能直接抄
   mcode 的 `executionMode: parallel`。
8. **落地规模可控**：新增 `tools/fs/edit.rs`（匹配梯 + 护栏）+ `tools/search/`
   （grep/glob，视 Q3 裁定）+ 测试；`definitions()` 已 260 行，加工具定义前先把
   定义表拆到 `tools/defs.rs`，否则破 300 行红线。

## 2. 三方对照总表

| 维度 | mcode（源码取证） | apiarist 现状（代码事实） | 既有调研结论（2026-12-06） | 本设计裁定 |
|---|---|---|---|---|
| 编辑工具 | `edit`：`edits[]` 批量 + `replace_all`，`executionMode: sequential`（`core-tools/defs.ts:93`） | **无**，只有 `write_file` 整覆 | §3.2 三路线对照；A4 建议「唯一 old_string + 显式 replace_all + read-set 指纹 + 失败给候选行」 | 采纳唯一字符串替换 + 批量 edits（§5.1） |
| 匹配策略 | 精确 `indexOf` 优先 → 归一化空间模糊（NFKC/去行尾空白/smart-quote）→ **映射回原文 span**（`edit-diff.ts:164-198`） | 无 | §3.2 各家放宽梯（Gemini exact→trim→regex→fuzzy）；Codex 四级放宽 | 采纳两级：精确 → 受控模糊（带保真/膨胀守卫），不做 regex 梯（§5.2） |
| 多匹配 | 报错 + 前 3 处行号 +「provide more context」（`edit-diff.ts:262-266`） | 无 | 结论 2：「唯一性失败要么报错给出路，要么给候选行」 | 采纳报错 + 行号候选 |
| 行号寻址 | 编辑**不用**行号；read 输出带 `N→` 前缀（对齐训练惯例，`read-postprocess.ts:14-15`） | read 输出**无行号前缀**（`fs/read.rs:62` 直接 join） | 结论 1：「消灭行号定位」；§3.1「行号\t内容前缀让模型复现 old_string」 | read 加行号前缀 + edit 配「误粘剥离重试」（§5.2/§5.4） |
| 先读后写 | **不强制**；靠描述引导 + not-found 附 RELOAD_HINT（`edit-diff.ts:232-233`） | 无编辑工具；write 有回收区快照 | 结论 3：「只有内核记住读结果指纹才可强制」；§3.4「检测到外部改动→回灌最新内容重试，不要让仲裁失败成为终态」 | 弱校验：未读不拒、但内核记 read-set 指纹，失配回灌最新内容（§5.3，Q2 裁定强弱） |
| 模糊保真 | 保真守卫：映射回原文重归一化必须复现目标，否则 fail-closed（ligature 案例，`edit-diff.ts:184-195`） | 无 | 未覆盖 | 采纳（§5.2） |
| 膨胀守卫 | 跨度 > oldText 行数 2×+3 或长度 4×+500 字符拒改（`:281-291`，阈值 follow opencode） | 无 | 未覆盖 | 采纳，阈值入常量可测（§5.2） |
| 批量 edits | 全部对**原始内容**匹配、**逆序应用**保偏移稳定（`edit.ts:312-315`）；文件级锁 `withFileMutationQueue` | 无 | 未覆盖 | 采纳逆序应用；apiarist 单写者由 write_intents/审批通道天然保证（§5.5） |
| 编码/行尾 | BOM 剥离 + 行尾归一 LF，写回还原（`edit.ts:346-353`） | write 走 UTF-8 整覆；无行尾归一逻辑 | §3.3 Codex「比较视图归一化、写回视图保留原风格」 | 采纳归一化比较 + 保留原风格写回 |
| 原子写 | 裸 `fsWriteFile`（无 temp+rename） | 回收区快照 + 前后 sha256（ADR 0013 D3）；非原子 | 结论 4：「补 temp+fsync+rename 即可反超」；B11 | 快照沿用 + 补原子写（§5.5） |
| 输入容错 | `prepareEditArguments`：edits 为 JSON 字符串时解析（Opus 4.6/GLM-5.1 实测行为）；legacy `oldText/newText` 单对兼容 | 参数缺失报「缺少 path/content」 | §4.4「参数非法返回 is_error，模型会带补全参数重试 2–3 次」 | 采纳 JSON 字符串容错；legacy 兼容**不做**（无历史包袱） |
| 授权 | 桌面 permission gate 审 `file_path` | `gate_fs` 三态（目录内免授权/目录外授权/跨会话硬拒）+ worker `audit_only` 限交付目录 | ADR 0006 U2/U3 | edit_file 与 write_file **同一条 gate_fs 路径**，零新授权语义（§5.6） |
| 检索 | `grep`/`glob` 独立工具，ripgrep 内核，三 output_mode + 分页 next_offset + 敏感文件排除；描述明令「NEVER invoke grep/rg via bash（bypass filtering and permission review）」 | **无**，靠 `run_script` shell grep | §4.2「两条路线都成立，但必须回流授权管线」；B10 | 新增；路线登记为 Q3（§5.7） |
| 输出预算 | 字节限额 + head_tail 首 45% 尾 55% + 结构化 continuation_hint（next_offset/preserve_args） | `MAX_OUTPUT=24000` 字符**硬截断即丢失**（`tools/outcome.rs:4,59-65`） | §4.3 双阈值模型；A5 | 本设计只消费 A5 的「续读游标」语义（检索/grep 分页），落盘归档是 A3 范畴（§5.7） |
| 并行 | read/grep/glob `parallel`，edit/write `sequential` | 工具批**顺序执行**（`agent/tools.rs:64`） | §4.5「read_file/list_dir/get_env/list_env 可并发；写类串行」 | 方向一致，但受 ADR 0008 档位约束（§5.8，Q4） |

## 3. mcode 编辑内核证据（实现细节）

分层：底层编辑算法在 vendored `third_party/pi-mono/packages/coding-agent/src/core/tools/`
（`edit.ts` / `edit-diff.ts`），mcode 侧 `packages/agent-tools/src/core-tools/write-edit-tools.ts`
是宿主无关包装层（文件 IO 走 `CoreToolHost` 端口），加固件在 `src/shared/`。

### 3.1 工具定义

- `LocalEditToolDef`（`core-tools/defs.ts:93`）：`name: 'edit'`、
  `executionMode: 'sequential'`、描述四条——`file_path` 绝对路径过权限门；
  「用 read 或自己成功 edit/write 的当前内容，内容不可得或可能过期才重读」；
  `old_string` 非空、**含空白缩进逐字匹配**、除 `replace_all: true` 外必须唯一否则
  失败；`replace_all: true` 替换所有出现。
- 对照 read（`defs.ts:19`，`executionMode: 'parallel'`）：2000 行上限、`N→` 行号前缀、
  截断续读协议（「仅当需要被省略文本时才按 next_offset 续读」）、
  「**不要为确认编辑成功而重读**」——编辑与读取的描述互相引用，构成闭环。

### 3.2 匹配与护栏（`edit-diff.ts`）

| 机制 | 位置 | 语义 |
|---|---|---|
| 精确匹配优先 | `fuzzyFindText` :164-198 | 先 `indexOf`；命中即止，归一化只是回退路径 |
| 归一化空间 | :28-61 | NFKC、去行尾空白、smart-quote 折叠；**比较视图归一化** |
| 映射回原文 | :164-198 | 归一化命中后换算回原文 span，**只触碰匹配区域** |
| 保真守卫 | :184-195 | 映射回原文后重新归一化必须复现目标文本，否则 fail-closed（注释案例：`"ix"` 匹配 `"ﬁx"` 会毁掉 ligature） |
| 膨胀守卫 | `isDisproportionateMatch` :281-291 | 模糊跨度 > oldText 行数 2×+3 或长度 4×+500 字符即拒改（阈值 follow opencode） |
| 唯一性 | :262-266 | `countOccurrences` > 1 报错，`findOccurrenceLineNumbers` :213 给前 3 处行号 |
| not-found | :232-233 | 错误附 `RELOAD_HINT`：「use the read tool to reload it before retrying」 |

### 3.3 写回与加固件

- **编码/行尾**（`edit.ts:346-353`）：BOM 剥离、行尾归一 LF 参与比较，写回还原原风格。
- **批量 edits**（`edit.ts:312-315`）：全部对原始内容匹配，**逆序应用**保偏移稳定；
  `withFileMutationQueue` 文件级锁串行化同文件写。
- **输入容错**（`edit.ts` `prepareEditArguments`）：`edits` 被模型发成 JSON 字符串时
  尝试解析（注释点名 Opus 4.6 / GLM-5.1 的实际行为）；legacy `oldText/newText` 单对
  自动并入 `edits[]`。
- **行号前缀剥离重试**（`shared/edit-line-number-retry.ts`）：模型把 read 输出的
  `N→` 前缀误粘进 `old_string` 时，**仅当每行都呈前缀形态**才剥前缀重试一次。
- **replace_all 折叠**（`shared/replace-all-edit.ts`）：自读文件计数替换次数，回显
  「Successfully replaced N occurrence(s)」；old_string 为空/未命中各有专属错误文案。
- **效果量化**（技术报告 §6.3）：编辑内核累计改进把 93 任务通过率 0.925→0.978；
  截断恢复引导把检索准确率 0.706→0.754。

### 3.4 检索工具（同波参照）

- `grep`（`defs.ts:176`，`parallel`）：ripgrep 内核；`output_mode` 三态
  （`files_with_matches` 默认 / `content` 带行号与 context / `count`）；`literal=true`
  关正则；`limit`+`offset` 分页、续读带 `next_offset` 且**保留全部搜索参数**；
  默认排除项目 ignore 规则与依赖/构建/缓存目录；**敏感文件（.env、keys、ssh configs）
  恒排除**，`include_ignored` 也绕不开；描述明令 NEVER 经 bash 调 grep/rg。
- `glob`（`defs.ts:225`，`parallel`）：200 路径默认上限；`sort="modified"` 最近修改
  优先（截断时保住最新文件）；同样敏感文件恒排除。

## 4. apiarist 现状证据（代码事实）

| 事实 | 位置 |
|---|---|
| 工具面 7 个常驻 + orch/web/worktree 合并；**无 edit/grep/glob** | `tools/mod.rs:111-207`（`definitions()`） |
| `read_file`：offset/limit（默认 2000 行）、**无行号前缀**、图像走图像块通道、目录内免授权/目录外 `gate_fs` | `tools/fs/read.rs:15-69`；`DEFAULT_READ_LINES=2000`（`tools/mod.rs:42`） |
| `write_file`：整覆；内容不同先快照进回收区 + 前后 sha256（ADR 0013 D3）；worker `audit_only` 硬限交付目录；目录外需授权 | `tools/fs/write.rs:24-70` |
| 输出预算：`MAX_OUTPUT=24000` 字符，超限**硬截断丢数据**，仅附「已截断」 | `tools/outcome.rs:4,59-65` |
| 授权三态 `Authz::Allowed/Denied/Cancelled` + `gate_fs` 统一入口 | `tools/fs/gate.rs`；ADR 0006 U2 |
| 工具批顺序执行 | `agent/tools.rs:64,81` |
| 契约档位 `qwen3_strata`：模板把连续 tool 消息合并进同一块、只读 `content`、忽略 `tool_call_id`（并行结果归属隐患） | `tool_profile/mod.rs`；ADR 0008 §1 |
| 无 regex / globset / walkdir / ignore 依赖 | `crates/apiarist-core/Cargo.toml`（核对无匹配） |
| 单文件 < 300 行门禁；`tools/mod.rs` 已 260 行 | AGENTS.md §3；实测行数 |

## 5. 设计契约

### 5.1 工具定义：`edit_file`

参数 schema（snake_case，与 apiarist 现有 `old_string` 惯例及 Claude Code 对齐；不采纳
mcode 的 camelCase——那是 TS 生态惯例）：

```json
{
  "type": "object",
  "properties": {
    "path":  {"type": "string",  "description": "文件路径（绝对或相对工作目录）"},
    "edits": {"type": "array",   "description": "替换列表，按文件内出现顺序无关；全部对原始内容匹配后逆序应用",
              "items": {"type": "object",
                "properties": {
                  "old_string": {"type": "string", "description": "非空；与文件逐字匹配（含空白缩进），除 replace_all 外必须唯一"},
                  "new_string": {"type": "string", "description": "替换后文本；允许为空串（删除）"}
                },
                "required": ["old_string", "new_string"]}},
    "replace_all": {"type": "boolean", "description": "true 时 old_string 的全部出现都被替换，默认 false"}
  },
  "required": ["path", "edits"]
}
```

描述文案（吸收 mcode 四条 + apiarist 授权事实）：

> 对本地文件做精确字符串替换。`path` 基于会话工作目录；目录内免授权，目录外需用户
> 授权，禁止写其他会话目录。用 `read_file` 或你自己成功的编辑/写入所得的当前内容；
> 内容不可得或可能过期才重读，**不要为确认编辑成功而重读**。`old_string` 必须非空、
> 含空白缩进逐字匹配，且除 `replace_all: true` 外必须唯一，否则编辑失败并给出候选
> 行号。覆盖前旧内容自动存入会话回收区。

**输入容错**：采纳 mcode 的「edits 发成 JSON 字符串则解析」一条（小模型实测高频
行为，成本一个 `serde_json::from_str` 分支）；**不做** legacy `oldText/newText` 兼容
（apiarist 无历史调用方）。

### 5.2 匹配梯与三重护栏

两级匹配（**不引入 regex 梯**——既有调研里 Gemini 的 regex 放宽是给大模型兜底的，
apiarist 的内网小模型生成 regex 的可靠性低，且正则误匹配比精确匹配失败更危险）：

1. **精确匹配**：`old_string` 在原始内容中 `find` 唯一命中 → 直接替换。
2. **受控模糊回退**：归一化空间（NFKC + 去行尾空白 + BOM 剥离 + CRLF→LF 比较视图）
   定位 → **换算回原文 span** → 过两道守卫才落盘：
   - **保真守卫**：span 原文重新归一化后必须复现 `old_string` 的归一化形，否则拒绝
     （fail-closed，防配字字符/全角标点被静默吞改）。
   - **膨胀守卫**：span 行数 > `old_string` 行数×2+3，或字符长度 > ×4+500，拒绝
     （阈值照 mcode/opencode，入具名常量便于测试与调参）。

比较视图归一化、**写回视图保留原风格**（BOM 与行尾风格按原文件还原，Codex 做法）。

**行号前缀剥离重试**：read 输出将加 `N→` 前缀（见 §5.9），模型误把前缀粘进
`old_string` 是高频错误；采纳 mcode 策略——精确与模糊都未命中、且 `old_string`
**每行**都呈 `^\d+→` 形态时，剥前缀重试一次，成功则在结果里如实说明「已忽略行号
前缀匹配」。只重试一次，避免放大错误。

**批量 edits**：全部 edit 先对**原始内容**逐一匹配（任一失败则整次拒绝、不落盘、
错误指明第几条失败），全部通过后按原位置**逆序应用**保偏移稳定。apiarist 无
`withFileMutationQueue` 的需求：同文件并发写已由 write_intents 单写者 + 审批通道
串行化（ADR 0013），不必再加工具层锁。

### 5.3 先读后写与并发冲突

三方做法对照后取**弱校验 + 指纹回灌**（介于 mcode 的纯引导与 Gemini CLI 的强乐观锁
之间，且符合既有调研「不要让仲裁失败成为终态」）：

- 内核维护**会话级 read-set**：`read_file` 成功返回时记下 `(path, 内容 sha256)`；
  `edit_file` 执行前若该 path 不在 read-set 或磁盘 sha256 与记录不符——
  **不拒绝**，而是照常执行精确/模糊匹配，但在结果尾部如实附
  「文件在本会话读取后有过改动，已基于最新内容匹配」。
- 匹配全部失败且磁盘内容与 read-set 记录不符时，错误文案升级为「文件已变化，
  请重新 read_file 后再编辑」并**回灌最新内容摘要**（Gemini CLI 做法），不让模型
  拿着过期上下文盲重试。
- read-set 存内存（会话生命周期内有效），**不落库**——它是投影辅助不是权威状态，
  与「内核唯一权威」不冲突；重启后 read-set 为空，退化为纯引导模式。
- 与 write_intents 的关系：edit_file 复用 write_file 的同一条授权/仲裁路径
  （§5.6），read-set 不新增任何写仲裁语义。

### 5.4 失败文案协议（可行动文案矩阵）

每条失败都必须给「下一步动作」（既有调研 §4.4 原则的落地）：

| 失败场景 | 文案要素 | 参照 |
|---|---|---|
| `old_string` 为空 | 「old_string 不能为空；如需删除内容，请用包含上下文的多行 old_string」 | mcode replace-all :57 |
| 未命中 | 「未找到匹配。先用 read_file 重读该文件再重试（编辑不会隐式刷新你的上下文）」+ 附当前文件 sha256 与行数 | mcode RELOAD_HINT :232 |
| 多匹配 | 「找到 N 处匹配，必须唯一。候选行号：L12、L48、L103（前 3 处）。请扩上下文使其唯一，或显式 replace_all」 | mcode :262-266 |
| 膨胀守卫拦截 | 「模糊匹配跨度过大（N 行 vs 期望 ≤M 行），已拒绝以免误改。请提供更精确的 old_string」 | mcode :281 |
| 保真守卫拦截 | 「匹配区域含无法保真还原的字符（归一化后不可复现），已拒绝。请用文件中的原文片段」 | mcode :184 |
| 批量中某条失败 | 「第 2/3 条替换失败（原因同上）；**整次未落盘**，修正后重发全部」——apiarist 语义是整次原子，与 aider「部分成功+定向重试」不同，文案必须说清 | 本设计决定 |
| 文件已变化 | 「文件在读取后有改动，已基于最新内容匹配；若仍失败请重读」+ 回灌摘要 | Gemini CLI |
| 跨会话目录 | 沿用 write_file 现有硬拒文案（不进确认流程） | ADR 0006 U2 |
| 非 UTF-8 文件 | 「文件不是合法 UTF-8，编辑工具拒绝处理；请用 run_script 或转码后重试」 | 既有调研 §3.1 编码守门 |

文案统一走 `ToolOutcome::err`（`ok: false`），不引入新错误通道——RPC 字段零变化。

### 5.5 写路径：快照、原子写、审计

复用 write_file 已裁定的证据链，补齐原子性（既有调研 B11/结论 4「可反超 mcode」）：

1. **匹配与校验全通过后**才进入写路径（整次原子：任一 edit 失败零落盘）。
2. 覆盖前旧内容快照进会话回收区 + 前后 sha256（**现有 `archive_before_overwrite`
   直接复用**，ADR 0013 D3；内容相同不产生快照的既有行为保留）。
3. 落盘改**同目录 temp + fsync + rename + 目录 fsync**——mcode 是裸
   `fsWriteFile`，apiarist 补上这一步即超过主流实现（Codex 亲口承认截断+ENOSPC 会失真、
   Goose/aider 裸写）。
4. 审计走现有 `audit_path(env, "edit", ...)` 通道，事件名 `edit_file`，与
   `write`/`overwrite_snapshot` 并列；worker 执行态沿用 `orch.worker.tool` 审计。
5. 结果文案带 diff 摘要（改了几处、替换计数），mcode replace_all 的
   「Successfully replaced N occurrence(s)」自计数语义一并吸收——计数由内核做，
   不信模型自述。

### 5.6 授权与 worker 作用域

**零新授权语义**：edit_file 与 write_file 走同一条 `gate_fs(env, cancel_rx, &target,
true /*写*/, false)`——目录内免授权、目录外用户授权（分级记忆按 ADR 0006 U4）、
跨会话目录硬拒、worker `audit_only` 硬限交付目录。符号链接解析与盘符根保护沿用
现有 `gate_path`/`resolve`。审批等待超时排序不变（仍受 `APPROVAL_TIMEOUT_SECS=300`
约束，本设计不新增任何覆盖审批等待的超时）。

### 5.7 grep / glob 检索工具

mcode 的批评点值得整段吸收：经 bash 调 grep 会「bypass filtering and permission
review」。apiarist 现状检索全靠 `run_script`，三个具体损失：输出无分页语义（24000 字符
硬截断）、敏感文件无排除（.env 可被 grep 全文打出来）、ignore 规则无默认（target/
node_modules 全量扫）。

两条路线（既有调研 §4.2 已论证都成立，关键在「回流管线」）：

| | 路线 A：内核独立工具 | 路线 B：shell 内嵌回流 |
|---|---|---|
| 实现 | 新增 `tools/search/`，纯 Rust 实现（需 regex + globset + ignore/walkdir 依赖，按 AGENTS.md 登记 crate/版本/用途） | 封装 `run_script`：内核拼 ripgrep/grep 命令、解析输出、施加排除与分页；exit code 白名单（grep 退 1 = 无匹配，既有调研 A5） |
| 小模型可靠性 | **高**：模型只填结构化参数，不拼 shell | 低：内网小模型拼 `grep -rn --include` 转义易错 |
| 敏感文件排除 / ignore 默认 | 内核强制，绕不开 | 依赖命令模板纪律，模型可绕 |
| 输出预算 | 内核直接控制 next_offset 分页 | 需解析 shell 输出再截断，head_tail 语义难保 |
| 依赖成本 | 3 个 crate（regex/globset/ignore，均为纯 Rust 无 FFI） | 依赖系统有 grep/rg（Linux 桌面成立） |
| 与 run_script 授权关系 | 检索免授权（只读，同 read_file 目录内语义）+ 目录外走 gate_fs | 每次执行过 run_script 授权（记忆后免问） |

**建议路线 A**，理由按权重：apiarist 主力是内网小模型（拼 shell 不可靠是实证痛点）、
敏感文件排除必须是内核强制而非描述纪律、分页语义在路线 B 下无法干净实现。依赖面：
regex/globset/ignore 均无 unsafe、无平台 FFI、无构建脚本风险，属最低风险引入档；
交付说明按仓规登记。**若用户裁定不引依赖，降级为路线 B 且必须补 exit code 白名单
与敏感路径黑名单**——两条路线不得混做。

工具语义契约（两路线通用，吸收 mcode）：

- `grep`：`pattern`（默认正则，`literal` 开关）+ `path` + `glob` 过滤 +
  `output_mode`（files_with_matches 默认 / content 带行号 / count）+ `limit`/`offset`
  分页；续读返回 `next_offset` 且**必须保留全部搜索参数**（mcode 文案原义）。
- `glob`：`pattern` + `path` + `sort`（none/modified）+ `limit`/`offset`；
  截断时 modified 排序保住最新文件。
- 默认排除：项目 ignore 规则（.gitignore）+ 依赖/构建/缓存目录 + **敏感文件恒排除**
  （.env、私钥、ssh 配置——与 apiarist `redact.rs` 的敏感清单对齐）；`include_ignored`
  需窄路径且敏感排除仍生效。
- 越界 offset 返回「此处没有条目」而非空结果（既有调研 §3.1：否则模型误判全局无匹配）。
- 授权：只读语义，目录内免授权、目录外走 gate_fs 读档（与 read_file 一致）。
- 描述反模式引导照抄 mcode 语气：「ALWAYS 用本工具做内容检索——不要经 run_script
  调 grep/rg（会绕过过滤、分页与敏感文件排除）」。

### 5.8 并行执行与 ADR 0008 约束

mcode 的 `executionMode`（read/grep/glob parallel、edit/write sequential）与既有调研
§4.5 判据一致。但 apiarist 落地前必须核对 `tool_profile`：本地部署 `radiance` 走
`qwen3_strata` 档，该档的已知隐患就是「并行工具结果无法归属」（模板合并连续 tool
消息、只读 content、忽略 tool_call_id，ADR 0008 §1）。因此：

- 波次 1 **先不做并行**（维持 `agent/tools.rs` 顺序执行），edit_file/grep/glob 按
  串行接入——功能正确性优先。
- 并行化（调研 A5）单独立项，前置条件是核对 `qwen3_strata` 档对多 tool 消息的
  归属处理已有方案；`generic` 档端点可先行。
- 本设计把「只读性」作为工具定义的元数据先登记（read/grep/glob/list_dir/get_env =
  只读；edit/write/run_script = 写），为后续并行与 PTC 式批处理留接口，但波次 1
  不消费它。

### 5.9 read_file 配套改动（本设计的必要前置）

编辑工具的可用的前提是模型能**逐字复现**文件内容：

1. read 输出加 `N→` 行号前缀（对齐前沿模型训练惯例；mcode `read-postprocess.ts:14-15`
   与既有调研 §3.1 同结论）。前缀只进**工具结果文本**，不进任何存储/审计字段。
2. 现有「共 N 行，显示第 X–Y 行」尾注保留，续读语义与 grep 的 next_offset 对齐。
3. read-set 指纹在 read_file 成功路径登记（§5.3）。
4. 图像/PDF 通道不变（多模态路径与文本前缀无交集）。
5. **行为变更评估**：行号前缀改变工具结果文本 → 影响历史会话重放视图与 UI 测试
   场景断言；`crates/apiarist-view/tests/ui/scenarios/` 中断言 read_file 输出的场景需
   同步更新（场景只增不减纪律下以新场景覆盖新格式）。

## 6. 落地要点

### 6.1 文件组织（300 行红线约束）

```
crates/apiarist-core/src/tools/
├── mod.rs            # 现状 260 行：先把 definitions() 拆出到 defs.rs（纯搬移），再注册新工具
├── defs.rs           # 新增：工具定义表（read_file/edit_file/grep/glob/...），描述文案集中地
├── fs/
│   ├── edit.rs       # 新增：匹配梯 + 三重护栏 + 逆序应用 + 写路径（预计 ~250 行，超限则拆
│   │                 #   fs/edit/{mod.rs,match.rs,guard.rs}，按职责不按大小）
│   ├── read.rs       # 改动：行号前缀 + read-set 登记
│   └── write.rs      # 改动：原子写（temp+fsync+rename）抽公共 helper 供 edit 复用
└── search/           # 新增（路线 A 时）：grep.rs / glob.rs / ignore_rules.rs
```

- 匹配/护栏是**纯函数**（输入 old/new/原文 → 输出匹配结果或拒绝原因），单独放
  `fs/edit/match.rs` 级别的可测单元，不碰 IO——对齐仓内「纯函数层 + 门面」惯例
  （knowledge/projection 同构）。
- 错误文案矩阵（§5.4）集中在一个 `fs/edit/messages.rs` 或纯函数内，中文面向用户。
- 新代码零 `unwrap`/`expect`/`unsafe`；次要失败用 `.ignore_with_log`。

### 6.2 依赖（仅路线 A）

`regex`、`globset`、`ignore` 三个纯 Rust crate（均无 FFI/平台面/构建脚本），
交付说明按 AGENTS.md 登记 crate 名、版本、用途、新构建面。路线 B 零新依赖。

### 6.3 测试计划（基线 715 只增不减）

edit_file（`tools/fs/tests/` 或独立 `tests/`）：

- 精确唯一命中 / 多匹配报错含行号 / 未命中附重读引导 / 空 old_string
- 模糊命中（CRLF、行尾空白、smart-quote、BOM）且写回保留原风格
- 保真守卫（配字字符场景）/ 膨胀守卫（跨度阈值两侧）
- 行号前缀误粘剥离重试（每行都是前缀才重试；混合形态不重试）
- 批量 edits：全部对原始内容匹配、逆序应用、任一失败整次零落盘
- replace_all 自计数回显；new_string 为空串 = 删除
- 非 UTF-8 拒绝；跨会话目录硬拒；worker audit_only 越界拒绝
- 回收区快照 + 前后 sha256 + 原子写（temp 残留清理）
- read-set：未读不拒但附提示；磁盘变化后回灌摘要

grep/glob：分页 next_offset 保留参数 / 越界 offset 显式文案 / 敏感文件恒排除 /
ignore 默认 / output_mode 三态 / literal 开关 / sort=modified。

集成：`run_turn` 全链路（模型经 edit_file 改文件 → 回收区快照 → 审计事件 →
视图投影）；UI 场景若涉及工具卡片展示新工具名，登记 `test_selectors.rs`
（kebab-case 稳定键，禁中文文案）。

### 6.4 门禁

五条门禁 + `pattern_scan.py --gate` 全绿（提交时由 pre-commit 强制）；单卡验收只跑
定向检查（如 `cargo test -p apiarist-core --lib tools::fs::edit`），`cargo test --workspace`
全量回归在批次最后一个任务结束后统一跑一次（2026-12-09 裁定，AGENTS.md §1）；基线只增；
纯搬移（definitions 拆分）按 AGENTS.md §4 用 `git show HEAD:` 逐行比对「丢失 0 /
变化 0」，回滚目标是跑前快照不是 HEAD。

## 7. 与既有调研文档的关系

本文是 [agent-file-tool-context-injection.md](../research/agent-file-tool-context-injection.md)
§8.2 **A4（编辑工具）与 B10（检索回流）两条目的深化**，不与其冲突：

- A4 建议的「唯一 old_string + 显式 replace_all + read-set 指纹 + 失败给候选行」
  全部被本设计吸收并细化到实现契约（§5.1–5.4）；「read-set 指纹」从建议落为
  弱校验 + 回灌方案（§5.3）。
- A4 未覆盖的 mcode 新证据：三重护栏中的**保真守卫与膨胀守卫**、行号前缀剥离
  重试、批量 edits 逆序应用、输入 JSON 字符串容错、replace_all 自计数——本设计
  增量吸收（§3.2–3.3）。
- B10 的「回流管线」原则在本文具化为路线 A/B 对照（§5.7），并给出建议。
- 既有调研结论 4/B11 的原子写在本文落为 §5.5 第 3 条。
- 两份文档的 UNKNOWN 清单继续有效：本文新增的未核实项见 §8 表尾。

## 8. 裁定记录（Q1–Q6，`USER`，2026-12-09：全部按建议采纳）

| # | 问题 | 裁定结果 |
|---|---|---|
| Q1 | 模糊回退梯的采纳程度 | **采纳**：两级（精确→受控模糊+保真/膨胀双守卫），**不做 regex 梯**；护栏代码保留，回退路径留配置开关 |
| Q2 | 先读后写强弱 | **采纳**：弱校验 + read-set 指纹（内存态）+ 磁盘失配回灌最新内容，不拒绝 |
| Q3 | grep/glob 实现路线 | **采纳**：路线 A——内核独立工具 + regex/globset/ignore 三个纯 Rust 依赖（交付说明按仓规登记）；敏感文件排除内核强制 |
| Q4 | 只读工具并行时机 | **采纳**：波次 1 串行、只登记只读性元数据；并行化待 `qwen3_strata` 档归属方案核对后单独立项 |
| Q5 | 批量 edits 的原子性语义 | **采纳**：整次原子（任一失败零落盘）；小模型批量失败率实测偏高再议 aider 式定向重试 |
| Q6 | read_file 行号前缀行为变更 | **采纳**：与 Q1–Q5 同批裁定；落地时先跑全量 UI 场景盘点，历史重放与场景断言同步更新 |

裁定已同步至 [ADR 0006](../decisions/0006-agent-tools-and-permission.md) §5 增补节（A1–A6）。

未核实项（不得凭印象实现）：mcode 膨胀守卫阈值「follow opencode」的 opencode 原始
出处未溯源；mcode read 的 2000 行上限与 apiarist `DEFAULT_READ_LINES=2000` 是否同因
未知（数值巧合，不构成互证）。

## 9. 证据索引

**mcode（源码基线 commit `8928e54`，2026-12-08 浅克隆）**：
`third_party/pi-mono/packages/coding-agent/src/core/tools/edit.ts`（批量/逆序/编码 :312-353、
输入容错 :102-125）、`edit-diff.ts`（匹配梯 :164-198、归一化 :28-61、保真 :184-195、
唯一性 :213-266、膨胀 :281-291、RELOAD_HINT :232）、
`packages/agent-tools/src/core-tools/defs.ts`（read :19 / edit :93 / grep :176 / glob :225）、
`core-tools/write-edit-tools.ts`（宿主包装）、`shared/edit-line-number-retry.ts`、
`shared/replace-all-edit.ts`、`desktop/output-limit.ts`（head_tail/continuation_hint）、
技术报告 §6.3（93 任务 0.925→0.978、检索 0.706→0.754）。

**apiarist**：`crates/apiarist-core/src/tools/mod.rs:42,111-207`、`tools/fs/{read,write,gate,archive}.rs`、
`tools/outcome.rs:4,59-65`、`agent/tools.rs:64,81`、`tool_profile/mod.rs`、
`crates/apiarist-core/Cargo.toml`（依赖核对）。

**仓内文档**：[ADR 0006](../decisions/0006-agent-tools-and-permission.md)（U2/U3/U4 授权）、
[ADR 0008](../decisions/0008-tool-call-profile-strata.md)（qwen3_strata 并行归属隐患）、
[ADR 0013](../decisions/0013-asset-governance-baseline.md) D3（覆盖快照）、
[文件工具调研](../research/agent-file-tool-context-injection.md)（结论 1–4、§3.2–3.4、§4.2–4.5、§8.2 A4/B10/B11）、
[mcode 调研](../research/minimax-mcode-harness-analysis.md)（§3.15–3.17）。
