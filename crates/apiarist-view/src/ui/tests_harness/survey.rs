//! 各视图的 selector 清单：给「结构层 / 交互层」用例提供寻址名单。
//!
//! 为什么单开一份：`debug_bounds` 只能按**已登记的 selector** 取盒子，测试想问
//! 「这个视图里该有 X 吗」必须先知道 X 的名字。这里按视图把固定 selector 分组列全，
//! 动态键（`session-{id}` / `cap-{kind}-{id}` 等）不进清单——它们要配合假内核数据，
//! 由具体用例按场景拼。
//!
//! 两份清单的分工：
//! - [`view_selectors`]：**默认态**（刚切进该视图、什么都没点）就该出现的节点。
//!   `ui/tests_view_surfaces.rs` 逐个断言其存在，漏挂 `.debug_selector()` 或用错名字即红。
//! - [`REVEALS`]：「点 X 出现 Y」表——按条件才出现的节点，由哪个触发器点开、
//!   再点哪里收回。用例点完触发器断言 Y 出现，点收回键断言 Y 消失。
//!
//! 新增可交互节点时两处都要登记，否则等于放弃对该节点的可测性。

/// rail 的 11 个一级视图 key（与 `View::key()` 一致，`view-{key}` / `rail-{key}` 同源）。
pub(crate) const VIEW_KEYS: &[&str] = &[
    "chat",
    "industry",
    "knowledge",
    "orchestration",
    "assets",
    "inbox",
    "archive",
    "audit",
    "capabilities",
    "models",
    "settings",
];

/// 全局壳层：任何视图下都在的节点。
/// 遮罩类（`modal-scrim` / `palette-list` / `status-reconnect` / `restart-kernel`）
/// 只在弹窗 / 命令面板 / 断线 / 内核停机时出现，归 [`REVEALS`] 与专项用例管。
pub(crate) const CHROME: &[&str] = &[
    "titlebar",
    "project-pill",
    "win-min",
    "win-max",
    "win-close",
    "kernel-info-open",
];

/// 「会话」：三栏（列表 / 消息流 / 检查器）+ composer + 页内 tab。
/// 会话头部胶囊、授权档、检查器条目要先选中会话才出现，见 [`REVEALS`]。
const CHAT: &[&str] = &[
    "view-chat",
    "new-session-industry-groups",
    "cfg-model",
    "cfg-effort",
    "cfg-temp",
    "cfg-tools",
    "cfg-security",
    "auth-mode-boundary",
    "apiarist-session-scroll",
    "apiarist-sess-col-collapse",
    "new-session",
    "session-search",
    "apiarist-message-scroll",
    "session-tab-messages",
    "session-tab-changes",
    "session-tab-logs",
    "composer-input",
    "composer-send",
    "apiarist-insp-collapse",
];

/// 「行业」：pack 列表 / 登记 / 导出 / 导入。选中 pack 后才有详情与链路。
const INDUSTRY: &[&str] = &[
    "view-industry",
    "ind-packs",
    "ind-pack-list",
    "ind-register",
    "ind-export",
    "ind-import-preview",
    "ind-import-confirm",
    "ind-auto-follow",
];

/// 「知识」：卡片 / 来源 / 快照。新增按钮点开才出现确认键。
///
/// 快照区顶部动作是**三态互斥**的（无快照→`kn-lock`；有未派生改动→`kn-regenerate`；
/// 一致→`kn-unlock`），默认态没有快照只会渲染 `kn-lock`。另两态由场景 26 / 27 断言，
/// 不要往这张「默认可见」表里加条件出现的键。
const KNOWLEDGE: &[&str] = &[
    "view-knowledge",
    "kn-scroll",
    "kn-cards",
    "kn-new-card",
    "kn-sources",
    "kn-new-src",
    "kn-snapshots",
    "kn-lock",
];

/// 「编排」：scope 切换 / task / 定时 / 事件日志 / 混沌。
/// 事件日志的分类筛选档常显，逐档登记（键=内核 category，不用中文文案）。
const ORCHESTRATION: &[&str] = &[
    "view-orchestration",
    "orch-scroll",
    "orch-create-toggle",
    "orch-reset",
    "orch-new-sched",
    "chaos-inject",
    "chaos-replay",
    "scope-proj",
    "scope-proj-assets",
    "scope-proj-knowledge",
    "orch-event-filter-all",
    "orch-event-filter-terminal",
    "orch-event-filter-control",
    "orch-event-filter-suspect",
    "orch-event-filter-fence",
    "orch-event-filter-scheduler",
];

/// 「资产」：列表 / 详情 / 检索 / 批量操作。
const ASSETS: &[&str] = &[
    "view-assets",
    "asset-scroll",
    "asset-list",
    "asset-detail",
    "asset-search-apply",
    "asset-register-toggle",
    "asset-batch-archive",
    "asset-batch-delete",
];

/// 「收件箱」：待确认项。条目与批量按钮都要有数据才出现。
const INBOX: &[&str] = &["view-inbox", "inbox-scroll"];

/// 「归档」。
const ARCHIVE: &[&str] = &["view-archive", "archive-list"];

/// 「审计」。条目行 selector 是 `audit-{id}`（动态）。
const AUDIT: &[&str] = &["view-audit", "audit-scroll", "audit-export", "audit-verify"];

/// 「能力」：分类列表 + 详情。详情面板要先选中一条能力。
const CAPABILITIES: &[&str] = &[
    "view-capabilities",
    "cap-list",
    "cap-body",
    "cap-contributions",
];

/// 「模型」。每行是 `model-row-{id}` / `model-check-{id}`（动态）。
const MODELS: &[&str] = &["view-models", "apiarist-models-refresh"];

/// 「设置」：分组表单。行内控件是 `setting-{key}` / `setting-toggle-{key}` /
/// `setting-step-{key}-{inc|dec}` / `setting-tier-{key}-{tier}`（动态，键=设置项 key）。
const SETTINGS: &[&str] = &[
    "view-settings",
    "settings-scroll",
    "settings-permissions",
    "settings-roles",
    "settings-restore-defaults",
];

/// 按视图 key 取该视图**默认态**就该出现的 selector。
pub(crate) fn view_selectors(key: &str) -> &'static [&'static str] {
    match key {
        "chat" => CHAT,
        "industry" => INDUSTRY,
        "knowledge" => KNOWLEDGE,
        "orchestration" => ORCHESTRATION,
        "assets" => ASSETS,
        "inbox" => INBOX,
        "archive" => ARCHIVE,
        "audit" => AUDIT,
        "capabilities" => CAPABILITIES,
        "models" => MODELS,
        "settings" => SETTINGS,
        // 新增一级视图时必须在这里补清单，否则守门用例的 key 遍历会漏掉它。
        _ => &[],
    }
}
