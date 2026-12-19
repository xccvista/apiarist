//! 路径选择：调系统原生对话框选目录 / 选文件，选完把路径写回对应的输入框。
//!
//! 为什么用 `rfd` 而不是自绘浏览器：原生框自带最近使用、隐藏项开关与平台快捷键，
//! 也不必在视图里重写一遍文件系统遍历。Linux 走 xdg-desktop-portal（`ashpd` 已由
//! `gpui-base` 带进依赖树），Windows 走 `IFileOpenDialog`，macOS 走 `NSOpenPanel`。
//!
//! ⚠️ **只能用 `AsyncFileDialog`**：同步的 `FileDialog::pick_*` 会阻塞调用线程，而
//! gpui 是单主线程事件循环，直接调会把整个窗口冻住。对话框在 `cx.spawn` 里 await，
//! 回来后要用 `AppContext::with_window` 把 `Window` 取回来——`InputState::set_value`
//! 的签名要 `&mut Window`，而 `Context::spawn` 只给 `&mut AsyncApp`。
//!
//! 输入框保留不删：它仍是唯一真值源，选择器只负责把路径写进去。这样「新建会话目录
//! 留空＝内核自动分配」与改绑弹窗的预填行为都不用改。

use std::path::{Path, PathBuf};

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::InteractiveElement;
use rfd::AsyncFileDialog;

use crate::ui::*;

/// 选完之后写回哪个输入框。一个目标对一个输入框，不再细分。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DirPick {
    /// 新建会话的工作目录（留空＝内核自动分配）
    NewSession,
    /// 改绑某个会话的工作目录
    RebindSession,
    /// 改绑当前项目的根目录
    RebindProject,
    /// 新建项目实例的根目录
    ProjectRoot,
    /// 已有项目只读预览的根目录
    PreviewRoot,
    /// 资产登记的文件路径（选文件，不是选目录）
    AssetFile,
}

impl DirPick {
    /// 元素 id 用的短名。
    fn slug(self) -> &'static str {
        match self {
            Self::NewSession => "new-session",
            Self::RebindSession => "rebind-session",
            Self::RebindProject => "rebind-project",
            Self::ProjectRoot => "project-root",
            Self::PreviewRoot => "preview-root",
            Self::AssetFile => "asset-file",
        }
    }

    /// 对话框标题。
    fn title(self) -> &'static str {
        match self {
            Self::AssetFile => "选择要登记的文件",
            Self::NewSession | Self::RebindSession => "选择工作目录",
            Self::RebindProject | Self::ProjectRoot | Self::PreviewRoot => "选择项目目录",
        }
    }

    /// 对话框右下角的格式说明（Linux portal 与 macOS 会显示）。
    fn format_label(self) -> &'static str {
        if self == Self::AssetFile {
            "文件"
        } else {
            "目录"
        }
    }

    /// 选完写进状态栏的前缀，让用户看得出这次改的是哪一条路径。
    fn picked_label(self) -> &'static str {
        match self {
            Self::NewSession => "会话工作目录",
            Self::RebindSession => "新工作目录",
            Self::RebindProject | Self::ProjectRoot | Self::PreviewRoot => "项目目录",
            Self::AssetFile => "登记路径",
        }
    }

    fn is_file(self) -> bool {
        self == Self::AssetFile
    }
}

/// 目标对应的输入框实体。
fn target_input(this: &ApiaristView, target: DirPick) -> Entity<InputState> {
    match target {
        DirPick::NewSession => this.ns_dir.clone(),
        DirPick::RebindSession => this.rb_dir.clone(),
        DirPick::RebindProject => this.pj_dir.clone(),
        DirPick::ProjectRoot => this.ind_project_dir.clone(),
        DirPick::PreviewRoot => this.preview.root.clone(),
        DirPick::AssetFile => this.asset_reg_path.clone(),
    }
}

/// 家目录。取不到就退回当前目录，由对话框自己决定起点。
fn home_dir() -> PathBuf {
    for key in ["HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(key) {
            let path = PathBuf::from(value);
            if path.is_dir() {
                return path;
            }
        }
    }
    PathBuf::from(".")
}

/// 由输入框现值推对话框起点：选文件取其父目录，选目录取其自身；现值为空或不可用时
/// 退回 `home`。纯函数，便于单测。
fn start_from_current(current: &str, is_file: bool, home: &Path) -> PathBuf {
    let trimmed = current.trim();
    if trimmed.is_empty() {
        return home.to_path_buf();
    }
    let path = Path::new(trimmed);
    let candidate = if is_file { path.parent() } else { Some(path) };
    match candidate.filter(|dir| dir.is_dir()) {
        Some(dir) => dir.to_path_buf(),
        None => home.to_path_buf(),
    }
}

impl ApiaristView {
    /// 路径输入框 + 「浏览…」按钮的一行。五个目录入口共用，免得每处重拼一遍 flex 行。
    pub(crate) fn dir_input_row(&self, view: &Entity<Self>, target: DirPick) -> AnyElement {
        let input = target_input(self, target);
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(Input::new(&input).w_full()))
            .child(self.dir_pick_button(view, target))
            .into_any()
    }

    /// 「浏览…」按钮：点开系统原生对话框，选完写回 `target` 对应的输入框。
    fn dir_pick_button(&self, view: &Entity<Self>, target: DirPick) -> AnyElement {
        let v = view.clone();
        div()
            .id(format!("dir-pick-{}", target.slug()))
            .debug_selector(|| format!("dir-pick-{}", target.slug()))
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .text_xs()
            .text_color(rgb(ACCENT))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                AppContext::update_entity(cx, &v, |this, cx| {
                    open_dir_pick(this, target, cx);
                });
            })
            .child("浏览…")
            .into_any()
    }
}

/// `open_dir_pick` 的准备段：目标输入框 + 对话框起点目录。
///
/// ⚠️ 只接 `&ApiaristView`，**绝不**在这里 `cx.read_entity(view, …)`：调用链是
/// `on_click` → `update_entity`，此刻 gpui 已对 `ApiaristView` 加了写租约（实体被暂时从
/// 实体表摘出，见 gpui-pre `entity_map.rs::lease_inner`），再读同一个实体会撞上双重
/// 租约断言 `cannot read ApiaristView while it is already being updated`
/// （`double_lease_panic`）。那是**主线程 panic**，进程直接退出——
/// 就是「点『浏览…』整个程序异常退出」的根因。
fn dir_pick_prep(this: &ApiaristView, target: DirPick, cx: &App) -> (Entity<InputState>, PathBuf) {
    let input = target_input(this, target);
    let current = input.read(cx).value().to_string();
    (
        input,
        start_from_current(&current, target.is_file(), &home_dir()),
    )
}

/// 打开系统对话框，把选中的路径写回 `target` 对应的输入框。
///
/// `this` 必须是 `update_entity` 交出来的当前 `ApiaristView`（缘由见 [`dir_pick_prep`]）。
/// 对话框不阻塞主线程；取消不改动。
fn open_dir_pick(this: &ApiaristView, target: DirPick, cx: &mut Context<ApiaristView>) {
    let (input, start) = dir_pick_prep(this, target, cx);
    let entity_id = cx.entity_id();
    let label = target.picked_label();
    let dialog = AsyncFileDialog::new()
        .set_title(target.title())
        .set_format_label(target.format_label())
        .set_directory(start);
    let as_file = target.is_file();

    cx.spawn(async move |this, cx| {
        let picked = if as_file {
            dialog.pick_file().await
        } else {
            dialog.pick_folder().await
        };
        // 用户取消不是错误：不写状态栏，也不动输入框。
        let Some(handle) = picked else {
            return;
        };
        let text = handle.path().to_string_lossy().into_owned();
        // `with_window` 返回 None 只可能是窗口/实体已经没了，此时写回没有意义，静默。
        let _ = cx.with_window(entity_id, |window, cx| {
            let _ = this.update(cx, |this, cx| {
                cx.update_entity(&input, |st, st_cx| {
                    st.set_value(text.clone(), window, st_cx)
                });
                this.status = format!("{label}：{text}");
                cx.notify();
            });
        });
    })
    .detach();
}

#[cfg(test)]
mod tests;
