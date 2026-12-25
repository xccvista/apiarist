//! 唯一状态库（SQLite）：行类型、查询常量、行映射与各域读写方法。
//!
//! 分层约定：
//! - `types_*`      行结构与 `Store` 本体
//! - `selects_*`    SQL 片段常量
//! - `row_mappers_*` 行 → 结构体的映射
//! - `schema_*` / `migrations` 建表与迁移
//! - `store`        `Store` 的构建与路径（`types_store` 只放结构体与取锁）
//! - 其余按业务域命名（`assets_*` / `industry_*` / `knowledge_*` / `sessions_*` 等）
//!
//! 各模块用 `pub use` / `pub(crate) use` 汇到 `state::` 根，调用方不感知文件划分。

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

mod assets_events;
mod assets_lifecycle;
mod audit;
mod backup_maintenance;
mod capabilities;
mod changes;
mod clients;
mod inbox;
mod industry_packs;
mod industry_publishing;
mod knowledge_anchors;
pub(crate) mod knowledge_binding;
mod knowledge_capture;
mod knowledge_cards;
mod knowledge_intake;
mod knowledge_provenance;
pub(crate) mod knowledge_publication;
mod knowledge_sources_snapshots;
mod knowledge_specs;
mod knowledge_summary;
pub(crate) mod knowledge_tree;
mod knowledge_verdicts;
mod mappers;
mod mcp;
mod migrations;
mod model_catalog;
mod model_catalog_reconcile;
mod model_catalog_rows;
mod orchestration_human;
mod orchestration_human_answer;
mod orchestration_schedules;
mod orchestration_task_deps;
mod orchestration_task_lifecycle;
mod orchestration_task_retry;
mod orchestration_task_runtime;
mod orchestration_wake;
mod outbox;
mod permissions_grants_requests;
mod permissions_scopes;
mod project_bindings;
mod project_roles;
mod projects_crud;
mod requirement_sources;
mod requirements;
mod row_mappers_core;
mod row_mappers_schema;
mod schema_base_migrations;
mod schema_migrations_v11_v16;
mod schema_migrations_v24;
mod schema_migrations_v29;
mod schema_migrations_v30;
mod schema_migrations_v31;
mod schema_migrations_v32;
mod schema_migrations_v7_v10;
mod selects_core;
mod selects_runtime;
mod sessions_approval;
mod sessions_fork;
mod sessions_links;
mod sessions_messages;
mod sessions_messages_revision;
mod sessions_plan;
mod sessions_records;
mod sessions_rollback;
mod settings_kv;
mod store;
mod trash;
mod types_core;
mod types_inputs;
mod types_records;
mod types_records_knowledge;
mod types_store;
mod work_ledger;
mod write_intent;

#[cfg(test)]
mod test_approval_message;
#[cfg(test)]
mod test_assets;
#[cfg(test)]
mod test_audit;
#[cfg(test)]
mod test_backup_maintenance;
#[cfg(test)]
mod test_capabilities;
#[cfg(test)]
mod test_changes;
#[cfg(test)]
mod test_dag_deps;
#[cfg(test)]
mod test_inbox;
#[cfg(test)]
mod test_industry;
#[cfg(test)]
mod test_knowledge;
#[cfg(test)]
mod test_knowledge_provenance;
#[cfg(test)]
mod test_knowledge_verdicts;
#[cfg(test)]
mod test_mcp;
mod test_messages_revision;
#[cfg(test)]
mod test_migrations;
#[cfg(test)]
mod test_model_catalog;
#[cfg(test)]
mod test_orchestration;
#[cfg(test)]
mod test_orchestration_events;
#[cfg(test)]
mod test_orchestration_retry;
#[cfg(test)]
mod test_orchestration_tasks;
#[cfg(test)]
mod test_orchestration_verify_guard;
#[cfg(test)]
mod test_orchestration_wake;
#[cfg(test)]
mod test_outbox;
#[cfg(test)]
mod test_permission_requests;
#[cfg(test)]
mod test_permissions;
#[cfg(test)]
mod test_projects;
#[cfg(test)]
mod test_session_kind;
#[cfg(test)]
mod test_session_plan;
mod test_session_unread;
#[cfg(test)]
mod test_sessions;
#[cfg(test)]
mod test_sessions_fork;
#[cfg(test)]
mod test_sessions_rollback;
#[cfg(test)]
mod test_store_core;
#[cfg(test)]
mod test_store_support;
#[cfg(test)]
mod test_work_ledger;
#[cfg(test)]
mod test_write_intent;
#[cfg(test)]
mod tests_common;

pub use schema_base_migrations::*;
pub use sessions_rollback::*;
pub use types_core::*;
pub use types_inputs::*;
pub use types_records::*;
pub use types_records_knowledge::*;
pub use types_store::*;
pub use work_ledger::*;

pub(crate) use backup_maintenance::*;
pub(crate) use knowledge_intake::*;
pub(crate) use model_catalog::MIGRATION_V45;
pub(crate) use row_mappers_core::*;
pub(crate) use row_mappers_schema::*;
pub(crate) use schema_migrations_v11_v16::*;
pub(crate) use schema_migrations_v24::*;
pub(crate) use schema_migrations_v29::*;
pub(crate) use schema_migrations_v30::*;
pub(crate) use schema_migrations_v31::*;
pub(crate) use schema_migrations_v32::*;
pub(crate) use schema_migrations_v7_v10::*;
pub(crate) use selects_core::*;
pub(crate) use selects_runtime::*;
