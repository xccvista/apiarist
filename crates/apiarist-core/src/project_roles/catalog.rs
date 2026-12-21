//! 项目角色目录的落库操作：seed、校验、CRUD 与审计。

use anyhow::{bail, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{json, Value};

use crate::audit::{self, AuditEvent};
use crate::state::Store;

use super::{normalize_model, normalize_name, normalize_prompt, ProjectRole};

const SELECT_COLUMNS: &str = "id, project_id, name, model, prompt, enabled, revision, source, \
                              builtin_key, created_at, updated_at";

fn map_role(r: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectRole> {
    Ok(ProjectRole {
        id: r.get(0)?,
        project_id: r.get(1)?,
        name: r.get(2)?,
        model: r.get(3)?,
        prompt: r.get(4)?,
        enabled: r.get::<_, i64>(5)? != 0,
        revision: r.get(6)?,
        source: r.get(7)?,
        builtin_key: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

fn ensure_project(conn: &Connection, project_id: &str) -> Result<()> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM projects WHERE id = ?1",
            params![project_id],
            |r| r.get(0),
        )
        .optional()?;
    if exists.is_none() {
        bail!("项目不存在: {project_id}");
    }
    Ok(())
}

/// 首次访问某项目角色目录时 seed 四个内置角色；`UNIQUE(project_id, builtin_key)` 保证幂等。
fn seed_builtins(conn: &Connection, project_id: &str) -> Result<()> {
    let now = crate::state::now_ms();
    for (key, name_zh, prompt) in crate::settings_roles::BUILTIN {
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT OR IGNORE INTO project_roles
             (id, project_id, name, model, prompt, enabled, revision, source, builtin_key,
              created_at, updated_at)
             VALUES (?1, ?2, ?3, '', ?4, 1, 1, 'builtin', ?5, ?6, ?6)",
            params![id, project_id, name_zh, prompt, key, now],
        )?;
    }
    Ok(())
}

fn in_tx<T>(
    store: &Store,
    project_id: &str,
    f: impl FnOnce(&Transaction<'_>) -> Result<T>,
) -> Result<T> {
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure_project(&tx, project_id)?;
    seed_builtins(&tx, project_id)?;
    let out = f(&tx)?;
    tx.commit()?;
    Ok(out)
}

fn fetch_role(tx: &Transaction<'_>, project_id: &str, role_id: &str) -> Result<ProjectRole> {
    let role = tx
        .query_row(
            &format!(
                "SELECT {SELECT_COLUMNS} FROM project_roles WHERE project_id = ?1 AND id = ?2"
            ),
            params![project_id, role_id],
            map_role,
        )
        .optional()?;
    role.ok_or_else(|| anyhow::anyhow!("角色不存在: {role_id}"))
}

fn name_taken(
    tx: &Transaction<'_>,
    project_id: &str,
    name: &str,
    exclude_id: Option<&str>,
) -> Result<bool> {
    let hit: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM project_roles
             WHERE project_id = ?1 AND name = ?2 AND (?3 IS NULL OR id != ?3)",
            params![project_id, name, exclude_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(hit.is_some())
}

fn audit_role(store: &Store, action: &str, role: &ProjectRole, extra: Value) {
    let mut detail = json!({
        "roleId": role.id,
        "projectId": role.project_id,
        "name": role.name,
        "revision": role.revision,
        "actor": "user",
        "actor_source": "default",
    });
    if let (Some(obj), Some(extra_obj)) = (detail.as_object_mut(), extra.as_object()) {
        for (k, v) in extra_obj {
            obj.insert(k.clone(), v.clone());
        }
    }
    let mut ev = AuditEvent::new(None, action);
    ev.detail = Some(detail);
    audit::record(store, ev);
}

pub fn list(store: &Store, project_id: &str) -> Result<Vec<ProjectRole>> {
    in_tx(store, project_id, |tx| {
        let mut stmt = tx.prepare(&format!(
            "SELECT {SELECT_COLUMNS} FROM project_roles
             WHERE project_id = ?1 ORDER BY created_at ASC, rowid ASC"
        ))?;
        let rows = stmt
            .query_map(params![project_id], map_role)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })
}

pub fn create(
    store: &Store,
    project_id: &str,
    name: &str,
    model: Option<&str>,
    prompt: &str,
) -> Result<ProjectRole> {
    let name = normalize_name(name)?;
    let model = normalize_model(model.unwrap_or(""))?;
    let prompt = normalize_prompt(prompt)?;
    let role = in_tx(store, project_id, |tx| {
        if name_taken(tx, project_id, &name, None)? {
            bail!("角色名称已存在：{name}");
        }
        let id = uuid::Uuid::new_v4().to_string();
        let now = crate::state::now_ms();
        tx.execute(
            "INSERT INTO project_roles
             (id, project_id, name, model, prompt, enabled, revision, source, builtin_key,
              created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, 1, 'custom', NULL, ?6, ?6)",
            params![id, project_id, name, model, prompt, now],
        )?;
        fetch_role(tx, project_id, &id)
    })?;
    audit_role(store, "orch.role.create", &role, json!({}));
    Ok(role)
}

pub fn copy(store: &Store, project_id: &str, role_id: &str, name: &str) -> Result<ProjectRole> {
    let name = normalize_name(name)?;
    let role = in_tx(store, project_id, |tx| {
        let source = fetch_role(tx, project_id, role_id)?;
        if name_taken(tx, project_id, &name, None)? {
            bail!("角色名称已存在：{name}");
        }
        let id = uuid::Uuid::new_v4().to_string();
        let now = crate::state::now_ms();
        tx.execute(
            "INSERT INTO project_roles
             (id, project_id, name, model, prompt, enabled, revision, source, builtin_key,
              created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, 1, 'copied', NULL, ?6, ?6)",
            params![id, project_id, name, source.model, source.prompt, now],
        )?;
        fetch_role(tx, project_id, &id)
    })?;
    audit_role(
        store,
        "orch.role.copy",
        &role,
        json!({ "sourceRoleId": role_id }),
    );
    Ok(role)
}

pub fn update(
    store: &Store,
    project_id: &str,
    role_id: &str,
    name: &str,
    model: &str,
    prompt: &str,
    expected_revision: i64,
) -> Result<ProjectRole> {
    let name = normalize_name(name)?;
    let model = normalize_model(model)?;
    let prompt = normalize_prompt(prompt)?;
    let (role, from_revision) = in_tx(store, project_id, |tx| {
        let current = fetch_role(tx, project_id, role_id)?;
        if current.revision != expected_revision {
            bail!(
                "角色已被修改（当前修订 {}，请回读后重试）",
                current.revision
            );
        }
        if name_taken(tx, project_id, &name, Some(role_id))? {
            bail!("角色名称已存在：{name}");
        }
        let now = crate::state::now_ms();
        tx.execute(
            "UPDATE project_roles
             SET name = ?3, model = ?4, prompt = ?5, revision = revision + 1, updated_at = ?6
             WHERE project_id = ?1 AND id = ?2",
            params![project_id, role_id, name, model, prompt, now],
        )?;
        let updated = fetch_role(tx, project_id, role_id)?;
        Ok((updated, current.revision))
    })?;
    audit_role(
        store,
        "orch.role.update",
        &role,
        json!({ "fromRevision": from_revision }),
    );
    Ok(role)
}

pub fn disable(store: &Store, project_id: &str, role_id: &str) -> Result<ProjectRole> {
    let (role, changed) = in_tx(store, project_id, |tx| {
        let current = fetch_role(tx, project_id, role_id)?;
        if !current.enabled {
            return Ok((current, false));
        }
        let others: i64 = tx.query_row(
            "SELECT COUNT(*) FROM project_roles
             WHERE project_id = ?1 AND enabled = 1 AND id != ?2",
            params![project_id, role_id],
            |r| r.get(0),
        )?;
        if others < 1 {
            bail!("至少保留一个可用角色，不能停用最后一个");
        }
        tx.execute(
            "UPDATE project_roles SET enabled = 0, updated_at = ?3
             WHERE project_id = ?1 AND id = ?2",
            params![project_id, role_id, crate::state::now_ms()],
        )?;
        Ok((fetch_role(tx, project_id, role_id)?, true))
    })?;
    if changed {
        audit_role(store, "orch.role.disable", &role, json!({}));
    }
    Ok(role)
}

pub fn enable(store: &Store, project_id: &str, role_id: &str) -> Result<ProjectRole> {
    let (role, changed) = in_tx(store, project_id, |tx| {
        let current = fetch_role(tx, project_id, role_id)?;
        if current.enabled {
            return Ok((current, false));
        }
        tx.execute(
            "UPDATE project_roles SET enabled = 1, updated_at = ?3
             WHERE project_id = ?1 AND id = ?2",
            params![project_id, role_id, crate::state::now_ms()],
        )?;
        Ok((fetch_role(tx, project_id, role_id)?, true))
    })?;
    if changed {
        audit_role(store, "orch.role.enable", &role, json!({}));
    }
    Ok(role)
}
