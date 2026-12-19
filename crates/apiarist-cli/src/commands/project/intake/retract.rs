//! CLI 撤回待复核历史：经内核列出待复核，再按编号撤回；未选择不写入。
//!
//! 撤回只把记录移出待复核并保留审计行，不删除提交信息，也不影响已发布版本。

use anyhow::{anyhow, ensure, Result};
use apiarist_core::client::Client;
use serde_json::{json, Value};

use super::{non_empty, prompt};

pub(super) async fn run(project: Option<String>) -> Result<()> {
    let mut params = json!({});
    if let Some(id) = non_empty(project.as_deref()) {
        params["projectId"] = json!(id);
    }
    let mut client = Client::connect().await?;
    let status = client
        .call("project/intake/status", params.clone(), |_| {})
        .await?;
    let items = status["pendingHistory"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if items.is_empty() {
        println!("暂无待复核历史");
        return Ok(());
    }
    println!("{:<4} {:<12} 说明", "编号", "提交");
    for (index, item) in items.iter().enumerate() {
        let commit = item["commit"].as_str().unwrap_or("");
        let short: String = commit.chars().take(10).collect();
        println!(
            "{:<4} {short:<12} {}",
            index + 1,
            item["subject"].as_str().unwrap_or("")
        );
    }
    let ids = parse_ids(
        &prompt("输入要撤回的编号（如 1 2），回车取消：")?,
        items.len(),
    )?;
    let selected = selected_ids(&items, &ids)?;
    if selected.is_empty() {
        println!("已取消，未撤回任何记录");
        return Ok(());
    }
    params["ids"] = json!(selected);
    let out = client
        .call("project/intake/retract", params, |_| {})
        .await?;
    let done = out["retracted"].as_array().map_or(0, Vec::len);
    let left = out["pendingHistory"].as_array().map_or(0, Vec::len);
    if done == 0 {
        println!("所选记录已在此前撤回（记录保留作审计），仍有 {left} 条待复核");
    } else {
        println!("已撤回 {done} 条待复核历史（记录保留作审计），仍有 {left} 条待复核");
    }
    Ok(())
}

/// 把用户输入的序号映射为快照里的记录编号：按快照的 `id` 字段取值，不按序号拼装；
/// 空输入返回空列表（表示取消，不写入）。
fn selected_ids(items: &[Value], ids: &[usize]) -> Result<Vec<String>> {
    let mut selected = Vec::with_capacity(ids.len());
    for &id in ids {
        let item = items
            .get(id - 1)
            .ok_or_else(|| anyhow!("待复核编号无效：{id}"))?;
        let entry = item["id"]
            .as_str()
            .filter(|text| !text.is_empty())
            .ok_or_else(|| anyhow!("待复核记录缺少编号"))?;
        selected.push(entry.to_owned());
    }
    Ok(selected)
}

fn parse_ids(input: &str, max: usize) -> Result<Vec<usize>> {
    let mut ids = Vec::new();
    for token in input.split_whitespace() {
        let id: usize = token
            .parse()
            .map_err(|_| anyhow!("无效待复核编号：{token}"))?;
        ensure!(
            (1..=max).contains(&id),
            "待复核编号超出范围：{id}（可选 1–{max}）"
        );
        ensure!(!ids.contains(&id), "重复待复核编号：{id}");
        ids.push(id);
    }
    ids.sort_unstable();
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::{parse_ids, selected_ids};
    use serde_json::json;

    #[test]
    fn parse_ids_sorts_and_rejects_out_of_range_and_duplicates() {
        assert_eq!(parse_ids("2 1", 2).unwrap(), vec![1, 2]);
        assert!(parse_ids("", 2).unwrap().is_empty());
        assert!(parse_ids("3", 2)
            .unwrap_err()
            .to_string()
            .contains("超出范围"));
        assert!(parse_ids("0", 2)
            .unwrap_err()
            .to_string()
            .contains("超出范围"));
        assert!(parse_ids("1 1", 2)
            .unwrap_err()
            .to_string()
            .contains("重复待复核编号"));
        assert!(parse_ids("x", 2)
            .unwrap_err()
            .to_string()
            .contains("无效待复核编号"));
    }

    #[test]
    fn selected_ids_maps_ordinals_to_snapshot_ids() {
        let items = vec![
            json!({"id": "h-2", "commit": "aaaa"}),
            json!({"id": "h-1", "commit": "bbbb"}),
        ];
        assert_eq!(
            selected_ids(&items, &[1, 2]).unwrap(),
            vec!["h-2".to_string(), "h-1".to_string()],
            "ordinals pick the snapshot's own ids rather than being rebuilt from the index"
        );
    }

    #[test]
    fn selected_ids_treats_empty_selection_as_cancel() {
        let items = vec![json!({"id": "h-2"})];
        assert!(selected_ids(&items, &[]).unwrap().is_empty());
    }

    #[test]
    fn selected_ids_rejects_an_ordinal_beyond_the_snapshot() {
        let items = vec![json!({"id": "h-2"})];
        let err = selected_ids(&items, &[2]).unwrap_err().to_string();
        assert!(err.contains("待复核编号无效：2"), "{err}");
    }

    #[test]
    fn selected_ids_rejects_a_snapshot_entry_without_id() {
        let items = vec![json!({"commit": "aaaa"})];
        let err = selected_ids(&items, &[1]).unwrap_err().to_string();
        assert!(err.contains("待复核记录缺少编号"), "{err}");
    }
}
