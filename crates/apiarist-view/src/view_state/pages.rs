//! 视图态 v2：`pages` 页面集的解析、裁剪与编码。

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::types::{PageKind, PageState, ProjectPages};

/// 工作台页的固定 id：不可关闭，也是 `activePage` 的回落值。
const WORKSPACE_ID: &str = "workspace";
/// 文件页 id 前缀：`file:<assetId>`，与落盘 `assetId` 必须一致。
const FILE_ID_PREFIX: &str = "file:";
/// `viewMode` 缺失或为空时的默认档（首期只有源码视图）。
const DEFAULT_VIEW_MODE: &str = "source";

/// 解析 `pages` 字段：键为项目 id，值为该项目的页面集。
///
/// 非对象、空项目 id、非对象条目一律跳过；条目内 `pages` 缺失或不是数组时
/// 视为空数组（该项目仍产出含工作台的页面集）。
pub fn parse_pages(v: Option<&Value>) -> BTreeMap<String, ProjectPages> {
    let mut out: BTreeMap<String, ProjectPages> = BTreeMap::new();
    let Some(obj) = v.and_then(Value::as_object) else {
        return out;
    };
    for (pid, entry) in obj {
        let pid = pid.trim();
        if pid.is_empty() {
            continue;
        }
        let Some(entry) = entry.as_object() else {
            continue;
        };
        let pages = parse_page_list(
            entry
                .get("pages")
                .and_then(Value::as_array)
                .map(Vec::as_slice),
        );
        let active_page =
            resolve_active_page(entry.get("activePage").and_then(Value::as_str), &pages);
        out.insert(pid.to_string(), ProjectPages { active_page, pages });
    }
    out
}

/// 把页面集编码回落盘的 `pages` 对象（键为项目 id）。
pub fn encode_pages(pages: &BTreeMap<String, ProjectPages>) -> Value {
    let mut out: Map<String, Value> = Map::new();
    for (pid, project) in pages {
        let list: Vec<Value> = project.pages.iter().map(encode_page).collect();
        out.insert(
            pid.clone(),
            json!({
                "activePage": project.active_page,
                "pages": list,
            }),
        );
    }
    Value::Object(out)
}

/// 逐项裁剪页面数组：按出现顺序保留、按 id 去重（先到先得），
/// 末尾保证至少有一个工作台页。
fn parse_page_list(items: Option<&[Value]>) -> Vec<PageState> {
    let mut pages: Vec<PageState> = Vec::new();
    if let Some(items) = items {
        for item in items {
            let Some(page) = parse_page(item) else {
                continue;
            };
            if pages.iter().any(|p| p.id == page.id) {
                continue;
            }
            pages.push(page);
        }
    }
    if !pages.iter().any(|p| p.id == WORKSPACE_ID) {
        pages.insert(0, PageState::workspace());
    }
    pages
}

/// 单项裁剪：只认 `workspace` 与 id 匹配的 `file:<assetId>`，其余（含
/// `browser:*`、缺 `assetId`、id 与 `assetId` 不一致）一律丢弃。
fn parse_page(item: &Value) -> Option<PageState> {
    let obj = item.as_object()?;
    let kind = obj.get("kind").and_then(Value::as_str)?;
    let id = obj.get("id").and_then(Value::as_str)?;
    match kind {
        "workspace" if id == WORKSPACE_ID => Some(PageState::workspace()),
        "file" => parse_file_page(obj, id),
        _ => None,
    }
}

/// 文件页裁剪：`assetId` 必须是非空字符串，且页 id 必须是 `file:<assetId>`。
fn parse_file_page(obj: &Map<String, Value>, id: &str) -> Option<PageState> {
    let asset_id = obj.get("assetId").and_then(Value::as_str)?;
    if asset_id.is_empty() || id != format!("{FILE_ID_PREFIX}{asset_id}") {
        return None;
    }
    Some(PageState {
        id: id.to_string(),
        kind: PageKind::File,
        asset_id: Some(asset_id.to_string()),
        path: text_field(obj, "path"),
        content_hash: text_field(obj, "contentHash"),
        updated_at: obj
            .get("updatedAt")
            .and_then(Value::as_i64)
            .unwrap_or_default(),
        view_mode: non_empty_field(obj, "viewMode")
            .unwrap_or(DEFAULT_VIEW_MODE)
            .to_string(),
        dirty: obj.get("dirty").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// `activePage` 取字符串 trim；不在页面集里（或缺失）时回落工作台。
fn resolve_active_page(raw: Option<&str>, pages: &[PageState]) -> String {
    let Some(raw) = raw else {
        return WORKSPACE_ID.to_string();
    };
    let active = raw.trim();
    if pages.iter().any(|p| p.id == active) {
        active.to_string()
    } else {
        WORKSPACE_ID.to_string()
    }
}

/// 字符串字段：缺失、非字符串或空串都按空串处理。
fn text_field(obj: &Map<String, Value>, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// 字符串字段：缺失、非字符串或 trim 后为空时返回 None（由调用方给默认值）。
fn non_empty_field<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// 单页编码：工作台页只落 id 与 kind，文件页落完整元数据。
fn encode_page(page: &PageState) -> Value {
    match &page.kind {
        PageKind::Workspace => json!({
            "id": WORKSPACE_ID,
            "kind": "workspace",
        }),
        PageKind::File => json!({
            "id": page.id,
            "kind": "file",
            "assetId": page.asset_id.as_deref().unwrap_or_default(),
            "path": page.path,
            "contentHash": page.content_hash,
            "updatedAt": page.updated_at,
            "viewMode": page.view_mode,
            "dirty": page.dirty,
        }),
    }
}
