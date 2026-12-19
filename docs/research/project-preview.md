# V2-01 本地预览验收

依据 [ADR 0030](../decisions/0030-project-preview.md) 与 [P4–P8 清单](project-intake-baseline.md)。本卡验证发布之前的读取和复核。

| 用例 | 操作和预期 |
|---|---|
| P4 | 只指定文档与代码，另放非法编码的未选测试与 Git 文件。预览仅列两项，二次选择仅复核文档，未选代码改变不影响结果。 |
| P4 边界 | 拒绝空范围、重复、越界、链接、保留目录、超限和非文本。恰好达到限制可读。不执行脚本或输出正文。 |
| P7 | 同长度改写、撤回授权、删除来源、伪造或重复索引均拒绝。 |
| P8 | 空选择或关闭输入后退出，再进重新读取。比较目录快照，隔离数据根不得出现。 |

## 复验方法与结论

执行 `cargo test -p apiarist-core --lib --offline project_preview`，再执行 `cargo build -p apiarist-cli --offline` 和 `python scripts/project_preview.py`。手工可在仓库根目录执行 `target/debug/apiarist.exe project preview --root . README.md CONTRIBUTING.md`，输入 1 只复核首项，直接回车丢弃。命令行参数及终端输出可能被终端记录，避免敏感路径。

- [内核](../../crates/apiarist-core/src/project_preview/mod.rs)限制 1–32 项，每项最多 1 MiB UTF-8 文本。保留相对路径、字节数、行数和 SHA-256，不留正文。只接收显式文件列表，不枚举目录。二次选择消耗原预览，重新检查授权、路径及内容。9 过、0 失败、0 忽略；补测后 13 过（Windows）。
- [真实 CLI](../../crates/apiarist-cli/src/commands/project.rs) 在连接内核之前分流。Windows 合成夹具通过上述脚本，覆盖 P4 子集、P8 回车和 EOF、重进、Git 路径、目录联接及选择前同长度改写被拒。对比目录内容和隔离数据根，未发现持久写入。未选文件的非法编码未导致失败，结合代码检查确认按清单打开。未做系统调用跟踪。CLI 的复核回调仅复述本次参数清单，代码已注明 CLI 无独立动态权限来源。
- apiarist 空项目单卡校对已 verified，模型与任务内容经核对一致（忽略行尾空白）。采纳分析与采纳分离、取消和复核反例。摘录未规定首项启动后一定禁止返回，不据此增设限制。校对没有接触项目文件或独立审查代码。
- 2026-12-18 追加两张本地模型校对卡（独立空项目、并发 1、终态均 verified）：首卡逐条判定尾随点/空格、空段、Windows 设备名、根目录为联接、`cfg(windows)` 范围及祖先目录含 `.apiarist` 或 `.git` 即整体拒绝；复核与源码逐条一致，末项属保守设计未改。次卡由另一模型反审新增断言，指出重解析点用例混合两个事实、设备名用例混入放行断言；采纳后拆成 4 个定向用例并复跑 13 过。祖先保留目录拒绝与其他系统路径未测。
- P7 只验证文件变化与内核授权回调。CLI 用原文件清单与实际重新打开检查，未接入动态项目权限。路径逐级检查可拒绝静态链接，无法保证检查到打开之间父目录不被并发替换。未处理硬链接别名，未测试其他系统。暂限用户信任的本机目录，不开放远程读取。
- 原生工作台接入（2026-12-18）：行业页项目实例页签新增「接入已有项目（只读预览）」面板（`crates/apiarist-view/src/ui/app/project_preview/`），根目录输入带原生目录选择，文件清单每行一个相对路径。「开始只读分析」在后台线程调用内核 `project_preview`，分析完成后默认全选并逐项显示路径、字节数与行数，点行切换勾选后点「复核所选」，未勾选的来源不送入 `recheck`。分析范围与采纳范围分两步确认；原生路径不调用内核 RPC，不登记项目、不发布知识。跳过、再次分析、切换行业页签、离开行业页或切换项目都会自增代号并丢弃当前预览，分析或复核的迟到回包对不上代号即被忽略（`PreviewFlow::ticket/accepts`）。复核授权回调仍为 `|_, _| true`，代码注明当前授权范围就是勾选项、接入项目级来源权限后再收紧。`ind-preview-*` 选择器沿用 `ind-` 动态前缀，未新增场景文件。
- 原生验收：`cargo test -p apiarist-view --bin apiarist-view --offline project_preview` 13 过、0 失败、0 忽略（5 个状态机单测与 8 个无头 UI 用例，覆盖显式文件采纳、空勾选保留 Ready、跳过、项目切换、离开页面、迟到分析/复核回包被忽略与非法路径提示）。视图二进制全量实跑 341 过、0 失败、1 忽略（含场景运行与工作台用例）。
- 2026-12-18 追加两张本地模型校对卡（独立空项目、并发 1、终态均 verified）：首卡逐行核对状态机 8 个检查点，全部成立；次卡由另一模型反审候选测试，指出纯状态机用例未覆盖「Ready 但勾选为空」与「reset 后迟到分析回包被忽略」两个缺口。已补 `empty_selection_is_not_taken_for_recheck` 与 `stale_analysis_result_is_ignored_after_reset`，并补断言原生预览过程不触发 `project/create`、`project/select`。次卡因材料未含渲染与内核源码，对 6 条 UI 集成用例只判到「证据不足」，已由本地实跑补证。原生复核仍无独立动态权限来源；未验证真实桌面窗口内的鼠标交互与路径选择对话框。
- 下一步（P5–P7 内核已补，见下节）：原生工作台与 CLI 接入历史勾选、仅留待复核、保存当前知识和发布结果；当前仅统计文本，未提取知识、保存历史或发布，不能据此判定整条流程通过。

## P5–P7 待复核保留与首次发布（2026-12-18 内核）

依据 [ADR 0031](../decisions/0031-project-intake.md)。本轮只在核心层补齐接口、存储与验收，不改原生工作台和 CLI 入口。

| 用例 | 操作和预期 |
|---|---|
| P5 | 仅选 Git 历史的预览与 `retain_history` 只写项目待复核记录，不建需求、树、当前版或指针，不写当前来源；同提交重复保留幂等，改写提交或撤权即拒绝。 |
| P6 | 混选当前文件与历史后确认：只发布当前来源节点与缺口一次；快速与完整入口共用专用需求和树，重复确认返回原发布 ID；历史不进入发布目录，提供方实际收到的请求不含历史标记。 |
| P7 | 预览后同长度改写或撤权在写入需求前拒绝；暂存期改写文件或 Git 历史在提交事务前拒绝，不切换指针；并发确认只一个胜出；文件修改或删除后旧版有效目录剔除该来源并保留缺口，重新分析发布新摘要版本。 |

### 复验方法与结论

执行：

```text
cargo test -p apiarist-core --lib --offline project_intake
cargo test -p apiarist-core --lib --offline delivery::intake
cargo test -p apiarist-core --lib --offline knowledge::tests::tree
```

- 新增 [project_intake](../../crates/apiarist-core/src/project_intake/mod.rs)：`retain_history` 先经预览复核权限与当前历史，再按项目、提交和说明摘要幂等写入 `kn_project_history`；`confirm` 只接受当前文件，先复核所选文件与历史，按路径排序建立专用需求“项目现状”的根节点、文件节点、来源摘要与无卡观察候选，采纳后进入缺口，再调用现有发布层。v41 迁移新增 `kn_project_intake`、`kn_project_sources`、`kn_project_history`，不存正文；`Catalog` 增加带 serde 默认值的 `materials`（路径、摘要、字节、行数）并在发布文件与有效目录读取时复核。历史从不进入树或发布目录，模型投递仍只组装显式授权句子。发布层增加最终事务内的来源/历史复检；`effective` 对改写或删除的来源剔除 `materials` 并保留节点缺口。
- 验收结果：`project_intake` 18 过（历史 5、发布与兼容 6、暂存与并发 7），另有 1 条真实 `run_turn` → HTTP → 本地 SSE 测试验证提供方实际收到的请求不含历史标记（合计 19 过、0 失败）；知识树既有 53 过、0 失败。本轮文件 `rustfmt --check` 与受影响代码 Clippy 通过（同工作区并发未跟踪的 `agent_service` 文件在验证期间出现两处 Clippy 告警及测试模块编译错误，严格 `-D warnings` 全包门禁暂未全绿）；本轮文件均小于 300 行，文档检查与生产 panic 扫描通过。未复跑 workspace 全量回归、性能门禁与视图全量测试。
- 本地模型编排（隔离空项目，并发 1，终态均 verified）：实现审查卡（`qwen4-35b-a3b-iq8r`）逐条核对 A1–A8，指出 `verify_history` 逐项重复读取 Git、`GIT_CONFIG_GLOBAL` 曾指向仓库内路径、`to_vec` 多余克隆及 Git 错误缺诊断；已改为一次读取当前历史、用临时目录唯一不存在的配置文件路径、限制输出体积并保留截断后的错误说明。其提示的“树同步早于发布 guard 会留非当前草稿”未做回滚，写入 ADR 0031 边界，并用重新分析换摘要测试确认当前目录会替换旧来源。测试独立反审卡（`qwen3.8-27b`）判 T1–T14 均成立、无严格假阳性，指出 T11 是单线程模拟并发并建议补历史暂存期变化、文件删除过滤与失败后清理/重分析；已补历史暂存期变化、删除来源过滤和重分析新版本三条测试，失败后树草稿残留按上述边界记录。两张卡对未附代码的发布保存/过滤细节原先标“证据不足”，已由本地测试补证。
- 尚未接入：原生工作台与 CLI 没有历史勾选、待复核保存、当前知识发布按钮/命令；来源权限仍是内核回调，未接动态项目权限；不提取文档/代码语义结论，当前 v1 的句子集合为空，只有节点、缺口和来源摘要。（历史待复核的撤回入口见末节。）

批末 cargo test --workspace --offline 实跑 1237 过、0 失败、3 忽略。CLI 参数拆分后另跑 CLI 19 过、0 失败、0 忽略及合成目录脚本通过。fmt、Clippy、行数、panic 扫描、模式门禁与 UI 资产检查通过。性能首次基线与构建重叠，空闲后重跑 5 对通过、0 噪声对，仅代表构建预算。2026-12-18 补测只改测试与注释：内核定向 13 过、CLI 19 过、合成目录脚本通过、fmt 与受影响 crate 的 Clippy 通过；未复跑全量回归与性能门禁。同日原生预览接入后：视图 crate 全量测试 341 过、0 失败、1 忽略，定向 13 过，fmt 与视图 Clippy 通过；未复跑 workspace 全量回归与性能门禁。

## P5–P7 确认入口接入（2026-12-18 内核 RPC / CLI / 原生工作台）

依据 [ADR 0031](../decisions/0031-project-intake.md)。本轮把已有项目只读盘点的确认能力接到内核 RPC、CLI 与原生工作台，不保存预览会话，不提取语义结论，不提交。

- 内核 RPC：新增 `project/intake/retain`、`project/intake/confirm`、`project/intake/status`（`crates/apiarist-core/src/endpoint/dispatch/project_intake.rs`），请求 `deny_unknown_fields`，调用方提交所选文件（index、path、digest）与历史（index、commit、subject）快照；内核只对所选范围重建一次性 `Preview` 并逐项核对后调用既有 `retain_history` / `confirm`；未选文件变化不影响。写入前校验项目已绑定 `root_dir` 且与预览规范化根一致，未绑定或跨项目根拒绝；`confirm` 在 `endpoint/frames.rs` 映射到 `knowledge` 域。首次确认建专用需求“项目现状”并发布 v1；重复同一输入复用原版本，历史保留按 `(project_id, digest)` 去重。
- CLI：新增 `project intake publish|retain-history|pending-history`（`crates/apiarist-cli/src/commands/project/intake.rs`）；前两项先本地只读分析并交互选择，取消/空选择不连接内核；编号解析拒绝越界与重复，支持 `H1`/`h1` 与裸数字；claims 使用内核 camelCase 契约。参数因单文件 <300 行使用嵌套 `ProjectIntakeCmd`。真实隔离内核联调通过（项目“接入联调”、临时 Git 仓库）：`retain-history` 与 `pending-history` 成功；首次 `publish` 选中 `doc.md` + H1 发布版本 `85dd7f6e-63cc-415f-aaac-09b62c49f9b7`，再次 publish 返回“沿用版本”同 ID；`APIARIST_DATA_DIR` 指向不存在目录且 stdin 回车输出“已取消，未保存也未发布”并退出 0。
- 原生工作台：项目实例页签预览面板增加“包含 Git 历史”开关、历史勾选（默认全不选）、仅保留所选历史、保存当前资料并发布；切换历史开关即重置旧预览；状态机新增 Retaining/Publishing/Retained/Published；`ind-preview-history-toggle`、`ind-preview-history-{n}`、`ind-preview-retain`、`ind-preview-confirm` 等选择器已登记；提交期间不渲染跳过，重复触发不再发请求并提示「正在提交，请稍候」；提交/切换项目/离开页面自增 ticket，迟到回包只被丢弃显示，已发出的内核写请求可能继续完成（写入 ADR 0031 边界）。新增视图目录拆分 `flow/request/submit/status` 保持单文件 <300 行。
- 本地模型编排（隔离内核，终态均 verified）：
  - 实现审查卡 7（`qwen4-35b-a3b-iq8r`，scope `26cefc08-7737-4b76-a696-8dbeb33cb544`，task `45370048-f980-4932-8e0f-342172256054`）：A1/A2/A4/A5/A6/A7 成立，A3 不成立；主要指出 `root` 与 `projectId` 无绑定、authority 回调恒允许、stateless 无请求级幂等、提交期间二次点击静默。复核后采纳并修复：内核增加项目已绑定根目录一致性校验与两条拒绝测试（未绑定项目、跨项目根），补充重复保留/重复确认幂等断言与提交中提示；动态项目级权限仍按 ADR 边界未接入，随机请求键仅用于回执、幂等由目录指纹与历史唯一键保证（已写入 ADR）。
  - 测试反审卡 8（`qwen3.8-27b`，scope `1869df28-c612-4d77-8c02-be7a00a0a121`，task `ba5adb44-5d92-4a20-b5a1-ae15889e6268`）：T1/T4/T5/T8 成立，T2/T3c/T3d/T6/T7a/T7b/T7d 指出缺口。已采纳：内核 RPC 补未知字段拒绝、跨项目/未绑定根拒绝、待复核按项目隔离、多选反转顺序与重复保留；原生 UI 补双重提交仅一次 RPC、无历史发布空数组载荷、在途保留离开页面丢弃、历史开关重置，并用 FakeKernel 完成计数替代固定 20×10ms 等待；CLI 补取消不连接内核的二进制级测试、缺参 clap 用法码测试与临时目录 RAII 清理。未改：git 缺失时测试直接失败（与既有套件一致）、视图临时目录仍手工清理、CLI 交互发布/保留全链路仍依赖隔离内核人工冒烟。
- 验收结果：`cargo test -p apiarist-core --lib --offline project_intake` 28 过、0 失败（内核模块 18、RPC 9、提供方请求 1）；`delivery::intake` 1 过；`knowledge::tests::tree` 53 过；`cargo test -p apiarist-view --bin apiarist-view --offline project_preview` 26 过、0 失败；`cargo test -p apiarist-cli --offline` 单元 16、CLI 集成 8、MCP 集成 1，共 25 过、0 失败。`python scripts/check_docs.py` OK；`python scripts/unwrap_scan.py --gate` 通过（为纯测试子文件 `test_project_intake/edge.rs` 加 `#![cfg(test)]` 以符合扫描器测试文件约定）；`bash scripts/ui_test_inventory.sh --gate` 通过（104 个 `#[gpui::test]`、24 个 selector 常量、285 个挂点、29 个场景）；`bash scripts/check_rs_lines.sh` 通过（本轮文件均 <300 行；工作区并发文件一度 322 行，复跑时已恢复）；本轮修改文件 `rustfmt --check` 通过；`cargo clippy -p apiarist-core -p apiarist-cli -p apiarist-view --all-targets --offline -- -D warnings` 通过。真实隔离内核重启加载最新校验后：跨项目根 `publish` 输出「来源目录与项目工作目录不一致」并退出 1、未写入；绑定项目有效 `publish` 输出「当前资料未变化，沿用版本 85dd7f6e-63cc-415f-aaac-09b62c49f9b7」并退出 0。
- 批末回归：清理工具环境预置的 `APIARIST_CONFIG` / `APIARIST_DATA_DIR` 后 `cargo test --workspace --offline` 实跑 1378 过、0 失败、2 忽略；`python scripts/perf_gate.py --gate` 5 对全部在回归预算内、噪声对 0（首对基线受构建影响，仅代表构建预算）。未清理 `APIARIST_CONFIG` 时既有 `config::tests::config_candidates_ends_with_data_dir_and_has_no_duplicates` 因候选重复失败，与本次改动无关。`cargo fmt --all -- --check` 在全仓范围仍有并发未跟踪 `agent_service` 文件格式差异（本轮文件已单独通过）。
- 尚未完成：未做真实桌面窗口鼠标手测；未接动态项目级权限；不提取文档/代码语义结论（当前发布目录为带来源的待核验节点与缺口）；未提交。历史待复核的移除入口已在下一节补齐。

## 待复核历史撤回（2026-12-18 内核 / CLI / 原生工作台）

依据 [ADR 0031](../decisions/0031-project-intake.md) 的撤回语义。撤回是**软撤回**：只写 `retracted_at` 让记录移出待复核，记录本身保留作审计，不触碰已发布版本与当前知识。本轮不提取语义结论、不接动态项目级权限、不提交。

| 用例 | 操作和预期 |
|---|---|
| 撤回 | 撤回后该条不再出现在待复核列表，记录仍在库内并带撤回时间；重发同一请求幂等。 |
| 重新保留 | 同一提交再次保留会清空撤回时间、刷新保留时间并复用同一行，不产生重复记录。 |
| 拒绝 | 空清单、重复编号、不存在或属于其他项目的编号都拒绝且不写入。 |
| 界面 | 在途（加载/撤回）重复点击只提示、不再发请求；切换项目、切换行业页签或离开行业页丢弃在途回包。 |

### 复验方法与结论

```text
cargo test -p apiarist-core --lib --offline project_intake
cargo test -p apiarist-view --bin apiarist-view --offline project_preview
cargo test -p apiarist-cli --offline
```

- 存储：`SCHEMA_VERSION` 41→42，`MIGRATION_V42 = ALTER TABLE kn_project_history ADD COLUMN retracted_at INTEGER`；`state/knowledge_intake/` 拆为目录模块（`mod.rs` 与 `history.rs`），保留/撤回/列表三个方法同处。v42 迁移按列是否存在判断后再 ALTER：升级夹具是先建当前结构再回退版本号，直接 ALTER 会报 `duplicate column name: retracted_at`。迁移台账 `record_migrations` 同步登记 v42。
- 领域与 RPC：`project_intake::retract_history` 拒绝空清单与重复编号；`project/intake/retract`（`{projectId?, ids:[…]}`，`deny_unknown_fields`，上限 32 条）返回 `{projectId, retracted, pendingHistory}`，错误文案沿用「项目接入请求参数无效」「待复核记录不存在」「重复的待复核记录编号」。撤回不改变已发布版本，也不触发知识投影刷新。
- CLI：`project intake retract-history --project <id>` 先列待复核再按编号选择，回车取消不写入；成功后输出「已撤回 N 条待复核历史（记录保留作审计），仍有 M 条待复核」。
- 原生工作台：预览面板在状态行后渲染「待复核历史（不会作为执行依据）」区块，含查询、行撤回与状态提示（`ind-preview-pending-load`、`ind-preview-pending-{n}`、`ind-preview-pending-retract-{n}`）。阶段为 `Idle/Loading/Ready/Retracting/Failed`，加载或撤回中重复点击只提示不重入；切换项目、切行业页签、离开行业页都会 `reset()` 作废在途回包。
- 验收结果：内核 `project_intake` 35 过、0 失败；视图 `project_preview` 37 过、0 失败（含 5 个待复核状态机单测与 6 个无头 UI 用例：撤回只发一次 RPC、失败提示、在途双击只一次 RPC、切项目丢弃在途回包、未选项目撤回保持列表、加载中撤回只提示）；CLI 单元 17、集成 8、MCP 1，共 26 过。批末 `cargo test --workspace --offline` 实跑 1405 过、0 失败、3 忽略（首次 12 条升级测试因台账未登记 v42 失败，补登后 8 条报重复列，加列存在判断后 16 条升级测试全过；并行加载下 `agent_service` 一条恢复用例曾偶发失败，单独复跑与整套复跑均通过，与本次改动无关）。`cargo clippy -p apiarist-core -p apiarist-cli -p apiarist-view --all-targets --offline -- -D warnings`、`python scripts/check_docs.py`、`python scripts/unwrap_scan.py --gate`、`bash scripts/check_rs_lines.sh`、`bash scripts/ui_test_inventory.sh --gate` 与 `python scripts/perf_gate.py --gate`（5 对、噪声对 0）均通过；本轮文件 `rustfmt --check` 通过（全仓 `cargo fmt --all -- --check` 仍受并发未跟踪 `agent_service` 文件影响）；无新增依赖与 unsafe。
- 本地模型编排（隔离内核，终态均 verified）：
  - 实现审查卡（`qwen4-35b-a3b-iq8r`，scope `24dc85a2-7919-4104-9bc1-6d6efa8d501e`）逐条核对 R1–R9：软撤回、幂等与重新保留、拒绝零写入、事务一致性、RPC 契约、CLI 与代码红线成立；R6 因 `SCHEMA_VERSION` 与升级断言未附材料判证据不足，已由本地实跑（16 条升级测试）补证；R8 不成立，指出 `retract_pending_entry` 先改状态再校验项目，未选项目时会把面板卡在 `Retracting`。已采纳并修复：先校验项目再 `take_retract`，并补 UI 用例「未选项目撤回保持列表」。卡同时指出 `retracted` 回显请求集合会把重复撤回计入；已改为存储层返回本次真正移出的编号，RPC、CLI 文案（0 条时提示「已在此前撤回」）与视图提示同步，并补内核断言。`cleanup_old_backups` 静默丢弃 `read_dir` 错误属既有代码，未纳入本轮改动。
  - 测试反审卡（`qwen3.8-27b`，scope `370b12df-3631-4b48-974f-596bc1a5d3eb`）：T1/T2/T5 主链路成立，无自证与明显假阳性；指出重新保留未直接断言字段、RPC 层缺空/重复/超限用例、CLI 仅测解析、状态机用例多事实、临时目录清理不一致。已采纳：重新保留补 `retracted_at` 置空与 `retained_at` 刷新断言、新增 RPC 空/重复/33 条拒绝用例、撤回后跨项目列表不变与「撤回→重新保留→恢复待复核」端到端断言、拆分多事实状态机用例、补加载中撤回只提示用例。未采纳：视图临时目录仍手工清理（既有惯例）、CLI 交互仍依赖隔离内核人工冒烟。
- 未验证：真实桌面窗口内的鼠标手测；并发替换父目录时的读取安全性；撤回后的记录只在库内可见，未提供导出或审计查询入口。

### 第三方复核缺口修复（2026-12-19）

第三方模型对撤回实现与测试做了只读复核，结论「未发现阻断性问题，可合入」，列出 G1–G8。本轮逐条处理如下（未提交）：

| 编号 | 处理 | 落点与验证 |
|---|---|---|
| G1 | 采纳：保留/发布成功后，若待复核面板已打开（`pending.phase` 非 Idle）则重新拉取列表；未打开过面板或提交失败、迟到回包不触发刷新 | `project_preview/submit.rs` 的 `refresh_pending_if_loaded`（`apply_preview_retained`、`apply_preview_published` 成功分支调用）；无头用例 `submit_refresh.rs` 两条（保留刷新、发布刷新），`intake.rs` 保留用例补「未打开面板不触发 status」断言 |
| G2 | 采纳：补「有效编号 + 未知编号」混合清单整单回滚反例 | `project_intake/tests/history_reject.rs::mixed_retraction_of_known_and_unknown_ids_rolls_back_every_row`（报错后两条仍在待复核且 `retracted_at` 均 NULL） |
| G3 | 采纳：补 `retracted: []` 幂等提示分支 | `project_preview/pending_tests.rs::pending_retract_of_already_retracted_entry_reports_it`（提示含「已在此前撤回」「仍有 1 条待复核」，列表等于回包列表） |
| G4 | 采纳：撤回应答严格解析，`retracted` 或 `pendingHistory` 不是数组按坏应答报错，不再 `map_or(0)` / `unwrap_or_default` 退化 | `pending.rs` 的 `parse_retracted_response`、`parse_entries`；单测 `pending_responses_missing_arrays_are_rejected`。注意：撤回已在内核生效但回包字段缺失时，界面会显示「撤回失败：内核未返回…」，以真实列表重查为准 |
| G5 | 采纳：ADR 边界改为「确认/保留校验项目已绑定根目录且 root 一致；撤回只按项目范围校验记录归属与项目 active 状态，不校验根目录」 | `docs/decisions/0031-project-intake.md` 边界段 |
| G6 | 采纳：补空白编号与非 active 项目两条拒绝分支 | `history_reject.rs` 的 `retracting_rejects_a_blank_id`、`retracting_from_an_archived_project_is_rejected`（默认项目不能经 `archive_project` 归档，测试直接 SQL 把 `projects.status` 改为 `archived`，断言报「项目不存在或不可用」且记录仍待复核） |
| G7 | 部分采纳：把编号到快照 `id` 的映射抽成纯函数 `selected_ids`（空输入返回空表示取消、越界报「待复核编号无效」、缺 id 报「待复核记录缺少编号」），新增 4 条单测；`retract-history` 交互取消的端到端自动化仍未覆盖（须先连内核取 status，不能像 `publish` 那样不连内核测） | `commands/project/intake/retract.rs` 与内联单测 |
| G8 | 采纳：成功提示改用 OK 色调并在文案中带剩余计数；删除 `project_preview/tests.rs` 末尾与被测事实无关的弱片段；pending 单测迁到纯测试文件 `pending_tests.rs`（`tests.rs` 由 315 行降回 222 行） | `pending.rs` 的 `hint_ok`/`set_hint`/`clear_hint`、`pending_render.rs::pending_status`、`mod.rs` 的 `#[cfg(test)] mod pending_tests;` |

实跑结果（均先清空 `APIARIST_CONFIG` / `APIARIST_DATA_DIR`）：`cargo test -p apiarist-core --lib --offline project_intake` 38 过、0 失败；`cargo test -p apiarist-view --bin apiarist-view --offline project_preview` 41 过、0 失败（待复核状态机单测 7、无头 UI 8：既有 6 加 `submit_refresh` 2）；`cargo test -p apiarist-cli --offline` 单元 21、集成 8、MCP 1，共 30 过；`cargo test --workspace --offline` 1430 过、0 失败、3 忽略（日志 `target/workspace-test-g-fixes.log`）。`cargo clippy -p apiarist-core -p apiarist-cli -p apiarist-view --all-targets --offline -- -D warnings`、本轮文件 `rustfmt --check`、`python scripts/unwrap_scan.py --gate`（0 处）、`python scripts/check_docs.py`（68 entries / 1088 links）、`python scripts/gen_integration_manifest.py --check`、`bash scripts/check_rs_lines.sh`（全部 <300 行）、`bash scripts/ui_test_inventory.sh --gate`（112 个 `#[gpui::test]`）与 `python scripts/perf_gate.py --gate`（5 对通过、噪声对 0）均通过；无新增依赖与 unsafe。

- 本地模型编排：重新启动隔离内核（数据根 `data-orch-20261218`，PID 27668，端口 59700）后，经 `orchestration/scope/create` 派发两张缺口修复卡，但两张任务都在启动后因本地模型端点不可达失败（内核日志：连接 `http://172.20.1.58:8000/v1/chat/completions` 重试 2 次后失败；本机当前不在该网段，端点探活超时）：
  - 实现审查卡（`qwen4-35b-a3b-iq8r`，scope `6f64573f-c4eb-48c0-a76a-acd002c08b16`，task `4de46b3e-5d18-48bb-b2a5-57efc8795207`）：`failed`。
  - 测试反审卡（`qwen3.8-27b`，scope `cee8c325-5a28-4dfd-9797-a46d1b44c40d`，task `fe186168-c9fc-4851-b177-226d166549bf`）：`failed`。
  - 两张卡的请求与摘录已保存在 `cards/request_card11.json`、`cards/request_card12.json`；本次缺口修复尚无本地模型双卡复核结论，待模型服务可达后重派（本轮启动的隔离内核进程已停止）。第三方复核者若在别的网络可达该端点，可先按上表自查。
