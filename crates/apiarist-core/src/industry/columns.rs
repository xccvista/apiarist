//! industry：columns。声明组的列语义与展示渲染。
//!
//! 为什么要有这一层：`lifecycle` / `flows` / `gates` 这类声明是**有列语义的数组**——
//! `["变更评审", "需求变更时", ["影响面分析", "回滚方案"], "评审结论"]` 分别是
//! 作业 / 节奏 / 步骤 / 产出。扁平拼接会把列语义抹平：真机跑 radiance 时模型就把
//! 「回滚方案」读成了产物。列标签是解药，而标签只能有一处定义。
//!
//! 本模块就是那份唯一定义，四处共用：`contract()` 告诉包作者每组要写几列、
//! `validate()` 拦住列数写错的包、注入给模型的 system 文案、以及行业包详情页的渲染。

use serde_json::Value;

/// 有固定列语义的声明组：组名 → 列标签（按位置对应声明项数组的各列）。
///
/// 列定义抄自 `docs/design/apiarist-ui-prototype.html` 的 14 组 fields 声明，并与
/// `approve_toolgen` 生成的 `[工具, 检查, 时机, 裁定]` 对齐。
///
/// 未列出的组（`entities` / `evidence` / `checkers` / `sources` 等）没有固定列语义：
/// 保持扁平展示，也不参与列数校验。
pub const COLUMN_GROUPS: [(&str, &[&str]); 3] = [
    ("lifecycle", &["阶段", "产出", "进入条件"]),
    ("flows", &["作业", "节奏", "步骤", "产出"]),
    ("gates", &["条件", "处置"]),
];

/// 某组的列标签；没有固定列语义的组返回空切片。
pub fn columns_of(group: &str) -> &'static [&'static str] {
    COLUMN_GROUPS
        .iter()
        .find(|(g, _)| *g == group)
        .map_or(&[][..], |(_, cols)| *cols)
}

/// 一条声明项 → 一行展示文本。
///
/// 有固定列语义的组按列贴标签（`作业（节奏：…；步骤：…；产出：…）`），其余形状按
/// ` · ` 扁平拼接。整项没有任何非空内容时返回空串，调用方据此跳过。
pub fn join_decl_item(item: &Value, group: &str) -> String {
    let cells = match item {
        Value::Array(a) => a,
        _ => return join_flat(item),
    };
    let cols = columns_of(group);
    if cols.is_empty() {
        return join_flat(item);
    }
    let mut head = String::new();
    let mut labeled = Vec::new();
    for (i, label) in cols.iter().enumerate() {
        let Some(text) = cell_text(cells.get(i)) else {
            continue;
        };
        if i == 0 {
            head = text;
        } else {
            labeled.push(format!("{label}：{text}"));
        }
    }
    if labeled.is_empty() {
        return head;
    }
    format!("{head}（{}）", labeled.join("；"))
}

/// 扁平拼接：字符串原样、数组展开到叶子、其余按 JSON 原样。
fn join_flat(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        _ => {
            let mut buf = Vec::new();
            collect_strs(v, &mut buf);
            if buf.is_empty() {
                v.to_string()
            } else {
                buf.join(" · ")
            }
        }
    }
}

/// 一列的文本；嵌套数组展开到叶子（`["影响面分析", "回滚方案"]` 这类步骤列）。
fn cell_text(v: Option<&Value>) -> Option<String> {
    let mut buf = Vec::new();
    collect_strs(v?, &mut buf);
    (!buf.is_empty()).then(|| buf.join(" · "))
}

/// 收集任意 JSON 里的非空字符串叶子。JSON 解析本身限深，递归安全。
fn collect_strs(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            let t = s.trim();
            if !t.is_empty() {
                out.push(t.to_string());
            }
        }
        Value::Array(items) => items.iter().for_each(|i| collect_strs(i, out)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 列标签必须在：扁平拼接会让模型把「回滚方案」读成产物（真机实测到的错位）。
    #[test]
    fn labels_carry_column_semantics() {
        let item = json!([
            "变更评审",
            "需求变更时",
            ["影响面分析", "回滚方案"],
            "评审结论"
        ]);
        assert_eq!(
            join_decl_item(&item, "flows"),
            "变更评审（节奏：需求变更时；步骤：影响面分析 · 回滚方案；产出：评审结论）"
        );
        assert_eq!(
            join_decl_item(&json!(["测试通过", "阻断"]), "gates"),
            "测试通过（处置：阻断）"
        );
    }

    /// 没有固定列语义的组保持扁平，不能被硬套标签。
    #[test]
    fn groups_without_columns_stay_flat() {
        assert_eq!(
            join_decl_item(&json!(["测试", "exit=0", "机器"]), "evidence"),
            "测试 · exit=0 · 机器"
        );
        assert_eq!(join_decl_item(&json!("立项"), "lifecycle"), "立项");
        assert!(columns_of("checkers").is_empty());
    }

    #[test]
    fn empty_items_render_as_empty() {
        assert_eq!(join_decl_item(&json!([]), "flows"), "");
        assert_eq!(join_decl_item(&json!(["", ""]), "gates"), "");
    }
}
