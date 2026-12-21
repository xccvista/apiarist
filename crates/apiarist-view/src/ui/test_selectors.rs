//! UI 语义标签契约表：固定名 selector 的**登记入口**。
//!
//! 如实说明（测试评审报告 P2）：生产代码里的 `.debug_selector()` 挂点多处是内联
//! 字符串字面量，本常量表只收敛了被测试跨文件共享的少数固定名；因此「改名即
//! 编译失败」并不成立——真正的一致性保证来自 `tests_selector_contract.rs` 的
//! 运行期核查（清单里每个固定名必须以字符串字面量出现在生产代码中）。
//! 新增固定 selector 优先在本表登记并引用常量；存量内联挂点逐步收编。
//!
//! 命名规范：
//!
//! - `{区域}-{组件}[-{键}]`，kebab-case；
//! - 只用稳定键（枚举 key / 实体 id / 请求 id），**绝不用中文文案**；
//! - 同一语义在一个视图内唯一。
//!
//! `debug_selector` 只在 debug 构建 + gpui `test-support` 特性下被记录
//! （见 gpui-pre `InteractiveElement::debug_selector`），release 构建为零成本 no-op。
//! 动态键的 selector（如 `session-{id}`）不走常量表，由渲染处的 `format!` 生成，
//! 命名规则与本表一致。
//!
//! `TITLEBAR` / `RAIL_CHAT` / `CONTRACT_FIXED` 只被 `#[cfg(test)]` 用例引用，
//! 非 test 编译单元里恒为 dead code，用 `cfg_attr(not(test), allow(...))` 标注
//! （`expect` 会在 test 编译单元里因「未触发」反向报错，不适用）。

/// 标题栏（拖动 / 状态区）。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const TITLEBAR: &str = "titlebar";

/// rail 一级视图入口：`rail-{View::key()}`，如 `rail-chat`、`rail-settings`。
/// 由 `shell::rail` 按枚举生成，不在此逐个登记；这里只放**固定**入口。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const RAIL_CHAT: &str = "rail-chat";
pub(crate) const RAIL_MORE: &str = "rail-more";

// 动态键（不进常量表，渲染处 `format!` 生成）：
// - 会话列表行 `session-{session_id}`（含 `.id()`，点击选中）；
// - 结束按钮 `session-end-{session_id}`；
// - 筛选 chips `session-filter-{key}`；排序档 `session-sort-{key}`。
// 命名规则与本表一致。
// - scope 卡视觉部件（走查 #4，只读不可点）：`scope-progress-{id}` 分段进度条、
//   `scope-kinddist-{id}` kind 分布行；前缀 `scope-` 已在 DYNAMIC_PREFIXES 登记。

/// 会话输入框（多行 Textarea）。Enter 发送的落点。
pub(crate) const COMPOSER_INPUT: &str = "composer-input";

/// 发送 / 插话按钮（busy 时同一按钮改文案为「插话」，selector 不变）。
pub(crate) const COMPOSER_SEND: &str = "composer-send";

/// 停止按钮（运行中出现）。
pub(crate) const COMPOSER_STOP: &str = "composer-stop";

/// 消息气泡（整列容器）：`msg-{message_key}`。message_key 是稳定键
/// （落库消息用内核 id，乐观消息用 `local-{seq}`）。
pub(crate) const MSG_PREFIX: &str = "msg-";

/// 流式正文气泡（生成中，带光标）。
pub(crate) const STREAMING_TEXT: &str = "streaming-text";

/// 授权卡片容器：`approval-card-{request_id}`。
/// 三档裁定按钮：`approval-once-{request_id}` / `approval-session-{request_id}` /
/// `approval-deny-{request_id}`。
pub(crate) const APPROVAL_ONCE_PREFIX: &str = "approval-once-";
pub(crate) const APPROVAL_SESSION_PREFIX: &str = "approval-session-";
pub(crate) const APPROVAL_DENY_PREFIX: &str = "approval-deny-";
pub(crate) const APPROVAL_CARD_PREFIX: &str = "approval-card-";

/// 编排页行内答题面板（D8；条件渲染——human 决策节点等待作答时在该 task 行下展开，
/// 同一时刻至多一个，故用固定名）。动态键（`task-` 前缀已登记）：
/// 作答入口 `task-answer-{task_id}`、选项 chip `task-answer-opt-{序号}`、
/// 派生徽标 `task-derived-{task_id}`（序号/后缀都是稳定键，不用选项文案——文案可中文）。
pub(crate) const ORCH_ASK_PANEL: &str = "task-answer-panel";
pub(crate) const ORCH_ASK_QUESTION: &str = "task-answer-question";
pub(crate) const ORCH_ASK_NOTE: &str = "task-answer-note";
pub(crate) const ORCH_ASK_HINT: &str = "task-answer-hint";
pub(crate) const ORCH_ASK_CONFIRM: &str = "task-answer-confirm";
pub(crate) const ORCH_ASK_CANCEL: &str = "task-answer-cancel";

/// 「新建编排」面板子任务编辑区（台账 C5b / C5c）：「加任务」按钮为固定名；
/// 行内为动态键 `orch-task-row-{i}`（i=行号），后缀 `-title` / `-kind` /
/// `-model` / `-command` / `-del` / `-deps` / `-role` / `-ask-question` /
/// `-ask-options` / `-ask-branches`，行容器 `orch-task-row-{i}`（前缀已登记）。
pub(crate) const ORCH_TASK_ADD: &str = "orch-task-add";

/// 新建会话按钮（会话列头部）。
pub(crate) const NEW_SESSION: &str = "new-session";

/// 设置页「Agent 角色配置」区块（V2-14 / FR-MODEL-06）：区块容器、新建按钮、
/// 编辑器及编辑器内的输入框 / 按钮 / 提示条。动态键（前缀已在 DYNAMIC_PREFIXES
/// 登记）：`role-row-{id}`、`role-preview-{id}`、`role-prompt-preview-{id}`、
/// `role-edit-{id}`、`role-copy-{id}`、`role-disable-{id}`、`role-enable-{id}`。
pub(crate) const SETTINGS_ROLES: &str = "settings-roles";
pub(crate) const ROLE_CREATE: &str = "role-create";
pub(crate) const ROLE_EDITOR: &str = "role-editor";
pub(crate) const ROLE_EDITOR_NAME: &str = "role-editor-name";
pub(crate) const ROLE_EDITOR_MODEL: &str = "role-editor-model";
pub(crate) const ROLE_EDITOR_PROMPT: &str = "role-editor-prompt";
pub(crate) const ROLE_EDITOR_SAVE: &str = "role-editor-save";
pub(crate) const ROLE_EDITOR_CANCEL: &str = "role-editor-cancel";
pub(crate) const ROLE_EDITOR_ERROR: &str = "role-editor-error";
pub(crate) const ROLE_EDITOR_CONFLICT: &str = "role-editor-conflict";
pub(crate) const ROLE_EDITOR_RELOAD: &str = "role-editor-reload";
pub(crate) const ROLE_EDITOR_CONFIRM: &str = "role-editor-confirm";
pub(crate) const ROLE_EDITOR_CONFIRM_DISCARD: &str = "role-editor-confirm-discard";
pub(crate) const ROLE_EDITOR_CONFIRM_KEEP: &str = "role-editor-confirm-keep";

/// 项目级页面栏（V2-03 / O25）：容器、固定工作台页、资产页「在页面中打开」入口、文件页正文、
/// 未保存页关闭确认条及其两个按钮。动态键见 DYNAMIC_PREFIXES：
/// `page-tab-file-{assetId}`、`page-tab-close-{assetId}`、`page-file-error-{assetId}`。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const PAGE_BAR: &str = "page-bar";
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const PAGE_TAB_WORKSPACE: &str = "page-tab-workspace";
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const ASSET_OPEN_PAGE: &str = "asset-open-page";
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const PAGE_FILE_BODY: &str = "page-file-body";
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const PAGE_CLOSE_CONFIRM: &str = "page-close-confirm";
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const PAGE_CLOSE_CONFIRM_DISCARD: &str = "page-close-confirm-discard";
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const PAGE_CLOSE_CONFIRM_KEEP: &str = "page-close-confirm-keep";

/// 会话搜索框（会话列头部）。按名称子串过滤会话列表。
pub(crate) const SESSION_SEARCH: &str = "session-search";

/// 动态键 selector 的**前缀**清单：这些名字由渲染处 `format!` 拼出，源码里不存在
/// 完整字面量，因此守门用例的「字面量必须出现在生产代码」核查会跳过它们。
/// 新增动态前缀要在这里登记，否则核查会把 `format!` 生成的名字误判成挂点缺失。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const DYNAMIC_PREFIXES: &[&str] = &[
    "view-",
    "rail-",
    "msg-",
    "session-",
    "inspector-tab-",
    "session-tab-",
    "dir-pick-",
    "setting-",
    "approval-once-",
    "approval-session-",
    "approval-deny-",
    "approval-card-",
    "asset-",
    "audit-",
    "inbox-",
    "cap-",
    "kn-reader-", // bind、watch、links、shape、follow、route、export 和稳定节点、候选、句子 ID
    "kn-",
    "ind-",
    "insp-",
    "chain-",
    "schedule-",
    "scope-",
    "task-",
    "orch-event-",
    "orch-task-row-",
    "orch-create-mode-",
    "model-",
    "archive-",
    "slash-item-",
    "changeset-",
    "grant-",
    "source-",
    "copy-msg-",
    "reasoning-toggle-",
    "tool-toggle-",
    "role-row-",
    "role-preview-",
    "role-prompt-preview-",
    "role-edit-",
    "role-copy-",
    "role-disable-",
    "role-enable-",
    "page-tab-file-",
    "page-tab-close-",
    "page-file-error-",
];

/// 斜杠命令菜单（输入框以 `/` 开头时出现）：容器 `slash-menu`，
/// 候选行 `slash-item-{slug}`（用命令 slug 这个稳定键，不用序号——筛选后序号会变）。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const SLASH_MENU: &str = "slash-menu";

/// 契约表全集：守门用例（`ui/tests_selector_contract.rs`）逐条断言**默认会话视图**里
/// 确实渲染过。只列固定名且默认可见的；`composer-stop`（仅运行中出现）与动态键
/// （`session-*` / `msg-*` / `approval-*`）的覆盖由具体用例按场景断言。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const CONTRACT_FIXED: &[&str] = &[
    TITLEBAR,
    RAIL_CHAT,
    COMPOSER_INPUT,
    COMPOSER_SEND,
    NEW_SESSION,
];
