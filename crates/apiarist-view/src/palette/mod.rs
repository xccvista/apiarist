//! 命令面板（Ctrl+K）：纯数据与过滤逻辑。

use crate::shell::View;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    /// 纯跳转，无副作用。
    Open(View),
    NewSession,
    EndCurrentSession,
    ExportAudit,
    /// 打开模态框（切换项目 / 新建会话 / 改绑目录等）。
    OpenModal(crate::ModalKind),
    /// 切到模型页并对所有端点发起探活（复用 `_apiarist/model/check`，不新增 RPC）。
    CheckAllModels,
    /// 切到能力中心并把筛选设为指定类别（#99 Skills 直达，原型 5217）。
    /// 取值与能力中心的 `cap-filter-*` chips 一致：`all` / `plugin` / `skill`。
    OpenCap(&'static str),
    /// 直达知识页的 Spec 页签（#99 原型 5218 的「打开 Spec 实施上下文」）。
    /// 内核 `capability/list` 的 kind 只有 plugin/skill，Spec 的事实源在知识页
    /// （`knowledge/spec/list`），所以直达落在知识页而不是能力中心。
    OpenSpecContext,
    /// 跳转到指定会话（#100，原型 5229 把每个会话作为一条命令追加在面板末尾）。
    OpenSession(String),
    /// Skill / 插件贡献的命令：选中后把 `/slug` 预填进会话输入框（#101）。
    FillInput(String),
}

#[derive(Clone)]
pub struct PaletteItem {
    pub title: String,
    pub keywords: String,
    pub action: PaletteAction,
    /// 命令来源：内置 / Skill / 插件（FR-SHELL-12 要求可区分）。
    pub source: String,
}

impl PaletteItem {
    /// Skill / 插件贡献的命令：预填进输入框，来源写清是哪个能力。
    pub fn contributed(title: &str, keywords: &str, source: &str, slug: &str) -> Self {
        Self {
            title: title.to_string(),
            keywords: keywords.to_string(),
            action: PaletteAction::FillInput(slug.to_string()),
            source: source.to_string(),
        }
    }

    /// 会话跳转条目（#100）：来源列显示会话目录末段（原型 5229 的 hint 口径），
    /// 目录缺失时退回「会话」，不留空白列。
    pub fn session(title: &str, keywords: &str, dir_tail: &str, session_id: String) -> Self {
        let source = if dir_tail.is_empty() {
            "会话"
        } else {
            dir_tail
        };
        Self {
            title: title.to_string(),
            keywords: keywords.to_string(),
            action: PaletteAction::OpenSession(session_id),
            source: source.to_string(),
        }
    }

    /// 内置命令：无副作用跳转与本地动作。
    pub fn builtin(title: &str, keywords: &str, action: PaletteAction) -> Self {
        Self {
            title: title.to_string(),
            keywords: keywords.to_string(),
            action,
            source: "内置".to_string(),
        }
    }
}

#[derive(Default)]
pub struct PaletteState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
}

pub fn filter_items(query: &str, items: &[PaletteItem]) -> Vec<PaletteItem> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return items.to_vec();
    }
    items
        .iter()
        .filter(|it| {
            it.title.to_lowercase().contains(&q) || it.keywords.to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

pub fn default_items() -> Vec<PaletteItem> {
    vec![
        PaletteItem::builtin("会话", "sessions chat", PaletteAction::Open(View::Sessions)),
        PaletteItem::builtin(
            "编排",
            "orchestration",
            PaletteAction::Open(View::Orchestration),
        ),
        PaletteItem::builtin("资产", "assets", PaletteAction::Open(View::Assets)),
        PaletteItem::builtin("知识", "knowledge", PaletteAction::Open(View::Knowledge)),
        PaletteItem::builtin("行业", "industry", PaletteAction::Open(View::Industry)),
        PaletteItem::builtin("收件箱", "inbox", PaletteAction::Open(View::Inbox)),
        PaletteItem::builtin("审计", "audit", PaletteAction::Open(View::Audit)),
        PaletteItem::builtin(
            "能力中心",
            "capabilities",
            PaletteAction::Open(View::Capabilities),
        ),
        // #99：原型 5217 的「打开 Skills」是带页签参数的直达（`S.capTab='skills'`）。
        // 本仓能力中心没有页签、只有 `cap_filter` 三档（all/plugin/skill），故直达 = 切页 + 设筛选。
        PaletteItem::builtin(
            "打开 Skills",
            "skills skill 能力中心 按需加载",
            PaletteAction::OpenCap("skill"),
        ),
        // #99 的另一半：原型的「打开 Spec 实施上下文」（5218）直达 Spec 清单。
        // Spec 不在能力中心（内核 kind 只有 plugin/skill），事实源是知识页的 Spec 页签。
        PaletteItem::builtin(
            "打开 Spec 实施上下文",
            "spec 需求 实施上下文 知识",
            PaletteAction::OpenSpecContext,
        ),
        // #96：原型 5219 这条就叫「治理设置」，落地页是本仓的设置一级页。
        PaletteItem::builtin(
            "治理设置",
            "settings 治理 设置 阈值 归档",
            PaletteAction::Open(View::Settings),
        ),
        // A3：rail 有、命令面板缺的两个一级入口（原型 RAIL_SECTIONS 的「治理 / 能力」组）。
        PaletteItem::builtin(
            "归档",
            "archive 冷归档 已归档",
            PaletteAction::Open(View::Archive),
        ),
        PaletteItem::builtin(
            "模型",
            "models model endpoint 端点 探活",
            PaletteAction::Open(View::Models),
        ),
        PaletteItem::builtin("新建会话", "new session 新建", PaletteAction::NewSession),
        PaletteItem::builtin(
            "结束当前会话",
            "end session close 结束 归档",
            PaletteAction::EndCurrentSession,
        ),
        PaletteItem::builtin(
            "导出审计",
            "export audit 审计 导出",
            PaletteAction::ExportAudit,
        ),
        PaletteItem::builtin(
            "切换项目",
            "switch project 项目 切换",
            PaletteAction::OpenModal(crate::ModalKind::ProjectSwitch),
        ),
        PaletteItem::builtin(
            "改绑工作目录",
            "rebind dir 目录 改绑",
            PaletteAction::OpenModal(crate::ModalKind::RebindDir),
        ),
        PaletteItem::builtin(
            "改绑项目目录",
            "rebind project dir 项目 目录 改绑",
            PaletteAction::OpenModal(crate::ModalKind::RebindProjectDir),
        ),
        PaletteItem::builtin(
            "关于 apiarist",
            "about 关于 版本 说明",
            PaletteAction::OpenModal(crate::ModalKind::About),
        ),
        PaletteItem::builtin(
            "绑定 Spec 实施上下文",
            "spec 需求 绑定 实施上下文",
            PaletteAction::OpenModal(crate::ModalKind::SpecPicker),
        ),
        PaletteItem::builtin(
            "检查全部模型",
            "models check 探活 端点 模型",
            PaletteAction::CheckAllModels,
        ),
    ]
}
