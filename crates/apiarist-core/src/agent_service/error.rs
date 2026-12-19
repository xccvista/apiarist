//! 对外服务的稳定错误契约。

use serde_json::{json, Value};

/// 结构化错误：`code` 稳定、面向外部 Agent 可判别；`retryable` 指示原样重试是否可能成功。
#[derive(Debug, Clone)]
pub struct ServiceError {
    pub code: &'static str,
    pub message: String,
    pub retryable: bool,
    pub details: Option<Value>,
}

impl ServiceError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: false,
            details: None,
        }
    }

    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("INVALID_ARGUMENT", message)
    }

    pub fn denied(message: impl Into<String>) -> Self {
        Self::new("POLICY_DENIED", message)
    }

    pub fn project_denied(project_id: &str) -> Self {
        Self::denied(format!("项目未授权给该外部调用者: {project_id}"))
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("NOT_FOUND", message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new("CONFLICT", message)
    }

    pub fn kernel_unavailable(message: impl Into<String>) -> Self {
        Self::new("KERNEL_UNAVAILABLE", message).retryable(true)
    }

    pub fn kernel(message: impl Into<String>) -> Self {
        Self::new("KERNEL_ERROR", message)
    }

    /// 把内核客户端错误映射成稳定错误码。
    ///
    /// 归类只看**结构化来源**：连接层失败在客户端被包成 `client::TransportError`，
    /// 这里按类型判断可重试的 `KERNEL_UNAVAILABLE`；内核回的业务 error 帧一律
    /// `KERNEL_ERROR` 并保留原文。不再比对中文文案子串——文案一改分类就漂移。
    pub fn from_kernel(err: anyhow::Error) -> Self {
        let transport = err
            .chain()
            .any(|cause| cause.is::<crate::client::TransportError>());
        let text = err.to_string();
        if transport {
            return Self::kernel_unavailable(format!("内核当前不可用: {text}"));
        }
        Self::kernel(text)
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "code": self.code,
            "message": self.message,
            "retryable": self.retryable,
        });
        if let Some(details) = &self.details {
            v["details"] = details.clone();
        }
        v
    }

    /// 对外统一信封：成功 `{ok:true,result}`，失败 `{ok:false,error}`。
    pub fn error_envelope(&self) -> Value {
        json!({ "ok": false, "error": self.to_json() })
    }
}

pub fn success_envelope(result: Value) -> Value {
    json!({ "ok": true, "result": result })
}

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}
