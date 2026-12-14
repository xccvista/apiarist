//! Store 领域方法：capabilities。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 编辑已有能力 manifest：校验通过才更新；保留 enabled / activation_count / created_at。
    pub fn update_capability_manifest(&self, cap: CapabilityInput<'_>) -> Result<CapabilityRow> {
        let CapabilityInput {
            kind,
            id,
            name,
            version,
            description,
            scope,
            project_id,
            path,
            manifest,
            triggers,
            source,
        } = cap;

        anyhow::ensure!(
            matches!(kind, "plugin" | "skill"),
            "能力类型必须是 plugin / skill"
        );
        anyhow::ensure!(is_slug(id), "能力 id 不合法: {id}");
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "能力名称不能为空");
        anyhow::ensure!(manifest.is_object(), "manifest 必须是对象");
        crate::capability::validate_manifest(kind, manifest)?;
        self.get_capability(kind, id)?
            .with_context(|| format!("能力不存在: {kind}/{id}"))?;
        let now = now_ms();
        let manifest_json = serde_json::to_string(manifest)?;
        let triggers_json = serde_json::to_string(triggers)?;
        let n = {
            let conn = self.conn();
            conn.execute(
                "UPDATE capabilities
                    SET name = ?3, version = ?4, description = ?5, scope = ?6,
                        project_id = ?7, path = ?8, manifest_json = ?9, triggers_json = ?10,
                        source = ?11, status = 'valid', updated_at = ?12
                  WHERE kind = ?1 AND id = ?2",
                params![
                    kind,
                    id,
                    name,
                    version,
                    description,
                    scope,
                    project_id,
                    path,
                    manifest_json,
                    triggers_json,
                    source,
                    now
                ],
            )?
        };
        anyhow::ensure!(n > 0, "能力不存在: {kind}/{id}");
        self.get_capability(kind, id)?.context("能力写入后读不回")
    }

    /// 登记插件 / Skill：校验通过即 `status = valid`，但**默认停用**（FR-CAP-13）。
    pub fn register_capability(&self, cap: CapabilityInput<'_>) -> Result<CapabilityRow> {
        let CapabilityInput {
            kind,
            id,
            name,
            version,
            description,
            scope,
            project_id,
            path,
            manifest,
            triggers,
            source,
        } = cap;

        anyhow::ensure!(
            matches!(kind, "plugin" | "skill"),
            "能力类型必须是 plugin / skill"
        );
        anyhow::ensure!(
            is_slug(id),
            "能力 id 不合法（需匹配 ^[a-z0-9][a-z0-9-_]*$）: {id}"
        );
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "能力名称不能为空");
        anyhow::ensure!(
            matches!(scope, "builtin" | "project" | "user"),
            "scope 必须是 builtin / project / user"
        );
        anyhow::ensure!(
            matches!(source, "builtin" | "local" | "community" | "import"),
            "source 不合法: {source}"
        );
        anyhow::ensure!(manifest.is_object(), "manifest 必须是对象");
        // 插件扩展点先校验：越权的视图插槽 / 非法命令在登记阶段即拒绝（FR-CAP-13）。
        crate::capability::validate_manifest(kind, manifest)?;
        let now = now_ms();
        let manifest_json = serde_json::to_string(manifest)?;
        let triggers_json = serde_json::to_string(triggers)?;
        {
            let conn = self.conn();
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM capabilities WHERE kind = ?1 AND id = ?2",
                params![kind, id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(exists == 0, "能力已存在: {kind}/{id}");
            conn.execute(
                "INSERT INTO capabilities(id, kind, name, version, description, scope, project_id,
                    path, manifest_json, triggers_json, enabled, status, source,
                    activation_count, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, 'valid', ?11, 0, ?12, ?12)",
                params![
                    id,
                    kind,
                    name,
                    version,
                    description,
                    scope,
                    project_id,
                    path,
                    manifest_json,
                    triggers_json,
                    source,
                    now
                ],
            )?;
        }
        self.get_capability(kind, id)?.context("能力写入后读不回")
    }

    pub fn get_capability(&self, kind: &str, id: &str) -> Result<Option<CapabilityRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("{CAPABILITY_SELECT} WHERE kind = ?1 AND id = ?2"),
                params![kind, id],
                capability_from_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 发现阶段列表：默认只返回已启用项；`include_disabled = true` 时全量。
    pub fn list_capabilities(
        &self,
        kind: Option<&str>,
        project_id: Option<&str>,
        include_disabled: bool,
    ) -> Result<Vec<CapabilityRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "{CAPABILITY_SELECT}
             WHERE (?1 IS NULL OR kind = ?1)
               AND (?2 IS NULL OR project_id IS NULL OR project_id = ?2)
               AND (?3 = 1 OR enabled = 1)
             ORDER BY kind ASC, enabled DESC, name ASC"
        ))?;
        let rows = stmt
            .query_map(
                params![kind, project_id, if include_disabled { 1 } else { 0 }],
                capability_from_row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 激活阶段：读取完整体（manifest / SKILL.md 等）。
    pub fn capability_manifest(&self, kind: &str, id: &str) -> Result<Option<serde_json::Value>> {
        let conn = self.conn();
        let json: Option<String> = conn
            .query_row(
                "SELECT manifest_json FROM capabilities WHERE kind = ?1 AND id = ?2",
                params![kind, id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(json.and_then(|s| serde_json::from_str(&s).ok()))
    }

    /// 启停：只有 `valid` 能力可以启用；停用立即生效（调用方每次从账本读取）。
    pub fn set_capability_enabled(&self, kind: &str, id: &str, enabled: bool) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE capabilities SET enabled = ?3, updated_at = ?4
             WHERE kind = ?1 AND id = ?2 AND status = 'valid'",
            params![kind, id, if enabled { 1 } else { 0 }, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 激活计数：渐进加载的 EXECUTION 阶段回写（FR-CAP-05）。
    pub fn touch_capability_activation(&self, kind: &str, id: &str) -> Result<bool> {
        let conn = self.conn();
        let now = now_ms();
        let n = conn.execute(
            "UPDATE capabilities SET activation_count = activation_count + 1,
                last_activated_at = ?3, updated_at = ?3
             WHERE kind = ?1 AND id = ?2 AND enabled = 1",
            params![kind, id, now],
        )?;
        Ok(n > 0)
    }

    // ---------- 资产（v9）----------
}
