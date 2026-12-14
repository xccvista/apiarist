//! Store 领域方法：mcp。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn mcp_pin_get(&self, server: &str) -> Result<Option<String>> {
        let conn = self.conn();
        let pin: Option<String> = conn
            .query_row(
                "SELECT pin FROM mcp_pins WHERE server = ?1",
                params![server],
                |r| r.get(0),
            )
            .optional()?;
        Ok(pin)
    }

    pub fn mcp_pin_set(&self, server: &str, pin: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO mcp_pins(server, pin, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(server) DO UPDATE SET pin = excluded.pin, updated_at = excluded.updated_at",
            params![server, pin, chrono::Utc::now().timestamp_millis()],
        )?;
        Ok(())
    }

    pub fn mcp_pin_remove(&self, server: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM mcp_pins WHERE server = ?1", params![server])?;
        Ok(())
    }

    // ---------- sessions ----------
}
