//! 记录与资料域子命令：inbox / audit / asset / knowledge。

use clap::Subcommand;

#[derive(Subcommand)]
pub(crate) enum InboxCmd {
    /// 列出收件箱（缺省当前项目）
    List {
        #[arg(long)]
        project: Option<String>,
        /// 跨项目查看（每条标注 project_id）
        #[arg(long)]
        all: bool,
        #[arg(long)]
        state: Option<String>,
        #[arg(long)]
        kind: Option<String>,
    },
    /// 待决数
    Count {
        #[arg(long)]
        project: Option<String>,
    },
    /// 新增条目（供其他域或人工登记）
    Add {
        #[arg(long, default_value = "notice")]
        kind: String,
        title: String,
        #[arg(long)]
        reason: Option<String>,
        #[arg(long, default_value = "low")]
        risk: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        source: Option<String>,
    },
    /// 裁定（approved / rejected / deferred / resolved）
    Decide { item_id: String, state: String },
    /// 批量裁定：显式 ids，或 --all 取当前项目全部待决
    DecideBatch {
        /// 待裁定的条目 id（可多个）
        ids: Vec<String>,
        /// 裁定当前项目全部 pending（可叠加 --kind）
        #[arg(long)]
        all: bool,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        /// approved / rejected / deferred / resolved
        state: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum AuditCmd {
    /// 查询审计事件
    List {
        #[arg(long)]
        session: Option<String>,
        /// 动作前缀（如 asset）
        #[arg(long)]
        action: Option<String>,
        /// 路径 / 会话 / 动作搜索
        #[arg(long)]
        query: Option<String>,
        #[arg(long, default_value = "200")]
        limit: i64,
        #[arg(long, default_value = "0")]
        offset: i64,
    },
    /// 导出为 JSON（保留原始字段）
    Export {
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        action: Option<String>,
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        out: Option<String>,
    },
    /// 校验审计导出的 hash 链（回读重算）
    Verify {
        /// 导出文件路径（JSON）
        #[arg(long)]
        input: String,
        /// 校验失败时写入收件箱告警
        #[arg(long, default_value_t = false)]
        alert: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum AssetCmd {
    /// 列出项目资产（可叠加状态 / 类型 / 搜索）
    List {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        state: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        session: Option<String>,
    },
    /// 登记资产（路径必须是项目目录内的已存在文件）
    Add {
        path: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        purpose: Option<String>,
        /// 直接登记为成果（artifact）
        #[arg(long)]
        artifact: bool,
    },
    /// 资产详情（目的 / 来源 / 引用信号 / 时间线 / 删除条件）
    Show { asset_id: String },
    /// scratch → artifact（保留为成果）
    Preserve { asset_id: String },
    /// 冷归档（之后仍可恢复）
    Archive { asset_id: String },
    /// 恢复（归档 / 回收窗口内 / 可恢复墓碑）
    Restore { asset_id: String },
    /// 申请删除（登记高风险收件箱项，批准后才移入回收区）
    RequestDelete { asset_id: String },
    /// 登记删除申请（默认与内核审批口径一致，批准后执行；--force 显式旁路）
    Delete {
        asset_id: String,
        /// 显式旁路审批直接软删除（内核写审计 asset.delete.bypass）
        #[arg(long)]
        force: bool,
    },
    /// 把超期且零引用的回收物下沉为墓碑
    Purge {
        #[arg(long)]
        project: Option<String>,
    },
    /// 物理清除（L3；仅可恢复墓碑 + 零引用 + 保留期已过）
    Clear { asset_id: String },
    /// 登记引用信号
    Ref {
        asset_id: String,
        #[arg(long, default_value = "session")]
        kind: String,
        #[arg(long)]
        ref_id: String,
        #[arg(long)]
        note: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum KnowledgeCmd {
    /// 项目概览（账本水位 / 未派生 / 生效快照 / 撤销 / 待裁定）
    Summary {
        #[arg(long)]
        project: Option<String>,
    },
    /// 列出需求
    SpecList {
        #[arg(long)]
        project: Option<String>,
    },
    /// 新建需求
    SpecNew {
        name: String,
        #[arg(long)]
        project: Option<String>,
    },
    /// 列出需求的源文档
    Sources { spec_id: String },
    /// 添加源文档
    SourceAdd {
        spec_id: String,
        name: String,
        #[arg(long)]
        path: Option<String>,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<String>,
    },
    /// 保存源文档工作副本（只标「有未派生改动」，不改快照）
    SourceEdit {
        source_id: String,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<String>,
    },
    /// 列出快照历史
    Snapshots { spec_id: String },
    /// 锁定派生（已有生效快照时用 --regenerate）
    Lock {
        spec_id: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        author: Option<String>,
        #[arg(long)]
        regenerate: bool,
    },
    /// 撤销锁定（历史保留）
    Revoke {
        snapshot_id: String,
        #[arg(long)]
        note: Option<String>,
    },
    /// 快照详情（冻结文档 + 知识卡）
    Show { snapshot_id: String },
    /// 追加知识卡（draft / conflict / unknown 计为待裁定）
    CardAdd {
        snapshot_id: String,
        title: String,
        body: String,
        #[arg(long, default_value = "draft")]
        status: String,
    },
    /// 列出未决知识卡（项目级；可用 --spec-id 过滤）
    Pending {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        spec_id: Option<String>,
    },
    /// 裁定未决知识卡（finalized 为吸收态；也可在未决状态间重分类）
    CardDecide {
        card_id: String,
        #[arg(long, default_value = "finalized")]
        status: String,
    },
}
