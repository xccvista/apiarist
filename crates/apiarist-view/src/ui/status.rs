//! 会话状态分类（供渲染与徽标着色共用）。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiState {
    Empty,
    Loading,
    Error,
    Offline,
    Quota,
    Conflict,
    Closed,
    Pending,
    Info,
}

pub(crate) fn classify_status(raw: &str) -> UiState {
    let s = raw.to_ascii_lowercase();
    if s.contains("断开") || s.contains("重连") || s.contains("offline") || s.contains("disconnect")
    {
        return UiState::Offline;
    }
    if s.contains("配额") || s.contains("quota") || s.contains("限额") || s.contains("超限") {
        return UiState::Quota;
    }
    if s.contains("冲突") || s.contains("conflict") {
        return UiState::Conflict;
    }
    if s.contains("失败") || s.contains("错误") || s.contains("error") {
        return UiState::Error;
    }
    if s.contains("生成中")
        || s.contains("加载")
        || s.contains("loading")
        || s.contains("连接内核中")
    {
        return UiState::Loading;
    }
    if s.contains("关闭") || s.contains("closed") {
        return UiState::Closed;
    }
    if s.contains("等待") || s.contains("pending") || s.contains("待") {
        return UiState::Pending;
    }
    if s.contains("空") || s.contains("empty") || s.contains("暂无") {
        return UiState::Empty;
    }
    UiState::Info
}
