//! human 决策节点的 ask 契约（台账 D7 / B4 / B5）：纯函数，零 DB、零 IO。
//!
//! ask 对象在创建期定稿（B4）：创建面（`Store::create_human_task`）落库前走
//! [`validate_ask`]；作答面（`Store::answer_human_task`）与超时放行（`orchestrator::human`）
//! 经本模块读字段、路由分支。校验一律在内核，GUI 只渲染不猜（B5）。

use anyhow::Result;
use serde_json::Value;

/// 分支内的一条任务模板（`ask.branches[选项文案]`）：作答后物化为新 task，
/// 之前从不进 tasks 表（append-only：作答时不存在「删除未选分支节点」这一步）。
pub struct BranchTask {
    pub title: String,
    /// "llm" | "command"——分支模板暂不支持嵌套 human 决策节点。
    pub kind: &'static str,
    pub command: Option<String>,
    pub model: Option<String>,
}

// ---------- 读取辅助：按契约默认值读，缺失 / 畸形不报错 ----------
// 语义校验是创建期 `validate_ask` 的职责；这里只服务作答路由与展示。

/// 选项文案列表（原样字符串；作答按全等匹配）。
pub fn options_of(ask: &Value) -> Vec<String> {
    ask.get("options")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 决策问题文本；缺失或非字符串按空串（展示层用）。
pub fn question_of(ask: &Value) -> &str {
    ask.get("question").and_then(|v| v.as_str()).unwrap_or("")
}

/// 是否多选；缺失按单选。
pub fn multi_of(ask: &Value) -> bool {
    ask.get("multi").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// 超时放行的默认选项（A3）；None = 到点继续等。
pub fn default_choice_of(ask: &Value) -> Option<String> {
    ask.get("default_choice")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

/// 超时毫秒数；非正或缺失按不超时。
pub fn timeout_ms_of(ask: &Value) -> Option<i64> {
    ask.get("human_timeout_ms")
        .and_then(|v| v.as_i64())
        .filter(|ms| *ms > 0)
}

/// 某选项的分支模板数组；None = 该选项没有预设分支。
pub fn branch_of<'a>(ask: &'a Value, choice: &str) -> Option<&'a Value> {
    ask.get("branches").and_then(|b| b.get(choice))
}

/// 校验并解析分支模板数组（创建期校验与作答期物化共用）：
/// 非空数组、每项是带 title 的对象；kind 仅 llm / command（human 嵌套暂拒）；
/// command 仅 kind=command 必填、且不得与其它 kind 连用。
pub fn parse_branch_tasks(arr: &Value, option: &str) -> Result<Vec<BranchTask>> {
    let list = arr
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("分支「{option}」的后续任务必须是数组。"))?;
    anyhow::ensure!(!list.is_empty(), "分支「{option}」的后续任务不能是空数组。");
    let mut out = Vec::with_capacity(list.len());
    for (i, item) in list.iter().enumerate() {
        let obj = item.as_object().ok_or_else(|| {
            anyhow::anyhow!(
                "分支「{option}」第 {i} 项必须是对象（title / kind / command / model）。"
            )
        })?;
        let title = obj
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        anyhow::ensure!(!title.is_empty(), "分支「{option}」第 {i} 项缺少 title。");
        let kind = obj.get("kind").and_then(|v| v.as_str()).unwrap_or("llm");
        anyhow::ensure!(
            matches!(kind, "llm" | "command"),
            "分支「{option}」第 {i} 项 kind 仅支持 llm / command（暂不支持在分支里嵌套 human 决策节点）。"
        );
        let command = opt_str(obj.get("command"));
        anyhow::ensure!(
            kind == "command" || command.is_none(),
            "分支「{option}」第 {i} 项 command 只能与 kind=command 连用。"
        );
        anyhow::ensure!(
            kind != "command" || command.is_some(),
            "分支「{option}」第 {i} 项 kind=command 必须提供 command。"
        );
        out.push(BranchTask {
            title: title.to_string(),
            kind: if kind == "command" { "command" } else { "llm" },
            command,
            model: opt_str(obj.get("model")),
        });
    }
    Ok(out)
}

/// 创建期定稿校验（B4）：question 非空字符串；options 非空、去重、字符串；
/// multi 为布尔；default_choice（若有）∈ options；human_timeout_ms（若有）为正；
/// branches 必填对象：键 ⊆ options，每个键的值是合法非空模板数组。
pub fn validate_ask(ask: &Value) -> Result<()> {
    anyhow::ensure!(
        ask.is_object(),
        "ask 必须是对象（question / options / branches）。"
    );
    let question = ask
        .get("question")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("ask.question 必须是字符串。"))?;
    anyhow::ensure!(!question.trim().is_empty(), "ask.question 不能为空。");
    let options = ask
        .get("options")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow::anyhow!("ask.options 必须是数组。"))?;
    anyhow::ensure!(!options.is_empty(), "ask.options 至少需要一个选项。");
    let mut opts: Vec<String> = Vec::with_capacity(options.len());
    for o in options {
        let s = o
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("ask.options 的每一项必须是字符串。"))?;
        anyhow::ensure!(!s.trim().is_empty(), "ask.options 的选项文案不能为空。");
        anyhow::ensure!(
            !opts.iter().any(|x| x == s),
            "ask.options 存在重复选项：「{s}」。"
        );
        opts.push(s.to_string());
    }
    if let Some(m) = ask.get("multi") {
        anyhow::ensure!(m.is_boolean(), "ask.multi 必须是布尔。");
    }
    if let Some(d) = ask.get("default_choice").and_then(|v| v.as_str()) {
        anyhow::ensure!(
            opts.iter().any(|o| o == d),
            "ask.default_choice「{d}」不在选项里。"
        );
    }
    if let Some(t) = ask.get("human_timeout_ms") {
        let ms = t
            .as_i64()
            .ok_or_else(|| anyhow::anyhow!("ask.human_timeout_ms 必须是正整数（毫秒）。"))?;
        anyhow::ensure!(ms > 0, "ask.human_timeout_ms 必须是正整数（毫秒）。");
    }
    let branches = ask
        .get("branches")
        .and_then(|v| v.as_object())
        .ok_or_else(|| {
            anyhow::anyhow!("ask.branches 必须是对象（选项文案 → 后续任务模板数组）。")
        })?;
    for (key, arr) in branches {
        anyhow::ensure!(
            opts.iter().any(|o| o == key),
            "ask.branches 的键「{key}」不在选项里。"
        );
        parse_branch_tasks(arr, key)?;
    }
    Ok(())
}

/// 取去空白后的非空字符串；其余（缺失 / 非字符串 / 空白）一律按 None。与 task_spec 同口径。
fn opt_str(v: Option<&Value>) -> Option<String> {
    v.and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn good_ask() -> Value {
        json!({
            "question": "选哪个方案？",
            "options": ["A", "B"],
            "multi": false,
            "branches": {
                "A": [{ "title": "做 A" }],
                "B": [{ "title": "跑 B 脚本", "kind": "command", "command": "echo b" }]
            }
        })
    }

    #[test]
    fn good_ask_passes() {
        validate_ask(&good_ask()).unwrap();
    }

    #[test]
    fn bad_question_rejected() {
        let mut a = good_ask();
        a["question"] = json!("  ");
        let err = validate_ask(&a).unwrap_err();
        assert!(
            err.to_string().contains("ask.question 不能为空"),
            "空白问题应命中空文案：{err}"
        );
        let mut b = good_ask();
        b.as_object_mut().unwrap().remove("question");
        let err = validate_ask(&b).unwrap_err();
        assert!(
            err.to_string().contains("ask.question"),
            "缺问题字段应命中 question 文案：{err}"
        );
    }

    #[test]
    fn bad_options_rejected() {
        let mut a = good_ask();
        a["options"] = json!([]);
        let err = validate_ask(&a).unwrap_err();
        assert!(
            err.to_string().contains("至少需要一个选项"),
            "空选项应命中数量文案：{err}"
        );
        let mut b = good_ask();
        b["options"] = json!(["A", "A"]);
        let err = validate_ask(&b).unwrap_err();
        assert!(
            err.to_string().contains("重复选项"),
            "重复选项应命中去重文案：{err}"
        );
    }

    #[test]
    fn default_and_timeout_rules() {
        let mut a = good_ask();
        a["default_choice"] = json!("C");
        let err = validate_ask(&a).unwrap_err();
        assert!(
            err.to_string().contains("不在选项里"),
            "默认选项越界应命中白名单文案：{err}"
        );
        a["default_choice"] = json!("B");
        a["human_timeout_ms"] = json!(0);
        let err = validate_ask(&a).unwrap_err();
        assert!(
            err.to_string().contains("human_timeout_ms"),
            "超时非正应命中超时文案：{err}"
        );
        a["human_timeout_ms"] = json!(60_000);
        validate_ask(&a).unwrap();
        assert_eq!(default_choice_of(&a).as_deref(), Some("B"));
        assert_eq!(timeout_ms_of(&a), Some(60_000));
    }

    #[test]
    fn branches_rules() {
        let mut a = good_ask();
        a["branches"] = json!({ "C": [{ "title": "x" }] });
        assert!(validate_ask(&a).is_err(), "分支键不在选项里");
        let mut b = good_ask();
        b["branches"] = json!({ "A": [] });
        assert!(validate_ask(&b).is_err(), "空分支数组");
        let mut c = good_ask();
        c["branches"] = json!({ "A": [{ "title": "x", "kind": "human" }] });
        assert!(validate_ask(&c).is_err(), "human 嵌套");
        let mut d = good_ask();
        d.as_object_mut().unwrap().remove("branches");
        assert!(validate_ask(&d).is_err(), "branches 必填");
    }

    #[test]
    fn branch_tasks_parse_kinds() {
        let ask = good_ask();
        let b = ask.get("branches").unwrap().get("B").unwrap();
        let tasks = parse_branch_tasks(b, "B").unwrap();
        assert_eq!(tasks[0].kind, "command");
        assert_eq!(tasks[0].command.as_deref(), Some("echo b"));
        let a = ask.get("branches").unwrap().get("A").unwrap();
        assert_eq!(parse_branch_tasks(a, "A").unwrap()[0].kind, "llm");
    }

    #[test]
    fn reader_defaults_on_empty_ask() {
        let ask = json!({});
        assert!(options_of(&ask).is_empty());
        assert!(!multi_of(&ask));
        assert_eq!(question_of(&ask), "");
        assert!(default_choice_of(&ask).is_none());
        assert!(timeout_ms_of(&ask).is_none());
        assert!(branch_of(&ask, "A").is_none());
    }
}
