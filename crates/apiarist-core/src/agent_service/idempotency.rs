//! 适配层持久化幂等日志：独立于内核 SQLite，一个请求键一个文件。
//!
//! 状态机：`pending`（已登记、执行中）→ `done`（已保存响应）。
//! 同一请求键并发进入时，后到者看到 pending 会等待或做恢复；不同请求体复用
//! 同一请求键直接报 `CONFLICT`，不会重复创建任务。

use crate::logging::LogErr;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalRecord {
    pub tool: String,
    pub project_id: String,
    pub request_hash: String,
    /// 提交该请求的调用方身份；归属判定必须核对它，不能只看「日志目录里有这条记录」。
    #[serde(default)]
    pub caller: String,
    /// `pending` | `done`
    pub state: String,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub scope_id: Option<String>,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    /// 提交类记录期望在内核建出的任务数；恢复时用于拒绝半成品 scope。
    #[serde(default)]
    pub expected_tasks: Option<usize>,
    #[serde(default)]
    pub expected_epoch: Option<i64>,
    /// 提交期约束也跟着记录走，恢复回执才能与原回执同形（`localOnly` / `knowledgeRef`）。
    #[serde(default)]
    pub local_only: bool,
    #[serde(default)]
    pub knowledge_ref: Option<String>,
    /// 提交阶段标记：`paused_for_grant`（知识路径内部暂停）/ `tasks_created` / `running`。
    /// 恢复时用它区分「提交阶段内部暂停」与「用户主动暂停」。
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub response: Option<Value>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

impl JournalRecord {
    pub fn new(tool: &str, project_id: &str, request_hash: &str, tag: Option<String>) -> Self {
        let now = now_ms();
        Self {
            tool: tool.to_string(),
            project_id: project_id.to_string(),
            request_hash: request_hash.to_string(),
            caller: String::new(),
            state: "pending".to_string(),
            tag,
            scope_id: None,
            task_id: None,
            request_id: None,
            expected_tasks: None,
            expected_epoch: None,
            local_only: false,
            knowledge_ref: None,
            phase: None,
            response: None,
            created_at_ms: now,
            updated_at_ms: now,
        }
    }

    pub fn is_done(&self) -> bool {
        self.state == "done"
    }
}

#[derive(Debug)]
pub enum Begin {
    Fresh,
    Done(JournalRecord),
    Pending(JournalRecord),
}

pub struct Journal {
    dir: PathBuf,
}

impl Journal {
    pub fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir)?;
        crate::paths::restrict_dir(&dir);
        Ok(Self { dir })
    }

    fn path_for(&self, key: &str) -> PathBuf {
        let digest = crate::state::sha256_hex(key.as_bytes());
        self.dir.join(format!("{digest}.json"))
    }

    fn read(&self, path: &std::path::Path) -> Result<Option<JournalRecord>> {
        match std::fs::read_to_string(path) {
            Ok(raw) => Ok(Some(serde_json::from_str(&raw)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// 登记请求：不存在则原子创建 pending；已存在则按状态与请求哈希判定。
    /// 先写独立临时文件再用 `hard_link` 原子占位，避免并发读者看到半截 JSON。
    pub fn begin(&self, key: &str, record: JournalRecord) -> Result<Begin> {
        let path = self.path_for(key);
        if let Some(existing) = self.read(&path)? {
            return classify(existing, &record.request_hash);
        }
        let tmp = self.dir.join(format!("{}.begin.tmp", uuid::Uuid::new_v4()));
        write_durable(&tmp, &serde_json::to_string(&record)?)?;
        let linked = match std::fs::hard_link(&tmp, &path) {
            Ok(()) => Ok(Begin::Fresh),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing = self
                    .read(&path)?
                    .ok_or_else(|| anyhow::anyhow!("幂等日志并发读取失败"))?;
                classify(existing, &record.request_hash)
            }
            Err(e) => Err(e.into()),
        };
        std::fs::remove_file(&tmp).ignore_with_log("幂等日志临时文件清理");
        linked
    }

    /// 该编排是否由**这个 callerId** 提交。
    ///
    /// 日志目录默认是所有调用方共享的（`data_dir/agent-service`），因此不能靠「目录里有这条
    /// 记录」推断归属：必须逐条核对记录里的 caller 与项目、并确认是已完成的提交回执。
    /// caller 为空的历史记录一律不认（无法证明归属时按拒绝处理）。
    pub fn owns_workflow(&self, caller: &str, project_id: &str, workflow_id: &str) -> bool {
        let caller = caller.trim();
        if caller.is_empty() {
            return false;
        }
        self.done_submits(project_id)
            .into_iter()
            .any(|(record_caller, workflow)| record_caller == caller && workflow == workflow_id)
    }

    /// 本调用方在该项目提交过的全部编排 id（用于事件按归属过滤）。
    pub fn owned_workflows(&self, caller: &str, project_id: &str) -> Vec<String> {
        let caller = caller.trim();
        if caller.is_empty() {
            return Vec::new();
        }
        self.done_submits(project_id)
            .into_iter()
            .filter(|(record_caller, _)| record_caller == caller)
            .map(|(_, workflow)| workflow)
            .collect()
    }

    /// 该编排最近一次提交回执（用于取回 localOnly 等提交期约束）。
    pub fn workflow_receipt(&self, project_id: &str, workflow_id: &str) -> Option<Value> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return None;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Ok(Some(record)) = self.read(&path) else {
                continue;
            };
            if record.project_id != project_id || !record.is_done() {
                continue;
            }
            let Some(response) = record.response else {
                continue;
            };
            if response["workflowId"].as_str() == Some(workflow_id) {
                return Some(response);
            }
        }
        None
    }

    /// 扫描已完成的提交记录，产出 `(caller, workflowId)`。读坏或未完成的记录跳过。
    fn done_submits(&self, project_id: &str) -> Vec<(String, String)> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Ok(Some(record)) = self.read(&path) else {
                continue;
            };
            if record.project_id != project_id
                || !record.tool.contains("submit")
                || !record.is_done()
            {
                continue;
            }
            let Some(workflow) = record
                .response
                .as_ref()
                .and_then(|r| r["workflowId"].as_str())
            else {
                continue;
            };
            out.push((record.caller.trim().to_string(), workflow.to_string()));
        }
        out
    }

    /// 保存为 done（原子替换）。
    pub fn complete(&self, key: &str, record: &mut JournalRecord, response: Value) -> Result<()> {
        record.state = "done".to_string();
        record.response = Some(response);
        record.updated_at_ms = now_ms();
        self.save(key, record)
    }

    /// 更新 pending / done 记录。
    ///
    /// 先写完整临时文件再 `rename` 覆盖（同盘 rename 是原子替换），读者只会看到旧版或新版，
    /// 不会看到「文件已删、尚未改名」的空窗——此前的 remove+rename 会短暂丢掉记录，
    /// 并发 `begin` 可能据空窗重建一条 fresh 记录。
    pub fn save(&self, key: &str, record: &mut JournalRecord) -> Result<()> {
        record.updated_at_ms = now_ms();
        let path = self.path_for(key);
        let tmp = self.dir.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        write_durable(&tmp, &serde_json::to_string(record)?)?;
        // Windows 上目标文件被短暂打开时 rename 可能返回 PermissionDenied：短重试后再报错，
        // 失败时清掉临时文件（旧记录仍完整可读，不会丢数据）。
        let mut last: Option<std::io::Error> = None;
        for _ in 0..4 {
            match std::fs::rename(&tmp, &path) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    last = Some(e);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => {
                    std::fs::remove_file(&tmp).ignore_with_log("幂等日志临时文件清理");
                    return Err(e.into());
                }
            }
        }
        std::fs::remove_file(&tmp).ignore_with_log("幂等日志临时文件清理");
        Err(last
            .map(Into::into)
            .unwrap_or_else(|| anyhow::anyhow!("幂等日志替换失败")))
    }

    /// 放弃 pending 记录（执行前失败且已清理内核半成品时调用）。
    pub fn abandon(&self, key: &str) {
        let path = self.path_for(key);
        if path.exists() {
            std::fs::remove_file(&path).ignore_with_log("幂等日志放弃清理");
        }
    }

    /// 尝试取得该请求键的操作系统独占锁（见 `idempotency_claim`）。
    pub fn try_claim(&self, key: &str) -> Option<super::idempotency_claim::ClaimGuard> {
        super::idempotency_claim::try_claim(&self.dir, key)
    }

    pub fn record(&self, key: &str) -> Result<Option<JournalRecord>> {
        self.read(&self.path_for(key))
    }
}

pub use super::idempotency_write::RequestConflict;
use super::idempotency_write::{classify, write_durable};

#[cfg(test)]
pub use super::idempotency_hash::canonical_json;
pub use super::idempotency_hash::{now_ms, request_hash};
