//! 视图态文件的读写、编解码与裁剪。

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use super::*;

pub fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("view-state.json")
}

/// 读取视图态。文件不存在、读失败、解析失败、版本不兼容都返回 None。
pub fn load() -> Option<ViewState> {
    load_from(&state_path(&apiarist_core::paths::data_dir()))
}

pub fn load_from(path: &Path) -> Option<ViewState> {
    let raw = std::fs::read_to_string(path).ok()?;
    parse(&raw)
}

/// 写盘：同目录 tmp 文件 + rename 原子替换；失败只打 stderr，不影响界面。
pub fn save(state: &ViewState) {
    let path = state_path(&apiarist_core::paths::data_dir());
    if let Err(e) = save_to(&path, state) {
        eprintln!("apiarist-view: 写入视图态失败（{}）：{e}", path.display());
    }
}

pub fn save_to(path: &Path, state: &ViewState) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("view-state.json");
    let tmp = path.with_file_name(format!("{file_name}.tmp.{}", std::process::id()));
    std::fs::write(&tmp, encode(state))?;
    // 同目录 rename：Unix 原子替换；Windows 上 std 也带 MOVEFILE_REPLACE_EXISTING。
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

pub fn encode(state: &ViewState) -> String {
    let window = state
        .window
        .map(|r| json!({ "x": r.x, "y": r.y, "w": r.w, "h": r.h }));
    json!({
        "version": VERSION,
        "tabs": state.tabs,
        "active": state.active,
        "window": window,
        "eventCursor": state.event_cursor,
        "inspectorCollapsed": state.inspector_collapsed,
        "sessionListCollapsed": state.session_list_collapsed,
        "sessionSort": state.session_sort,
        "pages": encode_pages(&state.pages),
    })
    .to_string()
}

/// 解析视图态。**不做**与内核会话列表的比对（那是 [`prune_tabs`] 的事）。
pub fn parse(raw: &str) -> Option<ViewState> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let version = v.get("version")?.as_u64()?;
    if version != 1 && version != VERSION {
        return None;
    }
    let mut tabs: Vec<String> = Vec::new();
    if let Some(arr) = v.get("tabs").and_then(|t| t.as_array()) {
        for item in arr {
            let Some(id) = item.as_str() else { continue };
            let id = id.trim();
            if !id.is_empty() && !tabs.iter().any(|t| t == id) {
                tabs.push(id.to_string());
            }
        }
    }
    let active = v
        .get("active")
        .and_then(|a| a.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let window = v.get("window").and_then(parse_window);
    let event_cursor = v
        .get("eventCursor")
        .and_then(|c| c.as_i64())
        .unwrap_or_default()
        .max(0);
    Some(ViewState {
        tabs,
        active,
        window,
        event_cursor,
        inspector_collapsed: v
            .get("inspectorCollapsed")
            .and_then(|c| c.as_bool())
            .unwrap_or_default(),
        session_list_collapsed: v
            .get("sessionListCollapsed")
            .and_then(|c| c.as_bool())
            .unwrap_or_default(),
        session_sort: v
            .get("sessionSort")
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_string(),
        pages: parse_pages(v.get("pages")),
    })
}

fn parse_window(v: &Value) -> Option<WindowRect> {
    let rect = WindowRect {
        x: i32::try_from(v.get("x")?.as_i64()?).ok()?,
        y: i32::try_from(v.get("y")?.as_i64()?).ok()?,
        w: u32::try_from(v.get("w")?.as_u64()?).ok()?,
        h: u32::try_from(v.get("h")?.as_u64()?).ok()?,
    };
    sanitize_window(rect)
}

/// 窗口几何校验：宽高必须在 [MIN, MAX] 内，位置夹回虚拟桌面可视区。
/// 返回 None 表示这组几何不可信（用默认窗口），否则返回夹取后的几何。
pub fn sanitize_window(rect: WindowRect) -> Option<WindowRect> {
    if rect.w < MIN_WIDTH || rect.h < MIN_HEIGHT {
        return None;
    }
    if rect.w > MAX_WIDTH || rect.h > MAX_HEIGHT {
        return None;
    }
    let w = rect.w as i64;
    // 左上角至少要留 MIN_VISIBLE 像素在虚拟桌面内，避免窗口整块跑到屏幕外找不回来。
    let max_x = VIRTUAL_WIDTH as i64 - MIN_VISIBLE as i64;
    let max_y = VIRTUAL_HEIGHT as i64 - MIN_VISIBLE as i64;
    let min_x = (MIN_VISIBLE as i64 - w).min(max_x);
    let min_y = 0i64.min(max_y);
    Some(WindowRect {
        x: (rect.x as i64).clamp(min_x, max_x) as i32,
        y: (rect.y as i64).clamp(min_y, max_y) as i32,
        w: rect.w,
        h: rect.h,
    })
}

/// 丢弃内核里已不存在的会话 id（会话是否存在以 `session/list` 为准），
/// 同时去重并保持原有顺序。
pub fn prune_tabs(tabs: &[String], existing: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tabs {
        if existing.iter().any(|e| e == t) && !out.iter().any(|o| o == t) {
            out.push(t.clone());
        }
    }
    out
}

/// 激活项必须在 tab 列表里，否则取第一个（列表为空则无激活项）。
pub fn resolve_active(tabs: &[String], active: Option<&str>) -> Option<String> {
    match active {
        Some(a) if tabs.iter().any(|t| t == a) => Some(a.to_string()),
        _ => tabs.first().cloned(),
    }
}
