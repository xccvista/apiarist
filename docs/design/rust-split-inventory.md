# Rust 拆分方法清单（自动生成）

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> **时效说明（2026-12-03）**：本文是**重构开工前的历史快照**，仅用于追溯当时的
> 拆分意图。其中「目标文件」一列是当时的编号名（`state/misc.rs`、`misc_7.rs` 等），
> 已全部在 P1（目录化）与 P2（职责化改名）中作废；`misc.rs` 本身也已在 T3.13 中
> 按表归属拆散。查当前结构请直接看源码目录。

> 由 `scripts/gen_split_inventory.py` 生成；数据来源：行级括号计数。
> 目标文件为**初始桶**；累计 > 299 行时按同域二次拆分。
> 「需pub(crate)」表示被 `self.方法()` 调用，分散后按需提升可见性。

## 1. `apiarist-view/src/main.rs`（96 行）

| 方法 | 起始行 | 长度 | 目标文件 | 可见性 |
|---|---:|---:|---|---|

## 2. `apiarist-core/src/state.rs`（8358 行）

| 方法 | 起始行 | 长度 | 目标文件 | 可见性 |
|---|---:|---:|---|---|
| `open` | 1209 | 24 | `state/misc.rs` | 私有 |
| `init_schema` | 1234 | 137 | `state/migrations.rs` | 私有 |
| `schema_version` | 1372 | 6 | `state/migrations.rs` | 私有 |
| `path_for_test` | 1381 | 3 | `state/misc.rs` | 私有 |
| `reclaim_write_intents` | 1389 | 17 | `state/write_intent.rs` | 需pub(crate) |
| `claim_write_intent` | 1413 | 107 | `state/write_intent.rs` | 私有 |
| `upgrade_write_intent` | 1523 | 11 | `state/write_intent.rs` | 私有 |
| `commit_write_intent` | 1536 | 9 | `state/write_intent.rs` | 私有 |
| `abort_write_intent` | 1547 | 9 | `state/write_intent.rs` | 私有 |
| `list_write_intents` | 1558 | 18 | `state/write_intent.rs` | 私有 |
| `settings_get` | 1579 | 11 | `state/misc.rs` | 私有 |
| `settings_set` | 1591 | 9 | `state/misc.rs` | 私有 |
| `append_audit_event` | 1602 | 19 | `state/audit.rs` | 私有 |
| `upsert_permission_grant` | 1627 | 36 | `state/permissions.rs` | 私有 |
| `list_permission_grants` | 1665 | 31 | `state/permissions.rs` | 私有 |
| `truncate_change_text` | 1700 | 11 | `state/changes.rs` | 私有 |
| `record_change_set` | 1714 | 70 | `state/changes.rs` | 私有 |
| `map_change_set_row` | 1785 | 20 | `state/mappers.rs` | 私有 |
| `list_change_sets` | 1806 | 26 | `state/changes.rs` | 私有 |
| `get_change_set` | 1833 | 14 | `state/changes.rs` | 私有 |
| `change_set_summary` | 1848 | 26 | `state/changes.rs` | 私有 |
| `set_change_review` | 1875 | 13 | `state/changes.rs` | 私有 |
| `pending_review_dirs` | 1889 | 8 | `state/misc.rs` | 私有 |
| `revoke_permission_grants` | 1900 | 22 | `state/permissions.rs` | 私有 |
| `delete_permission_grants_for_session` | 1924 | 7 | `state/sessions.rs` | 私有 |
| `append_client_event` | 1936 | 23 | `state/clients.rs` | 私有 |
| `client_events_after` | 1961 | 21 | `state/clients.rs` | 私有 |
| `client_max_seq` | 1984 | 6 | `state/clients.rs` | 私有 |
| `client_cursor_get` | 1991 | 11 | `state/clients.rs` | 私有 |
| `client_cursor_set` | 2003 | 9 | `state/clients.rs` | 私有 |
| `insert_permission_request` | 2017 | 28 | `state/permissions.rs` | 私有 |
| `resolve_permission_request` | 2047 | 13 | `state/permissions.rs` | 私有 |
| `list_permission_requests` | 2062 | 26 | `state/permissions.rs` | 私有 |
| `expire_pending_requests` | 2091 | 17 | `state/misc.rs` | 私有 |
| `session_override_get` | 2111 | 14 | `state/sessions.rs` | 私有 |
| `session_override_set` | 2127 | 23 | `state/sessions.rs` | 私有 |
| `delete_session_overrides` | 2151 | 8 | `state/sessions.rs` | 私有 |
| `session_draft_get` | 2162 | 11 | `state/sessions.rs` | 私有 |
| `session_draft_set` | 2175 | 16 | `state/sessions.rs` | 私有 |
| `session_draft_delete` | 2192 | 8 | `state/sessions.rs` | 私有 |
| `session_drafts_all` | 2202 | 6 | `state/sessions.rs` | 私有 |
| `mcp_pin_get` | 2211 | 11 | `state/mcp.rs` | 私有 |
| `mcp_pin_set` | 2223 | 9 | `state/mcp.rs` | 私有 |
| `mcp_pin_remove` | 2233 | 5 | `state/mcp.rs` | 私有 |
| `create_session` | 2241 | 36 | `state/sessions.rs` | 私有 |
| `get_session` | 2278 | 36 | `state/sessions.rs` | 需pub(crate) |
| `session_auth_mode` | 2315 | 11 | `state/sessions.rs` | 私有 |
| `set_session_auth_mode` | 2327 | 13 | `state/sessions.rs` | 私有 |
| `set_session_industry_rev` | 2342 | 9 | `state/sessions.rs` | 私有 |
| `list_sessions` | 2352 | 3 | `state/sessions.rs` | 私有 |
| `list_sessions_in_project` | 2356 | 3 | `state/sessions.rs` | 私有 |
| `list_sessions_filtered` | 2360 | 35 | `state/sessions.rs` | 需pub(crate) |
| `rename_session` | 2396 | 9 | `state/sessions.rs` | 私有 |
| `set_session_model` | 2406 | 9 | `state/sessions.rs` | 私有 |
| `set_session_working_dir` | 2417 | 9 | `state/sessions.rs` | 私有 |
| `close_session` | 2428 | 10 | `state/sessions.rs` | 私有 |
| `reopen_session` | 2440 | 9 | `state/sessions.rs` | 私有 |
| `set_session_project` | 2451 | 9 | `state/sessions.rs` | 私有 |
| `delete_session` | 2462 | 20 | `state/sessions.rs` | 私有 |
| `add_message` | 2485 | 9 | `state/sessions.rs` | 私有 |
| `add_message_with_reasoning` | 2496 | 10 | `state/sessions.rs` | 需pub(crate) |
| `add_message_full` | 2508 | 13 | `state/sessions.rs` | 需pub(crate) |
| `add_message_typed` | 2523 | 32 | `state/sessions.rs` | 需pub(crate) |
| `clear_messages` | 2557 | 12 | `state/sessions.rs` | 私有 |
| `replace_with_summary` | 2572 | 20 | `state/misc.rs` | 私有 |
| `list_messages` | 2593 | 27 | `state/sessions.rs` | 私有 |
| `upsert_endpoint` | 2623 | 37 | `state/clients.rs` | 私有 |
| `list_endpoints` | 2661 | 25 | `state/clients.rs` | 需pub(crate) |
| `get_endpoint` | 2687 | 3 | `state/clients.rs` | 私有 |
| `default_endpoint` | 2691 | 3 | `state/clients.rs` | 私有 |
| `set_default_endpoint` | 2695 | 12 | `state/clients.rs` | 私有 |
| `delete_endpoint` | 2708 | 6 | `state/clients.rs` | 私有 |
| `ensure_default_project` | 2719 | 15 | `state/projects.rs` | 私有 |
| `create_project` | 2735 | 15 | `state/projects.rs` | 私有 |
| `create_project_bound` | 2752 | 66 | `state/projects.rs` | 私有 |
| `get_project` | 2819 | 33 | `state/projects.rs` | 需pub(crate) |
| `list_projects` | 2853 | 32 | `state/projects.rs` | 私有 |
| `rename_project` | 2886 | 11 | `state/projects.rs` | 私有 |
| `check_project_archivable` | 2901 | 30 | `state/projects.rs` | 需pub(crate) |
| `archive_project` | 2935 | 11 | `state/projects.rs` | 私有 |
| `set_project_root_dir` | 2947 | 58 | `state/projects.rs` | 私有 |
| `delete_project` | 3006 | 21 | `state/projects.rs` | 私有 |
| `pack_from_row` | 3030 | 16 | `state/mappers.rs` | 私有 |
| `insert_industry_pack` | 3049 | 49 | `state/industry.rs` | 私有 |
| `get_industry_pack` | 3099 | 11 | `state/industry.rs` | 需pub(crate) |
| `list_industry_packs` | 3111 | 11 | `state/industry.rs` | 私有 |
| `get_pack_revision` | 3123 | 12 | `state/industry.rs` | 需pub(crate) |
| `list_pack_revisions` | 3136 | 11 | `state/industry.rs` | 私有 |
| `get_pack_draft` | 3148 | 13 | `state/industry.rs` | 需pub(crate) |
| `upsert_pack_draft` | 3164 | 67 | `state/industry.rs` | 私有 |
| `publish_pack_draft` | 3233 | 88 | `state/industry.rs` | 私有 |
| `discard_pack_draft` | 3322 | 8 | `state/industry.rs` | 私有 |
| `set_industry_pack_deleted` | 3332 | 17 | `state/industry.rs` | 私有 |
| `bind_project_industry` | 3351 | 17 | `state/projects.rs` | 私有 |
| `unbind_project_industry` | 3369 | 9 | `state/projects.rs` | 私有 |
| `create_inbox_item` | 3382 | 46 | `state/inbox.rs` | 私有 |
| `get_inbox_item` | 3429 | 11 | `state/inbox.rs` | 需pub(crate) |
| `list_inbox_items` | 3442 | 20 | `state/inbox.rs` | 私有 |
| `decide_inbox_item` | 3464 | 13 | `state/inbox.rs` | 需pub(crate) |
| `decide_inbox_items` | 3480 | 13 | `state/inbox.rs` | 私有 |
| `inbox_pending_count` | 3494 | 10 | `state/inbox.rs` | 私有 |
| `list_audit_events_scoped` | 3506 | 34 | `state/audit.rs` | 需pub(crate) |
| `list_audit_events` | 3542 | 3 | `state/audit.rs` | 私有 |
| `count_audit_events_scoped` | 3546 | 20 | `state/audit.rs` | 需pub(crate) |
| `count_audit_events` | 3567 | 3 | `state/audit.rs` | 私有 |
| `update_capability_manifest` | 3575 | 55 | `state/capabilities.rs` | 私有 |
| `register_capability` | 3633 | 69 | `state/capabilities.rs` | 私有 |
| `get_capability` | 3703 | 11 | `state/capabilities.rs` | 需pub(crate) |
| `list_capabilities` | 3716 | 22 | `state/capabilities.rs` | 私有 |
| `capability_manifest` | 3740 | 11 | `state/capabilities.rs` | 私有 |
| `set_capability_enabled` | 3753 | 9 | `state/capabilities.rs` | 私有 |
| `touch_capability_activation` | 3764 | 11 | `state/capabilities.rs` | 私有 |
| `data_dir` | 3779 | 6 | `state/misc.rs` | 私有 |
| `create_asset` | 3787 | 43 | `state/assets.rs` | 私有 |
| `get_asset` | 3831 | 11 | `state/assets.rs` | 需pub(crate) |
| `update_asset_content` | 3844 | 8 | `state/assets.rs` | 私有 |
| `find_asset_by_path` | 3853 | 14 | `state/assets.rs` | 私有 |
| `list_assets` | 3869 | 28 | `state/assets.rs` | 私有 |
| `list_assets_by_session` | 3899 | 10 | `state/sessions.rs` | 私有 |
| `preserve_asset` | 3911 | 8 | `state/assets.rs` | 私有 |
| `archive_asset` | 3921 | 10 | `state/assets.rs` | 私有 |
| `mark_asset_deleted` | 3933 | 10 | `state/assets.rs` | 私有 |
| `mark_asset_restored` | 3945 | 15 | `state/assets.rs` | 私有 |
| `mark_asset_tombstone` | 3962 | 9 | `state/assets.rs` | 私有 |
| `mark_asset_cleared` | 3973 | 9 | `state/assets.rs` | 私有 |
| `add_asset_ref` | 3984 | 41 | `state/assets.rs` | 私有 |
| `list_asset_refs` | 4026 | 20 | `state/assets.rs` | 私有 |
| `append_asset_event` | 4047 | 13 | `state/assets.rs` | 私有 |
| `list_asset_events` | 4061 | 20 | `state/assets.rs` | 私有 |
| `asset_stats` | 4082 | 54 | `state/assets.rs` | 私有 |
| `insert_trash_item` | 4139 | 36 | `state/misc.rs` | 私有 |
| `latest_trash_for_asset` | 4177 | 16 | `state/assets.rs` | 私有 |
| `mark_trash_restored` | 4194 | 8 | `state/misc.rs` | 私有 |
| `create_spec` | 4205 | 15 | `state/knowledge.rs` | 私有 |
| `get_spec` | 4221 | 11 | `state/knowledge.rs` | 需pub(crate) |
| `list_specs` | 4233 | 11 | `state/knowledge.rs` | 私有 |
| `delete_spec` | 4245 | 6 | `state/knowledge.rs` | 私有 |
| `latest_spec_revision` | 4254 | 12 | `state/industry.rs` | 需pub(crate) |
| `ensure_spec_revision` | 4268 | 6 | `state/industry.rs` | 私有 |
| `create_spec_revision` | 4275 | 32 | `state/industry.rs` | 需pub(crate) |
| `list_spec_requirements` | 4308 | 19 | `state/knowledge.rs` | 私有 |
| `add_spec_requirement` | 4328 | 28 | `state/knowledge.rs` | 私有 |
| `add_requirement_link` | 4358 | 37 | `state/knowledge.rs` | 私有 |
| `list_requirement_links_for_ref` | 4397 | 27 | `state/knowledge.rs` | 私有 |
| `spec_for_requirement` | 4426 | 15 | `state/knowledge.rs` | 私有 |
| `list_requirement_links_for_rev` | 4443 | 25 | `state/knowledge.rs` | 私有 |
| `create_kn_source` | 4469 | 28 | `state/knowledge.rs` | 私有 |
| `update_kn_source` | 4499 | 13 | `state/knowledge.rs` | 私有 |
| `get_kn_source` | 4513 | 13 | `state/knowledge.rs` | 需pub(crate) |
| `list_kn_sources` | 4527 | 12 | `state/knowledge.rs` | 私有 |
| `lock_knowledge_snapshot` | 4545 | 115 | `state/knowledge.rs` | 私有 |
| `revoke_kn_snapshot` | 4662 | 9 | `state/knowledge.rs` | 私有 |
| `get_kn_snapshot` | 4672 | 11 | `state/knowledge.rs` | 需pub(crate) |
| `list_kn_snapshots` | 4684 | 16 | `state/knowledge.rs` | 私有 |
| `list_kn_snapshot_docs` | 4701 | 19 | `state/knowledge.rs` | 私有 |
| `add_kn_card` | 4721 | 52 | `state/knowledge.rs` | 私有 |
| `list_kn_cards` | 4774 | 22 | `state/knowledge.rs` | 私有 |
| `get_kn_card` | 4797 | 12 | `state/knowledge.rs` | 需pub(crate) |
| `list_pending_kn_cards` | 4813 | 37 | `state/knowledge.rs` | 私有 |
| `count_pending_kn_cards` | 4852 | 12 | `state/knowledge.rs` | 私有 |
| `decide_kn_card` | 4866 | 24 | `state/knowledge.rs` | 私有 |
| `knowledge_summary` | 4892 | 89 | `state/knowledge.rs` | 私有 |
| `create_schedule` | 4984 | 49 | `state/orchestration.rs` | 私有 |
| `get_schedule` | 5034 | 11 | `state/orchestration.rs` | 需pub(crate) |
| `list_schedules` | 5046 | 11 | `state/orchestration.rs` | 私有 |
| `pause_project_schedules` | 5059 | 20 | `state/projects.rs` | 私有 |
| `set_schedule_enabled` | 5081 | 13 | `state/orchestration.rs` | 私有 |
| `delete_schedule` | 5095 | 5 | `state/orchestration.rs` | 私有 |
| `due_schedules` | 5102 | 11 | `state/orchestration.rs` | 私有 |
| `advance_schedule` | 5115 | 8 | `state/orchestration.rs` | 私有 |
| `update_schedule` | 5125 | 18 | `state/orchestration.rs` | 私有 |
| `create_scope` | 5147 | 44 | `state/permissions.rs` | 私有 |
| `update_scope` | 5193 | 48 | `state/permissions.rs` | 私有 |
| `get_scope` | 5242 | 11 | `state/permissions.rs` | 需pub(crate) |
| `list_scopes` | 5254 | 16 | `state/permissions.rs` | 私有 |
| `set_scope_status` | 5272 | 18 | `state/permissions.rs` | 私有 |
| `set_scope_control_mode` | 5292 | 13 | `state/permissions.rs` | 私有 |
| `create_task` | 5308 | 48 | `state/orchestration.rs` | 私有 |
| `get_task` | 5357 | 10 | `state/orchestration.rs` | 需pub(crate) |
| `attach_task_session` | 5369 | 8 | `state/sessions.rs` | 私有 |
| `expire_project_leases` | 5379 | 9 | `state/projects.rs` | 私有 |
| `fail_open_tasks` | 5390 | 9 | `state/orchestration.rs` | 私有 |
| `list_tasks` | 5400 | 18 | `state/orchestration.rs` | 私有 |
| `start_task` | 5420 | 10 | `state/orchestration.rs` | 私有 |
| `task_heartbeat` | 5432 | 9 | `state/orchestration.rs` | 私有 |
| `suspend_task_budget` | 5443 | 9 | `state/orchestration.rs` | 私有 |
| `escalate_watchdog` | 5454 | 9 | `state/misc.rs` | 私有 |
| `tick_budget` | 5465 | 14 | `state/misc.rs` | 私有 |
| `set_task_awaiting` | 5481 | 9 | `state/orchestration.rs` | 私有 |
| `resume_task` | 5491 | 9 | `state/orchestration.rs` | 私有 |
| `submit_claim` | 5503 | 14 | `state/misc.rs` | 私有 |
| `finish_task` | 5519 | 14 | `state/orchestration.rs` | 私有 |
| `count_task_verdicts` | 5535 | 14 | `state/orchestration.rs` | 私有 |
| `append_task_artifact` | 5551 | 30 | `state/orchestration.rs` | 私有 |
| `pause_scope_tasks` | 5585 | 9 | `state/permissions.rs` | 私有 |
| `resume_scope_tasks` | 5596 | 9 | `state/permissions.rs` | 私有 |
| `max_task_event_seq` | 5607 | 6 | `state/orchestration.rs` | 私有 |
| `task_events_between` | 5615 | 25 | `state/orchestration.rs` | 私有 |
| `append_task_event` | 5644 | 70 | `state/orchestration.rs` | 私有 |
| `list_task_events` | 5715 | 26 | `state/orchestration.rs` | 私有 |
| `pending_outbox` | 5743 | 14 | `state/misc.rs` | 私有 |
| `mark_outbox_delivered` | 5758 | 8 | `state/misc.rs` | 私有 |
| `mark_outbox_failed` | 5767 | 8 | `state/misc.rs` | 私有 |
| `retry_task` | 5777 | 11 | `state/orchestration.rs` | 私有 |
| `reset_project_orchestration` | 5791 | 41 | `state/projects.rs` | 私有 |
| `map_scope_row` | 5844 | 23 | `state/mappers.rs` | 私有 |
| `map_task_row` | 5872 | 26 | `state/mappers.rs` | 私有 |
| `asset_from_row` | 5903 | 22 | `state/mappers.rs` | 私有 |
| `pack_field` | 5933 | 9 | `state/mappers.rs` | 私有 |
| `pack_revision_from_row` | 5943 | 12 | `state/mappers.rs` | 私有 |
| `pack_draft_from_row` | 5956 | 14 | `state/mappers.rs` | 私有 |
| `enqueue_locked` | 5975 | 42 | `state/misc.rs` | 私有 |
| `write_intent_from_row` | 6018 | 12 | `state/mappers.rs` | 私有 |
| `inbox_from_row` | 6035 | 21 | `state/mappers.rs` | 私有 |
| `purge_project_rows` | 6057 | 95 | `state/projects.rs` | 私有 |
| `audit_from_row` | 6153 | 16 | `state/mappers.rs` | 私有 |
| `capability_from_row` | 6175 | 23 | `state/mappers.rs` | 私有 |
| `is_slug` | 6199 | 8 | `state/misc.rs` | 私有 |
| `schedule_from_row` | 6214 | 16 | `state/mappers.rs` | 私有 |
| `spec_from_row` | 6231 | 9 | `state/mappers.rs` | 私有 |
| `spec_revision_from_row` | 6241 | 10 | `state/mappers.rs` | 私有 |
| `kn_source_from_row` | 6252 | 14 | `state/mappers.rs` | 私有 |
| `kn_snapshot_from_row` | 6271 | 19 | `state/mappers.rs` | 私有 |
| `kn_card_from_row` | 6291 | 12 | `state/mappers.rs` | 私有 |
| `read_version` | 6309 | 17 | `state/migrations.rs` | 私有 |
| `has_column` | 6327 | 8 | `state/misc.rs` | 私有 |
| `backup_before_upgrade` | 6338 | 15 | `state/migrations.rs` | 私有 |
| `parse_backup_name` | 6356 | 25 | `state/migrations.rs` | 私有 |
| `cleanup_old_backups` | 6384 | 31 | `state/migrations.rs` | 私有 |
| `restrict_file_perms` | 6417 | 10 | `state/migrations.rs` | 私有 |
| `restrict_file_perms` | 6429 | 7 | `state/migrations.rs` | 私有 |
| `restrict_dir_perms` | 6433 | 3 | `state/migrations.rs` | 私有 |
| `restrict_dir_perms` | 6438 | 11 | `state/migrations.rs` | 私有 |
| `restrict_db_perms` | 6441 | 8 | `state/migrations.rs` | 私有 |
| `record_migrations` | 6451 | 30 | `state/migrations.rs` | 私有 |
| `sha256_hex` | 6482 | 6 | `state/mappers.rs` | 私有 |
| `temp_dir` | 6493 | 5 | `state/tests/domain.rs` | 私有 |
| `table_exists` | 6499 | 9 | `state/tests/domain.rs` | 私有 |
| `session_auth_mode_defaults_updates_and_rejects_invalid` | 6510 | 15 | `state/tests/domain.rs` | 私有 |
| `change_set_ledger_records_and_rejects_mutation` | 6527 | 58 | `state/tests/domain.rs` | 私有 |
| `scope_control_mode_defaults_and_updates` | 6587 | 26 | `state/tests/domain.rs` | 私有 |
| `fresh_db_creates_governance_tables` | 6615 | 132 | `state/tests/domain.rs` | 私有 |
| `settings_roundtrip_and_defaults_absent` | 6749 | 24 | `state/tests/domain.rs` | 私有 |
| `requirement_tables_enforce_enums_and_cascade` | 6775 | 54 | `state/tests/domain.rs` | 私有 |
| `upgrade_from_v3_backs_up_and_keeps_rows` | 6831 | 72 | `state/tests/domain.rs` | 私有 |
| `upgrade_from_v4_backs_up_and_keeps_old_structure` | 6905 | 96 | `state/tests/domain.rs` | 私有 |
| `cleanup_keeps_two_latest_backups_per_version` | 7003 | 31 | `state/tests/domain.rs` | 私有 |
| `unix_permissions_for_data_dir_and_db` | 7037 | 20 | `state/tests/domain.rs` | 私有 |
| `audit_events_reject_update_and_delete` | 7059 | 18 | `state/tests/domain.rs` | 私有 |
| `audit_events_are_attributed_to_session_project` | 7081 | 45 | `state/tests/domain.rs` | 私有 |
| `projects_and_session_attribution` | 7128 | 40 | `state/tests/domain.rs` | 私有 |
| `list_sessions_reports_asset_count_and_skips_deleted` | 7172 | 30 | `state/tests/domain.rs` | 私有 |
| `delete_project_cascades_children_but_keeps_audit` | 7205 | 93 | `state/tests/domain.rs` | 私有 |
| `rebind_project_dir_validates_and_updates` | 7301 | 39 | `state/tests/domain.rs` | 私有 |
| `sample_pack` | 7341 | 20 | `state/tests/domain.rs` | 私有 |
| `industry_pack_revisions_are_immutable_and_drafts_isolated` | 7363 | 79 | `state/tests/domain.rs` | 私有 |
| `industry_binding_blocks_delete_and_sessions_pin_rev` | 7444 | 50 | `state/tests/domain.rs` | 私有 |
| `inbox_items_are_project_scoped_and_only_pending_can_decide` | 7496 | 75 | `state/tests/domain.rs` | 私有 |
| `audit_query_filters_prefix_and_keeps_export_fields` | 7573 | 53 | `state/tests/domain.rs` | 私有 |
| `capability_defaults_disabled_and_progressive_loading` | 7628 | 100 | `state/tests/domain.rs` | 私有 |
| `orchestration_task_lifecycle_and_terminal_absorption` | 7730 | 134 | `state/tests/domain.rs` | 私有 |
| `outbox_is_written_with_events_and_delivered_once` | 7866 | 23 | `state/tests/domain.rs` | 私有 |
| `write_intent_arbitrates_conflicts_and_reclaims_expired` | 7891 | 69 | `state/tests/domain.rs` | 私有 |
| `write_intent_explicit_lease_upgrade_and_fifo_queue` | 7962 | 63 | `state/tests/domain.rs` | 私有 |
| `chaos_only_touches_current_project_and_worker_session_is_recorded` | 8027 | 66 | `state/tests/domain.rs` | 私有 |
| `archive_project_checks_live_session_and_open_tasks` | 8095 | 48 | `state/tests/domain.rs` | 私有 |
| `permission_grants_and_event_cursor_roundtrip` | 8145 | 94 | `state/tests/domain.rs` | 私有 |
| `session_delete_cascades_permission_grants` | 8241 | 14 | `state/tests/domain.rs` | 私有 |
| `v15_permission_request_lifecycle_and_expire` | 8257 | 52 | `state/tests/domain.rs` | 私有 |
| `v15_session_override_and_draft_roundtrip_and_cascade` | 8311 | 33 | `state/tests/domain.rs` | 私有 |
| `v15_mcp_pin_roundtrip` | 8346 | 12 | `state/tests/domain.rs` | 私有 |

## 3. `apiarist-cli/src/main.rs`（3766 行）

| 函数 | 起始行 | 长度 | 目标文件 |
|---|---:|---:|---|
| `main` | 918 | 26 | `cli/main.rs` |
| `mcp_cmd` | 945 | 23 | `cli/commands/misc.rs` |
| `session_cmd` | 969 | 163 | `cli/commands/session.rs` |
| `project_cmd` | 1133 | 79 | `cli/commands/project.rs` |
| `orch_cmd` | 1213 | 149 | `cli/commands/orchestration.rs` |
| `print_events` | 1363 | 11 | `cli/commands/misc.rs` |
| `scope_cmd` | 1375 | 99 | `cli/commands/orchestration.rs` |
| `task_cmd` | 1475 | 135 | `cli/commands/orchestration.rs` |
| `asset_cmd` | 1611 | 210 | `cli/commands/asset.rs` |
| `body_arg` | 1822 | 9 | `cli/commands/misc.rs` |
| `knowledge_cmd` | 1832 | 316 | `cli/commands/knowledge.rs` |
| `read_json_file` | 2149 | 4 | `cli/commands/misc.rs` |
| `industry_cmd` | 2154 | 393 | `cli/commands/industry.rs` |
| `inbox_cmd` | 2548 | 171 | `cli/commands/inbox.rs` |
| `audit_cmd` | 2720 | 116 | `cli/commands/audit.rs` |
| `capability_cmd` | 2837 | 192 | `cli/commands/capability.rs` |
| `write_intent_cmd` | 3030 | 53 | `cli/commands/write_intent.rs` |
| `chain_cmd` | 3084 | 97 | `cli/commands/chain.rs` |
| `schedule_cmd` | 3182 | 185 | `cli/commands/schedule.rs` |
| `settings_cmd` | 3368 | 44 | `cli/commands/settings.rs` |
| `permission_cmd` | 3413 | 48 | `cli/commands/misc.rs` |
| `events_cmd` | 3462 | 21 | `cli/commands/misc.rs` |
| `rpc_cmd` | 3485 | 9 | `cli/commands/misc.rs` |
| `sandbox_cmd` | 3495 | 24 | `cli/commands/misc.rs` |
| `chat` | 3520 | 47 | `cli/commands/misc.rs` |
| `print_tool_progress` | 3569 | 25 | `cli/commands/misc.rs` |
| `terminal_permission_reply` | 3597 | 26 | `cli/commands/misc.rs` |
| `plain_text` | 3625 | 25 | `cli/commands/misc.rs` |
| `model_cmd` | 3651 | 114 | `cli/commands/misc.rs` |

## 4. `endpoint::dispatch` 分支分布（实测）

> 共 135 个 match 分支、132 个唯一方法名、20 个前缀（含 `_apiarist/*` 内部方法 11 个）。

| 前缀 | 分支数 | 目标分派文件 |
|---|---:|---|
| `orchestration` | 30 | `endpoint/dispatch/orchestration.rs` |
| `industry` | 16 | `endpoint/dispatch/industry.rs` |
| `knowledge` | 13 | `endpoint/dispatch/knowledge.rs` |
| `asset` | 12 | `endpoint/dispatch/asset.rs` |
| `_apiarist` | 11 | `endpoint/dispatch/internal.rs` |
| `session` | 9 | `endpoint/dispatch/session.rs` |
| `project` | 8 | `endpoint/dispatch/project.rs` |
| `capability` | 6 | `endpoint/dispatch/capability.rs` |
| `inbox` | 5 | `endpoint/dispatch/inbox.rs` |
| `chain` | 4 | `endpoint/dispatch/chain.rs` |
| `changeset` | 4 | `endpoint/dispatch/changeset.rs` |
| `permission` | 4 | `endpoint/dispatch/permission.rs` |
| `audit` | 3 | `endpoint/dispatch/audit.rs` |
| `write-intent` | 2 | `endpoint/dispatch/misc.rs` |
| `settings` | 2 | `endpoint/dispatch/misc.rs` |
| `draft` | 2 | `endpoint/dispatch/misc.rs` |
| `kernel` | 1 | `endpoint/dispatch/misc.rs` |
| `sandbox` | 1 | `endpoint/dispatch/misc.rs` |
| `set_config_option` | 1 | `endpoint/dispatch/misc.rs` |
| `events` | 1 | `endpoint/dispatch/misc.rs` |

> `orchestration` 需再拆为 scope/task/schedule/event/other.rs；`industry` 按需拆 packs/toolgen/governance.rs。
