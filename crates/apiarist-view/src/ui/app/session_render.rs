//! 会话面板渲染（侧栏、消息流、输入区、页头）。

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::Disableable;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::app::session_phase::phase_for_session;
use crate::ui::ctx_meter::ctx_meter_label;
use crate::ui::test_selectors as sel;
use crate::ui::*;
use crate::*;

impl ApiaristView {
    #[rustfmt::skip]
    fn render_sessions_doc_pane(&mut self, view: &Entity<Self>, cx: &mut Context<Self>) -> AnyElement {
        // 空态守卫：没有文档 tab 时整块零高度。内部三个子件各自有空态守卫，
        // 但外层包装带 flex_1——不守卫就会与消息区均分剩余纵向空间，
        // 在消息区上方留一块无内容、无交互的空白（回归用例见
        // tests_real_view.rs::empty_docpane_must_not_squeeze_message_area）。
        if self.doc.tabs.is_empty() { return div().into_any(); }
        let view = view.clone();
        let doc_tabs_bar = self.render_doc_tabs(&view, cx); let doc_body = self.render_doc_body(cx);

        div() .flex() .flex_col() .flex_1() .overflow_hidden() .child(doc_tabs_bar) .child( div() .flex() .flex_row() .flex_1() .min_h(px(0.)) .overflow_hidden() .child(doc_body) .child(self.render_doc_side(cx)) .into_any(), ) .into_any()
    }

    #[rustfmt::skip]
    fn render_sessions_sidebar(&mut self, view: &Entity<Self>, cx: &mut Context<Self>) -> AnyElement {
        let view = view.clone();
        // --- 左栏：搜索 + 筛选 + 按阶段分组的会话列表（§6.2）---
        let query = self.search_state.read(cx).value().to_string(); let filter = self.sess_list.filter; let groups = visible_session_groups(&self.sessions, filter, &query, self.sess_list.sort, |s| self.phase_for(s)); let mut list_nodes: Vec<AnyElement> = Vec::new(); let mut visible = 0usize; if self.sessions.is_empty() { list_nodes.push(session_empty_hint("（暂无会话）", "点上方「新建会话」开始")); } else if groups.is_empty() { list_nodes.push(session_empty_hint( "没有匹配的会话", "调整搜索或筛选，或新建一个会话", )); } else { for (phase, list) in &groups { let phase = *phase; visible += list.len();
        // 「全部」按阶段分组；选中单一筛选时组标题是多余的
        if filter == SessionFilter::All { list_nodes.push(session_group_header(phase, list.len())); } for s in list { let active = self.selected.as_deref() == Some(s.id.as_str()); let row_id = format!("session-{}", s.id); let selector = row_id.clone(); let select_id = s.id.clone(); let end_id = s.id.clone(); let select_view = view.clone(); let end_view = view.clone(); list_nodes.push( div() .flex() .flex_row() .items_center() .w_full() .gap_1() .px_3() .py_2() .rounded_md() .bg(if active { rgb(USER_BUBBLE) } else { rgb(BG) }) .child( div()
        // `.id()` 把元素变成 Stateful，才能挂 on_click
        .id(row_id) .debug_selector(move || selector) .flex() .flex_col() .gap_1() .flex_1() .min_w(px(0.)) .overflow_hidden() .cursor_pointer() .on_click(move |_, window, cx| { AppContext::update_entity(cx, &select_view, |this, cx| { this.activate_session(select_id.clone(), window, cx); }); }) .child( div() .flex() .flex_row() .items_center() .gap_1() .text_sm() .font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL }) .text_color(rgb(TEXT)) .child(SharedString::from(s.name.clone())) .children(unread_badge(s.unread_count, active).map(|t| div().text_xs().child(SharedString::from(t)))), ) .child(div().text_xs().text_color(rgb(MUTED)).child( SharedString::from(session_meta_line(s, phase.label(), chrono::Utc::now())), )), ) .child(dot_color(phase.color())) .child(
        // 结束按钮独立于选中点击区：点 × 走冷归档确认弹窗，绝不硬删
        Button::new(format!("session-end-{end_id}")) .debug_selector(|| format!("session-end-{end_id}")) .label("×") .ghost() .tooltip("结束并冷归档") .on_click(move |_, _, cx| { AppContext::update_entity(cx, &end_view, |this, cx| { this.end_session(end_id.clone(), cx); }); }), ) .into_any(), ); } } } // #8 排序档：与筛选 chips 同构（原型是原生下拉，这里不为此引入新组件）。
        let mut sort_chips: Vec<AnyElement> = Vec::new(); for sv in SessionSort::ALL { let active = sv == self.sess_list.sort; let key = sv.key(); let sort_view = view.clone(); sort_chips.push( div() .id(format!("session-sort-{key}")) .debug_selector(move || format!("session-sort-{key}")) .px_2() .py_1() .rounded_full() .cursor_pointer() .text_xs() .text_color(rgb(if active { ACCENT } else { MUTED })) .on_click(move |_, _, cx| { AppContext::update_entity(cx, &sort_view, |this, cx| { if this.sess_list.sort != sv { this.sess_list.sort = sv; this.persist_view_state(); cx.notify(); } }); }) .child(SharedString::from(sv.label())) .into_any(), ); }
        let mut chips: Vec<AnyElement> = Vec::new(); for f in SessionFilter::ALL { let active = f == filter; let key = f.key(); let chip_view = view.clone(); chips.push( div() .id(format!("session-filter-{key}")) .debug_selector(move || format!("session-filter-{key}")) .px_2() .py_1() .rounded_full() .border_1() .border_color(rgb(if active { ACCENT } else { BORDER })) .bg(rgb(if active { USER_BUBBLE } else { BG })) .cursor_pointer() .text_xs() .text_color(rgb(if active { ACCENT } else { MUTED })) .on_click(move |_, _, cx| { AppContext::update_entity(cx, &chip_view, |this, cx| { if this.sess_list.filter != f { this.sess_list.filter = f; cx.notify(); } }); }) .child(SharedString::from(f.label())) .into_any(), ); }
        // 底部计数：筛选/搜索生效时同时给出可见数与总数，避免误以为会话变少了。
        let total = self.sessions.len(); let archived = archived_session_count(&self.sessions); let count_text = if filter == SessionFilter::All && query.trim().is_empty() { format!("{total} 个会话 · {archived} 已归档") } else { format!("{visible} / {total} 个会话 · {archived} 已归档") }; let new_view = view.clone(); let col_hide_view = view.clone(); let mut left = div() .flex() .flex_col() .w(px(shell::SESSION_COL_W)) .flex_shrink_0() .min_h(px(0.)) .gap_2() .p_3() .border_r_1() .border_color(rgb(BORDER)) .bg(rgb(PANEL)) .child( div() .flex() .flex_row() .items_center() .gap_1() .child( Button::new("apiarist-new-session") .debug_selector(|| sel::NEW_SESSION.to_string()) .label("＋ 新建会话") .primary() .on_click(move |_, window, cx| { AppContext::update_entity(cx, &new_view, |this, cx| { this.create_session(window, cx); }); }), )
 // 收起入口画在栏内：头部只在选中会话时渲染，靠它收起会在「没有选中会话」时失去入口
 .child( Button::new("apiarist-sess-col-collapse") .debug_selector(|| "apiarist-sess-col-collapse".to_string()) .label("«") .ghost() .tooltip("隐藏会话列表") .on_click(move |_, _, cx| { AppContext::update_entity(cx, &col_hide_view, |this, cx| { this.toggle_session_column(cx); }); }), ) ) .child( div() .id("new-session-industry-groups") .debug_selector(|| "new-session-industry-groups".to_string()) .flex() .flex_row() .flex_wrap() .gap_1()
        // A9：原来这里是一组「看起来能选行业、实际只写一行 status」的伪 chip。
        // 行业包由当前项目继承，新建会话时由内核装配，不该在界面上给人选择的错觉。
        .child( div() .text_xs() .text_color(rgb(MUTED)) .child(SharedString::from("行业包继承当前项目，创建时自动装配")), ), ) .child(div().w_full().debug_selector(|| sel::SESSION_SEARCH.to_string()).child(Input::new(&self.search_state).w_full())) .child(div().flex().flex_row().flex_wrap().gap_1().children(chips)) .child(div().flex().flex_row().items_center().flex_wrap().gap_1().child(div().text_xs().text_color(rgb(MUTED)).child("排序")).children(sort_chips)) .child( div() .id("apiarist-session-scroll") .debug_selector(|| "apiarist-session-scroll".to_string()) .flex() .flex_col() .flex_1() .min_h(px(0.)) .gap_1() .overflow_y_scroll() .child(div().flex_col().gap_1().children(list_nodes)), );
        // 插槽 session-sidebar：插件贡献的只读视图（停用后刷新即消失）。
        if let Some(extra) = self.render_contributed_views("session-sidebar") { left = left.child(extra); }
        // 会话列底部计数（§6.2）
        let left = left.child( div() .text_xs() .text_color(rgb(MUTED)) .child(SharedString::from(count_text)), );
        left.into_any()
    }

    #[rustfmt::skip]
    fn render_sessions_messages(&mut self, view: &Entity<Self>, cx: &mut Context<Self>) -> (usize, Vec<AnyElement>) {
        let view = view.clone();
        let selected_chars = self.selection.borrow().chars; let mut bubbles: Vec<AnyElement> = Vec::new();
        // 临时取出消息：循环内 selectable() 需要可变借用 self 登记选择句柄
        let messages = std::mem::take(&mut self.messages); self.live_text_keys.clear(); for (m_idx, m) in messages.iter().enumerate() { let is_user = m.role == "user"; let mut col = div().flex().flex_col().gap_1(); col = if is_user { col.items_end() } else { col.items_start() };
        // 思考过程：可折叠块（点击标题切换展开/收起）
        if let Some(rs) = &m.reasoning { if !rs.trim().is_empty() { let open = m.reasoning_open; let n = rs.chars().count(); let label = if open { format!("▼ 思考过程（{n} 字）") } else { format!("▶ 思考过程（{n} 字，已折叠）") }; let toggle_view = view.clone(); let toggle_key = m.key.clone(); col = col.child( div() .id(format!("reasoning-toggle-{}", m.key)) .debug_selector(|| format!("reasoning-toggle-{}", m.key)) .flex() .items_center() .px_2() .py_1() .rounded_md() .bg(rgb(PANEL)) .cursor_pointer() .on_click(move |_, _, cx| { AppContext::update_entity(cx, &toggle_view, |this, cx| {
        // 按稳定 key 找消息：下标在插入/重排后会错位
        if let Some(msg) = this.messages.iter_mut().find(|x| x.key == toggle_key) { msg.reasoning_open = !msg.reasoning_open; } cx.notify(); }); }) .child( div() .text_xs() .text_color(rgb(MUTED)) .child(SharedString::from(label)), ), ); if open {
        // 思考块也要能复制：正文之外的内容同样属于「对话内容」
        let rs_copy_view = view.clone(); let rs_text = rs.clone(); col = col.child( div() .max_w(px(760.)) .px_3() .py_2() .rounded_md() .whitespace_normal() .text_xs() .text_color(rgb(MUTED)) .bg(rgb(PANEL)) .child(self.selectable( format!("reasoning-{}", m.key), rs.clone(),
        // 思考块渲染在正文**上面**，编号也要在正文之前
        (m_idx as u64) * 2, cx, )) .child( div().flex().flex_row().justify_end().pt_1().child( div() .id(format!("copy-reasoning-{}", m.key)) .debug_selector(|| format!("copy-reasoning-{}", m.key)) .px_2() .py_1() .rounded_md() .cursor_pointer() .text_xs() .text_color(rgb(MUTED)) .on_click(move |_, _, cx| { AppContext::update_entity( cx, &rs_copy_view, |this, cx| { this.copy_to_clipboard(rs_text.clone(), cx); }, ); }) .child("复制思考过程"), ), ), ); } } } // 11 类消息卡：plan/tool/approval/skill/spec/dispatch/verify/summary/system 各走专用渲染，
        // 其余 role 仍是普通气泡。正文编号在思考块之后。
        col = col.child(self.render_message_card(&view, m, (m_idx as u64) * 2 + 1, cx));
        if let Some(control) = self.source_mark(view.clone(), m) { col = col.child(control); }
        // 整条复制：给原文（tool 消息界面上是 800 字预览，复制给的是全文）
        if !m.raw_content.trim().is_empty() { let copy_view = view.clone(); let copy_text = m.raw_content.clone(); col = col.child( div() .id(format!("copy-msg-{}", m.key)) .debug_selector(|| format!("copy-msg-{}", m.key)) .px_2() .py_1() .rounded_md() .cursor_pointer() .text_xs() .text_color(rgb(MUTED)) .on_click(move |_, _, cx| { AppContext::update_entity(cx, &copy_view, |this, cx| { this.copy_to_clipboard(copy_text.clone(), cx); }); }) .child("复制"), ); } let msg_selector = format!("{}{}", sel::MSG_PREFIX, m.key); let row = div().flex().flex_row().w_full(); bubbles.push( (if is_user { row.justify_end() } else { row }) .child(col.debug_selector(move || msg_selector.clone())) .into_any(), ); } self.messages = messages;
        (selected_chars, bubbles)
    }

    #[rustfmt::skip]
    // 长行 DSL 内相邻的两个独立 if（条件互不相关），非漏写 else。
    #[allow(clippy::possible_missing_else)]
    fn render_sessions_stream(&mut self, view: &Entity<Self>, cx: &mut Context<Self>, bubbles: &mut Vec<AnyElement>) {
        // 流式气泡排在**所有**已落库消息之后，编号要接着往下走
        let stream_base = (self.messages.len() as u64) * 2;
        // 流式中的思考过程（展开显示，边想边看）
        let stream_reasoning = self.streaming_reasoning.clone().filter(|s| !s.is_empty()); if let Some(rs) = stream_reasoning { bubbles.push( div() .flex() .flex_col() .items_start() .gap_1() .child( div() .text_xs() .text_color(rgb(MUTED)) .child(SharedString::from(format!( "▼ 思考中…（{} 字）", rs.chars().count() ))), ) .child( div() .max_w(px(760.)) .px_3() .py_2() .rounded_md() .whitespace_normal() .text_xs() .text_color(rgb(MUTED)) .bg(rgb(PANEL)) .child(self.selectable( "streaming-reasoning".into(), format!("{rs}▍"), stream_base, cx, )), ) .into_any(), ); } let stream_content = self.streaming.clone(); if let Some(s) = stream_content { bubbles.push( div() .flex() .flex_col() .items_start() .gap_1() .child(div().text_xs().text_color(rgb(MUTED)).child("apiarist")) .child( div() .debug_selector(|| sel::STREAMING_TEXT.to_string()) .max_w(px(760.)) .px_3() .py_2() .rounded_md() .whitespace_normal() .text_sm() .text_color(rgb(TEXT)) .bg(rgb(BOT_BUBBLE)) .child(self.markdown_bubble("streaming-text", &format!("{s}▍"), stream_base + 1, cx)), ) .into_any(), ); } if bubbles.is_empty() { let suggestions = empty_session_suggestions(self.selected.is_some(), !self.messages.is_empty()); let mut col = div().flex().flex_col().items_center().gap_2() .child( div().text_sm().text_color(rgb(TEXT)).child(if self.selected.is_some() { "新会话已就绪" } else { "左侧选一个会话，或新建一个开始对话" }), ); if self.selected.is_some() { col = col.child( div().text_xs().text_color(rgb(MUTED)).child("目录内读写免确认 · 模型只走远端 · 工作目录可改绑"), ); } for (i, text) in suggestions.into_iter().enumerate() { let v = view.clone(); let sid = self.selected.clone().unwrap_or_default(); let label = text.clone(); col = col.child( div().id(format!("apiarist-suggest-{i}")) .debug_selector(|| format!("apiarist-suggest-{i}")).flex().items_center().px_3().py_1().rounded_md().border_1().border_color(rgb(BORDER)).cursor_pointer().hover(|s| s.bg(rgb(PANEL))).on_click(move |_, window, cx| { let sid = sid.clone(); let text = text.clone(); AppContext::update_entity(cx, &v, move |this, cx| { this.do_send(sid, text, window, cx); }); }) .child( div().text_xs().text_color(rgb(TEXT)).child(SharedString::from(label)), ) ); } bubbles.push( div().flex().flex_1().items_center().justify_center().child(col).into_any(), ); }
        // 本帧没出现的句柄及时回收：切换会话后旧句柄留着只是白占内存。
        // 必须放在**所有** selectable() 之后——流式气泡的句柄也是本帧才登记的，
        // 提前回收会让它每帧重建一次，选区随之丢失。
        self.reclaim_text_handles();
    }

    #[rustfmt::skip]
    // 长行 DSL 内相邻的两个独立 if（条件互不相关），非漏写 else。
    #[allow(clippy::possible_missing_else)]
    fn render_sessions_input(&mut self, view: &Entity<Self>, selected_chars: usize) -> (AnyElement, AnyElement) {
        let view = view.clone();
        let send_view = view.clone(); let stop_view = view.clone();
        // busy 时仍可发送：走「插话」（停当前轮后自动发送）
        let endpoint_online = self.current_endpoint_online(); let model_offline = endpoint_online == Some(false); let can_send = self.connected && self.selected.is_some() && !model_offline;
        // --- 底部配置栏：模型（打开本会话模型选择弹窗）/ 思考强度 / 温度（循环切换）/ 工具（跳「能力」页）---
        let model_chip = { let v = view.clone();
        // 端点名与模型名一起显示（端点 id 与显示名相同则不重复）
        let ep_prefix = self .endpoints .iter() .find(|e| e.id == self.current_endpoint) .map(|e| e.name.clone()) .filter(|s| !s.is_empty() && s.as_str() != self.current_endpoint.as_str()) .map(|s| format!("{s} / ")) .unwrap_or_default(); let label = if self.current_model.is_empty() { "模型 ▸（未配置）".to_string() } else { format!("模型 ▸ {ep_prefix}{}", self.current_model) };
        // 非通用档时把契约档位亮出来：它决定了思考强度与工具结果的实际处理方式。
        let label = match self.profile_label.as_str() { "" | "generic" => label, p => format!("{label} · {p}"), }; div() .id("cfg-model") .debug_selector(|| "cfg-model".to_string()) .flex() .items_center() .px_2() .py_1() .rounded_md() .bg(rgb(PANEL)) .border_1() .border_color(rgb(BORDER)) .cursor_pointer() .on_click(move |_, _, cx| { AppContext::update_entity(cx, &v, |this, cx| this.open_switch_model_modal(cx)); }) .child( div() .text_xs() .text_color(rgb(TEXT)) .child(SharedString::from(label)), ) }; let effort_chip = { let v = view.clone();
        // 显示**实际生效**的强度：档位可能把「默认」注入为 low、把非法取值
        // 归一化；显示用户原始选择等于界面在说谎。
        let picked = EFFORTS[self.effort_idx]; let effective = self.effort_effective.as_deref(); let label = match effective { Some(e) if !e.is_empty() => { let name = match e { "low" => "低", "medium" => "中", "high" => "高", other => other, };
        // 与用户所选不一致时标注出来，避免「我明明选了 X」
        let differs = match picked.0 { Some(p) => !p.eq_ignore_ascii_case(e), None => true, }; if differs { format!("思考 ▸ {name}（{} → {name}）", picked.1) } else { format!("思考 ▸ {name}") } } _ => format!("思考 ▸ {}", picked.1), }; div() .id("cfg-effort") .debug_selector(|| "cfg-effort".to_string()) .flex() .items_center() .px_2() .py_1() .rounded_md() .bg(rgb(PANEL)) .border_1() .border_color(rgb(BORDER)) .cursor_pointer() .on_click(move |_, _, cx| { AppContext::update_entity(cx, &v, |this, cx| this.cycle_effort(cx)); }) .child( div() .text_xs() .text_color(rgb(TEXT)) .child(SharedString::from(label)), ) }; let temp_chip = { let v = view.clone(); let label = format!("温度 ▸ {}", TEMPS[self.temp_idx].1); div() .id("cfg-temp") .debug_selector(|| "cfg-temp".to_string()) .flex() .items_center() .px_2() .py_1() .rounded_md() .bg(rgb(PANEL)) .border_1() .border_color(rgb(BORDER)) .cursor_pointer() .on_click(move |_, _, cx| { AppContext::update_entity(cx, &v, |this, cx| this.cycle_temp(cx)); }) .child( div() .text_xs() .text_color(rgb(TEXT)) .child(SharedString::from(label)), ) }; let tools_chip = { let v = view.clone(); let (mcp_servers, mcp_tools) = mcp_tool_stats(&self.inspector.mcp); let label = tool_pill_text(mcp_servers, mcp_tools); div() .id("cfg-tools") .debug_selector(|| "cfg-tools".to_string()) .flex() .items_center() .px_2() .py_1() .rounded_md() .bg(rgb(PANEL)) .border_1() .border_color(rgb(BORDER)) .cursor_pointer() .on_click(move |_, _, cx| { AppContext::update_entity(cx, &v, |this, cx| this.set_inspector_tab("caps", cx)); }) .child( div() .text_xs() .text_color(rgb(TEXT)) .child(SharedString::from(label)), ) }; let mut auth_seg = div().flex().flex_row().items_center().gap_1(); for (mode, label, hint) in AUTH_MODES { let active = self.auth_mode == mode; let v = view.clone(); let m = mode.to_string(); auth_seg = auth_seg.child( Button::new(format!("auth-mode-{mode}")) .debug_selector(|| format!("auth-mode-{mode}")) .label(label) .ghost() .bg(rgb(if active { USER_BUBBLE } else { BG })) .text_color(rgb(if active { ACCENT } else { MUTED })) .tooltip(hint) .on_click(move |_, _, cx| { AppContext::update_entity(cx, &v, |this, cx| { this.set_auth_mode(m.clone(), cx); }); }) ); } let auth_seg_label = Button::new("auth-mode-boundary") .debug_selector(|| "auth-mode-boundary".to_string()) .label("授权") .ghost() .text_color(rgb(MUTED)) .tooltip(format!("{AUTH_MODE_BOUNDARY} 当前档位：{}", auth_mode_hint(&self.auth_mode))); let input = div() .flex() .flex_col() .gap_2() .p_3() .border_t_1() .border_color(rgb(BORDER)) .child( div() .flex() .flex_row() .flex_wrap() .items_center() .gap_2() .child(model_chip) .child(effort_chip) .child(temp_chip) .child(tools_chip) .child( Button::new("cfg-security") .debug_selector(|| "cfg-security".to_string()) .label(if dir_tail(self.working_dir.trim()).is_empty() { "未绑工作目录" } else { "目录内免确认" }) .ghost() .tooltip("ADR 0006：工作目录内读写免确认；目录外读写须逐次授权；跨会话写入硬拒绝（原型 2084 的安全边界 pill）") ) .child(auth_seg_label) .child(auth_seg) .child( div() .text_xs() .text_color(rgb(MUTED)) .child(SharedString::from( "/new /workspace /compact /clear /model /temperature /effort /help", )), ), ) .child(self.render_slash_menu(&view)) .child(div().debug_selector(|| sel::COMPOSER_INPUT.to_string()).child(Textarea::new(&self.input_state).w_full())) .child({ let mut row = div().flex().justify_end().gap_2(); if model_offline { row = row.child( div() .text_xs() .text_color(rgb(WARN)) .child("模型离线：请切换模型或检查服务"), ); } if self.selected_running() { row = row.child( div() .text_xs() .text_color(rgb(WARN)) .child("agent 正在工作…"), ); row = row.child(Button::new("apiarist-stop").debug_selector(|| sel::COMPOSER_STOP.to_string()).label("停止").danger().on_click( move |_, _, cx| { AppContext::update_entity(cx, &stop_view, |this, cx| { this.status = "停止中…".into(); this.cancel_run(cx); cx.notify(); }); }, )); } row.child( Button::new("apiarist-send") .debug_selector(|| sel::COMPOSER_SEND.to_string()) .label(if self.selected_running() { "插话" } else { "发送" }) .primary() .disabled(!can_send) .on_click(move |_, window, cx| { AppContext::update_entity(cx, &send_view, |this, cx| { let text = this.input_state.read(cx).value().to_string(); let Some(session_id) = this.selected.clone() else { return; }; this.do_send(session_id, text, window, cx); }); }), ) });
        // 选区提示条：有选区才出现，告诉用户「拖选后按 Ctrl+C 复制」。
        // 提示条本身没有按钮：鼠标按下就会清掉窗口选区（gpui-base 的既定行为），
        // 靠点击复制选中文字并不可靠，交给快捷键才是稳的。
        let selection_bar = if selected_chars > 0 { div() .flex() .flex_row() .items_center() .gap_2() .px_4() .py_1() .border_t_1() .border_color(rgb(BORDER)) .bg(rgb(PANEL)) .child( div() .text_xs() .text_color(rgb(TEXT)) .child(SharedString::from(format!("已选中 {selected_chars} 字"))), ) .child( div() .text_xs() .text_color(rgb(MUTED)) .child("按 Ctrl+C 复制选中内容"), ) .into_any() } else { div().w(px(0.)).h(px(0.)).into_any() };
        (input.into_any(), selection_bar)
    }

    /// 头部可点 pill：统一外观的「状态 + 跳转」小标签（§6.4 目录 / Spec / 改动 / 临时资产）。
    /// 只负责展示与跳页，取数交给跳转目标；这里不发 RPC。回调带上 `Window`，
    /// 需要写输入框的入口（改绑目录预填）才拿得到它。
    #[rustfmt::skip]
    fn header_pill(view: &Entity<Self>, id: &'static str, label: String, tone: u32, on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> AnyElement {
        let v = view.clone(); let on_click = std::rc::Rc::new(on_click);
        div() .id(id) .debug_selector(|| id.to_string()) .px_2() .py_1() .rounded_md() .border_1() .border_color(rgb(BORDER)) .text_xs() .text_color(rgb(tone)) .flex_shrink_0() .cursor_pointer() .on_click(move |_, window, cx| { let v = v.clone(); let f = on_click.clone(); AppContext::update_entity(cx, &v, move |this, cx| f(this, window, cx)); }) .child(SharedString::from(label)) .into_any()
    }

    #[rustfmt::skip]
    fn render_sessions_header(&mut self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        // --- 会话头部：标题 / 模型 / 状态 / 删除入口（§6.4）---
        // 下面整段是一条 `#[rustfmt::skip]` 长行，**行内不能写 `//` 注释**（会把后半行全注释掉）。
        // #19：状态点与会话列徽标 / 分组 / rail 待确认徽标同源，都走 `phase_for_session`。
        //      原来按内核 status 字符串判色，而内核只有 active/ended 两值，「等待人裁定」永远点不亮。
        // #27：0 个待审目录时改动 pill 改口「改动已确认」并着 OK 色（原型 2877 该分支是绿色 ok pill），
        //      不再报「未确认改动 0」；pill 仍可点跳检查器「改动」页（原型那里是纯静态 span，本仓保留跳转）。
        let session_header: Vec<AnyElement> = match self.selected.clone() { Some(sid) => { let current = self.sessions.iter().find(|s| s.id == sid).cloned(); let name = current .as_ref() .map(|s| s.name.clone()) .unwrap_or_else(|| "（未命名）".to_string()); let model = current .as_ref() .map(|s| s.model.clone()) .unwrap_or_else(|| self.current_model.clone()); let raw_status = current .as_ref() .map(|s| s.status.clone()) .unwrap_or_default(); let phase = phase_for_session(&sid, &self.run_sessions, &self.permissions); let status = if self.selected_running() { "生成中".to_string() } else if raw_status.is_empty() { "—".to_string() } else { raw_status }; let dir_text = dir_pill_text(&self.working_dir); let spec_text = if self.ind_import_status.is_empty() { "未关联需求".to_string() } else { self.ind_import_status.clone() }; let spec_tone = if self.overlay.spec_bound.is_empty() { MUTED } else { ACCENT }; let pending_dirs = Self::pending_change_dirs(&self.change_dirs); let changes_text = self.pending_changes_text(); let scratch_text = scratch_pill_text(Self::scratch_count(&self.inspector.assets)); let rename_view = view.clone(); let model_pill_view = view.clone(); vec![div() .flex() .flex_row() .items_center() .gap_2() .px_4() .py_2() .border_b_1() .border_color(rgb(BORDER)) .bg(rgb(BG)) .child(dot_color(phase.color())) .child( div() .flex() .flex_row() .items_center() .gap_1() .min_w(px(0.)) .flex_1() .child( div() .text_sm() .font_weight(FontWeight::BOLD) .text_color(rgb(TEXT)) .whitespace_nowrap() .text_ellipsis() .min_w(px(0.)) .flex_1() .child(SharedString::from(name)) ) .child( div() .id("chat-rename") .debug_selector(|| "chat-rename".to_string()) .px_1() .text_xs() .text_color(rgb(MUTED)) .cursor_pointer() .on_click(move |_, window, cx| { AppContext::update_entity(cx, &rename_view, |this, cx| { this.open_rename_modal(window, cx); }); }) .child("✎") ) ) .child( div() .id("chat-model-pill") .debug_selector(|| "chat-model-pill".to_string()) .px_2() .py_1() .rounded_md() .border_1() .border_color(rgb(BORDER)) .text_xs() .text_color(rgb(MUTED)) .flex_shrink_0() .cursor_pointer() .on_click(move |_, _, cx| { AppContext::update_entity(cx, &model_pill_view, |this, cx| { this.open_switch_model_modal(cx); }); }) .child(SharedString::from(if model.is_empty() { "—".to_string() } else { model })) ) .child( ctx_meter_label(&self.context_usage_text(), self.context_usage_pct()), ) .child(Self::header_pill(&view, "chat-dir-pill", dir_text, MUTED, |this, window, cx| this.open_rebind_dir_modal(window, cx))) .child(Self::header_pill(&view, "chat-spec-pill", spec_text, spec_tone, |this, _, cx| this.open_spec_picker_modal(cx))) .child(Self::header_pill(&view, "chat-changes-pill", changes_text, if pending_dirs > 0 { WARN } else { OK }, |this, _, cx| this.set_inspector_tab("changes", cx))) .child(Self::header_pill(&view, "chat-scratch-pill", scratch_text, MUTED, |this, _, cx| this.set_inspector_tab("assets", cx))) .child( div() .text_xs() .text_color(rgb(WARN)) .child(SharedString::from(self.pending_auth_text())), ) .child( div() .text_xs() .text_color(rgb(MUTED)) .flex_shrink_0() .child(SharedString::from(status)), ) .children({ let can_upgrade = pack_rev_badge(current .as_ref() .and_then(|s| s.industry_rev), self.projects.iter().find(|p| p.id == self.active_project).and_then(|p| p.industry_rev)) .map(|(_, behind)| behind) .unwrap_or(false); let upgrade_view = view.clone(); let upgrade_id = sid.clone(); if can_upgrade { vec![div() .id("apiarist-upgrade-industry") .debug_selector(|| "apiarist-upgrade-industry".to_string()) .px_2() .py_1() .rounded_md() .cursor_pointer() .text_xs() .text_color(rgb(ACCENT)) .on_click(move |_, _, cx| { let id = upgrade_id.clone(); AppContext::update_entity(cx, &upgrade_view, |this, cx| { this.upgrade_session_industry(id, cx); }); }) .child("升级行业修订") .into_any()] } else { Vec::new() } }) .child( div() .id("apiarist-end-session") .debug_selector(|| "apiarist-end-session".to_string()) .px_2() .py_1() .rounded_md() .cursor_pointer() .text_xs() .text_color(rgb(DANGER)) .on_click({ let end_view = view.clone(); let end_id = sid.clone(); move |_, _, cx| { AppContext::update_entity(cx, &end_view, |this, cx| { this.end_session(end_id.clone(), cx); }); } }) .child("结束会话"), ) .into_any()] } None => Vec::new(), };
        session_header
    }

    /// 侧栏折叠后的窄条（#12）：只放一个展开按钮，左右两侧共用。
    /// 折叠入口在栏内，栏可能只在选中会话时渲染——所以恢复入口必须独立存在，
    /// 否则「隐藏该栏后恰好没有选中会话」就再也找不到回去的路。`left` 只决定分隔线方位。
    fn side_reopen_bar(
        view: &Entity<Self>,
        left: bool,
        id: &'static str,
        label: &'static str,
        tip: &'static str,
        toggle: fn(&mut Self, &mut Context<Self>),
    ) -> AnyElement {
        let view = view.clone();
        let bar = div()
            .flex()
            .flex_col()
            .items_center()
            .w(px(34.))
            .flex_shrink_0()
            .pt_2()
            .bg(rgb(PANEL));
        let bar = if left {
            bar.border_r_1().border_color(rgb(BORDER))
        } else {
            bar.border_l_1().border_color(rgb(BORDER))
        };
        bar.child(
            Button::new(id)
                .debug_selector(|| id.to_string())
                .label(label)
                .ghost()
                .tooltip(tip)
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &view, |this, cx| {
                        toggle(this, cx);
                    });
                }),
        )
        .into_any()
    }

    /// 会话视图：会话列（292px）/ 对话主区 / 检查器（328px，窄屏收起）。
    #[rustfmt::skip]
    pub(crate) fn render_sessions(&mut self, view: &Entity<Self>, cx: &mut Context<Self>) -> AnyElement {
        let view = view.clone();
        let doc_tabs_bar = self.render_sessions_doc_pane(&view, cx);
        let folded = if shell::auto_fold_sessions(self.viewport_w) {
            !self.overlay.narrow_sessions_open
        } else {
            self.overlay.sess_col_collapsed
        };
        let left = if folded {
            Self::side_reopen_bar(&view, true, "apiarist-sess-col-expand", "»", "显示会话列表", Self::toggle_session_column)
        } else {
            self.render_sessions_sidebar(&view, cx)
        };
        let (selected_chars, mut bubbles) = self.render_sessions_messages(&view, cx);
        self.render_sessions_stream(&view, cx, &mut bubbles);
        let (input, selection_bar) = self.render_sessions_input(&view, selected_chars);
        let session_header = self.render_sessions_header(&view);
        let right = div() .flex() .flex_col() .flex_1() .min_w(px(0.))
        // 关键：夹住 flex 子项的最小高度，否则长内容会把输入区推出窗口
        .min_h(px(0.)) .children(session_header) .child(self.render_session_tabs(&view)) .child(doc_tabs_bar) .child( div()
        // `.id()` 让消息区可滚动；track_scroll 供自动滚底
        .id("apiarist-message-scroll") .debug_selector(|| "apiarist-message-scroll".to_string()) .track_scroll(&self.msg_scroll) .track_focus(&self.copy_focus) .flex() .flex_col() .flex_1() .min_h(px(0.)) .gap_3() .p_4() .overflow_y_scroll() .children(match self.session_tab.as_str() { "changes" => self.render_changes_list(&view), "logs" => self.render_logs_list(), _ => bubbles, }), ) .child(selection_bar) .child(input)
        // 选区探针：必须排在消息区**之后**，才能读到本帧刚画完的投影。
        .child(SelectionProbe { state: self.selection.clone(), view: cx.weak_entity(), }); let mut row = div() .flex() .flex_row() .flex_1() .min_w(px(0.)) .min_h(px(0.)) .overflow_hidden() .child(left) .child(right); if self.inspector_visible() { row = row.child(self.render_inspector(&view)); } else if self.overlay.insp_collapsed && shell::inspector_visible_at(self.viewport_w) { row = row.child(Self::side_reopen_bar(&view, false, "apiarist-insp-expand", "«", "显示检查器", Self::toggle_inspector_panel)); } row.into_any()
    }
}
