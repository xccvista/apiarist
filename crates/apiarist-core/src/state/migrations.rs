//! Store 领域方法：migrations。

use super::*;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;

impl Store {
    pub(super) fn init_schema(&self) -> Result<()> {
        let mut conn = self.conn();
        let current = read_version(&conn)?;

        // 升级前备份：旧库结构即将变化时先做一致性副本，失败则中止（R3 建议 2）。
        // 新库（current = 0）没有可备份的数据。
        if current > 0 && current < SCHEMA_VERSION {
            backup_before_upgrade(&conn, &self.path, current)?;
        }

        conn.execute_batch(BASE_SCHEMA)?;
        let tx = conn.transaction()?;
        tx.execute_batch(MIGRATION_LEDGER)?;

        // ---- v2：messages 增加 reasoning 列（思考内容与正文分存）----
        if current < 2 {
            let has_reasoning = has_column(&tx, "messages", "reasoning")?;
            if !has_reasoning {
                tx.execute_batch(MIGRATION_V2)?;
            }
        }

        // ---- v3：会话工作目录 + 消息工具元数据（agent 工具循环）----
        if current < 3 {
            if !has_column(&tx, "sessions", "working_dir")? {
                tx.execute_batch("ALTER TABLE sessions ADD COLUMN working_dir TEXT;")?;
            }
            if !has_column(&tx, "messages", "tool_json")? {
                tx.execute_batch("ALTER TABLE messages ADD COLUMN tool_json TEXT;")?;
            }
        }

        // ---- v4：治理最小表集（授权记忆 / 写意图 / 回收区 / 审计）----
        if current < 4 {
            tx.execute_batch(MIGRATION_V4)?;
        }

        // ---- v5：settings + 需求链路三张 Spec 表（ADR 0016 D4）----
        if current < 5 {
            tx.execute_batch(MIGRATION_V5)?;
        }

        // ---- v6：项目化（projects + sessions.project_id）----
        if current < 6 {
            tx.execute_batch(MIGRATION_V6)?;
            if !has_column(&tx, "sessions", "project_id")? {
                tx.execute_batch("ALTER TABLE sessions ADD COLUMN project_id TEXT;")?;
            }
            tx.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_sessions_project ON sessions(project_id);",
            )?;
        }

        // ---- v7：编排账本（scopes / tasks / task_events / schedules / outbox）----
        if current < 7 {
            tx.execute_batch(MIGRATION_V7)?;
        }

        // ---- v8：messages.kind（11 类消息的持久类型）----
        if current < 8 && !has_column(&tx, "messages", "kind")? {
            tx.execute_batch(MIGRATION_V8)?;
        }

        // ---- v9：资产账本（assets / asset_refs / asset_events + trash_items.asset_id）----
        if current < 9 {
            tx.execute_batch(MIGRATION_V9)?;
        }

        // ---- v10：知识投影（源文档 / 只读快照 / 快照文档 / 知识卡）----
        if current < 10 {
            tx.execute_batch(MIGRATION_V10)?;
        }

        // ---- v11：行业包（注册表 / 不可变修订 / 草稿 + 项目与会话绑定）----
        if current < 11 {
            tx.execute_batch(MIGRATION_V11)?;
        }

        // ---- v12：治理收件箱（risk / blocked / notice）----
        if current < 12 {
            tx.execute_batch(MIGRATION_V12)?;
        }

        // ---- v13：能力账本（插件 / Skill；默认停用）----
        if current < 13 {
            tx.execute_batch(MIGRATION_V13)?;
        }

        // ---- v14：事件游标（授权记忆表沿用 v4，不重建）----
        if current < 14 {
            tx.execute_batch(MIGRATION_V14)?;
        }

        // ---- v15：剩余内存事实状态落库（待审批 / 会话参数 / 草稿 / MCP pin）----
        if current < 15 {
            tx.execute_batch(MIGRATION_V15)?;
        }

        // ---- v16：变更集与变更审查（FR-SESS-14 / FR-SESS-25）----
        if current < 16 {
            tx.execute_batch(MIGRATION_V16)?;
        }

        // ---- v17：会话授权模式（confirm / memory / auto）----
        if current < 17 && !has_column(&tx, "sessions", "auth_mode")? {
            tx.execute_batch(MIGRATION_V17)?;
        }

        // ---- v18：编排接管模式（auto / human）----
        if current < 18 && !has_column(&tx, "scopes", "control_mode")? {
            tx.execute_batch(MIGRATION_V18)?;
        }

        // ---- v19：审计事件带项目归属（B5）----
        if current < 19 && !has_column(&tx, "audit_events", "project_id")? {
            tx.execute_batch(MIGRATION_V19)?;
        }

        // ---- v20：消息幂等键（approval 卡终态改写，§26.1）----
        if current < 20 && !has_column(&tx, "messages", "dedup_key")? {
            tx.execute_batch(MIGRATION_V20)?;
        }

        // ---- v21：会话任务清单（plan 单例，§26.1）----
        // 建表而非加列，语句本身幂等（CREATE TABLE IF NOT EXISTS）。
        if current < 21 {
            tx.execute_batch(MIGRATION_V21)?;
        }

        // ---- v22：会话未读游标（#130）----
        if current < 22 && !has_column(&tx, "sessions", "last_read_at")? {
            tx.execute_batch(MIGRATION_V22)?;
        }

        // ---- v23：编排子任务执行单元（kind=llm|command + command 文本）----
        if current < 23 && !has_column(&tx, "tasks", "kind")? {
            tx.execute_batch(MIGRATION_V23)?;
        }

        // ---- v24：编排 DAG（task_deps + tasks 重建扩 CHECK + notify_session + wake_outbox，台账 D3）----
        // role 列是 v24 重建 tasks 表新增列的哨兵：有它说明重建已跑过。
        if current < 24 && !has_column(&tx, "tasks", "role")? {
            tx.execute_batch(MIGRATION_V24)?;
        }

        // ---- v25：schedules 加 notify_session（定时面唤醒收件人固化，台账 D9 缺口补卡 D9b）----
        if current < 25 && !has_column(&tx, "schedules", "notify_session")? {
            tx.execute_batch(MIGRATION_V25)?;
        }

        // ---- v26：tasks 加 description（子任务正文，执行/核对共用同一份任务定义）----
        if current < 26 && !has_column(&tx, "tasks", "description")? {
            tx.execute_batch(MIGRATION_V26)?;
        }

        // ---- v27：scopes 加 isolation（编排级 worktree 隔离，ADR 0019 §3 遗留项）----
        if current < 27 && !has_column(&tx, "scopes", "isolation")? {
            tx.execute_batch(MIGRATION_V27)?;
        }

        // ---- v28：sessions 加 kind（会话出身，ADR 0020 §5 遗留项）----
        if current < 28 && !has_column(&tx, "sessions", "kind")? {
            tx.execute_batch(MIGRATION_V28)?;
        }

        // ---- v29：知识真值裁决与结构化出处（W1）----
        // 建表而非加列，语句本身幂等（CREATE TABLE IF NOT EXISTS）。
        if current < 29 {
            tx.execute_batch(MIGRATION_V29)?;
        }

        // ---- v30：messages 加 per-session 单调 revision（C2 历史提交版本号）----
        if current < 30 && !has_column(&tx, "messages", "revision")? {
            tx.execute_batch(MIGRATION_V30)?;
        }

        // ---- v31：编排 scope 的工作态账本（D2 工作态账本 MVP）----
        // 建表而非加列，语句本身幂等（CREATE TABLE IF NOT EXISTS）。
        if current < 31 {
            tx.execute_batch(MIGRATION_V31)?;
        }

        // ---- v32：覆盖前文件快照台账（D3 /rewind）----
        // 建表而非加列，语句本身幂等（CREATE TABLE IF NOT EXISTS）。
        if current < 32 {
            tx.execute_batch(MIGRATION_V32)?;
        }

        if current < 33 {
            tx.execute_batch(MIGRATION_V33)?;
            knowledge_capture::migrate(&tx)?;
        }
        if current < 34 {
            tx.execute_batch(knowledge_tree::MIGRATION_V34)?;
        }
        if current < 35 {
            tx.execute_batch(knowledge_publication::MIGRATION_V35)?;
        }
        if current < 36 {
            tx.execute_batch(knowledge_binding::MIGRATION_V36)?;
        }
        if current < 37 {
            tx.execute_batch(knowledge_binding::MIGRATION_V37)?;
        }
        if current < 38 {
            tx.execute_batch(knowledge_tree::MIGRATION_V38)?;
        }
        if current < 39 {
            tx.execute_batch(knowledge_publication::MIGRATION_V39)?;
        }
        if current < 40 {
            tx.execute_batch(requirement_sources::MIGRATION_V40)?;
        }
        // ---- v41：已有项目只读盘点的当前来源摘要、待复核历史与专用需求映射 ----
        if current < 41 {
            tx.execute_batch(knowledge_intake::MIGRATION_V41)?;
        }
        // ---- v42：待复核历史撤回（保留审计，撤回后不再列入待复核） ----
        // 旧库可能已带该列（升级夹具先建当前结构再回退版本号），按列存在判断更稳。
        if current < 42 && !has_column(&tx, "kn_project_history", "retracted_at")? {
            tx.execute_batch(knowledge_intake::MIGRATION_V42)?;
        }
        // ---- v43：项目级角色目录（ADR 0038，O24） ----
        if current < 43 {
            tx.execute_batch(project_roles::MIGRATION_V43)?;
        }
        // ---- v44：需求生命周期与验收决定（ADR 0037，O23 第一批） ----
        if current < 44 {
            tx.execute_batch(requirements::MIGRATION_V44)?;
        }
        // ---- v45：模型目录与变更通知（模型级元数据、退役状态、目录修订号） ----
        if current < 45 {
            tx.execute_batch(MIGRATION_V45)?;
        }
        record_migrations(&tx)?;

        if current < SCHEMA_VERSION {
            tx.execute(
                "INSERT OR REPLACE INTO schema_version(version, applied_at) VALUES (?1, ?2)",
                params![SCHEMA_VERSION, Utc::now().to_rfc3339()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        let conn = self.conn();
        let v: Option<i64> =
            conn.query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))?;
        Ok(v.unwrap_or(0))
    }
}
