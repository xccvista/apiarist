//! CLI 渲染层：把 RPC 响应 JSON 渲染成人读表格 / 列表的纯函数。
//!
//! 命令体只负责「取数 → 调渲染 → 输出」；渲染逻辑集中在此，
//! 可用假 JSON 直接单测（此前内联在 async 命令体里没有可测切面，
//! 见测试评审报告 P1-3 的结构性缺口分析）。

use serde_json::Value;

/// 编排事件列表（orch status 的事件段与 orch events 共用）。
pub(crate) fn render_events(events: &Value) -> String {
    let mut out = String::new();
    for e in events.as_array().cloned().unwrap_or_default() {
        out.push_str(&format!(
            "#{:<5} {:<18} {:<10} {}\n",
            e["seq"].as_i64().unwrap_or(0),
            e["type"].as_str().unwrap_or(""),
            e["category"].as_str().unwrap_or(""),
            e["message"].as_str().unwrap_or(""),
        ));
    }
    out
}

/// orch status 总览：项目行 + 调度器行 + Scope 表 + 任务表 + 最近事件。
pub(crate) fn render_orch_status(r: &Value) -> String {
    let p = &r["project"];
    let mut out = format!(
        "项目 {}（{}） | 未终态编排 {} | 运行 {} | 等授权 {} | 已验证 {}\n",
        p["name"].as_str().unwrap_or(""),
        p["id"].as_str().unwrap_or(""),
        r["openScopes"].as_i64().unwrap_or(0),
        r["runningTasks"].as_i64().unwrap_or(0),
        r["awaitingTasks"].as_i64().unwrap_or(0),
        r["verifiedTasks"].as_i64().unwrap_or(0),
    );
    out.push_str(&format!(
        "调度器 {} | 模型调用 {}\n",
        r["scheduler"]["state"].as_str().unwrap_or("?"),
        r["scheduler"]["modelCalls"].as_i64().unwrap_or(0)
    ));
    out.push_str(&format!(
        "{:<38} {:<10} {:<6} {:<6} 名称\n",
        "SCOPE", "状态", "任务", "并发"
    ));
    for s in r["scopes"].as_array().cloned().unwrap_or_default() {
        out.push_str(&format!(
            "{:<38} {:<10} {:<6} {:<6} {}\n",
            s["id"].as_str().unwrap_or(""),
            s["status"].as_str().unwrap_or(""),
            format!(
                "{}/{}",
                s["task_terminal"].as_i64().unwrap_or(0),
                s["task_total"].as_i64().unwrap_or(0)
            ),
            s["concurrency"].as_i64().unwrap_or(0),
            s["name"].as_str().unwrap_or(""),
        ));
    }
    out.push_str("--- 任务 ---\n");
    out.push_str(&format!(
        "{:<38} {:<10} {:<5} {:<12} {:<12} 标题\n",
        "TASK", "状态", "EP", "看门狗", "预算ms"
    ));
    for t in r["tasks"].as_array().cloned().unwrap_or_default() {
        out.push_str(&format!(
            "{:<38} {:<10} {:<5} {:<12} {:<12} {}\n",
            t["id"].as_str().unwrap_or(""),
            t["status"].as_str().unwrap_or(""),
            t["epoch"].as_i64().unwrap_or(0),
            t["watchdog"].as_str().unwrap_or(""),
            t["budget_remaining_ms"]
                .as_i64()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "∞".into()),
            t["title"].as_str().unwrap_or(""),
        ));
    }
    out.push_str("--- 最近事件 ---\n");
    out.push_str(&render_events(&r["events"]));
    out
}

/// orch roles 列表：空绑定与「未配模型」各有专属文案。
pub(crate) fn render_roles_list(roles: &Value) -> String {
    let items = roles.as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return "（无角色绑定）\n".to_string();
    }
    let mut out = format!("{:<12} {:<8} {:<24} 中文名\n", "ROLE", "来源", "MODEL");
    for item in items {
        out.push_str(&format!(
            "{:<12} {:<8} {:<24} {}\n",
            item["role"].as_str().unwrap_or(""),
            item["source"].as_str().unwrap_or(""),
            if item["model"].as_str().unwrap_or("").is_empty() {
                "（自动）"
            } else {
                item["model"].as_str().unwrap_or("")
            },
            item["name_zh"].as_str().unwrap_or(""),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn render_events_formats_rows_and_tolerates_missing_fields() {
        let events = json!([
            {"seq": 3, "type": "task.verified", "category": "scheduler", "message": "已验证"},
            {"seq": 4}
        ]);
        let rendered = render_events(&events);
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 2, "一条事件渲染一行");
        assert!(lines[0].contains("#3"), "首列是 seq：{}", lines[0]);
        assert!(
            lines[0].contains("task.verified"),
            "事件类型可见：{}",
            lines[0]
        );
        assert!(lines[0].contains("已验证"), "消息可见：{}", lines[0]);
        assert!(
            lines[1].starts_with("#4"),
            "缺字段的事件行仍以 seq 开头：{}",
            lines[1]
        );
        // 非数组（缺省 / 类型错误）渲染为空串，不 panic。
        assert_eq!(render_events(&json!(null)), "", "null 应渲染为空");
        assert_eq!(render_events(&json!({})), "", "对象应渲染为空");
    }

    #[test]
    fn render_orch_status_shows_counters_scope_task_and_event_sections() {
        let r = json!({
            "project": {"name": "演示项目", "id": "p-1"},
            "openScopes": 2, "runningTasks": 1, "awaitingTasks": 0, "verifiedTasks": 5,
            "scheduler": {"state": "running", "modelCalls": 7},
            "scopes": [{"id": "sc-1", "status": "running", "task_terminal": 1,
                        "task_total": 3, "concurrency": 2, "name": "波次一"}],
            "tasks": [
                {"id": "t-1", "status": "running", "epoch": 0, "watchdog": "normal",
                 "budget_remaining_ms": 1200, "title": "拆纯函数层"},
                {"id": "t-2", "status": "pending", "epoch": 0, "watchdog": "normal",
                 "title": "无预算任务"}
            ],
            "events": [{"seq": 1, "type": "scope.created", "category": "orch", "message": "建了"}]
        });
        let rendered = render_orch_status(&r);
        assert!(rendered.contains("演示项目（p-1）"), "项目行：{rendered}");
        assert!(rendered.contains("未终态编排 2"), "计数行：{rendered}");
        assert!(
            rendered.contains("调度器 running | 模型调用 7"),
            "调度器行：{rendered}"
        );
        assert!(
            rendered.contains("sc-1") && rendered.contains("1/3"),
            "Scope 行：{rendered}"
        );
        assert!(
            rendered.contains("t-1") && rendered.contains("1200"),
            "任务行：{rendered}"
        );
        assert!(
            rendered.contains("--- 任务 ---") && rendered.contains("--- 最近事件 ---"),
            "分段标题：{rendered}"
        );
        assert!(
            rendered.contains("∞"),
            "缺 budget_remaining_ms 应渲染为 ∞：{rendered}"
        );
        assert!(rendered.contains("建了"), "事件段应含最近事件：{rendered}");
    }

    #[test]
    fn render_orch_status_falls_back_on_empty_response() {
        let rendered = render_orch_status(&json!({}));
        assert!(
            rendered.contains("项目 （）"),
            "缺项目字段应回退空串：{rendered}"
        );
        assert!(
            rendered.contains("调度器 ? | 模型调用 0"),
            "缺调度器字段应回退：{rendered}"
        );
        assert!(
            rendered.contains("--- 任务 ---"),
            "空响应仍应有分段标题：{rendered}"
        );
    }

    #[test]
    fn render_roles_list_marks_empty_bindings_and_auto_model() {
        assert_eq!(
            render_roles_list(&json!([])),
            "（无角色绑定）\n",
            "空绑定应有专属文案"
        );
        let roles = json!([
            {"role": "worker", "source": "default", "model": "", "name_zh": "执行者"},
            {"role": "reviewer", "source": "user", "model": "qwen4-35b", "name_zh": "审查者"}
        ]);
        let rendered = render_roles_list(&roles);
        assert!(
            rendered.contains("（自动）"),
            "空 model 应渲染为（自动）：{rendered}"
        );
        assert!(
            rendered.contains("qwen4-35b"),
            "已配模型应原样显示：{rendered}"
        );
        assert!(rendered.contains("ROLE"), "表头应可见：{rendered}");
    }
}
