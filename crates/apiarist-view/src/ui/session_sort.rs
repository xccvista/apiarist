//! 会话列排序（原型 2848–2849 的 `sorters` 与 `S.sessSort`）。
//!
//! 排序只作用在**阶段分组内部**：分组顺序始终由阶段决定（待确认 → 进行中 → 空闲），
//! 这与原型 2850 的 `groups` 口径一致。

use crate::ui::SessionItem;

/// 会话列排序档：与原型下拉的三档一一对应。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SessionSort {
    /// 最近活跃（默认）：内核 `session/list` 已按 `updated_at` 倒序返回。
    #[default]
    Active,
    Name,
    Assets,
}

impl SessionSort {
    pub(crate) const ALL: [SessionSort; 3] =
        [SessionSort::Active, SessionSort::Name, SessionSort::Assets];

    pub(crate) fn label(self) -> &'static str {
        match self {
            SessionSort::Active => "最近活跃",
            SessionSort::Name => "名称",
            SessionSort::Assets => "资产量",
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            SessionSort::Active => "active",
            SessionSort::Name => "name",
            SessionSort::Assets => "assets",
        }
    }

    /// 落盘与读回都用 key。空串或未知值一律回落到默认档，不因脏数据改变视图口径。
    pub(crate) fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|s| s.key() == key)
            .unwrap_or_default()
    }
}

/// 组内排序：只重排传入的引用切片，不动元素本身。
///
/// 「最近活跃」刻意是**空操作**——内核已按更新时间倒序返回，视图再排一次只会把
/// 同一时间戳的会话排乱（`sort_by` 稳定，但键相同时的顺序仍取决于输入顺序）。
/// 名称档没有中文排序依赖（不为此引依赖），按小写英文 + Unicode 序比较，如实呈现。
/// 资产量档同数量时按名称收敛，保证多次渲染顺序一致。
pub(crate) fn apply_session_sort(list: &mut [&SessionItem], sort: SessionSort) {
    match sort {
        SessionSort::Active => {}
        SessionSort::Name => list.sort_by_key(|s| s.name.to_lowercase()),
        SessionSort::Assets => list.sort_by(|a, b| {
            b.asset_count
                .cmp(&a.asset_count)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
    }
}
