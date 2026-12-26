//! 视图态数据结构与几何常量。

use std::collections::BTreeMap;

/// 文件格式版本：encode 恒写 2；parse 兼容读 1（v1 无 pages 字段）。不认识的版本一律忽略（可重建，不做迁移）。
pub const VERSION: u64 = 2;

/// 窗口宽高下限：低于此值的几何视为损坏，不应用（回退默认窗口）。
pub const MIN_WIDTH: u32 = 390;
pub const MIN_HEIGHT: u32 = 400;
/// 宽高上限：挡住明显的坏值（防 i32 溢出、超大多显示器拼接）。
pub const MAX_WIDTH: u32 = 16384;
pub const MAX_HEIGHT: u32 = 16384;
/// 虚拟桌面边界：没有可靠的显示屏清单时只做保守夹取，保证窗口仍可被抓到。
pub const VIRTUAL_WIDTH: i32 = 12000;
pub const VIRTUAL_HEIGHT: i32 = 8000;
/// 越界夹取后至少留在可视区的像素（标题栏所在上边 + 左侧）。
pub const MIN_VISIBLE: i32 = 120;

/// 主窗口几何（全局坐标，逻辑像素）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// 页面类型：固定的工作台页，或指向某个资源文件的页。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageKind {
    Workspace,
    File,
}

/// 单个页面的持久化状态（ADR 0039）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageState {
    pub id: String,
    pub kind: PageKind,
    pub asset_id: Option<String>,
    pub path: String,
    pub content_hash: String,
    pub updated_at: i64,
    pub view_mode: String,
    pub dirty: bool,
}

/// `PageState` 的构造辅助。
impl PageState {
    pub fn workspace() -> Self {
        Self {
            id: "workspace".to_string(),
            kind: PageKind::Workspace,
            asset_id: None,
            path: String::new(),
            content_hash: String::new(),
            updated_at: 0,
            view_mode: String::new(),
            dirty: false,
        }
    }
}

/// 单个项目的页面集：当前激活页 id + 页面列表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectPages {
    pub active_page: String,
    pub pages: Vec<PageState>,
}

/// `ProjectPages` 的构造辅助。
impl ProjectPages {
    /// 第二批页面栏挂载时用于渲染无记录项目的默认页面集。
    #[allow(dead_code)]
    pub fn workspace_only() -> Self {
        Self {
            active_page: "workspace".to_string(),
            pages: vec![PageState::workspace()],
        }
    }
}

/// `view-state.json` 的内容。缺字段按默认处理。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewState {
    /// tab 列表（会话 id），按最近激活时间排序
    pub tabs: Vec<String>,
    /// 激活的会话 id（必须能在 tabs 里找到，否则取第一个）
    pub active: Option<String>,
    /// 主窗口几何；缺失或不可信时为 None（用默认窗口）
    pub window: Option<WindowRect>,
    /// 领域事件游标（P2-6）：断线重连后从 `eventCursor + 1` 增量拉取。
    /// 老版本文件缺字段时按 0 处理，不影响 tab / 几何恢复。
    pub event_cursor: i64,
    /// 用户手动折叠检查器（#119 的 `S.inspOpen`，反向存储使默认值为「显示」）。
    /// 缺字段按 `false` 处理，老文件照常恢复。
    pub inspector_collapsed: bool,
    /// 用户手动折叠会话列（#12 / 原型 2870 `toggle-sesscol`），同样只记用户意图。
    pub session_list_collapsed: bool,
    /// 会话列排序档（#117 的 `S.sessSort`）。存 key 字符串（active/name/assets），
    /// 缺字段或值不认识时按默认档「最近活跃」处理。
    pub session_sort: String,
    /// 按项目 id 的页面集（ADR 0039）；缺省为空，各项目缺省即默认工作台。
    pub pages: BTreeMap<String, ProjectPages>,
}
