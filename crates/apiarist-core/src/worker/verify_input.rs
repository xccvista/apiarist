//! 核对输入渲染：产物段与落盘清单如何进入语义核对提示。
//!
//! **为什么 `delivered_files` 要单独渲染**：完整清单（每文件 1500 字符正文）很容易
//! 超过 8K，而旧实现对整个产物做 8000 字符 `truncate`——清单排序是「已跟踪 M 在前、
//! 未跟踪 ?? 在后」（`worktree::changed_files`），截断点必然落在尾部的新建文件上：
//! 核对器永远看不到新建文件，于是确定性误判「新文件未落盘」（2026-12-10 批次 6 实测，
//! D3 两任务同因被判 failed，交付与五门禁全绿的预验证零差异）。
//!
//! 修复契约：**存在性清单永不截断**（文件名 + 状态全量列出，这是「文件真的写了吗」
//! 的客观证据），正文摘录仍受预算约束——超预算文件只列名字，并明示未展示，
//! 不让核对器把「没贴正文」误读成「文件不存在」。
//! 其余产物（model_output 等）维持原有单产物摘录上限，那是 2026-12-08 的既有裁定。

use serde_json::Value;

use crate::state::TaskRow;

use super::parse::truncate;

/// 核对时附上的产物正文摘录上限（每个产物）与产物个数上限。
const VERIFY_ARTIFACT_EXCERPT: usize = 8_000;
const VERIFY_ARTIFACT_LIMIT: usize = 3;

/// 单个 `delivered_files` 产物内正文摘录的总预算（字符）；名字清单不受此预算。
/// 与 `VERIFY_ARTIFACT_EXCERPT` 同量级：清单产物的总体 footprint 不比旧形态膨胀多少。
const FILE_HEAD_BUDGET: usize = 8_000;

/// 任务产物渲染成核对器可读的文本段（至多 `VERIFY_ARTIFACT_LIMIT` 个）。
pub(super) fn verify_artifacts(task: &TaskRow) -> String {
    let Some(arr) = task.artifacts.as_ref().and_then(|v| v.as_array()) else {
        return "[]".into();
    };
    if arr.is_empty() {
        return "[]".into();
    }
    arr.iter()
        .take(VERIFY_ARTIFACT_LIMIT)
        .map(render_artifact)
        .collect::<Vec<_>>()
        .join("\n---\n")
}

fn render_artifact(a: &Value) -> String {
    if a.get("kind").and_then(Value::as_str) == Some("delivered_files") {
        if let Some(files) = a.get("files").and_then(Value::as_array) {
            return render_delivered_files(files);
        }
    }
    truncate(&a.to_string(), VERIFY_ARTIFACT_EXCERPT)
}

/// 落盘清单的紧凑渲染：全量名字 + 状态，正文按预算摘录。
///
/// 两种来源形态共用：worktree 隔离走 `changed_files`（`status` M/??），
/// 交付目录扫描走 `delivered_files`（`bytes`，无 `status`）。
fn render_delivered_files(files: &[Value]) -> String {
    let mut out = format!(
        "delivered_files（共 {} 个文件；M=修改 ??=新建；全量清单，未截断）：\n",
        files.len()
    );
    for f in files {
        let name = file_name(f);
        match f.get("status").and_then(Value::as_str) {
            Some(s) => out.push_str(&format!("- {name} [{s}]\n")),
            None => out.push_str(&format!(
                "- {name}（{} 字节）\n",
                f.get("bytes").and_then(Value::as_i64).unwrap_or_default()
            )),
        }
    }
    let mut budget = FILE_HEAD_BUDGET;
    let mut heads = String::new();
    let mut omitted = 0usize;
    for f in files {
        let head = f.get("head").and_then(Value::as_str).unwrap_or("");
        if head.is_empty() {
            continue;
        }
        if budget == 0 {
            omitted += 1;
            continue;
        }
        let take: String = head.chars().take(budget).collect();
        budget = budget.saturating_sub(take.chars().count());
        heads.push_str(&format!("--- {} 正文开头 ---\n{take}\n", file_name(f)));
    }
    if !heads.is_empty() {
        out.push_str("\n正文摘录（预算内）：\n");
        out.push_str(&heads);
    }
    if omitted > 0 {
        out.push_str(&format!(
            "\n（其余 {omitted} 个文件正文未展示，文件是否落盘以上面清单为准）\n"
        ));
    }
    out
}

fn file_name(f: &Value) -> &str {
    f.get("name").and_then(Value::as_str).unwrap_or("(无名)")
}
