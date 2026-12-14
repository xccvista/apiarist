# apiarist UI 用例台账（「点 X 出现 Y」）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 目的：把每个界面功能收敛成**可执行**的用例，而不是靠用户点出来才发现 bug。
> 口径：一条用例只有在「前置 + 触发 + 期望」三件都能被机器判定时才算落地；
> 判不了的进 §5 缺口表，注明卡在哪一步，**不写「已验证」**。
> 本台账由 `cargo test` 的实际用例反推登记，逐条与源码/场景 JSON 对得上号；
> 改界面请同步改这张表（表里的 selector 名就是断言里的名字）。

## 0. 复跑与取证

```bash
cargo test -p apiarist-view --bins scenario_runner     # 18 个 JSON 场景（一次跑完，失败汇总后 panic）
cargo test -p apiarist-view --bins                     # 全部无头用例（221 passed，含 34 个 #[gpui::test]）
bash scripts/ui_test_inventory.sh --gate           # UI 资产只增不减（gpui::test 34 / 契约常量 16 / 场景 18）
bash scripts/ui_test_inventory.sh                  # 打表看当前数量
```

- 基座：`crates/apiarist-view/src/ui/tests_harness/`（渲染真实 `ApiaristView` + 假内核 `KernelClient`）。
- 观测产物：`target/ui-scenario-report.json`（逐步结果）、`target/ui-observations/{label}.json`
  （每步的实体状态 + selector 包围盒）。断言写不进状态的东西，一律留 dump 取证。
- selector 契约表：`crates/apiarist-view/src/ui/test_selectors.rs`；动态前缀在 `DYNAMIC_PREFIXES` 登记。
- 层级：**结构**=只验渲染存在/缺失；**交互**=点击后状态、RPC、渲染三分支；**边界**=非法/越界/空/竞态。

- 场景 runner 自身在 2026-12-06 因「单文件 < 300 行」拆成 `tests_scenario/{mod,steps}.rs`（纯搬移）；
  盘点脚本对 `tests_scenario.rs` 的硬路径也同步改掉，否则 `--gate` 会在 `set -e` 下静默退出。
- 本轮门禁（全绿）：`cargo test --workspace` 424 passed（core 193 + 集成 8 + view 221 + doctest 2）
  · `cargo fmt --all -- --check` · `cargo clippy --workspace --all-targets -- -D warnings` 零警告
  · `check_rs_lines.sh` 无超 300 行文件 · `unwrap_scan.py --gate` 生产零 panic 点 · `ui_test_inventory.sh --gate` PASS。

## 1. 场景用例（JSON，18 条 · `crates/apiarist-view/tests/ui/scenarios/`）

| 编号 | 功能点 | 设计基准 | 前置 | 步骤（点 X） | 期望（出现 Y） | 层级 | 落地位置 |
|---|---|---|---|---|---|---|---|
| SC-01 | rail 一级视图切换 | 原型 rail；`shell::View` | `rail_only` 空场景 | 点 `rail-industry` → 点 `rail-chat` | `state.view` 依次 = `industry` / `chat`；dump `01-industry` | 结构+交互 | 01-rail-navigation.json |
| SC-02 | 会话发送与流式 | ADR 0014 流式契约 | `session_two` + `emit_ready` | 点 `session-s1` → 键入 `composer-input` → 点 `composer-send`（首触探活）→ hold `session/prompt` → 再点发送 → notify `session/update` → release | `connected=true`、`messages=2`；`msg-db-1/2` 渲染；`session/prompt` 发出、`busy=true`、草稿清空；`streaming-text` 出现→release 后消失、`busy=false`、`messages=4` | 交互 | 02-session-send-flow.json |
| SC-03 | 授权卡三档裁定 | 内核 `permission::ask` | 同上 + notify `permission/request`(r1) | 点 `approval-once-r1` → notify `permission/resolved` | `approval-card-r1` 与 `approval-{once,session,deny}-r1` 同屏；`permission/reply` 发出；卡片消失、`permissions=0` | 交互 | 03-approval-flow.json |
| SC-04 | 检查器五页签 | 原型检查器 | 点 `session-s1` | 依次点 `inspector-tab-{assets,changes,grants,caps,assembly}` | 五枚页签全渲染；`state.inspector_tab` 逐页跟随 | 结构+交互 | 04-inspector-tabs.json |
| SC-05 | 设置读写 | `apiarist_core::settings::specs()`；ux-benchmarks §3「可键入优先」 | `rail_only`；`settings/get` 回 3 项 schema | 点 `rail-settings` → 点开关/`-inc`/`-dec`/档位/恢复默认 → 输入框键 `120`+Enter | Ready 阶段 **不**拉 `settings/get`，点 rail 才拉；`setting-{auth.persistGrants,toggle-*,input-assets.coldArchiveDays,step-*-inc/-dec,tier-assets.trashWindowDays-30,reset-*,…}` 全渲染；`settings/update` 入参逐条正确（步进 31/29、档位 30、越界 8 且**无** 31）；键入 120 提交 **90** 且**无** 120 | 交互+边界 | 05-settings-read-write.json |
| SC-06 | 资产列表与操作 | 原型资产页 | `asset/list` 回 3 条（scratch/artifact/archived） | 点 `rail-assets` → 点 `asset-row-a1` → 点 `asset-archive-a2` → 点 `asset-request-delete-a1` → 点 `asset-sort-name` | `asset-row-{a1,a2,a3}` 渲染；选中后 `asset-detail` 出现；`asset-restore-a1=false`/`asset-restore-a3=true`（按状态出按钮）；`asset/archive`、`asset/request-delete` 各发一次 | 结构+交互 | 06-assets-list-and-actions.json |
| SC-07 | 收件箱判定与筛选 | 原型收件箱；`inbox/list` 契约 | `inbox/list` 5 条 + `replies_when` 按筛选回不同集 | 点 `rail-inbox` → 点 `inbox-approved-i1` → `inbox-batch-approve` → `inbox-filter-risk` → `inbox-filter-deferred` → 点 `inbox-deferred-card` → `inbox-filter-all` | `rail-badge-inbox` 出现；按状态出不同按钮（i1 有 approved/rejected 无 deferred，i2 反之）；`inbox/decide`{i1,approved}、`inbox/decide_batch`{allPending}；筛选后 `inbox-item-*` 按回包增减、`state.inbox_filter` 跟随 | 交互+边界 | 07-inbox-decide.json |
| SC-08 | 审计筛选/导出/校验 | 原型审计页 | `audit/list` 3 条 + `export`/`verify` 回包 | 点 `rail-audit` → `audit-filter-write` → `audit-filter-all` → `audit-export` → `audit-verify` | `audit-{e1,e2,e3}` 渲染；筛选后仅 `audit-e1`（e2/e3 消失）；`audit/export`、`audit/verify` 各发一次 | 交互 | 08-audit-list-filter-export.json |
| SC-09 | 能力详情与开关 | 原型能力页 | `capability/list` 2 条（enabled 一真一假） | 点 `rail-capabilities` → `cap-detail-skill-pdf` → `cap-toggle-mcp-fs` → `cap-filter-all` | 进详情前 `cap-detail-panel=false`，点后 =true；`capability/enable`{mcp,fs,true} 发出；`cap_filter=all` | 交互 | 09-capabilities-detail-toggle.json |
| SC-10 | 编排范围/任务/定时 | 原型编排页 | `orchestration/status` 3 任务（running/failed/verified）+ `schedule/list` 2 条 | 点 `rail-orchestration` → `scope-card-sc1` → `task-terminal-t3` → scroll_to → `schedule-run-sch1` → `schedule-edit-sch1` → `-cancel` → `schedule-disable-sch1` | 按钮按任务状态出现（t1 只能 cancel、t2 只能 retry、t3 只看终态）；定时按 enabled 出 enable/disable；编辑态 `schedule-edit-save-sch1` 开后取消即收；`schedule/run`、`schedule/toggle` 入参正确 | 结构+交互+边界 | 10-orchestration-scope-task-schedule.json |
| SC-11 | 归档清单与恢复 | 原型归档页；ADR 冷归档 | `session/list` 含 archived/ended | 点 `rail-archive` → `archive-manifest-s9` → `asset-manifest-close` → `archive-reopen-s9` | `archive-{list,manifest-s9,reopen-s9,manifest-s8}` 渲染；清单发 `asset/list`，关闭后弹窗收回；`session/reopen` 发出 | 交互 | 11-archive-manifest-reopen.json |
| SC-12 | 行业修订选择 | 原型行业页 | `industry/list`（pk1 无 draft、pk2 有）+ `industry/get` | 点 `rail-industry` → `ind-pack-pk1` → `ind-tab-{chain,toolgen,packs}` | 五个页签渲染；`ind-publish-pk1=false`、`ind-publish-pk2=true`（有 draft 才能发布）；选包发 `industry/get` 且 `ind-detail` 出现；换页签旧面板收回 | 结构+交互 | 12-industry-pack-select.json |
| SC-13 | 知识页签（含概览栏挂载） | 原型知识页 | `knowledge/{source,pending,spec}/list` | 点 `rail-knowledge` → `kn-tab-spec` → `kn-tab-overview` | `kn-tab-overview` **必须渲染**（曾是缺陷：页签栏未挂载）；`state.kn_tab` 跟随 | 结构+交互 | 13-knowledge-tabs-pending.json |
| SC-14 | 模型端点列表与探活 | `_apiarist/model/*` 契约 | `_apiarist/model/list`（current=ep1） | 点 `rail-models` → `model-check-ep2` → `model-row-ep2` → `apiarist-models-refresh` | `model-row-{ep1,ep2}`、`model-check-ep1`、`apiarist-models-refresh` 渲染；探活发 `_apiarist/model/check`{ep2}；**点行不改 current_endpoint**（无「设默认」RPC，见 §5 GAP-05） | 交互+边界 | 14-models-list-check-refresh.json |
| SC-15 | 斜杠菜单开合与选取 | composer `/` 前缀 | `session_two` | 键入 `composer-input` `"/"` → 点 `slash-item-compact` | 未输入时 `slash-menu=false`，敲 `/` 后 =true 且 `slash-item-{new,help}` 出现；选中后草稿变 `"/compact "`、菜单收起、**不发** `session/prompt` | 交互+边界 | 15-slash-menu-open-pick.json |
| SC-16 | 能力贡献命令进斜杠菜单 | `capability/contributions` | contributions 回 `review-risk` | 点 `rail-capabilities` → `rail-chat` → `session-s1` → 键入 `"/review"` | 先拉 `capability/contributions`；筛选态下 `slash-item-review-risk=true`、`slash-item-new=false`；点后草稿 `"/review-risk "`。**同时锁定已知行为**：空查询时 `open_slash_menu` 的 `.take(8)` 会把 capability 命令挤出（见 §6 观察①） | 边界 | 16-slash-capability-contribution.json |
| SC-17 | 结束会话「取消→确认」 | 原型结束会话确认 | `session_two` | `assert_inside(apiarist-session-scroll, session-end-s1)` → 点 `session-end-s1` → `end-session-cancel` → 点 `apiarist-end-session` → `end-session-confirm` | 行内 `×` 盒子必须落在滚动容器内（曾被裁剪成点不到）；弹 `modal-card` 时**不得**已发 `session/close`；取消后弹窗收回且仍无 RPC；确认后 `session/close`{s1} 发出、`session/delete` 从未发出、随后重拉 `session/list` | 交互+边界 | 17-end-session-cancel-then-confirm.json |
| SC-18 | 会话搜索/筛选/头部 pill/页内 tab | 会话列与头部原型；gap-checklist | `session_two` | 键入 `session-search`「会话二」→ 三次 backspace → `session-filter-{idle,working,all}` → 点 `session-s1` → 六枚 `chat-*-pill` → `chat-changes-pill`/`chat-scratch-pill` → `chat-rename`+Esc → `session-tab-{logs,messages}` | 搜索实时过滤（s1 消失、s2 留）；清空后两行回来；`working` 下两行都无（两条会话均 Idle）；头部 pill 同屏；跳检查器页正确；弹窗 Esc 可关（`modal_open` true→false）；`state.session_tab` 跟随 | 交互+边界 | 18-session-list-filter-and-header-pills.json |

## 2. Rust 无头用例（34 个 `#[gpui::test]` + 静态核查）

| 编号 | 功能点 | 前置 | 触发 | 期望 | 层级 | 落地位置 |
|---|---|---|---|---|---|---|
| RU-01 | 未连内核先出骨架 | `Scene::new()`，**不** emit_ready | 只重画 | `titlebar` + `rail-{chat,industry,assets,settings}` 渲染；`connected=false`、`status="连接内核中…"` | 结构 | tests_real_view.rs |
| RU-02 | Ready 触发全量拉取 | 同上 | `emit_ready` | `session/list`、`project/list`、`events/since` 全部到达；`connected=true`、状态文案离开「连接中」 | 交互 | tests_real_view.rs |
| RU-03 | rail 点击改一级视图 | 初始 `View::Sessions` | 点 `rail-industry` | 实体 `view == Industry` | 交互 | tests_real_view.rs |
| RU-04 | 会话列骨架 | `session_two` + Ready | — | 11 项可寻址：`new-session`、`session-filter-{all,input,working,idle}`、`session-sort-{active,name,assets}`、`session-{s1,s2}`、`session-end-s1` | 结构 | tests_session_ui.rs |
| RU-05 | 搜索无命中 | 选中 s1 | 真键入 `session-search` | `session-s1` 不再渲染（空态留 dump） | 边界 | tests_session_ui.rs |
| RU-06 | 授权三档（真点击） | 选中 s1 | 点 `auth-mode-confirm` → `auth-mode-auto` | 三档 + `auth-mode-boundary` 渲染；`session/auth_mode`{s1,confirm} 与 {s1,auto} **各发一次**；`status="authMode: confirm"` | 交互 | tests_session_ui.rs |
| RU-07 | 头部 pill 与文案口径 | 选中 s1 | — | 7 个 pill 渲染；`pending_changes_text()=="改动已确认"`（0 待审目录不说「未确认改动 0」）、`pending_auth_text()=="待授权 0"` | 结构+边界 | tests_session_ui.rs |
| RU-08 | 页内三 tab | 选中 s1 | 点 `session-tab-{changes,logs,messages}` | 每档先验渲染，再验 `state.session_tab` | 交互 | tests_session_ui.rs |
| RU-09 | 运行中停止入口 | 选中 s1，键入后 send | hold `session/prompt` | `busy`、`selected_running()`；`composer-stop` 出现；release 后消失 | 交互+边界 | tests_session_ui.rs |
| RU-10 | 两栏折叠可回 | 选中 s1 | `apiarist-sess-col-collapse`→`-expand`；`apiarist-insp-collapse`→`-expand` | 折叠后行消失、展开条可点；`overlay.{sess_col_collapsed,insp_collapsed}` 翻转；折叠检查器不改一级视图 | 交互+边界 | tests_session_ui.rs |
| RU-11..16 | 回车与 IME 组字 | 真实 `TextareaState`，`submit_on_enter(true)` | 投递真实 `Enter` / `Enter{shift}` | 普通回车提交草稿；**组字中回车不发送**；上屏后二次回车才发送；Shift+Enter 只插换行；空草稿不提交；守卫不动预编辑串 | 边界 | tests_composer_ime.rs |
| RU-17 | 「点 X 出现 Y」总表 | 按表选场景 | 点 `rail-*` → `pre` → `trigger` → `close` | `appears` 每项成盒、`gone` 每项消失；16 条覆盖弹窗族（新建/改名/结束会话/换模型/改绑目录/Spec 选择/项目切换）、两栏折叠、各视图新增表单展开收起；**收集全部失败后统一报告** | 交互 | tests_view_surfaces.rs + tests_harness/reveals.rs |
| RU-18 | 每视图注册面 | `VIEW_KEYS` 11 个 | 逐个点 `rail-{key}` | 根容器 `view-{key}` 可寻址、`state.view` 一致、该视图默认态清单（CHAT 18 项…SETTINGS 4 项）逐项渲染 | 结构 | tests_view_surfaces.rs + survey.rs |
| RU-19 | 外壳常驻件 | 同上 | 逐个点 `rail-{key}` | `titlebar`/`project-pill`/`win-{min,max,close}`/`kernel-info-open` 在**每个**视图都可寻址 | 结构 | tests_view_surfaces.rs |
| RU-20 | 清单自洽 | 无需建窗 | — | 11 个 key 无重复、每视图清单非空且含根容器 | 静态 | tests_view_surfaces.rs |
| RU-21 | 数值越界夹取 | 双 `reply_when` 忠实回包 | 输入框置 `120`+Enter、`-5`+Enter | 提交的是夹取值 90 / 7；输入框回写夹取值；`status="设置已保存（即时生效，已写审计）"` | 边界 | tests_settings_input.rs |
| RU-22 | 非法输入不提交 | 单条回包 | 置 `7天`+Enter、`""`+Enter | 提示「…不是整数，已回到当前值 7」；**零** `settings/update`；输入框回退当前值 | 边界 | tests_settings_input.rs |
| RU-23 | 等值不刷审计 | — | 置 `30` / `" 30 "`+Enter | 零 RPC；框内归一成 `"30"` | 边界 | tests_settings_input.rs |
| RU-24 | 档位预设 + 懒建播种 | 镜像 COLD=60 | 进页面 / 点 `setting-tier-assets.coldArchiveDays-60` | 进页面框内即显示当前值（懒建时曾空白）；点档提交 60 且框内同步 | 交互+边界 | tests_settings_input.rs |
| RU-25 | 授权卡三档入参 | notify r1/r2 | 点 `approval-session-r1` → `approval-deny-r2` | `permission/reply` 按 `decision` 精确入参；反证未发出 `{r2,allow_once}`；卡片消失、计数归 0 | 交互+边界 | tests_permission_cards.rs |
| RU-26 | 多卡按 requestId 定位 | 连续 notify r3/r4 | 点 `approval-once-r3` | 只 r3 消失、r4 仍在，计数 2→1 | 边界 | tests_permission_cards.rs |
| RU-27 | 内核侧终结 | notify r5 | notify `permission/resolved`{expired} | 卡片消失且**不补发** `permission/reply`（判定权在内核） | 边界 | tests_permission_cards.rs |
| RU-28 | 契约固定件默认可见 | `Scene::new()` | — | `CONTRACT_FIXED`(5) 逐项成盒 | 结构 | tests_selector_contract.rs |
| RU-29 | 场景 runner | 18 个 JSON | — | 逐文件逐步执行，失败汇总后 panic；op 词汇 15 个 | 框架 | tests_scenario/{mod,steps}.rs |
| RU-30 | rail 与占位视图同步 | 影子 rail 基座 | 点 `rail-industry` → `rail-chat` | `view-industry`/`view-chat` 随实体切换 | 交互 | shell/ui_tests.rs |
| RU-31 | 11 枚 rail 全渲染且设置钉底 | 绘一帧 | — | `View::ALL` 11 项逐个可寻址；`rail-settings` 底边低于 `rail-models` | 结构 | shell/ui_tests.rs |
| RU-32 | rail 待确认徽标 | `needs_input=3` | 改 0 重绘 | `rail-badge-chat` 由有到无 | 边界 | shell/ui_tests.rs |
| RU-33 | 标题栏拖动就绪态 | `DragArmed` | 按下→重绘→按住移动→松手 | 按下置位；**重绘后不被吃掉**（回归）；按住移动后消费 | 边界 | shell/ui_tests.rs |
| RU-34 | 目录选择预解析在租约内 | `session_two` | 在 `update_entity` 租约内 `dir_pick_prep` | 返回的 `start.is_dir()`（双重写租约会 panic，回归） | 边界 | ui/app/dir_dialog/tests.rs |

静态核查（`tests_selector_contract.rs`，4 个 `#[test]`）：命名全 kebab-case 纯 ASCII；契约名在生产代码有字面量挂点（`DYNAMIC_PREFIXES` 除外）；同视图内不重名；**场景 JSON 里每个 selector 都有生产挂点**——专治 `present:false` 反证因名字写错而假通过。

## 3. 本轮用例暴露并已修的缺陷

| # | 现象 | 根因 | 修复 | 锁定用例 |
|---|---|---|---|---|
| 1 | 会话行 `×` 坐标读得到却永远点不中 | flex 子项不肯收缩，盒子被挤出滚动容器 | 补 `min_w(0)`/裁剪链 | SC-17 `assert_inside` + `try_contains` 基座断言 |
| 2 | 知识页「概览」页签整栏不见 | 页签栏未挂载 | 挂回渲染树 | SC-13 |
| 3 | 数值设置项无可测入口 | 无 `setting-input-{key}` selector | 登记 selector | SC-05、RU-21..24 |
| 4 | 数值框永远显示占位符「键入数值」 | `sync_setting_inputs` 在渲染**开头**跑，框是渲染行时才懒建——下一轮同步也追不上 | `setting_input` 建框当场播种镜像值 | RU-24 |
| 5 | 点档位/步进后框内仍留旧值；`" 30 "` 等值时框内留空格 | `apply_settings_patch` 成功分支未置 `inputs_stale`；比较用了 `raw.trim()` | 置 stale + 用原文比较 | RU-21、RU-23 |

## 4. 三态符合性结论

- **符合**：§1 的 18 条场景 + §2 的 34 条无头用例全绿（`cargo test -p apiarist-view --bins` 221 passed），覆盖 rail 11 视图、会话（列表/搜索/筛选/头部/页内 tab/发送流式/授权卡/折叠/结束会话确认）、设置（开关/步进/档位/键入/非法/越界/恢复默认）、检查器五页、资产、收件箱、审计、能力、编排、归档、行业、知识、模型、斜杠菜单。
- **偏差（已在用例中锁定为现状，不改 UI 行为）**：见 §6 的 5 条设计观察 + RU-16 场景 16 的 `.take(8)` 截断行为，均按「实现即现状」断言，改行为时该用例会红，提醒重新裁定。
- **无法自动验证**：见 §5。

## 5. 缺口与「无法自动验证」清单

| 编号 | 缺口 | 卡在哪 | 建议 |
|---|---|---|---|
| GAP-01 | 27/36 个输入框无法键入 | `try_type_text` 要先 `click(selector)` 拿盒子，而这些 `Input::new` 附近没有 `debug_selector` | 按视图补 `input-{语义键}` selector 并登记契约表，再逐视图加键入用例（scope_chaos 4、create_panel 3、orchestration 3、kn_source 3 …） |
| GAP-02 | 整块面板/弹窗从未被打开 | kernel_lifecycle、changes_preview、project_switch、rebind_dir(project)、reset_panel、about_modal、create_panel、命令面板 | 进 `reveals.rs` 的 `REVEALS` 表即可批量补「点开→收回」 |
| GAP-03 | 动作类零引用挂点 55 个（固定名的 36%） | 资产编辑/分页/树、changes 批准驳回、能力 manifest 编辑、行业实例与链/工具生成、知识 spec/source 表单、审计导出后的校验弹窗等 | 按簇补场景；优先资产簇（10 个）与 changes 簇（5 个） |
| GAP-04 | 动态 selector 引用率仅 43% | `insp-*`、`ind-*`、`kn-*`、`orchestration` 等按实体 id 生成的行内按钮无用例 | 场景里喂 2–3 条实体后点行内按钮；`ui_test_inventory.sh` 可加「零引用挂点数只减不增」基线 |
| GAP-05 | 「设默认端点」根本不存在 | `model-row-{id}` 无点击处理，全仓无对应 RPC | 属产品缺口：要么加 RPC + 用例，要么在界面去掉整行可点暗示。SC-14 已锁定「点了不变」的现状 |
| GAP-06 | 契约表漂移 | `DYNAMIC_PREFIXES` 里 `chain-`/`grant-`/`changeset-` 与实际挂点（`ind-chain-`/`insp-grant-`/无）不符 | 改正登记表，否则静态核查会误放行 |
| GAP-07 | 视觉/几何细节 | 无头帧能比盒子，不能比像素：字体渲染、圆角、对比度、真机多分辨率 | 人工看 `target/ui-observations/` 的 dump 或截图；不写「已验证」 |
| GAP-08 | 真 OS 行为 | 系统目录对话框（rfd/libdbus）、真内核进程回收（Job Object / 进程组）、真 IME 前端、真拖窗 | 只能真机手测；IME 组字用 `TextareaState` 影子基座近似（RU-11..16） |
| GAP-09 | 时序类 | 授权倒计时、审批 300s 超时排序（AGENTS.md §4）在无头里靠假时钟注入，覆盖不到真实墙钟抖动 | 保留 `tests_approval_countdown.rs` / `tests_approval_settle.rs` 的纯函数用例，真机抽查 |

## 6. 设计观察（未改 UI 行为，待裁定）

1. 斜杠菜单 `open_slash_menu` 用 `.take(8)`：空查询时 capability 贡献的命令全被内置命令挤掉（场景 16 已锁定）。
2. `inbox-deferred-card` 的计数只基于当前筛选结果：筛选为 risk/notice/blocked 时会少报。
3. capability 卡片本体不可点，只有子按钮可点——与「点卡片进详情」的直觉相反。
4. 设置视图没有 enum 控件（内核也不产 enum 项），将来内核若加 enum 需先定控件形态。
5. `model-row-{id}` 无点击处理、全仓无「设默认端点」RPC（同 GAP-05）。

另：`crates/apiarist-view/src/ui/app/dir_dialog.rs` 文件头注释写的是 ashpd / xdg-desktop-portal，实际实现是 rfd 0.18（libdbus FFI）——注释与实现不符，待确认后更正。
