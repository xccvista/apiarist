//! 编排子任务声明与 tasks 数组解析，工具层与 RPC 创建面共用。

use anyhow::Result;
use serde_json::Value;

/// 子任务声明：标题 + 执行方式（llm=模型补全 / command=跑 shell 命令 / human=人工决策），
/// 以及可选的模型 / 角色 / 命令 / ask。
pub struct TaskSpec {
    pub title: String,
    /// 任务正文（v26）：执行与语义核对共用的任务定义；None = 回退用标题。
    pub description: Option<String>,
    /// "llm" | "command" | "human"
    pub kind: &'static str,
    pub command: Option<String>,
    pub model: Option<String>,
    /// 角色绑定键（台账 D5，tasks[].role）：worker 据此查 `orch.roleBindings`
    /// 解析模型与角色 prompt；缺失 / 非字符串按未绑定（None）。
    pub role: Option<String>,
    /// custom 模式显式依赖：上游任务下标（来自 tasks[].deps）；其余 mode 忽略。
    pub deps: Vec<usize>,
    /// human 决策节点的 ask 对象原样（台账 D7）：透传给 `Store::create_human_task`
    /// 做内核侧定稿校验；其余 kind 为 None。
    pub ask: Option<Value>,
}

/// 从 `tasks` 数组解析子任务声明；兼容 `["标题", ...]`、`[{"title": ...}, ...]`
/// 与带 kind / command / model 的对象形态。
pub fn parse_task_specs(args: &Value) -> Result<Vec<TaskSpec>> {
    let raw = args
        .get("tasks")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow::anyhow!("参数不合契约：tasks 必须是数组。"))?;
    let mut out = Vec::with_capacity(raw.len());
    for (i, item) in raw.iter().enumerate() {
        let (title, description, kind, command, model, role, deps, ask) = match item {
            Value::String(s) => (s.clone(), None, "llm", None, None, None, Vec::new(), None),
            Value::Object(obj) => {
                let title = obj.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let description = opt_str(obj.get("description"));
                let kind = obj.get("kind").and_then(|v| v.as_str()).unwrap_or("llm");
                // ask 只认对象形态；语义校验（question / options / branches）在
                // `Store::create_human_task` 经 human_ask::validate_ask 收口（内核侧）。
                let ask = obj.get("ask").cloned().filter(|v| v.is_object());
                let deps = match obj.get("deps") {
                    None => Vec::new(),
                    Some(Value::Array(arr)) => {
                        let mut v = Vec::with_capacity(arr.len());
                        for d in arr {
                            let idx = d
                                .as_u64()
                                .and_then(|x| usize::try_from(x).ok())
                                .ok_or_else(|| {
                                    anyhow::anyhow!(
                                        "参数不合契约：tasks 第 {i} 项 deps 元素必须是非负整数下标。"
                                    )
                                })?;
                            if !v.contains(&idx) {
                                v.push(idx);
                            }
                        }
                        v
                    }
                    Some(_) => anyhow::bail!("参数不合契约：tasks 第 {i} 项 deps 必须是下标数组。"),
                };
                (
                    title.to_string(),
                    description,
                    kind,
                    opt_str(obj.get("command")),
                    opt_str(obj.get("model")),
                    opt_str(obj.get("role")),
                    deps,
                    ask,
                )
            }
            _ => anyhow::bail!("参数不合契约：tasks 第 {i} 项必须是字符串或对象。"),
        };
        let title = title.trim().to_string();
        anyhow::ensure!(
            !title.is_empty(),
            "参数不合契约：tasks 第 {i} 项缺少 title。"
        );
        anyhow::ensure!(
            matches!(kind, "llm" | "command" | "human"),
            "参数不合契约：tasks 第 {i} 项 kind 仅支持 llm / command / human。"
        );
        anyhow::ensure!(
            kind != "human" || ask.is_some(),
            "参数不合契约：tasks 第 {i} 项 kind=human 必须提供 ask 对象（question / options / branches）。"
        );
        let is_command = kind == "command";
        anyhow::ensure!(
            !is_command || command.is_some(),
            "参数不合契约：tasks 第 {i} 项 kind=command 必须提供 command。"
        );
        anyhow::ensure!(
            is_command || command.is_none(),
            "参数不合契约：tasks 第 {i} 项 command 只能与 kind=command 连用。"
        );
        let kind_final: &'static str = match kind {
            "command" => "command",
            "human" => "human",
            _ => "llm",
        };
        out.push(TaskSpec {
            title,
            description,
            kind: kind_final,
            command,
            model,
            role,
            deps,
            ask: if kind_final == "human" { ask } else { None },
        });
    }
    let total = out.len();
    for (i, spec) in out.iter().enumerate() {
        for &d in &spec.deps {
            anyhow::ensure!(d != i, "参数不合契约：tasks 第 {i} 项 deps 不能引用自身。");
            anyhow::ensure!(
                d < total,
                "参数不合契约：tasks 第 {i} 项 deps 下标 {d} 越界（共 {total} 项）。"
            );
        }
    }
    Ok(out)
}

/// 取去空白后的非空字符串；其余（缺失 / 非字符串 / 空白）一律按 None。
///
/// `pub(crate)`：RPC 单数创建面（`endpoint::dispatch`）组装 tasks 数组时要用同一条
/// 口径，避免两处各写一遍 trim/filter 而漂移。
pub(crate) fn opt_str(v: Option<&Value>) -> Option<String> {
    v.and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(tasks: Value) -> Result<Vec<TaskSpec>> {
        parse_task_specs(&json!({ "tasks": tasks }))
    }

    #[test]
    fn deps_parsed_and_string_form_empty() {
        let specs = parse(json!([
            { "title": "a", "deps": [1] },
            { "title": "b", "deps": [2, 0] },
            "c"
        ]))
        .unwrap();
        assert_eq!(specs[0].deps, vec![1]);
        assert_eq!(specs[1].deps, vec![2, 0]);
        assert_eq!(specs[2].deps, Vec::<usize>::new());
    }

    #[test]
    fn deps_out_of_range_rejected() {
        let err = parse(json!([
            { "title": "a", "deps": [5] },
            { "title": "b" }
        ]))
        .err()
        .unwrap();
        assert!(err.to_string().contains("越界"));

        let specs = parse(json!([
            { "title": "a", "deps": [1] },
            { "title": "b" }
        ]))
        .unwrap();
        assert_eq!(specs[0].deps, vec![1]);
    }

    #[test]
    fn deps_self_rejected() {
        let err = parse(json!([
            { "title": "a", "deps": [0] }
        ]))
        .err()
        .unwrap();
        assert!(err.to_string().contains("自身"));
    }

    #[test]
    fn deps_deduped_preserving_order() {
        let specs = parse(json!([
            { "title": "a" },
            { "title": "b" },
            { "title": "c", "deps": [1, 1, 0] }
        ]))
        .unwrap();
        assert_eq!(specs[2].deps, vec![1, 0]);
    }

    #[test]
    fn deps_bad_shape_rejected() {
        let err = parse(json!([
            { "title": "a", "deps": "0" }
        ]))
        .err()
        .unwrap();
        assert!(err.to_string().contains("数组"));

        let err = parse(json!([
            { "title": "a", "deps": [-1] }
        ]))
        .err()
        .unwrap();
        assert!(err.to_string().contains("非负整数"));

        let err = parse(json!([
            { "title": "a", "deps": [1.5] }
        ]))
        .err()
        .unwrap();
        assert!(err.to_string().contains("非负整数"));
    }

    /// D5：tasks[].role 透传进 TaskSpec；空白 / 非字符串按未绑定（None）。
    #[test]
    fn role_parsed_when_present() {
        let specs = parse(json!([
            { "title": "a", "role": "implement" },
            { "title": "b", "role": "  " },
            { "title": "c", "role": 3 },
            { "title": "d" },
            "e"
        ]))
        .unwrap();
        assert_eq!(specs[0].role.as_deref(), Some("implement"));
        assert_eq!(specs[1].role, None);
        assert_eq!(specs[2].role, None);
        assert_eq!(specs[3].role, None);
        assert_eq!(specs[4].role, None);
    }

    /// D7：kind=human 透传 ask 对象；缺 ask / 与 command 连用都在解析期被拒。
    /// ask 的语义校验（question / options / branches）在 Store::create_human_task。
    #[test]
    fn human_spec_carries_ask_and_rejects_bad_shape() {
        let specs = parse(json!([
            { "title": "决策", "kind": "human",
              "ask": { "question": "q", "options": ["A"], "branches": {} } }
        ]))
        .unwrap();
        assert_eq!(specs[0].kind, "human");
        assert!(specs[0].ask.is_some());

        let err = parse(json!([{ "title": "决策", "kind": "human" }]))
            .err()
            .unwrap();
        assert!(err.to_string().contains("ask"));

        let err = parse(json!([
            { "title": "决策", "kind": "human", "command": "ls", "ask": { "question": "q" } }
        ]))
        .err()
        .unwrap();
        assert!(err.to_string().contains("command"));
    }
}
