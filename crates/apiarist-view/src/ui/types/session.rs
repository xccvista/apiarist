//! 会话、消息、模型端点与模态类型。

use crate::ui::constants::{ACCENT, MUTED, WARN};
use crate::ui::session_sort::SessionSort;
use serde_json::Value;

// ---------------------------------------------------------------------------
// 数据模型
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct SessionItem {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) provider_ref: Option<String>,
    pub(crate) model: String,
    pub(crate) status: String,
    pub(crate) message_count: i64,
    pub(crate) asset_count: i64,
    /// #130 未读条数：内核游标之后的助手侧新消息；选中会话不显示徽标。
    pub(crate) unread_count: i64,
    pub(crate) industry_rev: Option<i64>,
    pub(crate) project_id: Option<String>,
    /// 会话绑定的独立工作目录（自动分配或改绑）
    pub(crate) working_dir: String,
    /// 内核更新时间（RFC3339，UTC），会话项相对时间用；缺失为空串
    pub(crate) updated_at: String,
}

#[derive(Clone)]
pub(crate) struct MessageItem {
    /// 选择句柄的稳定 key。
    ///
    /// **不能用数组下标**：切换会话、插入乐观消息后下标会整体错位，句柄一旦错位复用，
    /// 上一条消息的选区就会落到下一条头上。内核消息用 SQLite 自增 id（`db-{id}`），
    /// 还没落库的乐观消息用本地自增序号（`local-{n}`）。
    pub(crate) key: String,
    pub(crate) role: String,
    pub(crate) kind: Option<String>,
    pub(crate) content: String,
    /// 完整原文：tool 消息在界面上只展示 800 字预览，复制时给的是全文。
    pub(crate) raw_content: String,
    /// 模型思考过程（独立于正文，可折叠显示）
    pub(crate) reasoning: Option<String>,
    /// 思考块当前是否展开
    pub(crate) reasoning_open: bool,
    /// 工具卡当前是否展开（ARGS / RESULT / diff）
    pub(crate) tool_open: bool,
    /// 消息创建时间（内核 created_at）；消息卡页脚展示时钟
    pub(crate) created_at: String,
    /// 结构化消息负载：正文是 JSON 对象时解析到这里，供专用卡渲染
    pub(crate) payload: Option<Value>,
}

/// 模型页探活状态
#[derive(Clone, Default)]
pub(crate) struct ModelCheckState {
    pub(crate) checking: bool,
    pub(crate) online: Option<bool>,
    pub(crate) latency_ms: Option<i64>,
}

/// 模型端点（来自 _apiarist/model/list，供底部配置栏切换）
#[derive(Clone)]
pub(crate) struct EndpointLite {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) models: Vec<String>,
    pub(crate) is_default: bool,
}

/// 编排页的项目选择器条目（服务端已按项目过滤，视图不再二次裁剪）。
#[derive(Clone)]
pub(crate) struct ProjectItem {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) session_count: i64,
    pub(crate) open_scopes: i64,
    pub(crate) root_dir: Option<String>,
    pub(crate) industry: Option<String>,
    pub(crate) industry_rev: Option<i64>,
    pub(crate) asset_count: i64,
    pub(crate) spec_count: i64,
}

/// 会话列筛选项（需求 §6.2：全部 / 待确认 / 进行中 / 空闲）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SessionFilter {
    /// 默认档：不额外筛选
    #[default]
    All,
    NeedsInput,
    Working,
    Idle,
}

impl SessionFilter {
    pub(crate) const ALL: [SessionFilter; 4] = [
        SessionFilter::All,
        SessionFilter::NeedsInput,
        SessionFilter::Working,
        SessionFilter::Idle,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            SessionFilter::All => "全部",
            SessionFilter::NeedsInput => "待确认",
            SessionFilter::Working => "进行中",
            SessionFilter::Idle => "空闲",
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            SessionFilter::All => "all",
            SessionFilter::NeedsInput => "input",
            SessionFilter::Working => "working",
            SessionFilter::Idle => "idle",
        }
    }

    /// 该筛选对应的阶段；「全部」不对应单一阶段。
    pub(crate) fn phase(self) -> Option<SessionPhase> {
        match self {
            SessionFilter::All => None,
            SessionFilter::NeedsInput => Some(SessionPhase::NeedsInput),
            SessionFilter::Working => Some(SessionPhase::Working),
            SessionFilter::Idle => Some(SessionPhase::Idle),
        }
    }
}

/// 会话列表请求代次、项目切换后的草稿同步及本地筛选排序。
#[derive(Clone, Copy, Default)]
pub(crate) struct SessionListState {
    pub(crate) request: u64,
    pub(crate) sync_draft: bool,
    /// 切项目时先清输入框，列表异步选中会话后再恢复其草稿。
    pub(crate) awaiting_selection: bool,
    pub(crate) filter: SessionFilter,
    /// 组内排序档（#8 / #117）；默认「最近活跃」= 保持内核顺序。
    pub(crate) sort: SessionSort,
}

/// 会话在界面上呈现的阶段。
///
/// 仅由**视图内存态**推导：内核的 `status` 只有 active/ended，表达不了
/// 「正在生成」与「等待人裁定」。运行标记按 sessionId 归属，授权请求自带
/// sessionId，因此非当前会话也能独立呈现阶段（原型 `session.state` 口径）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SessionPhase {
    NeedsInput,
    Working,
    Idle,
}

impl SessionPhase {
    pub(crate) fn label(self) -> &'static str {
        match self {
            SessionPhase::NeedsInput => "待确认",
            SessionPhase::Working => "进行中",
            SessionPhase::Idle => "空闲",
        }
    }

    /// 分组顺序：待确认在最上（需要人处理），其后进行中、空闲。
    pub(crate) fn order(self) -> u8 {
        match self {
            SessionPhase::NeedsInput => 0,
            SessionPhase::Working => 1,
            SessionPhase::Idle => 2,
        }
    }

    pub(crate) fn color(self) -> u32 {
        match self {
            SessionPhase::NeedsInput => WARN,
            SessionPhase::Working => ACCENT,
            SessionPhase::Idle => MUTED,
        }
    }
}

/// 思考强度档位：(发送值, 显示名)；None = 不发送该参数（服务端默认）
pub(crate) const EFFORTS: [(Option<&str>, &str); 4] = [
    (None, "默认"),
    (Some("low"), "低"),
    (Some("medium"), "中"),
    (Some("high"), "高"),
];

/// 温度档位
pub(crate) const TEMPS: [(Option<f64>, &str); 4] = [
    (None, "默认"),
    (Some(0.3), "0.3"),
    (Some(0.7), "0.7"),
    (Some(1.0), "1.0"),
];

/// 窗口级模态：同一时刻只允许一个（与命令面板共用「遮罩 + 居中卡片」这一层）。
///
/// 原型把切换项目 / 新建会话 / 改绑目录都做成居中弹窗；此前这些入口要么不存在，
/// 要么被塞进页面里（会话页那组伪行业 chip 就是这样来的）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModalKind {
    /// 切换当前项目（标题栏胶囊 + 命令面板 + 作用域条共用）
    ProjectSwitch,
    /// 新建会话：名称 / 项目 / 工作目录
    NewSession,
    /// 改绑某个会话的工作目录
    RebindDir,
    /// 改绑当前项目的工作目录（只改指向，不移动文件）
    RebindProjectDir,
    /// 结束会话并冷归档：列 scratch 数、artifact 保留与资产清单说明后再确认
    EndSession,
    /// 重命名当前会话：输入框预填当前标题，保存走 `_apiarist/session/rename`
    RenameSession,
    /// 切换本会话模型：按 endpoint 列出模型、在线点与当前标记
    SwitchModel,
    /// 关于本视图：设计依据 / 外部借鉴 / 能力边界的静态说明，不连内核
    About,
    /// 给当前会话绑定 Spec 实施上下文：列 `knowledge/spec/list`，点击走 `chain/link`
    SpecPicker,
    /// 归档会话的资产清单：`asset/list` 按 sessionId 过滤，说明归档后还剩什么
    AssetManifest,
    /// 改动预览：按目录列出文件与单文件 diff，底部就地确认 / 驳回（#84）
    ChangesPreview,
    /// 知识页派生动作确认：锁定 / 重新派生 / 撤销都会改写账本水位，
    /// 原型要求先弹确认再发 RPC（prototype 2507-2508）。
    KnSnapshotAction,
}

/// 弹窗态：归档卡的资产清单与会话 Spec 绑定的当前值。
///
/// 字段声明收在这里（而不是 `apiarist_view.rs`）是因为该文件已到 300 行门禁边缘。
/// `insp_collapsed` / `sess_col_collapsed` 是唯一的例外——它们会随 `view_state` 落盘
/// （见 `view_state::ViewState`）。
#[derive(Default)]
pub(crate) struct OverlayState {
    // 仅在对应窄窗区间内有效，不落盘。
    pub(crate) nav_more_open: bool,
    pub(crate) narrow_sessions_open: bool,
    /// 资产清单对应的会话 id（归档卡点「资产清单」时写入）
    pub(crate) manifest_session: String,
    /// 清单行：`asset/list` 按 `sessionId` 过滤后的 `assets`
    pub(crate) manifest_assets: Vec<Value>,
    /// 清单是否正在拉取
    pub(crate) manifest_loading: bool,
    /// 当前会话已绑定的 Spec id（`chain/session_progress` 的 `specId`，空 = 未绑定）
    pub(crate) spec_bound: String,
    /// 用户手动折叠检查器（#29 / #119 的 `S.inspOpen`，反向存储让默认值为「显示」）。
    /// 与窄屏自动收起相互独立：这里只记用户意图，宽度判定仍在 `inspector_visible`。
    pub(crate) insp_collapsed: bool,
    /// 用户手动折叠会话列（#12，原型 2870 的 `toggle-sesscol`；同样反向存储，默认「显示」）。
    /// 与检查器折叠互不影响。
    pub(crate) sess_col_collapsed: bool,
    /// 改动预览弹窗的目录（`None` = 未打开；`ModalKind::ChangesPreview` 期间有效）
    pub(crate) preview_dir: Option<String>,
    /// 内核重启进行中（停机全屏页防重复点击；Ready / Reconnected 时复位）
    pub(crate) kernel_restarting: bool,
    /// 「新建会话」弹窗里选中的项目（`None` = 沿用当前项目；#78）
    pub(crate) ns_project: Option<String>,
    /// 「新建会话」弹窗里选中的模型服务端点（`None` = 当前端点；#78）
    pub(crate) ns_endpoint: Option<String>,
    /// 待确认的派生动作（`None` = 弹窗未打开；`ModalKind::KnSnapshotAction` 期间有效）。
    /// 存的是「哪个动作 + 哪一份快照 + 第几版」，确认时照此发 RPC。
    pub(crate) kn_confirm: Option<KnConfirm>,
}

/// 知识页派生动作的待确认目标。
#[derive(Clone, Debug)]
pub(crate) struct KnConfirm {
    /// `lock` = 锁定派生 / `regenerate` = 重新派生 / `revoke` = 撤销锁定
    pub(crate) action: String,
    /// 目标快照 id；`lock` / `regenerate` 时为空串（这两个动作按需求定位快照）
    pub(crate) snapshot_id: String,
    /// 目标快照的 seq，仅用于弹窗文案；没有定稿时为 0
    pub(crate) seq: i64,
}
