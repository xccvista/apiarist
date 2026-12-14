//! 动作方法：palette（第 1/1 片）。

use crate::ui::helpers_view::dir_tail;
use crate::ui::*;

/// 斜杠菜单候选的匹配口径：命令名、界面标题、描述任一命中即入选（#122）。
///
/// 原型 5012 把三个字段拼成一个串再 `includes`；逐字段判断与拼接后判断等价，
/// 但不必为每次按键造一个临时字符串。
pub(crate) fn slash_matches(cmd: &str, label: &str, desc: &str, query: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    let q = query.to_lowercase();
    cmd.to_lowercase().contains(&q)
        || label.to_lowercase().contains(&q)
        || desc.to_lowercase().contains(&q)
}

impl ApiaristView {
    /// 命令面板动作分发。返回 true 表示已执行、可关闭面板。
    pub(crate) fn run_palette_action(
        &mut self,
        action: palette::PaletteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use palette::PaletteAction;
        match action {
            PaletteAction::Open(v) => {
                self.set_view(v, cx);
                true
            }
            PaletteAction::NewSession => {
                self.open_new_session_modal(cx);
                true
            }
            PaletteAction::EndCurrentSession => {
                let Some(id) = self.selected.clone() else {
                    self.status = "没有选中的会话，无法结束".into();
                    cx.notify();
                    return true;
                };
                // 结束会话改为弹窗确认：命令面板交棒后就关闭，由弹窗接管后续交互。
                self.end_session(id, cx);
                true
            }
            PaletteAction::ExportAudit => {
                self.export_audit(cx);
                true
            }
            PaletteAction::OpenModal(kind) => {
                if kind == ModalKind::RebindDir {
                    self.open_rebind_dir_modal(window, cx);
                    return true;
                }
                // Spec 选择器的列表平时只在知识页拉，这里按需补一次。
                if kind == ModalKind::SpecPicker {
                    self.open_spec_picker_modal(cx);
                    return true;
                }
                self.modal = Some(kind);
                // 切换项目按行业分组，组名要显示行业包**名字**而不是 id（`general`）。
                // 包列表平时只在行业页拉，这里按需补一次，缺数据时分组名退回 id。
                if kind == ModalKind::ProjectSwitch && self.ind_packs.is_empty() {
                    self.refresh_industry(cx);
                }
                true
            }
            PaletteAction::CheckAllModels => {
                self.check_all_models(cx);
                true
            }
            PaletteAction::OpenCap(kind) => {
                // 能力中心是「先定筛选、再拉列表」：已在该页就直接刷新；不在该页则把筛选
                // 写好交给 `set_view` 内部的 refresh_capabilities，避免同一页连发两次 RPC。
                if self.view == shell::View::Capabilities {
                    self.set_cap_filter(kind, cx);
                } else {
                    self.cap_filter = kind.to_string();
                    self.set_view(shell::View::Capabilities, cx);
                }
                true
            }
            PaletteAction::OpenSpecContext => {
                // #99：直达知识页的 Spec 页签。`select_kn_tab` 对同页签会早退（不重复
                // 拉列表），故只在「还不在 Spec 页签」时切；`set_view` 内部也只在
                // 真换页时才 refresh，已在知识页时不会多打一次概览 RPC。
                self.set_view(shell::View::Knowledge, cx);
                if self.kn_tab != "spec" {
                    self.select_kn_tab("spec".to_string(), cx);
                }
                true
            }
            PaletteAction::OpenSession(id) => {
                self.set_view(shell::View::Sessions, cx);
                self.select_session(id, cx);
                true
            }
            PaletteAction::FillInput(cmd) => {
                // #101：Skill / 插件贡献的命令**填进会话输入框**，而不是只提示一句
                // 「去输入框输入」。写回 `/slug ` 后关面板，与 `pick_slash` 同一口径——
                // **不代发「发送」**，参数还要用户自己补。
                let state = self.input_state.clone();
                cx.update_entity(&state, |st, st_cx| {
                    st.set_value(format!("/{cmd} "), window, st_cx);
                });
                self.slash_open = false;
                self.status = format!("已填入 /{cmd}，补完参数按 Enter 发送");
                true
            }
        }
    }

    /// 斜杠菜单候选：内置命令 + 能力贡献 commands（slug / 标题 / 描述）。
    ///
    /// #122：描述必须一路带到菜单。内核 `CommandContribution.description`
    /// （`capability/types.rs:47`）经装配层填好后原样下发到 `cap_contributions`，
    /// 原来在这里被丢掉，菜单只剩一个标题。内置命令的描述逐字取自内核
    /// `HELP_TEXT`（`endpoint/command_consts.rs:19`），不是自己编的说法。
    pub(crate) fn slash_candidates(&self) -> Vec<(String, String, String)> {
        let mut out: Vec<(String, String, String)> = [
            ("new", "新建会话", "新建会话（自动分配独立工作目录）"),
            (
                "fork",
                "分叉会话",
                "把本会话历史复制进新会话；给编号保留到第 N 条用户消息",
            ),
            (
                "workspace",
                "切换工作目录",
                "查看工作目录；给绝对路径则改绑",
            ),
            ("compact", "压缩上下文", "把本会话历史压缩成一条摘要"),
            ("clear", "清空会话", "清空本会话全部消息"),
            (
                "rewind",
                "回滚会话",
                "列出可回滚边界；给编号删除该条之后消息并还原被覆盖文件",
            ),
            ("model", "切换模型", "切换本会话模型（同一端点）"),
            ("temperature", "调整温度", "设置采样温度（0.0~2.0）"),
            (
                "effort",
                "调整推理强度",
                "设置思考强度（off/low/medium/high）",
            ),
            ("help", "命令帮助", "显示内置命令帮助"),
        ]
        .iter()
        .map(|(slug, title, desc)| (slug.to_string(), title.to_string(), desc.to_string()))
        .collect();
        if let Some(cmds) = self.cap_contributions["commands"].as_array() {
            for c in cmds {
                let slug = c["slug"].as_str().unwrap_or("");
                if slug.is_empty() {
                    continue;
                }
                let title = c["title"].as_str().unwrap_or(slug);
                let desc = c["description"].as_str().unwrap_or("");
                out.push((slug.to_string(), title.to_string(), desc.to_string()));
            }
        }
        out
    }

    /// 根据输入框文本刷新斜杠菜单状态。
    pub(crate) fn refresh_slash_menu(&mut self, text: &str, cx: &mut Context<Self>) {
        // #42：输入框已是多行 Textarea，粘贴或 Shift+Enter 都可能带进换行——
        // 判定收在 `slash_query` 里（整段无空白才算命令），换行即关闭菜单。
        let Some(query) = slash_query(text) else {
            self.slash_open = false;
            self.slash_query.clear();
            self.slash_selected = 0;
            self.slash_candidates.clear();
            cx.notify();
            return;
        };

        let filtered: Vec<(String, String, String)> = self
            .slash_candidates()
            .into_iter()
            .filter(|(slug, title, desc)| slash_matches(slug, title, desc, &query))
            .collect();

        self.slash_open = !filtered.is_empty();
        self.slash_query = query;
        self.slash_selected = 0;
        self.slash_candidates = filtered;
        cx.notify();
    }

    /// 斜杠菜单的选项移动（↑ / ↓）：与命令面板一致地**循环**。
    ///
    /// 原型 5736–5737 是夹取（到端点不动），本仓命令面板早已循环；两处口径统一
    /// 比逐字照抄原型更重要，否则同一个应用里两种手感。
    pub(crate) fn slash_move(&mut self, step: i32) {
        let len = self.slash_candidates.len();
        if len == 0 {
            return;
        }
        let current = self.slash_selected.min(len - 1) as i32;
        self.slash_selected = (current + step).rem_euclid(len as i32) as usize;
    }

    /// 斜杠菜单确认（#107 / #108，Enter 与 Tab 共用）。
    ///
    /// 与原型 `pickSlash`（5022–5028）一致：把 `/slug ` 写回输入框并关闭菜单，
    /// **不代发「发送」**——原型只对 `/spec` 这类需要立即执行的命令特判，
    /// 本仓候选里没有这类命令。候选为空时也只关菜单，不能让回车穿透去发消息。
    pub(crate) fn pick_slash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.slash_candidates.len().saturating_sub(1);
        let Some((slug, _, _)) = self
            .slash_candidates
            .get(self.slash_selected.min(last))
            .cloned()
        else {
            self.slash_open = false;
            cx.notify();
            return;
        };
        let state = self.input_state.clone();
        cx.update_entity(&state, |st, st_cx| {
            st.set_value(format!("/{slug} "), window, st_cx);
        });
        self.slash_open = false;
        cx.notify();
    }

    /// 命令面板条目：内置 12 条 + Skill / 插件贡献的命令（选中后预填进输入框）。
    pub(crate) fn palette_items(&self) -> Vec<palette::PaletteItem> {
        let mut all = palette::default_items();
        if let Some(cmds) = self.cap_contributions["commands"].as_array() {
            for c in cmds {
                let slug = c["slug"].as_str().unwrap_or("");
                if slug.is_empty() {
                    continue;
                }
                let title = c["title"].as_str().unwrap_or(slug);
                let cap = c["capability_id"].as_str().unwrap_or("");
                let kind = c["kind"].as_str().unwrap_or("plugin");
                let source = if kind == "skill" {
                    format!("Skill · {cap}")
                } else {
                    format!("插件 · {cap}")
                };
                let keywords = format!("{} {}", slug, c["description"].as_str().unwrap_or(""));
                all.push(palette::PaletteItem::contributed(
                    title, &keywords, &source, slug,
                ));
            }
        }
        // #100：会话跳转条目（原型 5229 把每个会话追加在命令之后）。关键字带上目录与 id，
        // 面板搜索框才能像原型那样「输入命令或搜索会话」。
        for s in &self.sessions {
            all.push(palette::PaletteItem::session(
                &format!("跳转：{}", s.name),
                &format!("{} {} {}", s.name, s.working_dir, s.id),
                &dir_tail(&s.working_dir),
                s.id.clone(),
            ));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::slash_matches;

    #[test]
    fn empty_query_matches_everything() {
        assert!(slash_matches("new", "新建会话", "", "  "));
    }

    #[test]
    fn matches_by_command_name() {
        assert!(slash_matches(
            "workspace",
            "工作区",
            "切换当前工作区",
            "WORK"
        ));
    }

    #[test]
    fn matches_by_description_only() {
        assert!(slash_matches("ws", "工作区", "切换当前工作区", "切换"));
    }

    #[test]
    fn no_match_when_all_fields_miss() {
        assert!(!slash_matches("ws", "工作区", "切换当前工作区", "pdf"));
    }
}
