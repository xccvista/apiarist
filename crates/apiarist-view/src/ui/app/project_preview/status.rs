//! 预览面板状态行：补充提示优先，否则按阶段给文案与颜色。

use super::PreviewPhase;
use crate::ui::*;

impl ApiaristView {
    pub(super) fn preview_status(&self) -> Option<(String, u32)> {
        if !self.preview.flow.hint.is_empty() {
            return Some((self.preview.flow.hint.clone(), WARN));
        }
        match &self.preview.flow.phase {
            PreviewPhase::Idle => None,
            PreviewPhase::Analyzing => Some(("正在只读分析…".to_string(), MUTED)),
            PreviewPhase::Ready { preview, .. } => Some((
                format!(
                    "已分析 {} 个当前文件{}；勾选后复核、仅保留历史或保存并发布，未勾选的不会采纳。",
                    preview.sources().len(),
                    if preview.history().is_empty() {
                        String::new()
                    } else {
                        format!("与 {} 条历史", preview.history().len())
                    }
                ),
                MUTED,
            )),
            PreviewPhase::Rechecking => Some(("正在复核所选来源…".to_string(), MUTED)),
            PreviewPhase::Rechecked { paths } => Some((
                format!("复核一致：{}（未验证内容正确性）", paths.join("、")),
                OK,
            )),
            PreviewPhase::Retaining => Some(("正在保留所选历史为待复核…".to_string(), MUTED)),
            PreviewPhase::Publishing => Some(("正在保存当前资料并发布…".to_string(), MUTED)),
            PreviewPhase::Retained { count } => Some((
                format!("已保留 {count} 条历史为待复核（不会作为执行依据）。"),
                OK,
            )),
            PreviewPhase::Published { release, changed } => Some((
                if *changed {
                    format!("已保存当前资料并发布版本 {release}。")
                } else {
                    format!("当前资料未变化，沿用版本 {release}。")
                },
                OK,
            )),
            PreviewPhase::Skipped => Some(("已跳过，预览已丢弃。".to_string(), MUTED)),
            PreviewPhase::Failed { message } => Some((message.clone(), WARN)),
        }
    }
}
