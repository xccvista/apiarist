//! 交付链：链路分段定义。

/// 8 段定义（顺序即界面顺序）。
pub const SEGMENTS: &[(&str, &str)] = &[
    ("intent", "意图 INTENT"),
    ("plan", "计划 PLAN"),
    ("execute", "执行 EXECUTE"),
    ("evidence", "客观证据 EVIDENCE"),
    ("govern", "授权 GOVERN"),
    ("change", "改动 CHANGE"),
    ("asset", "资产 ASSET"),
    ("trace", "追溯 TRACE"),
];
