//! ApiaristView 字段定义（所有 impl 位于 ui 后代模块，可访问 pub(crate) 字段）。
use apiarist_core::client::KernelClient;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::*;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use crate::permission_panel::PermissionItem;
use crate::ui::types::*;
use crate::{palette, shell, view_state};

pub(crate) struct ApiaristView {
    /// 内核调用面。生产是 `EventClient`，无头测试换成内存假实现。
    pub(crate) client: Arc<dyn KernelClient + Send + Sync>,
    /// 当前一级视图（rail 切换；仅内存态，不持久化、不写内核）
    pub(crate) view: shell::View,
    /// 检查器页签（装配 / 资产 / 改动 / 授权 / 能力；仅内存态）
    pub(crate) inspector_tab: String,
    /// 检查器各页签的懒加载数据（切换会话时清空）
    pub(crate) inspector: crate::ui::app::inspector_data::InspectorData,
    /// 当前窗口逻辑宽度（窄屏收起检查器的判据，见 `inspector_visible`）
    pub(crate) viewport_w: f32,
    pub(crate) sessions: Vec<SessionItem>,
    pub(crate) selected: Option<String>,
    pub(crate) message_load: u64,
    pub(crate) messages: Vec<MessageItem>,
    /// 流式接收：当前会话的正文 / 思考，以及切走会话攒下的 `bg_streams` 预览（#124）
    pub(crate) streaming: Option<String>,
    pub(crate) streaming_reasoning: Option<String>,
    pub(crate) bg_streams: HashMap<String, crate::ui::app::bg_stream::StreamAccum>,
    /// 模型端点（底部配置栏）
    pub(crate) endpoints: Vec<EndpointLite>,
    /// 模型页：原始端点对象（用于展示 base_url 等字段，字段缺失时显示「—」）
    pub(crate) model_endpoints: Vec<Value>,
    /// 模型页探活结果（endpoint id -> 状态）
    pub(crate) model_checks: HashMap<String, ModelCheckState>,
    pub(crate) current_endpoint: String,
    pub(crate) current_model: String,
    pub(crate) effort_idx: usize,
    pub(crate) temp_idx: usize,
    /// 当前端点的工具调用契约档位（内核探测；generic 表示标准 OpenAI 兼容）。
    pub(crate) profile_label: String,
    /// 内核回报的实际生效思考强度（档位可能注入或归一化，界面以它为准）。
    pub(crate) effort_effective: Option<String>,
    /// 当前会话的 maxTokens（来自 session/profile；取不到时为 None，显示「未知」）
    pub(crate) max_tokens: Option<u64>,
    /// 当前会话的 authMode（confirm / memory / auto；来自 session/profile 与 session/auth_mode）
    pub(crate) auth_mode: String,
    pub(crate) input_state: Entity<TextareaState>, // 会话输入框：多行（#42）
    /// 会话列搜索框（名称 / 模型 / 工作目录 / id）
    pub(crate) search_state: Entity<InputState>,
    /// 会话列的筛选与排序（筛选只属内存态；排序随 view_state 落盘）
    pub(crate) sess_list: SessionListState,
    /// 每个会话的未发送草稿（仅内存；跨重启保护属 OPEN，见 FR-SESS-19）
    pub(crate) drafts: HashMap<String, String>,
    /// 消息区滚动句柄（新内容时自动滚到底部）
    pub(crate) msg_scroll: ScrollHandle,
    /// 编排视图滚动句柄（打开答题面板时把面板滚进视口，修 F7/F8）
    pub(crate) orch_scroll: ScrollHandle,
    /// 选区句柄按稳定 key 复用，key 变化时换句柄，避免选区错位。
    pub(crate) text_handles: HashMap<String, base::TextSelectionHandle>,
    /// 本帧渲染出来的选择 key：渲染后回收失效句柄，避免切会话后句柄只增不减。
    pub(crate) live_text_keys: Vec<String>,
    /// 窗口级选区快照：由**选区探针**在 paint 阶段回填（render 读不到精确投影）。
    pub(crate) selection: Rc<RefCell<SelectionState>>,
    /// 本地消息自增序号：给尚未落库的乐观消息生成稳定 key。
    pub(crate) local_seq: u64,
    /// 中性焦点：消息区可聚焦，点击正文后键盘事件有落点。
    pub(crate) copy_focus: FocusHandle,
    /// 标题栏拖动待命标志：跨帧持有，否则重绘会丢状态（见 `shell::DragArmed`）。
    pub(crate) titlebar_drag: shell::DragArmed,
    /// 待裁定的授权请求（内核推 permission/request；resolved 或回复成功后移除）
    pub(crate) permissions: Vec<PermissionItem>,
    /// 运行中的会话 id（按会话归属，切走后原会话仍可显示「进行中」）。
    pub(crate) run_sessions: HashSet<String>,
    /// 当前打开的模态层（None = 没有弹窗）。见 [`ModalKind`]。
    pub(crate) modal: Option<ModalKind>,
    pub(crate) overlay: OverlayState, // 弹窗态：资产清单 / 会话 Spec 绑定
    /// 当前选中会话的工作目录，展示在顶栏
    pub(crate) working_dir: String,
    /// 编排页：项目选择器与当前项目的 Scope / Task / 事件快照（只读 + Scope 控制）。
    pub(crate) projects: Vec<ProjectItem>,
    pub(crate) active_project: String,
    pub(crate) orch_summary: String,
    pub(crate) orch_scopes: Vec<Value>,
    pub(crate) orch_tasks: Vec<Value>,
    pub(crate) orch_events: Vec<Value>,
    pub(crate) orch_event_category: String, // 事件日志分类过滤（空 = 全部）
    /// 筛选档生效时的事件日志（台账 C7b）：非空分类由内核过滤后填入；全部档读快照。
    pub(crate) orch_event_log: Vec<Value>,
    pub(crate) orch_scope_delete: Option<String>, // 删除二次确认的待删 scope id
    /// 当前选中的 scope id（只读参数坞的数据源）
    pub(crate) orch_selected_scope: Option<String>,
    /// 编排页 task 行交互状态：证据展开集合 + D8 答题面板（[`OrchRowState`]）。
    pub(crate) orch_rows: crate::ui::app::orch_task_rows::OrchRowState,
    /// 编排页新建面板草稿（展开 / 标题 / mode / joinSemantics / maxTasks / concurrency / 错误）。
    pub(crate) orch_create_draft: crate::ui::app::orch_create_draft::OrchCreateDraft,
    /// 编排页参数坞：maxTasks / concurrency / budgetMs 的数值编辑缓冲。
    pub(crate) orch_edit_max_tasks: Entity<InputState>,
    pub(crate) orch_edit_concurrency: Entity<InputState>,
    pub(crate) orch_edit_budget_ms: Entity<InputState>,
    /// 阶段条数据（只读派生，来自 industry/stage）。
    pub(crate) stage_strip: Value,
    /// 资产页：项目资产列表 / 配额 / 选中详情（需求 §7）。
    pub(crate) assets: Vec<Value>,
    pub(crate) asset_stats: Value,
    /// 状态筛选：all / scratch / artifact / archived / deleted
    pub(crate) asset_filter: String,
    pub(crate) asset_query: Entity<InputState>,
    pub(crate) asset_kind: String,
    pub(crate) asset_sort: String,
    pub(crate) asset_session: String, // 会话筛选：空串表示「全部会话」
    pub(crate) asset_selected: HashSet<String>,
    pub(crate) asset_detail: Option<Value>,
    /// 资产页视图侧分页（每页 50 条；切换筛选时重置为 0）
    pub(crate) asset_page: usize,
    /// 资产页「登记文件」：表单是否展开 / 路径 / 用途。
    pub(crate) asset_register_open: bool,
    pub(crate) asset_reg_path: Entity<InputState>,
    pub(crate) asset_reg_purpose: Entity<InputState>,
    /// 资产正文编辑器与正在编辑的资产 id（FR-ASSET-18）。
    pub(crate) asset_edit_state: Entity<TextareaState>,
    pub(crate) asset_edit_id: Option<String>,
    /// 知识页：项目概览 / 需求 / 源文档 / 快照 / 知识卡（需求 §9）。
    pub(crate) kn_summary: Value,
    pub(crate) intake: crate::ui::app::intake::Intake,
    pub(crate) reader: crate::ui::app::knowledge_reader::Reader,
    pub(crate) kn_specs: Vec<Value>,
    pub(crate) kn_selected_spec: String,
    /// 知识页「新建需求」：表单是否展开 / 名称输入。
    pub(crate) kn_new_spec_open: bool,
    pub(crate) kn_new_spec_name: Entity<InputState>,
    pub(crate) kn_sources: Vec<Value>,
    pub(crate) kn_snapshots: Vec<Value>,
    pub(crate) kn_selected_snapshot: Option<String>,
    pub(crate) kn_detail: Option<Value>,
    /// 当前需求的未决知识卡（与需求链路同一内核查询）。
    pub(crate) kn_pending: Vec<Value>,
    /// 深链跳转后的高亮知识卡。
    pub(crate) kn_focus_card: Option<String>,
    /// 正在编辑的源文档 id；编辑器内容在 `kn_edit_state`。
    pub(crate) kn_edit_source: Option<String>,
    pub(crate) kn_edit_state: Entity<TextareaState>,
    /// 知识页「新建源文档」：表单是否展开 / 名称 / 正文。
    pub(crate) kn_new_src_open: bool,
    pub(crate) kn_new_src_name: Entity<InputState>,
    pub(crate) kn_new_src_body: Entity<TextareaState>,
    /// 知识页页签：overview / spec（仅内存态）
    pub(crate) kn_tab: String,
    /// 知识页「新建知识卡」：表单是否展开 / 标题 / 正文。
    pub(crate) kn_new_card_open: bool,
    pub(crate) kn_new_card_title: Entity<InputState>,
    pub(crate) kn_new_card_body: Entity<TextareaState>,
    /// Spec 页签列表（knowledge/spec/list）
    pub(crate) kn_spec_list: Vec<Value>,
    /// 行业页：页签 / 基座契约 / 行业包注册表 / 选中包详情（需求 §8）。
    pub(crate) ind_tab: String,
    pub(crate) ind_contract: Value,
    pub(crate) ind_packs: Vec<Value>,
    pub(crate) ind_selected_pack: Option<String>,
    pub(crate) ind_detail: Option<Value>,
    /// 行业页「需求链路」：当前需求的 8 段投影（`chain/projection`）。
    pub(crate) ind_chain: Option<Value>,
    /// 字段级编辑：JSON Pointer 与 JSON 值（仅作用于选中包的草稿）。
    pub(crate) ind_field_pointer: Entity<InputState>,
    pub(crate) ind_field_value: Entity<InputState>,
    pub(crate) ind_project_name: Entity<InputState>,
    /// 行业页项目卡「重命名」：正在改名的项目 id（None = 未编辑）与输入框。
    pub(crate) ind_rename_id: Option<String>,
    pub(crate) ind_rename_name: Entity<InputState>,
    pub(crate) ind_project_dir: Entity<InputState>,
    pub(crate) ind_scaffold_ok: std::collections::HashSet<String>,
    /// 会话名输入：新建留空默认，重命名时预填当前标题。
    pub(crate) rename_name: Entity<InputState>,
    /// 「新建会话」弹窗：会话名与工作目录（目录留空 = 内核自动分配）。
    pub(crate) ns_name: Entity<InputState>,
    pub(crate) ns_dir: Entity<InputState>,
    pub(crate) rb_dir: Entity<InputState>,
    /// 改绑目录弹窗的字段级错误（校验不通过时显示在输入框下方）
    pub(crate) rb_error: Option<String>,
    /// 斜杠菜单：是否打开、当前查询、选中项、候选（slug, title）。
    pub(crate) slash_open: bool,
    pub(crate) slash_query: String,
    pub(crate) slash_selected: usize,
    pub(crate) slash_candidates: Vec<(String, String, String)>, // 命令名 / 标题 / 描述（#122）
    pub(crate) pj_dir: Entity<InputState>,
    /// 需求链路「新增条目」：表单是否展开 / key / 标题 / 验收标准。
    pub(crate) ind_req_open: bool,
    pub(crate) ind_req_key: Entity<InputState>,
    pub(crate) ind_req_title: Entity<InputState>,
    pub(crate) ind_req_acceptance: Entity<InputState>,
    /// 行业页导入/注册：多行 JSON 文本区与导入预览报告。
    pub(crate) ind_import_state: Entity<TextareaState>,
    pub(crate) ind_import_report: Option<Value>,
    pub(crate) ind_import_status: String,
    /// 行业页包详情：自动跟随修订开关（内核 industry/auto_follow）。
    pub(crate) ind_auto_follow: bool,
    /// 行业页「检查工具」：最近一次试跑结果（多行文本）。
    pub(crate) ind_toolgen_result: Option<String>,
    pub(crate) preview: crate::ui::app::project_preview::PreviewPanel,
    /// 收件箱：待决条目与类型筛选（需求 §11.1）。
    pub(crate) inbox_items: Vec<Value>,
    pub(crate) inbox_pending: i64,
    pub(crate) inbox_filter: String,
    /// 审计：事件页与动作筛选（需求 §11.3）。
    pub(crate) audit_events: Vec<Value>,
    pub(crate) audit_total: i64,
    pub(crate) audit_action: String,
    /// 最近一次链完整性验证结果（None = 还没验证过）。
    pub(crate) audit_verify: Option<Value>,
    /// 能力中心：插件 / Skill 账本与选中详情（需求 §12）。
    pub(crate) caps: Vec<Value>,
    pub(crate) cap_filter: String,
    pub(crate) cap_selected: Option<(String, String)>,
    pub(crate) cap_detail: Option<Value>,
    /// 能力 manifest 编辑：是否展开与编辑缓冲（保存走 capability/register）。
    pub(crate) cap_manifest_open: bool,
    pub(crate) cap_manifest_state: Entity<TextareaState>,
    /// 运行时装配结果（已启用能力贡献的命令 / 视图；停用后刷新即消失）。
    pub(crate) cap_contributions: Value,
    /// 沙箱预检结果（sandbox/status；None = 还没查过）。
    pub(crate) sandbox_status: Option<Value>,
    /// 编排页定时与设置页（需求 §10.8 / §13）。
    pub(crate) orch_schedules: Vec<Value>,
    /// 正在编辑的定时 id（None = 未编辑）；编辑缓冲在下面三个输入框。
    pub(crate) orch_edit_sched_id: Option<String>,
    pub(crate) orch_sched_name: Entity<InputState>,
    pub(crate) orch_sched_flow: Entity<InputState>,
    pub(crate) orch_sched_cron: Entity<InputState>,
    pub(crate) orch_cron_hint: String,
    /// 编排页「新建定时」：表单是否展开 / 名称 / 流程 / cron / 产出。
    pub(crate) orch_new_sched_open: bool,
    pub(crate) orch_new_sched_name: Entity<InputState>,
    pub(crate) orch_new_sched_flow: Entity<InputState>,
    pub(crate) orch_new_sched_cron: Entity<InputState>,
    pub(crate) orch_new_sched_output: Entity<InputState>,
    /// 设置页状态：内核 values/schema、授权镜像、数值项可键入输入框。
    pub(crate) settings: crate::ui::app::settings::SettingsPanel,
    /// 编排页危险操作：混沌注入 kind 输入与最近一次结果。
    pub(crate) chaos_kind: Entity<InputState>,
    pub(crate) chaos_result: String,
    /// 编排页重置二次确认：第一次点击进入确认态，第二次才真正调用 orchestration/reset。
    pub(crate) orch_reset_confirm: bool,
    /// 结束会话弹窗的目标会话 id（None = 没有待确认的结束操作）。
    pub(crate) confirm_end: Option<String>,
    /// 结束会话弹窗的 scratch 数量（None = 还没拉到，展示"统计中"）。
    pub(crate) end_scratch_count: Option<usize>,
    /// 会话右栏页签：messages / changes（仅内存态）
    pub(crate) session_tab: String,
    /// 当前会话的文件改动列表（changeset/list）
    pub(crate) changes: Vec<Value>,
    /// changeset/list 的 nextCursor（created_at 游标）
    pub(crate) changes_cursor: Option<i64>,
    /// 当前选中的改动 id
    pub(crate) changes_selected: Option<String>,
    /// 当前选中改动的详情（changeset/get）
    pub(crate) changes_detail: Option<Value>,
    /// 目录级确认状态（changeset/summary）
    pub(crate) change_dirs: Vec<Value>,
    /// 打开的 tab（会话 id，最近激活优先）。只存 id，会话是否存在以内核为准。
    pub(crate) tabs: Vec<String>,
    /// 文档区（tab 栏 + 正文 + 侧栏）状态；与会话 tab 分开，不持久化。
    pub(crate) doc: crate::ui::types::DocPaneState,
    pub(crate) pages: PagePane, // 项目级页面栏（V2-03）：页面集持久化，正文仅内存
    /// 启动时读到、尚未与内核会话列表对齐的视图态
    pub(crate) pending_view_state: Option<view_state::ViewState>,
    /// 视图态是否已与内核会话列表对齐。对齐前不写盘，避免用空状态覆盖上次的 tab。
    pub(crate) view_state_applied: bool,
    /// 是否允许写 `view-state.json`：生产恒真；无头测试夹具置假（见 `tests_harness`）。
    pub(crate) view_state_writable: bool,
    /// 最近一次已知的主窗口几何（与 view-state.json 的 window 共用，R9/R12）
    pub(crate) window_rect: Option<view_state::WindowRect>,
    /// 客户端事件游标（P2-6）：与 `view-state.json` 往返，重连后按它增量恢复；这里不保存任何批准状态，批准事件只由内核审计、不参与重放。
    pub(crate) event_cursor: i64,
    pub(crate) status: String,
    /// 短时提示（如「已复制到剪贴板」）：与 status 分开，免得把生成进度覆盖掉。
    pub(crate) notice: Option<String>,
    /// 提示代号：每次设置 notice 自增；清除定时器只清自己那条，免得先前的定时器把后一次复制的提示提前清掉（见 copy_to_clipboard）。
    pub(crate) notice_seq: u64,
    /// approval 卡倒计时链代号：0 = 没在跑，详见 `app::approval_tick`（#50①）。
    pub(crate) approval_tick_seq: u64,
    pub(crate) connected: bool,
    pub(crate) busy: bool,
    /// 首个流式 delta 的时刻：生成速度（字/秒）从此起算，不含首 token 等待
    pub(crate) gen_start: Option<Instant>,
    /// 插话：busy 时收到的新消息，等当前轮收尾后自动发送
    pub(crate) palette: palette::PaletteState,
    /// 内核状态浮层开关（纯视图，不持久化）
    pub(crate) kernel_info_open: bool,
    /// 优雅停机二次确认（第一次点击只变成「确认停机」，再点才发请求）。
    pub(crate) kernel_shutdown_confirm: bool,
    pub(crate) started_at: Instant,
    pub(crate) _subscriptions: Vec<Subscription>,
    pub(crate) _event_task: Option<Task<()>>,
}
