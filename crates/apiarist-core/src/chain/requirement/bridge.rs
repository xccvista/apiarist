//! 旧入口 `chain/requirement/add` 的桥接：同一事务写 Spec 条目与需求聚合。

use anyhow::{anyhow, bail, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};

use crate::state::{SpecRequirementRow, Store};

use super::rows::allocate_code;

/// 桥接结果：旧入口返回的 Spec 条目 + 新建需求的身份。
#[derive(Debug)]
pub struct SpecBridgeOutcome {
    pub spec_requirement: SpecRequirementRow,
    pub requirement_id: String,
    pub code: String,
}

/// 给当前 Spec 修订追加条款，并在同一事务内建对应需求（`initiated`、修订 1、轮次 1）。
pub fn add_from_spec(
    store: &Store,
    spec_id: &str,
    key: &str,
    title: &str,
    acceptance: Option<&str>,
) -> Result<SpecBridgeOutcome> {
    let key = key.trim();
    let title = title.trim();
    if key.is_empty() {
        bail!("需求条目 key 不能为空");
    }
    if title.is_empty() {
        bail!("需求条目标题不能为空");
    }
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let project_id: String = tx
        .query_row(
            "SELECT project_id FROM specs WHERE id = ?1",
            params![spec_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| anyhow!("需求不存在: {spec_id}"))?;
    let now = crate::state::now_ms();
    let spec_rev_id: String = match tx
        .query_row(
            "SELECT id FROM spec_revisions WHERE spec_id = ?1 ORDER BY rev DESC LIMIT 1",
            params![spec_id],
            |r| r.get(0),
        )
        .optional()?
    {
        Some(id) => id,
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO spec_revisions(id, spec_id, rev, source_path, content_hash, created_at)
                 VALUES (?1, ?2, 1, NULL, 'unpublished', ?3)",
                params![id, spec_id, now],
            )?;
            id
        }
    };
    let spec_req_id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO spec_requirements(id, spec_rev_id, key, title, acceptance)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![spec_req_id, spec_rev_id, key, title, acceptance],
    )?;

    let code = allocate_code(&tx, &project_id)?;
    let req_id = uuid::Uuid::new_v4().to_string();
    let goal = title;
    let acceptance_text = acceptance.unwrap_or("").trim();
    tx.execute(
        "INSERT INTO requirements
         (id, project_id, code, title, status, current_revision, current_round, upstream_id,
          created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'initiated', 1, 1, NULL, ?5, ?5)",
        params![req_id, project_id, code, title, now],
    )?;
    tx.execute(
        "INSERT INTO requirement_revisions (requirement_id, revision, goal, acceptance, created_at)
         VALUES (?1, 1, ?2, ?3, ?4)",
        params![req_id, goal, acceptance_text, now],
    )?;
    tx.execute(
        "INSERT INTO requirement_rounds (requirement_id, round, revision, status)
         VALUES (?1, 1, 1, 'open')",
        params![req_id],
    )?;
    tx.execute(
        "INSERT INTO requirement_spec_links (spec_requirement_id, requirement_id, created_at)
         VALUES (?1, ?2, ?3)",
        params![spec_req_id, req_id, now],
    )?;
    tx.commit()?;
    Ok(SpecBridgeOutcome {
        spec_requirement: SpecRequirementRow {
            id: spec_req_id,
            spec_rev_id,
            key: key.to_string(),
            title: title.to_string(),
            acceptance: acceptance.map(str::to_string),
        },
        requirement_id: req_id,
        code,
    })
}
