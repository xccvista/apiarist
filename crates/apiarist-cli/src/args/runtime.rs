//! 运行时域子命令：session / model / mcp / permission / events。

use clap::Subcommand;

#[derive(Subcommand)]
pub(crate) enum ModelCmd {
    /// 新增或更新模型端点
    Add {
        /// 端点 id
        id: String,
        /// 显示名
        #[arg(long, default_value = "")]
        name: String,
        /// OpenAI 兼容 base_url，例如 http://127.0.0.1:8000/v1
        #[arg(long)]
        base_url: String,
        /// API key（可省略）
        #[arg(long)]
        api_key: Option<String>,
        /// 模型名（可重复）
        #[arg(long)]
        model: Vec<String>,
        /// 设为默认端点
        #[arg(long)]
        default: bool,
    },
    /// 列出模型端点
    List,
    /// 连通性校验（省略端点 id 则检查默认端点）
    Check { endpoint_id: Option<String> },
    /// 设为默认端点
    Default { endpoint_id: String },
    /// 给会话指定模型
    Use {
        #[arg(long)]
        session: String,
        endpoint_id: String,
        model: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum McpCmd {
    /// 启动对外 MCP stdio 服务（本进程即 MCP server，stdout 只走协议帧）
    Serve {
        /// 外部 Agent 服务策略配置文件路径（仓库外）
        #[arg(long)]
        config: Option<String>,
    },
    /// 列出 MCP server（状态 / era / 版本 / 工具数 / 排除项）
    List,
    /// 重连并重新发现工具；工具定义变化会撤销该 server 的授权
    Reload {
        /// 只重载指定 server；省略则全部
        name: Option<String>,
    },
    /// 运行时启用 / 停用某个 server（不写回 apiarist.toml）
    Enable {
        name: String,
        /// 停用（缺省为启用）
        #[arg(long)]
        disable: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum PermissionCmd {
    /// 列出授权记忆（默认只看未撤销）
    List {
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        include_revoked: bool,
    },
    /// 撤销授权记忆（至少一个过滤条件）
    Revoke {
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        server: Option<String>,
        #[arg(long)]
        tool: Option<String>,
        #[arg(long)]
        reason: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum AgentCmd {
    /// 列出当前策略下对外可见的 MCP 工具与输入 Schema
    Tools {
        /// 策略配置文件路径（仓库外）；缺省读 APIARIST_AGENT_SERVICE_CONFIG 或 data_dir/agent-service.toml
        #[arg(long)]
        config: Option<String>,
    },
    /// 以机器可读 JSON 信封调用一个对外工具
    Call {
        /// 工具名，如 apiarist_task_submit
        tool: String,
        /// JSON 对象参数；传 - 从 stdin 读取
        #[arg(long, default_value = "{}")]
        json: String,
        /// 策略配置文件路径（仓库外）
        #[arg(long)]
        config: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum EventsCmd {
    /// 按游标拉取可重放事件（批准事件不重放）
    Since {
        #[arg(long, default_value_t = 0)]
        after: i64,
        #[arg(long, default_value = "cli")]
        client: String,
        #[arg(long, default_value_t = 200)]
        limit: i64,
    },
}

#[derive(Subcommand)]
pub(crate) enum SessionCmd {
    /// 新建会话（默认自动分配独立工作目录）
    New {
        /// 绑定到指定已存在的绝对目录
        #[arg(long)]
        dir: Option<String>,
    },
    /// 列出会话
    List,
    /// 查看或改绑会话工作目录（不给目录则查看）
    Workspace {
        session_id: String,
        dir: Option<String>,
    },
    /// 查看会话与历史消息
    Show { session_id: String },
    /// 结束会话（只标记，不删除）
    Close { session_id: String },
    /// 恢复已结束会话
    Reopen { session_id: String },
    /// 删除会话及其全部消息（不可恢复）
    Delete { session_id: String },
    /// 停止该会话正在进行的模型生成（部分文本保留）
    Cancel { session_id: String },
    /// 重命名
    Rename { session_id: String, name: String },
}
