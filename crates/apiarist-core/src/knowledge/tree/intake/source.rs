use super::*;
use Source::*;

impl Source {
    // 归属、分类和执行环境均不能用来绕过同一原文的拒绝决定。
    pub(super) fn fingerprint(&self, hash: &str) -> Result<String> {
        let location = match self {
            Message { session, id } => serde_json::json!(["message", session, id]),
            Research { id, line } | Code { id, line } => serde_json::json!(["material", id, line]),
            Execution { card, .. } => serde_json::json!(["card", card]),
            ProjectFile { id } => serde_json::json!(["project-file", id]),
        };
        Ok(sha256_hex(&serde_json::to_vec(&(location, hash))?))
    }
    pub(super) fn read(&self, scope: &db::Scope<'_>, hash: &str) -> Result<String> {
        let (body, line): (String, Option<usize>) = match self {
            Message { session, id } => (
                scope
                    .conn
                    .query_row(
                        "SELECT m.content
             FROM messages m JOIN sessions s ON m.session_id=s.id
             WHERE s.project_id=?1 AND s.kind='main' AND s.id=?2 AND m.id=?3
             AND m.role='user' AND m.kind='text'",
                        params![scope.project, session, id],
                        |r| r.get(0),
                    )
                    .context("用户原话不可用")?,
                None,
            ),
            Research { id, line } | Code { id, line } => (
                scope
                    .conn
                    .query_row(
                        "SELECT body
             FROM kn_sources
             WHERE project_id=?1 AND spec_id=?2 AND id=?3 AND content_hash=?4 AND path IS NULL",
                        params![scope.project, scope.spec, id, hash],
                        |r| r.get(0),
                    )
                    .context("材料不可用或已换版")?,
                Some(*line),
            ),
            Execution { card, environment } => {
                ensure!(!environment.trim().is_empty(), "需要执行环境");
                (
                    scope
                        .conn
                        .query_row(
                            "SELECT c.body
             FROM kn_cards c JOIN kn_snapshots s ON c.snapshot_id=s.id
             WHERE s.project_id=?1 AND s.spec_id=?2 AND c.id=?3",
                            params![scope.project, scope.spec, card],
                            |r| r.get(0),
                        )
                        .context("执行卡不可用")?,
                    None,
                )
            }
            ProjectFile { id } => {
                let (path, digest, bytes, lines): (String, String, i64, i64) = scope
                    .conn
                    .query_row(
                        "SELECT path,digest,bytes,lines FROM kn_project_sources
                         WHERE project_id=?1 AND spec_id=?2 AND id=?3 AND digest=?4",
                        params![scope.project, scope.spec, id, hash],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .context("项目来源不可用或已换版")?;
                ensure!(!path.trim().is_empty() && digest == hash, "来源修订不符");
                return Ok(format!("现有资料：{path}（{bytes} 字节，{lines} 行）"));
            }
        };
        ensure!(sha256_hex(body.as_bytes()) == hash, "来源修订不符");
        let text = match line {
            Some(n) => body
                .lines()
                .nth(n.checked_sub(1).context("行号从 1 开始")?)
                .context("摘录超出材料")?
                .to_owned(),
            None => body,
        };
        ensure!(!text.trim().is_empty(), "原文为空");
        Ok(text)
    }
    pub(super) fn propose(
        &self,
        quote: &str,
        target: Target,
        env: &str,
        truncated: bool,
    ) -> (Proposal, &'static str) {
        let observation = |card, environment: &str| Kind::Observation {
            card,
            environment: environment.into(),
        };
        let (kind, value, reason) = match self {
            Message { .. } => classify(quote.trim()),
            Research { .. } => (observation(None, env), quote, "调研摘录，缺执行确证"),
            Code { .. } => (observation(None, env), quote, "代码摘录，缺执行确证"),
            Execution { card, environment } => (
                observation(Some(card.clone()), environment),
                quote,
                "执行卡，决定时复核证据与环境",
            ),
            ProjectFile { .. } => (observation(None, env), quote, "当前资料，缺确证依据"),
        };
        let draft = truncated || matches!(kind, Kind::Question) || value.trim().is_empty();
        (
            Proposal {
                node: target.node,
                aspect: target.aspect,
                limits: target.limits,
                kind,
                value: value.into(),
                text: value.into(),
                draft,
                replaces: None,
                trace: vec![],
                required: vec![],
                alternatives: vec![],
            },
            if truncated { "来源截断" } else { reason },
        )
    }
}
fn classify(text: &str) -> (Kind, &str, &'static str) {
    let goal = text
        .strip_prefix("目标：")
        .or_else(|| text.strip_prefix("变更："));
    let reason = if text.contains(['？', '?']) || text.starts_with("是否") {
        "用户疑问"
    } else if ["不要", "取消", "禁止", "否定", "无需", "不再"]
        .iter()
        .any(|s| text.contains(s))
    {
        "否定表达"
    } else if text.starts_with("进度：") || text.starts_with("已完成") {
        "进度陈述"
    } else if let Some(value) = goal
        .map(str::trim)
        .filter(|v| !v.is_empty() && !v.contains(['\r', '\n']))
    {
        return (
            Kind::Goal,
            value,
            if text.starts_with("目标") {
                "明确目标"
            } else {
                "明确变更"
            },
        );
    } else {
        "意图待确认"
    };
    (Kind::Question, text, reason)
}
