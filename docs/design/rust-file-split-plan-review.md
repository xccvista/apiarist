# 拆分计划审查报告：`rust-file-split-plan.md`

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 日期：2026-12-03
> 审查对象：`docs/design/rust-file-split-plan.md`
> 结论：**数据大体可用，但存在 1 个致命技术方案错误、1 个严重数据错误、1 个文档断链，需修正后才可执行。**

---

## 1. 审查结论速览

| 维度 | 评价 |
|---|---|
| 超限文件识别 | ✅ 21 个文件全部正确（行数有 1 行口径差，见 §3.4） |
| 大函数识别 | ✅ `render_industry` 1499 / `render_knowledge` 1032 / `render_assets` 955 / `render_sessions` 945 / `render_orchestration` 925 / `new` 639 / `into_frame` 882 均准确 |
| 技术方案（可见性） | ❌ **致命错误**：`ApiaristView` 放 `app::mod`、渲染 impl 放 `view/**`，私有字段跨兄弟模块不可访问 |
| `dispatch` 拆分依据 | ❌ **严重错误**：实际 3,125 行 / 126 分支 / 18 个前缀，计划写 2,209 行 / 95 分支 / 12 个域，会漏掉 31 个分支 |
| 函数级映射 | ❌ **文档断链**：Phase 1.3 引用「第 3 节函数清单」，第 3 节实际没有清单 |
| 阶段划分与门禁设计 | ✅ 合理，可保留 |
| 执行粒度 | ⚠️  Phase 7/8 只有模块名无函数映射；缺工时/依赖/达标文件清单 |

---

## 2. 必须修正的错误

### 2.1 【致命】Rust 可见性方案自相矛盾

**计划原文**：

- §3.1：「把 `ApiaristView` 定义放在 `crate::app::mod`，所有 `impl ApiaristView` 放在 `crate::app::*` 子模块中，子模块可直接访问**私有字段**」
- §4 Phase 1.4：「**渲染方法**外迁到 `view/**`；`impl Render for ApiaristView` 落 `view/render.rs`」

**为什么冲突**：Rust 的私有项对「定义模块及其**后代**」可见。`view::*` 与 `app::*` 是**兄弟**模块，不是后代。当前 `ApiaristView` 定义于 `main.rs:421`，字段全部无 `pub`（如 `client`、`view`、`inspector_tab`）；`impl Render for ApiaristView` 在 `main.rs:6322`，大量读取这些私有字段。按计划搬到 `view/**` 后，**每一个 `self.xxx` 都会编译失败**。

**第二个同类问题**：`main.rs` 的 `impl ApiaristView` 共 229 个方法，全部是私有 `fn`，其中 94 个被 `self.xxx()` 调用（`refresh_sessions` 4 次、`refresh_projects` 6 次、`refresh_industry` 4 次等）。方法一旦分散到 `app/session.rs`、`app/composer.rs`、`view/sessions/header.rs` 等兄弟模块，**跨模块的 `self.方法()` 调用全部编译失败**。计划 §5 风险表只提到「私有字段」，没有覆盖私有方法。

**建议修正（三选一，推荐第 1 个）**：

1. 把 `ApiaristView` 定义留在 crate 根（`main.rs` 顶部或一个 `root.rs`），所有 `app::*` / `view::*` 都是它的后代，字段与方法保持私有即可访问；但 229 个方法要跨兄弟模块调用，仍需把**被调用的 94 个方法**提升为 `pub(crate)`。
2. 把 `ApiaristView` 放 `app::mod`，并把所有访问到的字段设为 `pub(crate)`，被调用的方法设为 `pub(crate)`。
3. 把 `app` 与 `view` 合并为同一父模块（如 `ui::{app,view}`），类型定义放 `ui::mod`。

无论哪种，计划都必须**新增一节**列出需要提可见性的字段与方法清单，否则 Phase 1.2/1.3/1.4 会反复卡在编译错误上。

### 2.2 【严重】`dispatch` 的数据与拆分表错误

| 项目 | 计划 | 实测 |
|---|---|---|
| `dispatch` 行数 | 2,209 | **3,125**（`endpoint.rs:256–3380`） |
| RPC 分支数 | 95 | **126** |
| 前缀域数 | 12 | **18** |

实测分布：`orchestration` 33、`industry` 18、`knowledge` 13、`asset` 12、`session` 9、`project` 7、`capability` 6、`inbox` 5、`chain` 4、`changeset` 4、`permission` 4、`audit` 3、`settings` 2、`draft` 2、`kernel` 1、`sandbox` 1、`set_config_option` 1、`events` 1。

计划 §4 Phase 4.1 的 12 个分派函数**遗漏** `changeset`(4)、`permission`(4)、`settings`(2)、`draft`(2)、`set_config_option`(1)、`events`(1) 共 14 个分支；`session`(9) 和 `chain`(4) 也远多于计划的「各 1 / 2」。按现表执行会直接漏掉 31 个分支。

**修正**：把 Phase 4.1 改为按 18 个前缀分组，分派函数至少 18 个（或合并小域为 `dispatch_misc`），并明确「逐分支搬移、以 `cargo test -p apiarist-core` 与 RPC 冒烟为准」。

### 2.3 【文档断链】Phase 1.3 引用的「第 3 节函数清单」不存在

计划 §4 Phase 1.3 写「按第 3 节函数清单对号入座」，但第 3 节是「重构原则与技术要点」，只有原则说明，没有任何函数列表。229 个方法、约 60 个目标文件之间没有映射表，执行者每批都要重新扫描函数分布，正是计划想避免的「累积分析成本」。

**修正**：新增附录「函数→目标文件映射表」，至少覆盖 `main.rs` 的 229 个方法（按 `app/{session,composer,model,project,industry,asset,knowledge,orchestration,inbox,audit,capability,settings,modal,palette,slash,changes,inspector}.rs` 归类），`state.rs` 的 272 个方法，`endpoint.rs` 的 26 个顶层函数。

---

## 3. 次要问题（建议修正）

### 3.1 硬约束自相矛盾
§1 规定 `< 300` 行，Phase 1.1 完成标准却写「crate 根 < 500 行」。统一为 `< 300`。

### 3.2 行数口径差 1
计划中的 `state.rs` 8,356 / `endpoint.rs` 4,566 / `shell.rs` 924，实测 `wc -l` 为 8,355 / 4,565 / 923。原因是编辑器行号与 `wc -l` 计数换行符的差异。门禁脚本既然用 `wc -l`，全文应统一为 `wc -l` 口径。

### 3.3 文件总数
§2.2 写「约 50 个源文件」，实测 `find crates -name '*.rs' | wc -l` = **48**。预估的 180–210 个目标文件可按 48→170–200 重算，不影响方案。

### 3.4 `cargo fmt --all` 的提交边界
Phase 0.4 用 `cargo fmt --all` 统一格式，若当前代码未格式化，会产生覆盖全库的巨大 diff，与 §1.5「每批一个独立 commit、失败可单批回退」冲突。建议把 fmt 作为 Phase 0 的**单独一个 commit**，并在其中只做格式变更；或先跑 `cargo fmt --all -- --check` 确认无差异则跳过。

### 3.5 文件转目录的 git 操作未说明
`state.rs → state/`、`endpoint.rs → endpoint/`、`shell.rs → shell/`、`industry.rs → industry/`、`capability.rs → capability/`、`mcp/registry.rs → mcp/registry/` 都是「文件转同名目录」。git 不跟踪目录，需明确操作顺序（先 `git mv xxx.rs xxx_tmp.rs`，建目录后再 `git mv xxx_tmp.rs xxx/mod.rs`），否则工作内容易混杂、diff 难 review。

### 3.6 门禁脚本缺少完整定义
§3.4 给了命令行，Phase 0.3 要求创建 `scripts/check_rs_lines.sh`，但没有给出脚本完整内容（shebang、`set -e`、退出码约定）。没有退出码的脚本无法接入 CI 或作为验证门禁——`awk` 有输出但退出码为 0，会导致门禁「看起来通过」。

**建议脚本要点**：收集超限行到临时文件，非空则打印并 `exit 1`，空则 `exit 0`。

---

## 4. 不够详细的地方

1. **工时与依赖缺失**：只有 Phase 0 和 Phase 9 标注 0.5 天，其余 8 个阶段无工时；Phase 间依赖关系（如 Phase 3/4 都改 `apiarist-core`，不能并行提交）未说明。
2. **Phase 7/8 无函数级映射**：只给模块名（`orchestrator/{mod,engine,workers,...}`），没说哪个函数进哪个文件，1,158 行的 `orchestrator.rs` 执行时仍需重新分析。
3. **达标文件未列出**：48 个源文件中 27 个已达标，计划只明确说了 4 个 view 文件「不动」，其余 23 个是否该动不清晰。
4. **测试迁移策略不够具体**：`state.rs` 的 42 个测试如何分组、`#[cfg(test)] mod tests` 入口放在哪里、测试模块访问私有方法的可见性处理，只有原则（§3.2、§5）没有清单。
5. **`pub use` 重导出清单不完整**：§3.1 只举了 `ModalKind`、`ApiaristView`、`SessionItem` 三个例子，没列全需要从 crate 根重导出的类型/函数。
6. **GUI 冒烟步骤过于笼统**：Phase 9.5 只写「能新建、发送消息、切视图」，没有具体路径；此前的 Xvfb 方案记录在 memory 里，计划未引用具体脚本。

---

## 5. 计划中正确的部分（可保留）

- 21 个超限文件的识别与行数排序准确（除 1 行口径差）。
- 各超长函数的识别准确，包括 `into_frame` 882 行（位于 `endpoint.rs:2499` 的 trait impl 内，缩进较深，容易漏查）。
- 「按领域垂直切、不按函数长度水平切」的拆分原则正确。
- 先搬类型/常量、再搬 impl、最后搬渲染大函数的顺序正确。
- 每批 `fmt + test + 行数门禁 + 独立 commit` 的节奏正确。
- 风险对策表的方向正确，只需补上「私有方法跨兄弟模块」一项。

---

## 6. 建议的修正执行顺序

1. **先修 §2.1 可见性方案**——这是唯一会导致方案整体不可行的问题，必须在 Phase 0 之前定稿。
2. **重做 §2.2 dispatch 数据**——按实测 3,125 行 / 126 分支 / 18 前缀重写 Phase 4.1。
3. **补函数→文件映射附录**——至少覆盖 `main.rs` 229 个方法和 `state.rs` 272 个方法。
4. 修 §1/Phase 1.1 的 300 vs 500 矛盾、行数口径、文件总数。
5. 补门禁脚本完整内容（含退出码）。
6. 补文件转目录的 git 操作步骤。
7. 再进入 Phase 0。

> 修正前不建议开始 Phase 1：1.2/1.3/1.4 都会撞上可见性问题，返工成本高。
