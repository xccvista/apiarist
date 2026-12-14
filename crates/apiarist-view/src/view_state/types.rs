//! 视图态数据结构与几何常量。

/// 文件格式版本。不认识的版本一律忽略（可重建，不做迁移）。
pub const VERSION: u64 = 1;

/// 窗口宽高下限：低于此值的几何视为损坏，不应用（回退默认窗口）。
pub const MIN_WIDTH: u32 = 640;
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
}
