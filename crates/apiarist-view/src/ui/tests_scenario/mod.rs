//! 场景驱动 runner：模型可读写的 JSON 脚本 → 真实 `ApiaristView` 上的观测与点击。
//!
//! 模型**不需要改 Rust 代码**就能驱动界面：往 `crates/apiarist-view/tests/ui/scenarios/`
//! 放一个 JSON，跑
//!
//! ```sh
//! cargo test -p apiarist-view scenario_runner -- --nocapture
//! ```
//!
//! 每步结果与观测写 `target/ui-scenario-report.json`，逐次观测写
//! `target/ui-observations/{label}.json`——这就是「对模型可见」的读界面方式。
//!
//! 步骤词汇表（`op`）：
//!
//! | op | 参数 | 效果 |
//! |---|---|---|
//! | `park` | — | 空闲执行器并重画 |
//! | `click` | `selector` | 点击（未渲染即失败） |
//! | `type_text` | `selector`, `text` | 点击聚焦后逐字键入 |
//! | `press` | `keys` | 合成按键（gpui 语法，如 `"enter"`） |
//! | `emit_ready` | — | 注入内核 Ready 事件 |
//! | `notify` | `method`, `params` | 注入内核通知（`session/update` 等） |
//! | `hold` | `method` | 扣住该方法的应答，等 `release`（流式时序确定性） |
//! | `release` | `method` | 放行被 `hold` 扣住的应答 |
//! | `dump` | `label`, `selectors`? | 状态 + selector 位置落 JSON |
//! | `assert_selector` | `selector`, `present` | selector 存在 / 不存在 |
//! | `assert_inside` | `container`, `selector` | 子盒子完全落在容器内（查裁剪幽灵） |
//! | `assert_rpc` | `method`, `params`? | 假内核收到过该 RPC（给了 `params` 就要求参数含这些键值） |
//! | `assert_no_rpc` | `method` | 假内核**没有**收到过该 RPC（取消不该发请求） |
//! | `assert_state` | `field`, `equals` | 状态字段等于给定值 |
//!
//! `scene` 取值：`rail_only`（空场景）/ `session_two`（两会话 + 预载消息）。
//!
//! 顶层可选 `"replies": { "<RPC 方法>": <返回值> }`：给假内核补一条应答，用来喂只有
//! 拿到数据才渲染的节点（行业 pack 列表、能力清单、待确认项……）。写了它就不必为了
//! 一个视图去改 `Scene`。应答形状照内核真实返回写，别自己发明字段。
//!
//! 顶层可选 `"reply_seqs": { "<RPC 方法>": [<返回值1>, <返回值2>, …] }`：**按调用次序**
//! 应答——第 n 次调用消耗第 n 个值，耗尽回落 `replies`。用来表达「动作前后同一方法
//! 返回不同值」的时序（如作答前后的 `orchestration/status`）。
//!
//! 服务端筛选类方法（`audit/list` 的 `action`、`asset/list` 的 `state`…）无视参数的
//! 假内核验不出「点了筛选、列表没变」。这类用 `"replies_when"`：
//!
//! ```json
//! "replies_when": [
//!   { "method": "audit/list", "when": { "action": "asset" },
//!     "value": { "events": [ { "id": "e1", "action": "asset.archive" } ] } }
//! ]
//! ```
//!
//! `when` 全部命中调用参数才生效，且优先于 `replies`。
//!
//! 不用 serde derive（apiarist-view 无 serde 依赖），手工解析 + 明确报错。
//!
//! 目录模块：`steps.rs` 是 op 词汇表的落地（一步怎么做、怎么算失败），本文件只管
//! 场景解析、跑批与报告（行数门禁下不再往里塞动作实现）。

mod steps;

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use serde_json::{json, Value};

use crate::ui::tests_harness::{Scene, UiHarness};
use steps::run_step;

/// 单个场景文件（手工解析）。
struct Scenario {
    name: String,
    scene: String,
    replies: Vec<(String, Value)>,
    reply_seqs: Vec<(String, Vec<Value>)>,
    replies_when: Vec<(String, Value, Value)>,
    steps: Vec<Value>,
}

fn parse_scenario(v: &Value) -> Result<Scenario, String> {
    let name = v["name"].as_str().unwrap_or("(unnamed)").to_string();
    let scene = v["scene"].as_str().unwrap_or("rail_only").to_string();
    let replies = match &v["replies"] {
        Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Value::Null => Vec::new(),
        _ => return Err("replies 必须是对象".to_string()),
    };
    let reply_seqs = match &v["reply_seqs"] {
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| {
                let vals = v
                    .as_array()
                    .ok_or_else(|| format!("reply_seqs.{k} 必须是数组"))?
                    .clone();
                Ok((k.clone(), vals))
            })
            .collect::<Result<Vec<_>, String>>()?,
        Value::Null => Vec::new(),
        _ => return Err("reply_seqs 必须是对象".to_string()),
    };
    let replies_when = match &v["replies_when"] {
        Value::Array(arr) => arr
            .iter()
            .map(|r| {
                let method = r["method"].as_str().ok_or("replies_when 项缺 method")?;
                let when = r["when"].as_object().ok_or("replies_when 项缺 when 对象")?;
                let value = r["value"].clone();
                Ok((
                    method.to_string(),
                    Value::Object(serde_json::Map::from_iter(when.clone())),
                    value,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?,
        Value::Null => Vec::new(),
        _ => return Err("replies_when 必须是数组".to_string()),
    };
    let steps = v["steps"].as_array().cloned().ok_or("steps 必须是数组")?;
    Ok(Scenario {
        name,
        scene,
        replies,
        reply_seqs,
        replies_when,
        steps,
    })
}

fn open_scene(sc: &Scenario) -> Scene {
    let mut scene = match sc.scene.as_str() {
        "session_two" => Scene::session_two(),
        _ => Scene::new(),
    };
    for (method, value) in &sc.replies {
        scene = scene.reply(method, value.clone());
    }
    for (method, values) in &sc.reply_seqs {
        scene = scene.reply_seq(method, values.clone());
    }
    for (method, when, value) in &sc.replies_when {
        scene = scene.reply_when(method, when.clone(), value.clone());
    }
    scene
}

fn run_scenario(cx: &mut TestAppContext, sc: &Scenario) -> Vec<Value> {
    let mut h = UiHarness::open(cx, open_scene(sc));
    h.redraw();
    let mut results = Vec::new();
    for step in &sc.steps {
        let op = step["op"].as_str().unwrap_or("?").to_string();
        let outcome = run_step(&mut h, step);
        let (ok, error, observation) = match outcome {
            Ok(obs) => (true, Value::Null, obs),
            Err(e) => (false, json!(e), None),
        };
        results.push(json!({
            "op": op, "args": step, "ok": ok, "error": error, "observation": observation,
        }));
        if !ok {
            break; // 后面的步骤建立在前面之上，失败即停。
        }
    }
    results
}

/// 场景入口：跑完 `tests/ui/scenarios/*.json`，报告落盘；任何一步失败即测试失败。
#[gpui::test]
fn scenario_runner(cx: &mut TestAppContext) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ui/scenarios");
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("场景目录 {} 读不了：{e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "没有任何场景文件：{}", dir.display());

    let mut report = Vec::new();
    let mut failures = Vec::new();
    for path in &entries {
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("场景 {} 读不了：{e}", path.display()));
        let file: Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("场景 {} 不是合法 JSON：{e}", path.display()));
        let sc =
            parse_scenario(&file).unwrap_or_else(|e| panic!("场景 {} 非法：{e}", path.display()));
        let results = run_scenario(cx, &sc);
        let bad = results.iter().any(|r| r["ok"] != true);
        if bad {
            failures.push((path.display().to_string(), results.clone()));
        }
        report.push(json!({
            "file": path.file_name().unwrap_or_default(),
            "name": sc.name,
            "steps": results,
        }));
    }

    let report_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-scenario-report.json");
    std::fs::write(
        &report_path,
        serde_json::to_string_pretty(&report).expect("报告可序列化"),
    )
    .expect("报告可写");

    if !failures.is_empty() {
        let brief: Vec<String> = failures
            .iter()
            .map(|(file, steps)| {
                let bad = steps.iter().find(|r| r["ok"] != true);
                let op = bad.as_ref().and_then(|r| r["op"].as_str()).unwrap_or("?");
                let sel = bad
                    .as_ref()
                    .and_then(|r| r["args"]["selector"].as_str())
                    .unwrap_or("");
                let err = bad
                    .as_ref()
                    .and_then(|r| r["error"].as_str())
                    .unwrap_or("未知");
                format!("{file} 第 {op} 步（{sel}）失败：{err}")
            })
            .collect();
        panic!(
            "{} 个场景失败：\n{}\n（全量见 {}）",
            failures.len(),
            brief.join("\n"),
            report_path.display()
        );
    }
}
