pub(crate) const CAPABILITY_SELECT: &str =
    "SELECT id, kind, name, version, description, scope, project_id,
        path, triggers_json, enabled, status, source, activation_count, last_activated_at,
        created_at, updated_at
     FROM capabilities";

pub(crate) const SCHEDULE_SELECT: &str =
    "SELECT s.id, s.project_id, s.pack_rev, s.flow, s.name, s.cron, s.output,
        s.enabled, s.next_run_at, s.created_at, s.updated_at, s.notify_session,
        (SELECT p.industry FROM projects p WHERE p.id = s.project_id) AS pack_id
     FROM schedules s";

pub(crate) const SNAPSHOT_COLUMNS: &str =
    "s.id, s.project_id, s.spec_id, s.seq, s.status, s.content_hash,
        s.doc_count, s.claims_json, s.author, s.note, s.created_at, s.updated_at,
        (SELECT COUNT(*) FROM kn_cards c WHERE c.snapshot_id = s.id),
        (SELECT COUNT(*) FROM kn_cards c WHERE c.snapshot_id = s.id AND c.status = 'finalized')";

// ---------------------------------------------------------------------------
// 迁移辅助
// ---------------------------------------------------------------------------
