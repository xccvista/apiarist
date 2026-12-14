//! 知识：来源与卡片链接。

use crate::state::KnSourceRow;

/// 知识对象深链：`apiarist://knowledge/<project>/<spec>/snapshot/<snapshot>[#card-<card>]`。
///
/// 链接由既有 id 确定性拼接，不新增表：同一对象每次得到同一链接，
/// 不同对象（快照 / 知识卡）得到不同链接。
pub fn snapshot_link(project_id: &str, spec_id: &str, snapshot_id: &str) -> String {
    format!("apiarist://knowledge/{project_id}/{spec_id}/snapshot/{snapshot_id}")
}

pub fn card_link(project_id: &str, spec_id: &str, snapshot_id: &str, card_id: &str) -> String {
    format!(
        "{}#card-{card_id}",
        snapshot_link(project_id, spec_id, snapshot_id)
    )
}

/// 源文档写意图的仲裁键：优先用文档路径，否则用项目内稳定标识。
pub fn source_intent_path(source: &KnSourceRow) -> String {
    source.path.clone().unwrap_or_else(|| {
        format!(
            "knowledge://{}/{}/{}",
            source.project_id, source.spec_id, source.id
        )
    })
}
