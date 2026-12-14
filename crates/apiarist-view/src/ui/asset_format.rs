//! 资产清单的展示文案纯函数：字节数格式化与资产状态中文标签。
//!
//! 数据来自内核 `asset/list` 的 `AssetRow`（`apiarist-core/src/state/types_core.rs:233-252`，
//! JSON 为 snake_case）：`size` 是字节数，`state` 取 `scratch | artifact | archived | deleted`
//! （见 `apiarist-core/src/state/assets_lifecycle.rs:124-176`）。

/// 字节数 → 人类可读：B / KB / MB / GB；KB 及以上保留 1 位小数。
pub(crate) fn fmt_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = bytes as f64;
    let mut i = 0usize;
    while v >= 1024.0 && i + 1 < UNITS.len() {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        return format!("{} {}", bytes, UNITS[0]);
    }
    format!("{:.1} {}", v, UNITS[i])
}

/// 资产状态 → 中文标签；未知状态原样返回，便于暴露内核将来新增的状态。
pub(crate) fn asset_state_label(state: &str) -> String {
    match state {
        "all" => "全部",
        "scratch" => "临时",
        "artifact" => "成果",
        "archived" => "已归档",
        "deleted" => "已删除",
        other => return other.to_string(),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_size_units() {
        assert_eq!(fmt_size(0), "0 B");
        assert_eq!(fmt_size(999), "999 B");
        assert_eq!(fmt_size(1024), "1.0 KB");
        assert_eq!(fmt_size(1536), "1.5 KB");
        assert_eq!(fmt_size(1048576), "1.0 MB");
        assert_eq!(fmt_size(5_u64 * 1024 * 1024 * 1024), "5.0 GB");
    }

    #[test]
    fn asset_state_label_maps_known_states() {
        assert_eq!(asset_state_label("all"), "全部");
        assert_eq!(asset_state_label("scratch"), "临时");
        assert_eq!(asset_state_label("artifact"), "成果");
        assert_eq!(asset_state_label("archived"), "已归档");
        assert_eq!(asset_state_label("deleted"), "已删除");
    }

    #[test]
    fn asset_state_label_passes_through_unknown() {
        assert_eq!(asset_state_label("pinned"), "pinned");
        assert_eq!(asset_state_label(""), "");
    }
}
