//! 项目级页面栏状态（V2-03 / O25）：数据模型、打开/激活/关闭与读取回包合并。
//!
//! 仅内存态 + 经 `view_state` v2 持久化的页面列表；不直接读盘写盘（正文来自 `asset/read`）。

#![allow(dead_code)] // 页面栏渲染/动作接入前暂未在非测试构建引用，接入后移除。

use std::collections::{BTreeMap, HashMap};

use crate::view_state::{PageKind, PageState, ProjectPages, ViewState};

/// 工作台页固定 id：不可关闭，也是无页时的回落页。
pub(crate) const WORKSPACE_ID: &str = "workspace";
/// 文件页 id 前缀：`file:<assetId>`。
pub(crate) const FILE_ID_PREFIX: &str = "file:";

/// `asset/read` 成功回包解析后的文件正文（仅内存，不落盘）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileBody {
    pub project_id: String,
    pub asset_id: String,
    pub path: String,
    pub content: String,
    pub content_hash: String,
    pub updated_at: i64,
}

/// 项目级页面栏全部状态：持久化页面集 + 仅内存的正文 / 错误 / 确认。
#[derive(Default)]
pub(crate) struct PagePane {
    /// 按项目 id 的页面集（与 view_state v2 的 `pages` 同构）。
    pub projects: BTreeMap<String, ProjectPages>,
    /// 按 `(project_id, asset_id)` 缓存的只读正文；切项目不串页。
    pub bodies: HashMap<(String, String), FileBody>,
    /// 按 `(project_id, asset_id)` 的读取错误文案（内核中文错误）。
    pub errors: HashMap<(String, String), String>,
    /// 未保存页关闭确认中的 page id（None = 无确认）。
    pub close_confirm: Option<String>,
}

impl PagePane {
    /// 确保项目有页面集，返回可变引用；缺省为仅工作台。
    pub fn project_mut(&mut self, project_id: &str) -> &mut ProjectPages {
        self.projects
            .entry(project_id.to_string())
            .or_insert_with(ProjectPages::workspace_only)
    }
    /// 当前激活页 id（缺项目或空串回落工作台）。
    pub fn active_page_id(&self, project_id: &str) -> String {
        self.projects
            .get(project_id)
            .map(|p| p.active_page.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| WORKSPACE_ID.to_string())
    }
    /// 激活页若是文件页，返回其 `assetId`。
    pub fn active_file_asset(&self, project_id: &str) -> Option<String> {
        let id = self.active_page_id(project_id);
        let asset = id.strip_prefix(FILE_ID_PREFIX)?;
        if asset.is_empty() {
            None
        } else {
            Some(asset.to_string())
        }
    }
    /// 打开或定位文件页：已存在则只激活并返回 false；新建并激活返回 true。
    pub fn open_file(&mut self, project_id: &str, asset_id: &str) -> bool {
        let page_id = format!("{FILE_ID_PREFIX}{asset_id}");
        let pages = self.project_mut(project_id);
        let created = if pages.pages.iter().any(|p| p.id == page_id) {
            false
        } else {
            pages.pages.push(PageState {
                id: page_id.clone(),
                kind: PageKind::File,
                asset_id: Some(asset_id.to_string()),
                path: String::new(),
                content_hash: String::new(),
                updated_at: 0,
                view_mode: "source".to_string(),
                dirty: false,
            });
            true
        };
        pages.active_page = page_id;
        created
    }
    /// 激活已有页；不存在或项目无记录返回 false。
    pub fn activate(&mut self, project_id: &str, page_id: &str) -> bool {
        let Some(pages) = self.projects.get_mut(project_id) else {
            return false;
        };
        if !pages.pages.iter().any(|p| p.id == page_id) {
            return false;
        }
        pages.active_page = page_id.to_string();
        true
    }
    /// 关闭页面：工作台不可关；关闭激活页回退到页表中前一个存活页（无则工作台）。
    pub fn close_page(&mut self, project_id: &str, page_id: &str) -> bool {
        if page_id == WORKSPACE_ID {
            return false;
        }
        let Some(pages) = self.projects.get_mut(project_id) else {
            return false;
        };
        let Some(idx) = pages.pages.iter().position(|p| p.id == page_id) else {
            return false;
        };
        pages.pages.remove(idx);
        if let Some(asset) = page_id.strip_prefix(FILE_ID_PREFIX) {
            let key = (project_id.to_string(), asset.to_string());
            self.bodies.remove(&key);
            self.errors.remove(&key);
        }
        if pages.active_page == page_id {
            let next = if idx > 0 {
                pages.pages[idx - 1].id.clone()
            } else {
                pages
                    .pages
                    .first()
                    .map(|p| p.id.clone())
                    .unwrap_or_else(|| WORKSPACE_ID.to_string())
            };
            pages.active_page = next;
        }
        true
    }
    /// 关闭该页是否需要确认（仅 dirty 文件页需要）。
    pub fn needs_confirm(&self, project_id: &str, page_id: &str) -> bool {
        self.projects
            .get(project_id)
            .and_then(|pp| pp.pages.iter().find(|p| p.id == page_id))
            .map(|p| p.kind == PageKind::File && p.dirty)
            .unwrap_or(false)
    }
    /// 合并 `asset/read` 成功回包：仅当该页仍存在于该项目时写入正文并清错误。
    pub fn apply_read(
        &mut self,
        project_id: &str,
        asset_id: &str,
        path: &str,
        content: &str,
        content_hash: &str,
        updated_at: i64,
    ) {
        let key = (project_id.to_string(), asset_id.to_string());
        let page_id = format!("{FILE_ID_PREFIX}{asset_id}");
        let Some(pages) = self.projects.get_mut(project_id) else {
            return;
        };
        let Some(page) = pages
            .pages
            .iter_mut()
            .find(|p| p.id == page_id && p.kind == PageKind::File)
        else {
            return;
        };
        page.path = path.to_string();
        page.content_hash = content_hash.to_string();
        page.updated_at = updated_at;
        self.errors.remove(&key);
        self.bodies.insert(
            key,
            FileBody {
                project_id: project_id.to_string(),
                asset_id: asset_id.to_string(),
                path: path.to_string(),
                content: content.to_string(),
                content_hash: content_hash.to_string(),
                updated_at,
            },
        );
    }
    /// 合并 `asset/read` 失败：仅当该页仍存在时记录错误并清掉旧正文。
    pub fn apply_read_error(&mut self, project_id: &str, asset_id: &str, message: &str) {
        let page_id = format!("{FILE_ID_PREFIX}{asset_id}");
        let exists = self
            .projects
            .get(project_id)
            .is_some_and(|pp| pp.pages.iter().any(|p| p.id == page_id));
        if !exists {
            return;
        }
        let key = (project_id.to_string(), asset_id.to_string());
        self.bodies.remove(&key);
        self.errors.insert(key, message.to_string());
    }
    /// 取项目下某资产的缓存正文。
    pub fn body(&self, project_id: &str, asset_id: &str) -> Option<&FileBody> {
        self.bodies
            .get(&(project_id.to_string(), asset_id.to_string()))
    }
    /// 取项目下某资产的读取错误。
    pub fn error(&self, project_id: &str, asset_id: &str) -> Option<&str> {
        self.errors
            .get(&(project_id.to_string(), asset_id.to_string()))
            .map(String::as_str)
    }
    /// 用已保存的视图态初始化项目页面集（v1 无 pages 时为空）。
    pub fn load_saved(&mut self, saved: &ViewState) {
        self.projects = saved.pages.clone();
    }
    /// 当前项目页面集快照（缺省默认工作台）。
    pub fn snapshot(&self, project_id: &str) -> ProjectPages {
        self.projects
            .get(project_id)
            .cloned()
            .unwrap_or_else(ProjectPages::workspace_only)
    }
    /// 写盘用页面集：并入当前项目（缺省补工作台），其余项目原样保留。
    pub fn export_pages(&self, active_project: &str) -> BTreeMap<String, ProjectPages> {
        let mut out = self.projects.clone();
        if !active_project.is_empty() {
            out.entry(active_project.to_string())
                .or_insert_with(ProjectPages::workspace_only);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_file_creates_then_locates_same_page() {
        let mut pane = PagePane::default();
        assert!(pane.open_file("p1", "a1"));
        assert!(!pane.open_file("p1", "a1"));
        assert_eq!(pane.active_file_asset("p1").as_deref(), Some("a1"));
        assert_eq!(pane.project_mut("p1").pages.len(), 2);
        assert!(pane.open_file("p1", "a2"));
        assert_eq!(pane.project_mut("p1").pages.len(), 3);
    }

    #[test]
    fn close_active_falls_back_to_previous_and_workspace_is_fixed() {
        let mut pane = PagePane::default();
        pane.open_file("p1", "a1");
        pane.open_file("p1", "a2");
        assert!(pane.close_page("p1", "file:a2"));
        assert_eq!(pane.active_page_id("p1"), "file:a1");
        assert!(pane.close_page("p1", "file:a1"));
        assert_eq!(pane.active_page_id("p1"), "workspace");
        assert!(!pane.close_page("p1", "workspace"));
        assert!(!pane.close_page("p1", "file:none"));
    }

    #[test]
    fn apply_read_merges_metadata_and_clears_error() {
        let mut pane = PagePane::default();
        pane.open_file("p1", "a1");
        pane.apply_read_error("p1", "a1", "非文本");
        assert_eq!(pane.error("p1", "a1"), Some("非文本"));
        pane.apply_read("p1", "a1", "/abs/a.md", "hello", "hash1", 1790000000000);
        assert!(pane.error("p1", "a1").is_none());
        let body = pane.body("p1", "a1").expect("正文应缓存");
        assert_eq!(body.content, "hello");
        let page = &pane.project_mut("p1").pages[1];
        assert_eq!(page.path, "/abs/a.md");
        assert_eq!(page.content_hash, "hash1");
        assert_eq!(page.updated_at, 1790000000000);
    }

    #[test]
    fn read_results_for_missing_page_or_other_project_are_dropped() {
        let mut pane = PagePane::default();
        pane.open_file("p1", "a1");
        pane.apply_read("p2", "a1", "/x", "late", "h", 1);
        assert!(pane.body("p2", "a1").is_none());
        pane.apply_read_error("p1", "a9", "err");
        assert!(pane.error("p1", "a9").is_none());
    }

    #[test]
    fn confirm_only_for_dirty_file_page() {
        let mut pane = PagePane::default();
        pane.open_file("p1", "a1");
        assert!(!pane.needs_confirm("p1", "file:a1"));
        pane.project_mut("p1").pages[1].dirty = true;
        assert!(pane.needs_confirm("p1", "file:a1"));
        assert!(!pane.needs_confirm("p1", "workspace"));
    }

    #[test]
    fn export_includes_active_project_and_v1_has_no_projects() {
        let mut pane = PagePane::default();
        pane.load_saved(&ViewState::default());
        assert!(pane.projects.is_empty());
        assert_eq!(pane.export_pages("p1").len(), 1);
        assert_eq!(pane.snapshot("p1").active_page, "workspace");
    }
}
