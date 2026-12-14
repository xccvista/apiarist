//! 文档区侧栏（#91）：正文右侧的信息卡。
//!
//! 对应原型 `dv-side`（`docs/design/apiarist-ui-prototype.html:4626`）的六张卡：
//! 标签 / 修改信息 / 来源会话 / 变动分析 / 什么时候可以删除 / 引用信号。
//! 数据只来自两处：`asset/list` 的资产行与 `asset/get` 的 `detail`。
//! **视图不编造值**——缺字段记「—」，详情还没回来就写「详情未加载」，
//! 资产行都没有时整块不画（宁可不画，也不摆一排「—」冒充事实）。
//!
//! 按职责拆分：`fields` 只管取值口径，`cards` 只管六张卡的内容，`pane` 管 tab 状态与渲染。

mod cards;
mod fields;
mod pane;
#[cfg(test)]
mod tests;

use chrono::{DateTime, Utc};
use serde_json::Value;

use cards::{changes_card, purge_card, refs_card, revision_card, source_card, tags_card};

/// 侧栏每类列表最多列几条：侧栏只有 280px 宽，全列会把正文挤没。
const DOC_SIDE_MAX_ITEMS: usize = 5;
/// 内容指纹只展示前几位：完整十六进制在侧栏里必然折行。
const DOC_SIDE_HASH_PREFIX: usize = 12;
/// 内核没给、或给了空值时的占位（D7：缺数据显示「—」，不留白、不编）。
const DASH: &str = "—";
/// 详情（`asset/get`）还在路上时的占位：与「内核说没有」是两件事，不能混写。
const DETAIL_PENDING: &str = "详情未加载";

/// 侧栏里的一张卡：标题 + 若干「标签 / 值」行。
pub(crate) struct DocCard {
    pub(crate) title: &'static str,
    pub(crate) rows: Vec<(String, String)>,
}

/// 把资产行（`asset/list`）与详情（`asset/get` 应答里的 `detail`）切成侧栏的信息卡。
///
/// `row` 为 `None`（这份文档对应的资产不在已加载列表里）时返回空列表：
/// 此刻侧栏没有任何可写的事实，调用方据空列表整块不画。
pub(crate) fn doc_side_cards(
    row: Option<&Value>,
    detail: Option<&Value>,
    now_utc: DateTime<Utc>,
) -> Vec<DocCard> {
    let Some(row) = row else {
        return Vec::new();
    };
    vec![
        tags_card(row),
        revision_card(row, now_utc),
        source_card(row),
        changes_card(detail, now_utc),
        purge_card(row, detail),
        refs_card(row, detail),
    ]
}
