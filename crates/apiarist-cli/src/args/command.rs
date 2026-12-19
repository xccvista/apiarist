//! 顶层 `Command` 与平台配置类子命令：chain / schedule / sandbox / settings / capability / write_intent。

use clap::Subcommand;

use super::*;

#[derive(Subcommand)]
pub(crate) enum Command {
    /// 启动内核（前台运行）
    Serve,
    /// 会话管理
    Session {
        #[command(subcommand)]
        cmd: SessionCmd,
    },
    /// 发送一轮对话（流式输出）
    Chat {
        /// 指定已有会话；不指定则新建
        #[arg(long)]
        session: Option<String>,
        /// 输入内容
        text: String,
    },
    /// 模型管理
    Model {
        #[command(subcommand)]
        cmd: ModelCmd,
    },
    /// 外部 MCP server 管理（ADR 0010）
    Mcp {
        #[command(subcommand)]
        cmd: McpCmd,
    },
    /// 对外 Agent 服务（工具清单 / 机器可读调用；策略配置在仓库外）
    Agent {
        #[command(subcommand)]
        cmd: AgentCmd,
    },
    /// 项目（编排与会话按项目隔离）
    Project {
        #[command(subcommand)]
        cmd: ProjectCmd,
    },
    /// 编排（Scope / Task / 事件日志）
    Orch {
        #[command(subcommand)]
        cmd: OrchCmd,
    },
    /// 资产（项目工作区账本 / 回收区）
    Asset {
        #[command(subcommand)]
        cmd: AssetCmd,
    },
    /// 共享路径写意图（lease / 排队排查）
    WriteIntent {
        #[command(subcommand)]
        cmd: WriteIntentCmd,
    },
    /// 知识投影（源文档 / 只读快照 / 知识卡）
    Knowledge {
        #[command(subcommand)]
        cmd: KnowledgeCmd,
    },
    /// 行业包（注册 / 草稿 / 发布 / 导入导出 / 项目绑定）
    Industry {
        #[command(subcommand)]
        cmd: IndustryCmd,
    },
    /// 治理收件箱（risk / blocked / notice）
    Inbox {
        #[command(subcommand)]
        cmd: InboxCmd,
    },
    /// 改动审计（查询 / 导出）
    Audit {
        #[command(subcommand)]
        cmd: AuditCmd,
    },
    /// 能力账本（插件 / Skill；默认停用）
    Capability {
        #[command(subcommand)]
        cmd: CapabilityCmd,
    },
    /// 需求链路（8 段投影）
    Chain {
        #[command(subcommand)]
        cmd: ChainCmd,
    },
    /// 定时作业（cron；归属项目）
    Schedule {
        #[command(subcommand)]
        cmd: ScheduleCmd,
    },
    /// 设置（保留期 / 容量 / 回收窗口）
    Settings {
        #[command(subcommand)]
        cmd: SettingsCmd,
    },
    /// OS 级沙箱预检（不启用隔离）
    Sandbox {
        #[command(subcommand)]
        cmd: SandboxCmd,
    },
    /// 授权记忆（查看 / 撤销；ADR 0013 D2）
    Permission {
        #[command(subcommand)]
        cmd: PermissionCmd,
    },
    /// 客户端事件游标（按 seq 增量拉取）
    Events {
        #[command(subcommand)]
        cmd: EventsCmd,
    },
    /// 通用 RPC 调试调用（JSON 参数，原样打印响应）
    Rpc {
        /// 方法名，如 permission/requests、draft/list
        method: String,
        /// JSON 对象参数；省略则为空对象
        #[arg(default_value = "{}")]
        params: String,
        /// 输出格式：json（紧凑单行）/ stream-json（NDJSON 信封）；缺省 pretty 缩进
        #[arg(long)]
        output_format: Option<String>,
        /// 按 JSON Schema 文件校验响应；不合规退出码 3 并报 STRUCTURED_OUTPUT_INVALID
        #[arg(long)]
        output_schema: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum WriteIntentCmd {
    /// 列出写意图（可按路径 / 状态过滤）
    List {
        #[arg(long)]
        path: Option<String>,
        #[arg(long)]
        state: Option<String>,
    },
    /// 长任务显式升级 lease（仅持有者；5s–10min）
    Upgrade {
        id: String,
        #[arg(long)]
        session: String,
        #[arg(long, default_value_t = 300_000)]
        lease_ms: i64,
    },
}

#[derive(Subcommand)]
pub(crate) enum ChainCmd {
    /// 查看某个 Spec 的 8 段链路投影
    Show { spec_id: String },
    /// 追加需求条目（没有修订时自动建 rev 1）
    RequirementAdd {
        spec_id: String,
        key: String,
        title: String,
        #[arg(long)]
        acceptance: Option<String>,
    },
    /// 追加链路引用
    Link {
        spec_id: String,
        requirement_id: String,
        #[arg(long)]
        kind: String,
        #[arg(long)]
        r#ref: String,
        #[arg(long)]
        segment: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum ScheduleCmd {
    /// 列出当前项目定时
    List {
        #[arg(long)]
        project: Option<String>,
    },
    /// 新建定时（cron 5 段）
    Create {
        name: String,
        #[arg(long)]
        flow: String,
        #[arg(long)]
        pack: String,
        #[arg(long)]
        cron: String,
        #[arg(long)]
        output: Option<String>,
        #[arg(long)]
        project: Option<String>,
    },
    /// 启用（按 cron 重算下一次）
    Enable { schedule_id: String },
    /// 暂停（不删除历史）
    Disable { schedule_id: String },
    /// 删除定时（不删历史运行）
    Delete { schedule_id: String },
    /// 立即运行一次（以项目为作用域发起编排）
    Run { schedule_id: String },
    /// 编辑定时（只传要改的字段；cron 变化会重算下一次）
    Edit {
        schedule_id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        flow: Option<String>,
        #[arg(long)]
        cron: Option<String>,
        /// 传空串表示清空产出
        #[arg(long)]
        output: Option<String>,
    },
    /// 处理到期定时（显式 tick；--now 用于验收指定时间戳）
    Tick {
        #[arg(long)]
        now: Option<i64>,
    },
}

#[derive(Subcommand)]
pub(crate) enum SandboxCmd {
    /// 探测宿主可用的沙箱组件（不改变执行行为）
    Status,
}

#[derive(Subcommand)]
pub(crate) enum SettingsCmd {
    /// 读取有效设置
    Get,
    /// 更新单个设置项（值为 JSON，如 14 / true）
    Set { key: String, value: String },
}

#[derive(Subcommand)]
pub(crate) enum CapabilityCmd {
    /// 列出能力（默认只列已启用；--all 含停用）
    List {
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// 详情（--activate 读取完整 manifest 并计激活）
    Show {
        kind: String,
        id: String,
        #[arg(long)]
        activate: bool,
    },
    /// 登记能力（manifest 为 JSON 文件；默认停用）
    Add {
        kind: String,
        id: String,
        name: String,
        file: String,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        triggers: Option<String>,
        #[arg(long, default_value = "user")]
        scope: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value = "local")]
        source: String,
    },
    /// 启用 / 停用
    Enable {
        kind: String,
        id: String,
        #[arg(long)]
        disable: bool,
    },
    /// 运行时装配：列出已启用能力贡献的命令与视图
    Contributions {
        #[arg(long)]
        project: Option<String>,
    },
}
