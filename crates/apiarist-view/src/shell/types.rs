//! 工作台外壳：视图枚举、常量与拖拽句柄。

use std::rc::Rc;

/// rail 项点击回调：`Fn(View, &mut Window, &mut App)` 的共享句柄（3 个模块共用）。
pub(crate) type RailSelectCb = Rc<dyn Fn(super::View, &mut gpui_kit::Window, &mut gpui_kit::App)>;
/// 标题栏动作回调：`Fn(&mut Window, &mut App)` 的共享句柄。
pub(crate) type ShellActionCb = Rc<dyn Fn(&mut gpui_kit::Window, &mut gpui_kit::App)>;

/// 标题栏高度（需求 §5.1；原型 `--tb` 44px）。
pub const TITLEBAR_H: f32 = 44.0;
/// 左侧 rail 固定宽度（需求 §5.4；原型 `--rail` 68px）。
pub const RAIL_W: f32 = 68.0;
/// 会话列宽度（需求 §6.1）。
pub const SESSION_COL_W: f32 = 292.0;
/// 检查器宽度（需求 §6.1）。
pub const INSPECTOR_W: f32 = 328.0;
/// 窄屏断点：视口宽度低于此值收起检查器（需求 §5.7）。
pub const INSPECTOR_MIN_W: f32 = 1180.0;

/// 一级视图（rail 入口）。会话是当前批次的完整实现，其余为占位页。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Sessions,
    Industry,
    Knowledge,
    Orchestration,
    Assets,
    Inbox,
    Archive,
    Audit,
    Capabilities,
    Models,
    Settings,
}

impl View {
    /// 中文标签（rail 下方文字与占位页标题）。
    pub fn label(self) -> &'static str {
        match self {
            View::Sessions => "会话",
            View::Industry => "行业",
            View::Knowledge => "知识",
            View::Orchestration => "编排",
            View::Assets => "资产",
            View::Inbox => "收件箱",
            View::Archive => "归档",
            View::Audit => "审计",
            View::Capabilities => "能力",
            View::Models => "模型",
            View::Settings => "设置",
        }
    }

    /// rail 图标（Lucide 内置资源路径，随 `gpui_kit::assets` 打包）。
    ///
    /// 直接给路径而不是 `component::IconName`：组件层只挑了几十个常用图标，
    /// 而 rail 需要「流程 / 归档 / 卷轴 / 拼图」这些它没收录的语义图标；
    /// 应用资产源就是完整的 Lucide 集合，路径取得到。
    ///
    /// 选型按**语义**而不是形似：会话=对话气泡、行业=楼宇、编排=流程图、
    /// 审计=卷轴（留痕），避免「设置齿轮」一图多义。
    pub fn icon_path(self) -> &'static str {
        match self {
            View::Sessions => "icons/messages-square.svg",
            View::Industry => "icons/building-2.svg",
            View::Knowledge => "icons/book-open.svg",
            View::Orchestration => "icons/workflow.svg",
            View::Assets => "icons/folder-open.svg",
            View::Inbox => "icons/inbox.svg",
            View::Archive => "icons/archive.svg",
            View::Audit => "icons/scroll-text.svg",
            View::Capabilities => "icons/puzzle.svg",
            View::Models => "icons/cpu.svg",
            View::Settings => "icons/settings.svg",
        }
    }

    /// 元素 id 片段。
    pub fn key(self) -> &'static str {
        match self {
            View::Sessions => "chat",
            View::Industry => "industry",
            View::Knowledge => "knowledge",
            View::Orchestration => "orchestration",
            View::Assets => "assets",
            View::Inbox => "inbox",
            View::Archive => "archive",
            View::Audit => "audit",
            View::Capabilities => "capabilities",
            View::Models => "models",
            View::Settings => "settings",
        }
    }
}

/// rail 三组主入口的顺序：工作 / 治理 / 能力（需求 §4.1）。
/// 「设置」不在分组内，固定在 rail 底部（见 [`rail`]）。
pub const GROUPS: [(&str, &[View]); 3] = [
    (
        "工作",
        &[
            View::Sessions,
            View::Industry,
            View::Knowledge,
            View::Orchestration,
            View::Assets,
        ],
    ),
    ("治理", &[View::Inbox, View::Archive, View::Audit]),
    ("能力", &[View::Capabilities, View::Models]),
];

/// 全部一级视图（供启动参数解析与遍历使用）。
pub const ALL: [View; 11] = [
    View::Sessions,
    View::Industry,
    View::Knowledge,
    View::Orchestration,
    View::Assets,
    View::Inbox,
    View::Archive,
    View::Audit,
    View::Capabilities,
    View::Models,
    View::Settings,
];

impl View {
    /// 由 [`View::key`] 反查；未知值返回 `None`（启动参数容错）。
    pub fn from_key(key: &str) -> Option<Self> {
        ALL.into_iter().find(|v| v.key() == key)
    }
}

pub fn bottom_nav_at(width: f32) -> bool {
    width <= 630.
}

pub fn auto_fold_sessions(width: f32) -> bool {
    width <= 880.
}

/// 视口宽度是否足以放下检查器（V2.20）。
pub fn inspector_visible_at(width: f32) -> bool {
    width >= INSPECTOR_MIN_W
}

/// 会话 id 短码：只展示前 8 个字符（检查器里用于人工核对）。
pub fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

#[derive(Clone, Copy)]
pub struct ProjectCapsule<'a> {
    pub industry: Option<&'a str>,
    pub name: &'a str,
    pub industry_rev: Option<i64>,
}

/// 标题栏「已按下、等一次移动」的待命标志。
///
/// **必须由宿主实体跨帧持有**（见 [`new_drag_armed`]）。用渲染期新建的
/// `Rc<Cell<bool>>` 会立刻失效：视图因内核事件频繁 `notify` 重绘，每次重绘都会
/// 产出新的 Cell，按下时置的 `true` 在下一帧就丢了，`on_mouse_move` 永远读到
/// `false`，于是窗口**一次也拖不动**。
pub type DragArmed = Rc<std::cell::Cell<bool>>;

/// 新建一份待命标志；`ApiaristView::new` 里建一次，之后每帧传引用。
pub fn new_drag_armed() -> DragArmed {
    Rc::new(std::cell::Cell::new(false))
}
