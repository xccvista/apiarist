//! Store 领域方法：会话流里的 approval 卡（`kind="approval"` 消息）。
//!
//! 悬浮授权面板是瞬时通知（`permission/request`），库里这一行是它在会话流中的持久投影：
//! 请求产生时落一行 pending，之后**只改写同一行**、不追加新行（§26.1 裁定）。
//! 定位靠 `messages.dedup_key`（v20 部分唯一索引，键格式由内核 `permission::approval_card` 决定）。

use super::*;
use anyhow::Result;
use rusqlite::params;
use serde_json::Value;

impl Store {
    /// 把 approval 卡改写成终态：读出正文 → 只替换 `status` 字段 → 写回同一行。
    ///
    /// 读不到行、或正文不是 JSON 对象时**不改写**并返回 `false`——绝不用重建的
    /// 半截数据盖掉用户本来能看到的原文；调用方据此记日志。
    /// 不刷新 `sessions.updated_at`：卡片终态不是新内容，不该把会话顶到列表最前。
    pub fn set_approval_card_status(&self, dedup_key: &str, status: &str) -> Result<bool> {
        let conn = self.conn();
        let raw: Option<String> = conn
            .query_row(
                "SELECT content FROM messages WHERE dedup_key = ?1",
                params![dedup_key],
                |r| r.get(0),
            )
            .ok();
        let Some(raw) = raw else {
            return Ok(false);
        };
        let Ok(Value::Object(mut payload)) = serde_json::from_str::<Value>(&raw) else {
            return Ok(false);
        };
        if payload.get("status").and_then(|v| v.as_str()) == Some(status) {
            return Ok(true);
        }
        payload.insert("status".into(), Value::String(status.to_string()));
        let n = conn.execute(
            "UPDATE messages SET content = ?2 WHERE dedup_key = ?1",
            params![dedup_key, Value::Object(payload).to_string()],
        )?;
        Ok(n > 0)
    }
}
