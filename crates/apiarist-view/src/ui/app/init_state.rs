//! ApiaristView 初始状态组装。

use apiarist_core::client::KernelClient;
use gpui_kit::component::input::{InputState, TextareaState};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use crate::ui::app::orch_create_draft::OrchCreateDraft;
use crate::ui::app::orch_task_rows::OrchRowState;
use crate::ui::app::settings::SettingsPanel;
use crate::ui::*;

use super::init_inputs::Inputs;
use crate::{palette, rect_from_bounds, shell, view_state};

pub(crate) fn build_state(
    client: Arc<dyn KernelClient + Send + Sync>,
    window: &mut Window,
    cx: &mut Context<ApiaristView>,
    inputs: Inputs,
    restore: Option<view_state::ViewState>,
    subscriptions: Vec<Subscription>,
    event_task: Task<()>,
) -> ApiaristView {
    let event_cursor = restore
        .as_ref()
        .map(|s| s.event_cursor.max(0))
        .unwrap_or_default();
    let window_rect = rect_from_bounds(window.bounds());
    // 首帧视口宽度：拿不到有效值时按默认窗口宽度处理（不写盘、不影响几何恢复）。
    let viewport_w = match f32::from(window.bounds().size.width) {
        w if w > 0.0 => w,
        _ => 1180.0,
    };

    let Inputs {
        input_state,
        search_state,
        ind_field_pointer,
        ind_field_value,
        ind_project_name,
        ind_rename_name,
        ind_project_dir,
        rename_name,
        ns_name,
        ns_dir,
        rb_dir,
        kn_edit_state,
        asset_edit_state,
        asset_query,
        ind_import_state,
        ind_preview_root,
        ind_preview_files,
        cap_manifest_state,
        chaos_kind,
        orch_edit_max_tasks,
        orch_edit_concurrency,
        orch_edit_budget_ms,
    } = inputs;

    ApiaristView {
        client,
        // 开发/测试用启动视图：APIARIST_VIEW_START=industry 等；缺省或未知值回落会话页。
        view: std::env::var("APIARIST_VIEW_START")
            .ok()
            .and_then(|k| shell::View::from_key(&k))
            .unwrap_or(shell::View::Sessions),
        viewport_w,
        inspector_tab: "assembly".into(),
        inspector: crate::ui::app::inspector_data::InspectorData::default(),
        sessions: Vec::new(),
        selected: None,
        messages: Vec::new(),
        streaming: None,
        streaming_reasoning: None,
        bg_streams: HashMap::new(),
        endpoints: Vec::new(),
        model_endpoints: Vec::new(),
        model_checks: HashMap::new(),
        current_endpoint: String::new(),
        current_model: String::new(),
        effort_idx: 0,
        temp_idx: 0,
        profile_label: String::new(),
        effort_effective: None,
        max_tokens: None,
        input_state,
        search_state,
        rename_name,
        sess_list: SessionListState::default(),
        drafts: HashMap::new(),
        msg_scroll: ScrollHandle::new(),
        orch_scroll: ScrollHandle::new(),
        text_handles: HashMap::new(),
        live_text_keys: Vec::new(),
        selection: Rc::new(RefCell::new(SelectionState::default())),
        local_seq: 0,
        copy_focus: cx.focus_handle(),
        titlebar_drag: shell::new_drag_armed(),
        permissions: Vec::new(),
        run_sessions: HashSet::new(),
        modal: None,
        working_dir: String::new(),
        projects: Vec::new(),
        active_project: String::new(),
        orch_summary: String::new(),
        orch_scopes: Vec::new(),
        orch_tasks: Vec::new(),
        orch_events: Vec::new(),
        orch_event_category: String::new(),
        orch_event_log: Vec::new(),
        orch_scope_delete: None,
        orch_selected_scope: None,
        orch_rows: OrchRowState::new(window, cx),
        orch_create_draft: OrchCreateDraft::new(window, cx),
        orch_edit_max_tasks,
        orch_edit_concurrency,
        orch_edit_budget_ms,
        stage_strip: Value::Null,
        assets: Vec::new(),
        asset_stats: Value::Null,
        asset_filter: "all".into(),
        asset_query,
        asset_kind: "all".into(),
        asset_sort: "recent".into(),
        asset_session: String::new(),
        asset_selected: HashSet::new(),
        asset_detail: None,
        asset_page: 0,
        asset_register_open: false,
        asset_reg_path: cx
            .new(|cx| InputState::new(window, cx).placeholder("文件或目录的绝对路径")),
        asset_reg_purpose: cx.new(|cx| InputState::new(window, cx).placeholder("用途说明（可选）")),
        asset_edit_state,
        asset_edit_id: None,
        message_load: 0,
        intake: Default::default(),
        reader: super::knowledge_reader::Reader::new(window, cx),
        kn_summary: Value::Null,
        kn_specs: Vec::new(),
        kn_selected_spec: String::new(),
        kn_new_spec_open: false,
        kn_new_spec_name: cx
            .new(|cx| InputState::new(window, cx).placeholder("需求名称（如：会话资产治理）")),
        kn_sources: Vec::new(),
        kn_snapshots: Vec::new(),
        kn_selected_snapshot: None,
        kn_detail: None,
        kn_pending: Vec::new(),
        kn_focus_card: None,
        kn_edit_source: None,
        kn_edit_state,
        kn_new_src_open: false,
        kn_new_src_name: cx
            .new(|cx| InputState::new(window, cx).placeholder("源文档名称（如：接口草案）")),
        kn_new_src_body: cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("源文档正文（保存走写意图与审计）")
        }),
        kn_tab: "overview".into(),
        kn_new_card_open: false,
        kn_new_card_title: cx.new(|cx| InputState::new(window, cx).placeholder("知识卡标题")),
        kn_new_card_body: cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("结论正文（默认 draft，需裁定后才生效）")
        }),
        kn_spec_list: Vec::new(),
        ind_tab: "packs".into(),
        ind_contract: Value::Null,
        ind_packs: Vec::new(),
        ind_selected_pack: None,
        ind_detail: None,
        ind_chain: None,
        ind_field_pointer,
        ind_field_value,
        ind_project_name,
        ind_project_dir,
        ind_scaffold_ok: std::collections::HashSet::new(),
        ns_name,
        ns_dir,
        rb_dir,
        rb_error: None,
        slash_open: false,
        slash_query: String::new(),
        slash_selected: 0,
        slash_candidates: Vec::new(),
        pj_dir: cx.new(|cx| {
            InputState::new(window, cx).placeholder("新项目目录：绝对路径（必须已存在）")
        }),
        ind_req_open: false,
        ind_req_key: cx
            .new(|cx| InputState::new(window, cx).placeholder("需求 key（如 FR-ASSET-23）")),
        ind_req_title: cx.new(|cx| InputState::new(window, cx).placeholder("需求标题")),
        ind_req_acceptance: cx
            .new(|cx| InputState::new(window, cx).placeholder("验收标准（可选）")),
        ind_rename_id: None,
        ind_rename_name,
        ind_import_state,
        ind_import_report: None,
        ind_import_status: String::new(),
        ind_auto_follow: false,
        ind_toolgen_result: None,
        preview: super::project_preview::PreviewPanel::new(ind_preview_root, ind_preview_files),
        inbox_items: Vec::new(),
        inbox_pending: 0,
        inbox_filter: "all".into(),
        audit_events: Vec::new(),
        audit_total: 0,
        audit_action: "all".into(),
        audit_verify: None,
        caps: Vec::new(),
        cap_filter: "all".into(),
        cap_selected: None,
        cap_detail: None,
        cap_manifest_open: false,
        cap_manifest_state,
        cap_contributions: serde_json::json!({}),
        sandbox_status: None,
        orch_schedules: Vec::new(),
        orch_edit_sched_id: None,
        orch_sched_name: cx.new(|cx| InputState::new(window, cx).placeholder("名称")),
        orch_sched_flow: cx.new(|cx| InputState::new(window, cx).placeholder("flow")),
        orch_sched_cron: cx
            .new(|cx| InputState::new(window, cx).placeholder("cron 5 段，如 0 9 * * 1-5")),
        orch_cron_hint: String::new(),
        orch_new_sched_open: false,
        orch_new_sched_name: cx
            .new(|cx| InputState::new(window, cx).placeholder("定时名称（如：每日巡检）")),
        orch_new_sched_flow: cx
            .new(|cx| InputState::new(window, cx).placeholder("flow：当前项目行业包内的流程 id")),
        orch_new_sched_cron: cx
            .new(|cx| InputState::new(window, cx).placeholder("cron 5 段，如 0 9 * * 1-5")),
        orch_new_sched_output: cx
            .new(|cx| InputState::new(window, cx).placeholder("预期产出（可选）")),
        settings: SettingsPanel {
            values: Value::Null,
            schema: Vec::new(),
            inputs: HashMap::new(),
            inputs_stale: false,
            permission_grants: Vec::new(),
            permissions_loaded: false,
            roles: RolesPanel::new(
                cx.new(|cx| InputState::new(window, cx).placeholder("角色名称（必填）")),
                cx.new(|cx| InputState::new(window, cx).placeholder("模型标识（留空＝默认模型）")),
                cx.new(|cx| TextareaState::new(window, cx).placeholder("角色指令（prompt，必填）")),
            ),
        },
        chaos_kind,
        chaos_result: String::new(),
        orch_reset_confirm: false,
        confirm_end: None,
        end_scratch_count: None,
        overlay: OverlayState::default(),
        tabs: Vec::new(),
        doc: crate::ui::types::DocPaneState::default(),
        pages: {
            let mut pane = crate::ui::types::PagePane::default();
            if let Some(saved) = restore.as_ref() {
                pane.load_saved(saved);
            }
            pane
        },
        pending_view_state: restore,
        view_state_applied: false,
        view_state_writable: true,
        window_rect,
        event_cursor,
        status: "连接内核中…".into(),
        notice: None,
        notice_seq: 0,
        approval_tick_seq: 0,
        connected: false,
        busy: false,
        gen_start: None,
        palette: palette::PaletteState::default(),
        kernel_info_open: false,
        kernel_shutdown_confirm: false,
        started_at: Instant::now(),
        session_tab: "messages".to_string(),
        changes: Vec::new(),
        changes_cursor: None,
        changes_selected: None,
        changes_detail: None,
        change_dirs: Vec::new(),
        auth_mode: "memory".into(),
        _subscriptions: subscriptions,
        _event_task: Some(event_task),
    }
}
