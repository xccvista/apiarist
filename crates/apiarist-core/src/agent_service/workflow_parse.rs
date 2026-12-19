//! `apiarist_task_submit` 入参解析与策略校验（纯函数，便于单测）。

use super::ask_shape::validate_human_ask;
use super::config::PolicyConfig;
use super::error::ServiceError;
use super::input::{deny_extra, opt_bool, opt_str, opt_u64, req_array, req_str};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone)]
pub(super) struct TaskSpecInput {
    pub title: String,
    pub description: Option<String>,
    pub kind: String,
    pub model: Option<String>,
    pub role: Option<String>,
    pub command: Option<String>,
    pub deps: Vec<usize>,
    pub ask: Option<Value>,
}

#[derive(Debug, Clone)]
pub(super) struct SubmitPlan {
    pub request_id: String,
    pub project_id: String,
    pub title: String,
    pub mode: String,
    pub join: String,
    pub concurrency: u64,
    pub isolation: String,
    pub budget: Value,
    pub knowledge_ref: Option<String>,
    pub local_only: bool,
    pub tasks: Vec<TaskSpecInput>,
}

pub(super) fn parse_submit(
    args: &Map<String, Value>,
    policy: &PolicyConfig,
) -> Result<SubmitPlan, ServiceError> {
    deny_extra(
        args,
        &[
            "requestId",
            "projectId",
            "title",
            "tasks",
            "mode",
            "joinSemantics",
            "concurrency",
            "isolation",
            "knowledgeRef",
            "localOnly",
            "budgetMs",
        ],
    )?;
    let request_id = req_str(args, "requestId")?;
    if request_id.chars().count() > 128 {
        return Err(ServiceError::invalid("requestId 最多 128 字符"));
    }
    let project_id = req_str(args, "projectId")?;
    let title = req_str(args, "title")?;
    if title.chars().count() > 200 {
        return Err(ServiceError::invalid("title 最多 200 字符"));
    }
    let raw_tasks = req_array(args, "tasks")?;
    if raw_tasks.is_empty() {
        return Err(ServiceError::invalid("tasks 至少包含 1 个任务"));
    }
    if raw_tasks.len() > 5 {
        return Err(ServiceError::invalid("tasks 最多 5 个任务"));
    }
    if raw_tasks.len() > policy.max_tasks_per_workflow {
        return Err(ServiceError::denied(format!(
            "任务数 {} 超过策略上限 {}",
            raw_tasks.len(),
            policy.max_tasks_per_workflow
        )));
    }
    let mode = opt_str(args, "mode")?.unwrap_or_else(|| "fanout".to_string());
    if !matches!(mode.as_str(), "fanout" | "pipeline" | "copilot" | "custom") {
        return Err(ServiceError::invalid(
            "mode 取值：fanout | pipeline | copilot | custom",
        ));
    }
    let join = opt_str(args, "joinSemantics")?.unwrap_or_else(|| "all".to_string());
    if !matches!(join.as_str(), "all" | "any" | "quorum") {
        return Err(ServiceError::invalid(
            "joinSemantics 取值：all | any | quorum",
        ));
    }
    let concurrency = opt_u64(args, "concurrency")?.unwrap_or(1);
    if !(1..=5).contains(&concurrency) {
        return Err(ServiceError::invalid("concurrency 取值 1–5"));
    }
    if concurrency as usize > policy.max_concurrency {
        return Err(ServiceError::denied(format!(
            "concurrency {concurrency} 超过策略上限 {}",
            policy.max_concurrency
        )));
    }
    let isolation = opt_str(args, "isolation")?.unwrap_or_else(|| "none".to_string());
    if !matches!(isolation.as_str(), "none" | "worktree") {
        return Err(ServiceError::invalid("isolation 取值：none | worktree"));
    }
    if isolation == "worktree" && !policy.allow_worktree_isolation {
        return Err(ServiceError::denied("策略未允许 worktree 隔离"));
    }
    let budget = match opt_u64(args, "budgetMs")? {
        Some(ms) if (1_000..=600_000).contains(&ms) => json!({ "budgetMs": ms }),
        Some(_) => return Err(ServiceError::invalid("budgetMs 取值 1000–600000")),
        None => json!({}),
    };
    let knowledge_ref = opt_str(args, "knowledgeRef")?;
    let local_only = opt_bool(args, "localOnly", false)? || policy.require_local_only;

    let mut tasks = Vec::with_capacity(raw_tasks.len());
    for (index, raw) in raw_tasks.iter().enumerate() {
        let obj = raw
            .as_object()
            .ok_or_else(|| ServiceError::invalid(format!("tasks[{index}] 必须是对象")))?;
        let task = parse_task(obj, policy, index)?;
        tasks.push(task);
    }
    for (index, task) in tasks.iter().enumerate() {
        for d in &task.deps {
            if *d >= tasks.len() {
                return Err(ServiceError::invalid(format!(
                    "tasks[{index}].deps 越界: {d}"
                )));
            }
            if *d == index {
                return Err(ServiceError::invalid(format!(
                    "tasks[{index}] 不能依赖自身"
                )));
            }
        }
    }
    if has_dep_cycle(&tasks) {
        return Err(ServiceError::invalid("tasks 的 deps 存在循环依赖"));
    }
    if knowledge_ref.is_some() {
        if let Some(kind) = tasks
            .iter()
            .find(|t| t.kind != "llm")
            .map(|t| t.kind.as_str())
        {
            return Err(ServiceError::invalid(format!(
                "带 knowledgeRef 的工作流暂不支持 {kind} 任务（v1 只允许 llm）"
            )));
        }
        if tasks.iter().any(|t| !t.deps.is_empty()) {
            return Err(ServiceError::invalid(
                "带 knowledgeRef 的工作流暂不支持自定义 deps（v1 限制）",
            ));
        }
        if !matches!(mode.as_str(), "fanout" | "copilot") {
            // 知识路径先建空 scope 再逐条 task/create，无法复现 pipeline 的隐式链式依赖；
            // 接受却丢掉依赖会让调用方误以为任务串行，因此直接拒绝。
            return Err(ServiceError::invalid(
                "带 knowledgeRef 的工作流只支持 fanout / copilot（v1 无法保证 pipeline/custom 依赖）",
            ));
        }
        if !tasks.iter().any(|t| t.kind == "llm") {
            return Err(ServiceError::invalid(
                "带 knowledgeRef 的工作流至少需要 1 个 llm 任务",
            ));
        }
    }
    Ok(SubmitPlan {
        request_id,
        project_id,
        title,
        mode,
        join,
        concurrency,
        isolation,
        budget,
        knowledge_ref,
        local_only,
        tasks,
    })
}

/// 依赖图判环：任务数上限 5，直接三色 DFS 即可。
fn has_dep_cycle(tasks: &[TaskSpecInput]) -> bool {
    fn visit(index: usize, tasks: &[TaskSpecInput], state: &mut [u8]) -> bool {
        match state[index] {
            1 => return true,
            2 => return false,
            _ => state[index] = 1,
        }
        for &dep in &tasks[index].deps {
            if dep < tasks.len() && visit(dep, tasks, state) {
                return true;
            }
        }
        state[index] = 2;
        false
    }
    let mut state = vec![0u8; tasks.len()];
    (0..tasks.len()).any(|index| visit(index, tasks, &mut state))
}

fn parse_task(
    obj: &Map<String, Value>,
    policy: &PolicyConfig,
    index: usize,
) -> Result<TaskSpecInput, ServiceError> {
    deny_extra(
        obj,
        &[
            "title",
            "description",
            "kind",
            "model",
            "role",
            "command",
            "deps",
            "ask",
        ],
    )?;
    let title = req_str(obj, "title")?;
    if title.chars().count() > 200 {
        return Err(ServiceError::invalid(format!(
            "tasks[{index}].title 最多 200 字符"
        )));
    }
    let description = match obj.get("description") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            if s.chars().count() > 20_000 {
                return Err(ServiceError::invalid(format!(
                    "tasks[{index}].description 超过 20000 字符"
                )));
            }
            Some(s.clone())
        }
        Some(_) => return Err(ServiceError::invalid("description 应为字符串")),
    };
    let kind = opt_str(obj, "kind")?.unwrap_or_else(|| "llm".to_string());
    if !matches!(kind.as_str(), "llm" | "command" | "human") {
        return Err(ServiceError::invalid("kind 取值：llm | command | human"));
    }
    let command = opt_str(obj, "command")?;
    let ask = obj.get("ask").filter(|v| !v.is_null()).cloned();
    match kind.as_str() {
        "command" => {
            if !policy.allow_commands {
                return Err(ServiceError::denied("策略未允许提交 command 任务"));
            }
            if command.is_none() {
                return Err(ServiceError::invalid("command 任务缺少 command"));
            }
            if ask.is_some() {
                return Err(ServiceError::invalid("ask 仅用于 human 任务"));
            }
        }
        "human" => {
            if !policy.allow_human_tasks {
                return Err(ServiceError::denied("策略未允许提交 human 任务"));
            }
            if command.is_some() {
                return Err(ServiceError::invalid("command 仅用于 command 任务"));
            }
            validate_human_ask(ask.as_ref(), index)?;
        }
        _ => {
            if command.is_some() {
                return Err(ServiceError::invalid("command 仅用于 command 任务"));
            }
            if ask.is_some() {
                return Err(ServiceError::invalid("ask 仅用于 human 任务"));
            }
        }
    }
    let mut deps = Vec::new();
    if let Some(v) = obj.get("deps").filter(|v| !v.is_null()) {
        let items = v
            .as_array()
            .ok_or_else(|| ServiceError::invalid("deps 应为非负整数数组"))?;
        for item in items {
            let d = item
                .as_u64()
                .ok_or_else(|| ServiceError::invalid("deps 应为非负整数数组"))?;
            deps.push(d as usize);
        }
    }
    Ok(TaskSpecInput {
        title,
        description,
        kind,
        model: opt_str(obj, "model")?,
        role: opt_str(obj, "role")?,
        command,
        deps,
        ask,
    })
}
