//! Store：`settings` 键值表（内核配置的持久化）。

use super::*;
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn settings_get(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let conn = self.conn();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn settings_set(&self, key: &str, value: &serde_json::Value) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO settings(key, value_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![key, serde_json::to_string(value)?, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    /// 多键批量写入：单事务包裹，任一键失败整体回滚（缺口 #5：落库层原子性）。
    pub fn settings_set_many(&self, entries: &[(&str, &serde_json::Value)]) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let now = Utc::now().to_rfc3339();
        for (key, value) in entries {
            tx.execute(
                "INSERT INTO settings(key, value_json, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                params![key, serde_json::to_string(value)?, now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
