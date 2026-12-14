//! 权限：裁定与批准方式。

use std::path::PathBuf;

/// 用户对一次权限请求的裁定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    AllowOnce,
    AllowSession,
    Deny,
}

impl Decision {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "allow_once" => Some(Self::AllowOnce),
            "allow_session" => Some(Self::AllowSession),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AllowOnce => "allow_once",
            Self::AllowSession => "allow_session",
            Self::Deny => "deny",
        }
    }
}

/// 审计中记录的批准方式（ADR 0016 D5）。
///
/// `Auto` = 工作目录内 / 本会话已记忆（未打扰用户）；其余对应用户裁定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    Auto,
    AllowOnce,
    AllowSession,
    Denied,
}

impl Approval {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::AllowOnce => "allow_once",
            Self::AllowSession => "allow_session",
            Self::Denied => "denied",
        }
    }

    pub fn from_decision(decision: Decision) -> Self {
        match decision {
            Decision::AllowOnce => Self::AllowOnce,
            Decision::AllowSession => Self::AllowSession,
            Decision::Deny => Self::Denied,
        }
    }
}

/// 待授权的操作（工作目录内的访问不会到这里）。
#[derive(Debug, Clone)]
pub enum Need {
    /// 目录外文件系统访问。`scope` = AllowSession 将记住的前缀。
    Fs {
        target: PathBuf,
        scope: PathBuf,
    },
    Exec,
    Env,
    /// 调用外部 MCP server 的某个工具（ADR 0010 M4）。
    Mcp {
        server: String,
        tool: String,
    },
}

/// ask 的结果：用户裁定、等待超时无人应答，或本轮被取消。
///
/// `Timeout` 与 `Decision(Deny)` 分开：两者的后续语义不同——用户点了拒绝不得追问，
/// 超时无应答则**没有**写入任何授权或抑制，代理可以在下一轮重新发起同一请求。
pub enum AskResult {
    Decision(Decision),
    Timeout,
    Cancelled,
}
