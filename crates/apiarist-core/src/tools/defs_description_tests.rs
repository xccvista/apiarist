//! 工具描述工程契约测试（B6，mcode 吸收规格 §5）：描述质量与结构约束的固化。
//!
//! 规范来源：mcode 机制精华——参数名内嵌单位、未知键拒绝、反模式引导、
//! 截断续读协议预声明、契约测试强制描述一致。 apiarist 侧把「描述是模型看到的
//! 全部用法说明」固化为可回归的契约：新工具漏写描述、授权语义缺失、参数无
//! 说明，都要在这里第一时间炸，而不是等模型用错。

use serde_json::Value;

use crate::tools::definitions;

/// 取全部工具定义的 (name, description)。
fn all() -> Vec<(String, String)> {
    definitions()
        .iter()
        .map(|d| {
            let name = d
                .pointer("/function/name")
                .and_then(Value::as_str)
                .unwrap_or("<缺失>")
                .to_string();
            let desc = d
                .pointer("/function/description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            (name, desc)
        })
        .collect()
}

/// D1：每个工具描述非空且足够传达用法（≥10 字符）。
#[test]
fn every_tool_description_is_substantive() {
    for (name, desc) in all() {
        assert!(
            desc.chars().count() >= 10,
            "{name} 的描述过短（{} 字符），模型无从得知用法",
            desc.chars().count()
        );
    }
}

/// D2：触达授权边界的工具必须如实声明授权语义——模型据此决定要不要用、
/// 怎么向用户解释。漏声明会让模型误判「免确认」而反复撞审批。
#[test]
fn tools_touching_permission_boundaries_declare_auth_semantics() {
    let expectations = [
        ("read_file", "授权"),
        ("write_file", "授权"),
        ("edit_file", "授权"),
        ("list_dir", "授权"),
        ("run_script", "授权"),
        ("get_env", "授权"),
    ];
    let defs = all();
    for (tool, keyword) in expectations {
        let desc = defs
            .iter()
            .find(|(n, _)| n == tool)
            .map(|(_, d)| d.as_str())
            .unwrap_or_else(|| panic!("{tool} 应注册进定义表"));
        assert!(
            desc.contains(keyword),
            "{tool} 的描述必须声明授权语义（含「{keyword}」）：{desc}"
        );
    }
}

/// D2 补：免授权工具也要如实声明，防止模型多问一轮。
#[test]
fn no_auth_tools_declare_it_explicitly() {
    let defs = all();
    for tool in ["list_env", "worktree_status", "web_search", "web_fetch"] {
        let desc = defs
            .iter()
            .find(|(n, _)| n == tool)
            .map(|(_, d)| d.as_str())
            .unwrap_or_else(|| panic!("{tool} 应注册进定义表"));
        assert!(
            desc.contains("免授权") || desc.contains("免确认"),
            "{tool} 免授权工具应显式声明：{desc}"
        );
    }
}

/// D3：参数级 description 全覆盖——递归遍历 properties，每个属性都要有说明。
/// 枚举值（enum）属性也必须有 description（取值语义不能只靠枚举字面量猜）。
#[test]
fn every_parameter_property_carries_a_description() {
    fn walk(value: &Value, path: &str, missing: &mut Vec<String>) {
        let Some(obj) = value.as_object() else {
            return;
        };
        if let Some(props) = obj.get("properties").and_then(Value::as_object) {
            for (key, schema) in props {
                let here = format!("{path}.{key}");
                let has_desc = schema.get("description").is_some();
                if !has_desc {
                    missing.push(here.clone());
                }
                walk(schema, &here, missing);
            }
        }
        if let Some(items) = obj.get("items") {
            walk(items, &format!("{path}[]"), missing);
        }
        if let Some(list) = obj.get("oneOf").and_then(Value::as_array) {
            for (i, sub) in list.iter().enumerate() {
                walk(sub, &format!("{path}[oneOf{i}]"), missing);
            }
        }
    }
    let mut missing = Vec::new();
    for d in definitions() {
        let name = d
            .pointer("/function/name")
            .and_then(Value::as_str)
            .unwrap_or("<缺失>");
        walk(
            d.pointer("/function/parameters").unwrap_or(&Value::Null),
            name,
            &mut missing,
        );
    }
    assert!(
        missing.is_empty(),
        "以下参数缺 description（模型只能靠名字猜）：{missing:?}"
    );
}

/// D4：反模式引导——edit_file 必须声明唯一性约束与重读纪律（mcode 实测
/// 编辑失败主因是 old_string 不唯一 / 内容过期）。
#[test]
fn edit_file_description_carries_anti_pattern_guidance() {
    let defs = all();
    let desc = defs
        .iter()
        .find(|(n, _)| n == "edit_file")
        .map(|(_, d)| d.as_str())
        .expect("edit_file 应注册");
    assert!(desc.contains("唯一"), "edit_file 要声明唯一性约束：{desc}");
    assert!(
        desc.contains("逐字"),
        "edit_file 要声明逐字匹配语义：{desc}"
    );
}

/// D5：截断续读协议预声明——检索工具描述必须告知分页与续读姿势
/// （A8 continuation_hint 协议的工具面载体）。
#[test]
fn search_tools_predeclare_pagination_and_resume_protocol() {
    let defs = all();
    for tool in ["grep", "glob"] {
        let desc = defs
            .iter()
            .find(|(n, _)| n == tool)
            .map(|(_, d)| d.as_str())
            .unwrap_or_else(|| panic!("{tool} 应注册进定义表"));
        assert!(
            desc.contains("next_offset") && desc.contains("offset"),
            "{tool} 描述要预声明分页续读协议：{desc}"
        );
    }
}

/// D5 补：grep 描述必须含反模式引导（禁止经 run_script 调 grep/rg——
/// 那会绕过过滤、分页与敏感文件排除）。
#[test]
fn grep_description_forbids_bypassing_via_shell() {
    let defs = all();
    let desc = defs
        .iter()
        .find(|(n, _)| n == "grep")
        .map(|(_, d)| d.as_str())
        .expect("grep 应注册");
    assert!(
        desc.contains("run_script"),
        "grep 描述要引导不要经 run_script 绕道检索：{desc}"
    );
}

/// D7（mcode trash 护栏吸收）：run_script 描述必须预声明删除引导——
/// 优先回收站 / 会话回收区归档、受保护目录写入硬拒绝。缺了它，模型默认
/// 走 rm -rf，护栏只剩事后可解释、没有事前引导。
#[test]
fn run_script_description_declares_trash_and_protected_dir_guidance() {
    let defs = all();
    let desc = defs
        .iter()
        .find(|(n, _)| n == "run_script")
        .map(|(_, d)| d.as_str())
        .expect("run_script 应注册");
    assert!(
        desc.contains("gio trash") || desc.contains("trash-put"),
        "run_script 描述要给出回收站删除的具体引导：{desc}"
    );
    assert!(
        desc.contains("受保护目录"),
        "run_script 描述要声明受保护目录硬拒绝边界：{desc}"
    );
}
