//! assets：资产详情结构。

use crate::state::{AssetEventRow, AssetRefRow, AssetRow};

use serde::Serialize;

/// 资产详情：账本 + 引用信号 + 时间线（「是什么 / 从哪来 / 改过什么 / 何时能删」）。
#[derive(Debug, Clone, Serialize)]
pub struct AssetDetail {
    pub asset: AssetRow,
    pub refs: Vec<AssetRefRow>,
    pub events: Vec<AssetEventRow>,
    pub delete_condition: String,
}
