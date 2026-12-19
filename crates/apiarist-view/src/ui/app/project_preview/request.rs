use apiarist_core::project_preview::Preview;
use std::collections::HashSet;

/// 发送给内核的来源/历史快照声明：内容摘要与提交说明必须仍与当前磁盘一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileClaim {
    pub(crate) index: usize,
    pub(crate) path: String,
    pub(crate) digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HistoryClaim {
    pub(crate) index: usize,
    pub(crate) commit: String,
    pub(crate) subject: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreviewRequest {
    pub(crate) root: String,
    pub(crate) files: Vec<FileClaim>,
    pub(crate) history: Vec<HistoryClaim>,
}

pub(super) fn build_request(
    preview: &Preview,
    files: &HashSet<usize>,
    history: &HashSet<usize>,
) -> Option<PreviewRequest> {
    let root = preview.root().to_str()?.to_owned();
    let mut file_ids: Vec<usize> = files.iter().copied().collect();
    file_ids.sort_unstable();
    let mut file_claims = Vec::with_capacity(file_ids.len());
    for index in file_ids {
        let source = preview.sources().get(index)?;
        file_claims.push(FileClaim {
            index: index + 1,
            path: source.path.clone(),
            digest: source.digest().to_owned(),
        });
    }
    let mut history_ids: Vec<usize> = history.iter().copied().collect();
    history_ids.sort_unstable();
    let mut history_claims = Vec::with_capacity(history_ids.len());
    for index in history_ids {
        let item = preview.history().get(index)?;
        history_claims.push(HistoryClaim {
            index: index + 1,
            commit: item.commit.clone(),
            subject: item.subject.clone(),
        });
    }
    Some(PreviewRequest {
        root,
        files: file_claims,
        history: history_claims,
    })
}
