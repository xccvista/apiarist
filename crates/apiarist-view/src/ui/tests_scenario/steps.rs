//! 步骤词汇表：JSON `op` → 基座动作/断言。
//!
//! 从 `mod.rs` 拆出（行数门禁）：这里只有「一步怎么做、怎么算失败」，
//! 场景解析与跑批在上级模块，跑批结果与报告在 `report.rs`。
//! 新增 op 只改这里 + `mod.rs` 的词汇表注释。

use serde_json::Value;

use crate::ui::tests_harness::{observe::DEFAULT_SELECTORS, UiHarness};

/// 执行一步。`Ok(obs)` 表示通过（`dump` 会带回观测）；`Err` 是断言失败原因。
pub(crate) fn run_step(h: &mut UiHarness<'_>, step: &Value) -> Result<Option<Value>, String> {
    let op = step["op"].as_str().ok_or("步骤缺 op")?;
    let selector = step["selector"].as_str().unwrap_or("");
    match op {
        "park" => {
            h.park();
            Ok(None)
        }
        "click" => {
            h.try_click(selector)?;
            Ok(None)
        }
        "type_text" => {
            let text = step["text"].as_str().unwrap_or("");
            h.try_type_text(selector, text)?;
            Ok(None)
        }
        "press" => {
            h.press(step["keys"].as_str().unwrap_or(""));
            Ok(None)
        }
        "emit_ready" => {
            h.emit_ready();
            h.park();
            Ok(None)
        }
        "notify" => {
            let method = step["method"].as_str().ok_or("notify 缺 method")?;
            let params = step.get("params").cloned().unwrap_or(Value::Null);
            h.notify(method, params);
            h.park();
            Ok(None)
        }
        "hold" => {
            let method = step["method"].as_str().ok_or("hold 缺 method")?;
            h.fake.begin_hold(method);
            Ok(None)
        }
        "release" => {
            let method = step["method"].as_str().ok_or("release 缺 method")?;
            h.fake.release(method);
            Ok(None)
        }
        "dump" => {
            let label = step["label"].as_str().ok_or("dump 缺 label")?;
            let sels: Vec<&str> = match step["selectors"].as_array() {
                Some(arr) => arr.iter().filter_map(|v| v.as_str()).collect(),
                None => DEFAULT_SELECTORS.to_vec(),
            };
            Ok(Some(h.dump(label, &sels)))
        }
        "assert_selector" => {
            let present = step["present"].as_bool().unwrap_or(true);
            let found = h.bounds_of(selector).is_some();
            if found == present {
                Ok(None)
            } else {
                Err(format!(
                    "selector {selector} present={present}，实际渲染={found}"
                ))
            }
        }
        "assert_inside" => {
            let container = step["container"]
                .as_str()
                .ok_or("assert_inside 缺 container")?;
            h.try_contains(container, selector)?;
            Ok(None)
        }
        "scroll_to" => {
            let container = step["container"].as_str().ok_or("scroll_to 缺 container")?;
            h.try_scroll_to(container, selector)?;
            Ok(None)
        }
        "assert_rpc" => {
            let method = step["method"].as_str().ok_or("assert_rpc 缺 method")?;
            let ok = match step.get("params") {
                Some(when) if !when.is_null() => h.fake.saw_call_with(method, when),
                _ => h.fake.saw_call(method),
            };
            if ok {
                Ok(None)
            } else {
                Err(format!(
                    "假内核未收到 {method}{}，实际：{:?}",
                    match step.get("params") {
                        Some(when) if !when.is_null() => format!("（参数含 {when}）"),
                        _ => String::new(),
                    },
                    h.fake.rpc_methods()
                ))
            }
        }
        "assert_no_rpc" => {
            let method = step["method"].as_str().ok_or("assert_no_rpc 缺 method")?;
            let ok = match step.get("params") {
                Some(when) if !when.is_null() => h.fake.saw_call_with(method, when),
                _ => h.fake.saw_call(method),
            };
            if ok {
                Err(format!(
                    "假内核不该收到 {method}，实际：{:?}",
                    h.fake.rpc_methods()
                ))
            } else {
                Ok(None)
            }
        }
        "assert_state" => {
            let field = step["field"].as_str().ok_or("assert_state 缺 field")?;
            let want = &step["equals"];
            let state = h.state_snapshot();
            match state.get(field) {
                Some(got) if got == want => Ok(None),
                other => Err(format!(
                    "state.{field} 期望 {want}，实际 {:?}",
                    other.unwrap_or(&Value::Null)
                )),
            }
        }
        other => Err(format!("未知 op：{other}")),
    }
}
