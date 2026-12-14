// notify_session 追加在列尾（D9）：map_scope_row 按位置取值，插入中间会移位全部下标。
// isolation 同样追加在列尾（v27），规则同上。
pub(crate) const SCOPE_SELECT: &str =
    "SELECT sc.id, sc.project_id, sc.name, sc.mode, sc.join_semantics, sc.status,
        sc.max_tasks, sc.concurrency, sc.budget_json, sc.source, sc.created_at, sc.updated_at,
        (SELECT COUNT(*) FROM tasks t WHERE t.scope_id = sc.id),
        (SELECT COUNT(*) FROM tasks t WHERE t.scope_id = sc.id
            AND t.status IN ('verified','failed','cancelled')),
        (SELECT COUNT(*) FROM tasks t WHERE t.scope_id = sc.id AND t.status = 'running'),
        sc.control_mode, sc.notify_session, sc.isolation
     FROM scopes sc";

// role 追加在列尾（D5）：map_task_row 按位置取值，插入中间会移位全部下标。
// description 同样追加在列尾（v26），规则同上。
pub(crate) const TASK_SELECT: &str = "SELECT id, scope_id, project_id, epoch, title, model,
        kind, command, ask_json, status, lease_until, budget_remaining_ms, watchdog, claim_json,
        evidence_json, verdict, artifacts_json, parent_session_id, created_at, updated_at, role,
        description
        FROM tasks";

pub(crate) const ASSET_COLUMNS: &str =
    "id, project_id, session_id, name, path, kind, state, purpose, size,
        content_hash, ref_count, origin, restorable, archived_at, deleted_at, purge_at,
        created_at, updated_at";

pub(crate) const PACK_SELECT: &str = "SELECT p.id, p.name, p.version, p.industry, p.summary, p.rev,
        p.digest, p.deleted,
        (SELECT d.rev FROM pack_drafts d WHERE d.pack_id = p.id),
        (SELECT COUNT(*) FROM projects pr WHERE pr.industry = p.id),
        p.created_at, p.updated_at
     FROM industry_packs p";

pub(crate) const WRITE_INTENT_SELECT: &str = "SELECT id, session_id, path, state, baseline_hash,
        lease_until, created_at, updated_at FROM write_intents";

pub(crate) const INBOX_SELECT: &str =
    "SELECT id, project_id, session_id, kind, title, reason, risk, state,
        payload_json, source, created_at, updated_at, decided_at, decided_by
     FROM inbox_items";
