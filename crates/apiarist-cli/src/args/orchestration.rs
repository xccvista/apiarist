//! 编排与项目域子命令：industry / project / orch / scope / task。

use clap::Subcommand;

#[derive(Subcommand)]
pub(crate) enum IndustryCmd {
    /// 列出行业包
    List {
        #[arg(long)]
        include_deleted: bool,
    },
    /// 基座契约（9 能力 / 14 组声明 / 10 步接入）
    Contract,
    /// 包详情（正式修订 / 草稿 / 最近历史）
    Show { pack_id: String },
    /// 从 JSON 文件注册新包（rev 1）
    Register {
        file: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// 编辑已发布包，生成 rev+1 草稿
    Edit {
        pack_id: String,
        file: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// 字段级编辑草稿（JSON Pointer；值须为 JSON）
    Patch {
        pack_id: String,
        pointer: String,
        value: String,
        #[arg(long)]
        author: Option<String>,
    },
    /// 发布草稿（rev+1，旧修订保留）
    Publish {
        pack_id: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// 放弃草稿（正式修订不变）
    Discard {
        pack_id: String,
        #[arg(long)]
        author: Option<String>,
    },
    /// 软删除（绑定中拒绝）
    Delete {
        pack_id: String,
        #[arg(long)]
        author: Option<String>,
    },
    /// 恢复软删除
    Restore {
        pack_id: String,
        #[arg(long)]
        author: Option<String>,
    },
    /// 绑定项目（缺省当前项目）
    Bind {
        pack_id: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// 解绑项目（缺省当前项目）
    Unbind {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// 导入 JSON（先校验；--confirm 才写入）
    Import {
        file: String,
        #[arg(long)]
        confirm: bool,
        #[arg(long)]
        author: Option<String>,
    },
    /// 扫描包目录（*.json；默认预览，--confirm 才写入）
    Scan {
        dir: String,
        #[arg(long)]
        confirm: bool,
        #[arg(long)]
        author: Option<String>,
    },
    /// 导出未删除包（剥离草稿）
    Export {
        #[arg(long)]
        out: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum ProjectCmd {
    /// 仅在本机盘点指定 UTF-8 文件，不登记、不发布。文件路径相对于根目录
    Preview(super::PreviewArgs),
    /// 确认保存当前资料/仅保留历史待复核/查询待复核；需连接内核
    #[command(subcommand)]
    Intake(super::ProjectIntakeCmd),
    /// 列出项目（含当前选择）
    List,
    /// 新建项目
    New {
        name: String,
        #[arg(long)]
        root: Option<String>,
        /// 绑定的行业包 id；省略则用内置通用底座包（general）
        #[arg(long)]
        pack: Option<String>,
    },
    /// 切换当前项目
    Use { project_id: String },
    /// 重命名项目
    Rename { project_id: String, name: String },
    /// 归档项目（无未结束会话与未终态任务时才允许）
    Archive { project_id: String },
    /// 删除项目（有编排记录时拒绝）
    Delete { project_id: String },
}

#[derive(Subcommand)]
pub(crate) enum OrchCmd {
    /// 编排总览（项目 / Scope / Task / 事件）
    Status {
        #[arg(long)]
        project: Option<String>,
    },
    /// 事件日志
    Events {
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value = "200")]
        limit: i64,
    },
    /// 清空当前项目编排账本（需 --yes）
    Reset {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Scope 管理
    Scope {
        #[command(subcommand)]
        cmd: ScopeCmd,
    },
    /// Task 管理
    Task {
        #[command(subcommand)]
        cmd: TaskCmd,
    },
    /// 角色绑定（orch.roleBindings）读写
    Roles {
        #[command(subcommand)]
        cmd: RolesCmd,
    },
    /// 导出当前项目编排账本（JSON）
    Export {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        output: Option<String>,
    },
    /// 项目级混沌注入（expire_leases / fail_open_tasks）
    Chaos {
        kind: String,
        #[arg(long)]
        project: Option<String>,
    },
    /// 回放该项目已记录的混沌注入
    ChaosReplay {
        #[arg(long)]
        project: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum ScopeCmd {
    /// 列出编排
    List {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// 新建编排
    New {
        name: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value = "fanout")]
        mode: String,
        #[arg(long, default_value = "all")]
        join: String,
        #[arg(long, default_value_t = 3)]
        max_tasks: i64,
        #[arg(long, default_value_t = 3)]
        concurrency: i64,
        #[arg(long, default_value_t = 30_000)]
        lease_ms: i64,
        #[arg(long, default_value_t = 18_000)]
        budget_ms: i64,
        /// 工作区隔离：none（worker 只写自己的交付目录）| worktree（每任务一个 git worktree）
        #[arg(long, default_value = "none")]
        isolation: String,
    },
    Pause {
        scope_id: String,
    },
    Resume {
        scope_id: String,
    },
    Stop {
        scope_id: String,
    },
    Delete {
        scope_id: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum TaskCmd {
    /// 列出任务
    List {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        scope: Option<String>,
    },
    /// 追加子任务
    New {
        scope_id: String,
        title: String,
        #[arg(long)]
        model: Option<String>,
        /// 任务正文：执行与语义核对共用的任务定义（验收口径、文件清单、禁止事项都写这里）
        #[arg(long)]
        description: Option<String>,
    },
    /// 续租（worker 心跳）
    Heartbeat {
        task_id: String,
    },
    /// 进入等待授权（预算挂起为 ∞）
    Await {
        task_id: String,
    },
    /// 授权完成，恢复运行
    Resume {
        task_id: String,
    },
    /// 提交完成声明与证据（harness 机械验证）
    Claim {
        task_id: String,
        #[arg(long)]
        claim: String,
        /// 证据，可重复
        #[arg(long = "evidence")]
        evidence: Vec<String>,
    },
    /// 登记产物（终态后只记录，不改状态）
    Artifact {
        task_id: String,
        #[arg(long)]
        path: String,
        #[arg(long, default_value = "")]
        note: String,
    },
    Cancel {
        task_id: String,
    },
    Retry {
        task_id: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum RolesCmd {
    /// 列出角色 → 模型绑定
    List,
    /// 整体替换绑定（JSON 文件；`{"version":1,"roles":[…]}`）
    Set {
        file: String,
        #[arg(long)]
        author: Option<String>,
    },
}
