//! 改动账本的纯投影（#84）：按目录聚合改动与目录级裁定状态。

use serde_json::Value;

/// 按目录聚合 changeset/list 回执中的改动，保持目录首次出现顺序。
/// 目录内文件保持输入顺序，缺 `dir` 的改动归入空字符串目录。
pub(crate) fn group_changes_by_dir(changes: &[Value]) -> Vec<(String, Vec<&Value>)> {
    let mut out: Vec<(String, Vec<&Value>)> = Vec::new();
    for c in changes {
        let dir = c.get("dir").and_then(Value::as_str).unwrap_or("");
        match out.iter_mut().find(|(d, _)| d.as_str() == dir) {
            Some((_, items)) => items.push(c),
            None => out.push((dir.to_string(), vec![c])),
        }
    }
    out
}

/// 读取 changeset/summary 回执中的目录裁定状态。
/// 仅识别 `approved` 与 `rejected`，其余情况一律返回 `pending`。
pub(crate) fn dir_review_state(dirs: &[Value], dir: &str) -> &'static str {
    let state = dirs
        .iter()
        .find(|d| d.get("dir").and_then(Value::as_str) == Some(dir))
        .and_then(|d| d.get("state"))
        .and_then(Value::as_str)
        .unwrap_or("pending");
    match state {
        "approved" => "approved",
        "rejected" => "rejected",
        _ => "pending",
    }
}

#[cfg(test)]
mod tests {
    use super::{dir_review_state, group_changes_by_dir};
    use serde_json::json;

    #[test]
    fn groups_keep_first_seen_dir_order() {
        let changes = vec![
            json!({"dir": "/b", "path": "a"}),
            json!({"dir": "/a", "path": "x"}),
            json!({"dir": "/b", "path": "c"}),
        ];
        let groups = group_changes_by_dir(&changes);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "/b");
        assert_eq!(groups[1].0, "/a");
        assert_eq!(groups[0].1.len(), 2);
        assert_eq!(
            groups[0].1[0].get("path").and_then(|v| v.as_str()),
            Some("a")
        );
        assert_eq!(
            groups[0].1[1].get("path").and_then(|v| v.as_str()),
            Some("c")
        );
    }

    #[test]
    fn empty_changes_yield_no_groups() {
        assert!(group_changes_by_dir(&[]).is_empty());
    }

    #[test]
    fn dir_state_reads_approved_rejected_and_pending() {
        let dirs = vec![
            json!({"dir": "/a", "state": "approved"}),
            json!({"dir": "/b", "state": "rejected"}),
            json!({"dir": "/c", "state": "pending"}),
        ];
        assert_eq!(dir_review_state(&dirs, "/a"), "approved");
        assert_eq!(dir_review_state(&dirs, "/b"), "rejected");
        assert_eq!(dir_review_state(&dirs, "/c"), "pending");
    }

    #[test]
    fn unknown_or_missing_state_falls_back_to_pending() {
        let dirs = vec![json!({"dir": "/d"})];
        assert_eq!(dir_review_state(&[], "/zzz"), "pending");
        assert_eq!(dir_review_state(&dirs, "/d"), "pending");
    }
}
