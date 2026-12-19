//! 一次性预览状态机：ticket 防迟到回包，Ready 之外不保留预览对象。

use apiarist_core::project_preview::{Preview, Source};

use super::request::{build_request, PreviewRequest};

/// 预览阶段。预览对象只在 `Ready` 里存在，复核、跳过、保留或发布即消耗/丢弃。
pub(crate) enum PreviewPhase {
    /// 尚未开始，或已切走项目/离开页面。
    Idle,
    /// 后台正在做只读分析。
    Analyzing,
    /// 分析完成：结果与勾选的来源/历史下标（0 起）。
    Ready {
        preview: Preview,
        selected: std::collections::HashSet<usize>,
        selected_history: std::collections::HashSet<usize>,
    },
    /// 已把选中的来源交给后台复核，预览已消耗。
    Rechecking,
    /// 复核一致，仅保留路径用于展示。
    Rechecked { paths: Vec<String> },
    /// 正在请求内核保留所选历史为待复核。
    Retaining,
    /// 正在请求内核保存当前资料并发布。
    Publishing,
    /// 历史保留完成。
    Retained { count: usize },
    /// 当前资料发布完成。
    Published { release: String, changed: bool },
    /// 用户跳过或取消：预览与授权作废。
    Skipped,
    /// 输入校验、分析、复核或提交失败；当前预览不可再用，需重新分析。
    Failed { message: String },
}

/// 一次性预览的状态机：`ticket` 是防迟到回包的操作代号。
pub(crate) struct PreviewFlow {
    ticket: u64,
    pub(crate) phase: PreviewPhase,
    /// 当前阶段给用户看的补充提示（如「请至少勾选一项」），进入下一阶段即清空。
    pub(crate) hint: String,
}

impl PreviewFlow {
    pub(crate) fn new() -> Self {
        Self {
            ticket: 0,
            phase: PreviewPhase::Idle,
            hint: String::new(),
        }
    }

    pub(crate) fn ticket(&self) -> u64 {
        self.ticket
    }

    pub(crate) fn accepts(&self, ticket: u64) -> bool {
        self.ticket == ticket
    }

    /// 开始一次新分析：旧预览与在途回包一并作废。
    pub(crate) fn begin(&mut self) {
        self.ticket += 1;
        self.hint.clear();
        self.phase = PreviewPhase::Analyzing;
    }

    /// 回到空闲并作废在途回包（切换项目、离开页面）。
    pub(crate) fn reset(&mut self) {
        self.ticket += 1;
        self.hint.clear();
        self.phase = PreviewPhase::Idle;
    }

    /// 跳过或取消：丢弃预览与授权，在途回包作废。
    pub(crate) fn skip(&mut self) {
        self.ticket += 1;
        self.hint.clear();
        self.phase = PreviewPhase::Skipped;
    }

    /// 输入校验失败等错误：结束当前预览，需重新分析。
    pub(crate) fn fail(&mut self, message: impl Into<String>) {
        self.ticket += 1;
        self.hint.clear();
        self.phase = PreviewPhase::Failed {
            message: message.into(),
        };
    }

    /// 应用一次分析结果；代号过期则忽略并返回 false。
    pub(crate) fn apply_analyzed(&mut self, ticket: u64, result: Result<Preview, String>) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.hint.clear();
        self.phase = match result {
            Ok(preview) => {
                let selected = (0..preview.sources().len()).collect();
                PreviewPhase::Ready {
                    preview,
                    selected,
                    selected_history: std::collections::HashSet::new(),
                }
            }
            Err(message) => PreviewPhase::Failed {
                message: format!("分析失败：{message}"),
            },
        };
        true
    }

    /// 切换某项当前文件的勾选状态；只有 Ready 阶段有效。
    pub(crate) fn toggle(&mut self, index: usize) {
        if let PreviewPhase::Ready {
            preview, selected, ..
        } = &mut self.phase
        {
            if index >= preview.sources().len() {
                return;
            }
            self.hint.clear();
            if !selected.remove(&index) {
                selected.insert(index);
            }
        }
    }

    /// 切换某项 Git 历史的勾选状态；默认不勾选，需明确选择才保留。
    pub(crate) fn toggle_history(&mut self, index: usize) {
        if let PreviewPhase::Ready {
            preview,
            selected_history,
            ..
        } = &mut self.phase
        {
            if index >= preview.history().len() {
                return;
            }
            self.hint.clear();
            if !selected_history.remove(&index) {
                selected_history.insert(index);
            }
        }
    }

    pub(crate) fn selection_empty(&self) -> bool {
        matches!(&self.phase, PreviewPhase::Ready { selected, .. } if selected.is_empty())
    }

    pub(crate) fn history_selection_empty(&self) -> bool {
        matches!(&self.phase, PreviewPhase::Ready { selected_history, .. } if selected_history.is_empty())
    }

    /// 提交/复核在途时再次触发动作：不重入，只给用户明确提示。
    fn note_in_flight(&mut self) {
        self.hint = match self.phase {
            PreviewPhase::Rechecking => "正在复核所选来源，请稍候",
            PreviewPhase::Retaining | PreviewPhase::Publishing => "正在提交，请稍候",
            _ => return,
        }
        .to_string();
    }

    /// 取出预览交给复核：代号自增，选中项按编号（1 起）升序返回。
    /// 未勾选或不在 Ready 阶段时返回 None 并保持原状。
    pub(crate) fn take_for_recheck(&mut self) -> Option<(u64, Preview, Vec<usize>)> {
        if self.selection_empty() {
            return None;
        }
        if !matches!(&self.phase, PreviewPhase::Ready { .. }) {
            self.note_in_flight();
            return None;
        }
        self.ticket += 1;
        let ticket = self.ticket;
        self.hint.clear();
        let PreviewPhase::Ready {
            preview, selected, ..
        } = std::mem::replace(&mut self.phase, PreviewPhase::Rechecking)
        else {
            return None;
        };
        let mut ids: Vec<usize> = selected.into_iter().map(|index| index + 1).collect();
        ids.sort_unstable();
        Some((ticket, preview, ids))
    }

    /// 生成“仅保留历史”的请求并离开 Ready；必须勾选至少一条历史。
    pub(crate) fn take_for_retain(&mut self) -> Option<(u64, PreviewRequest)> {
        if self.history_selection_empty() {
            return None;
        }
        let request = match &self.phase {
            PreviewPhase::Ready {
                preview,
                selected_history,
                ..
            } => build_request(preview, &std::collections::HashSet::new(), selected_history)?,
            _ => {
                self.note_in_flight();
                return None;
            }
        };
        self.ticket += 1;
        let ticket = self.ticket;
        self.hint.clear();
        self.phase = PreviewPhase::Retaining;
        Some((ticket, request))
    }

    /// 生成“保存当前资料并发布”的请求并离开 Ready；必须勾选至少一个当前文件。
    pub(crate) fn take_for_publish(&mut self) -> Option<(u64, PreviewRequest)> {
        if self.selection_empty() {
            return None;
        }
        let request = match &self.phase {
            PreviewPhase::Ready {
                preview,
                selected,
                selected_history,
            } => build_request(preview, selected, selected_history)?,
            _ => {
                self.note_in_flight();
                return None;
            }
        };
        self.ticket += 1;
        let ticket = self.ticket;
        self.hint.clear();
        self.phase = PreviewPhase::Publishing;
        Some((ticket, request))
    }

    /// 应用一次复核结果；代号过期则忽略并返回 false。
    pub(crate) fn apply_rechecked(
        &mut self,
        ticket: u64,
        result: Result<Vec<Source>, String>,
    ) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.hint.clear();
        self.phase = match result {
            Ok(sources) => PreviewPhase::Rechecked {
                paths: sources.into_iter().map(|source| source.path).collect(),
            },
            Err(message) => PreviewPhase::Failed {
                message: format!("复核失败：{message}"),
            },
        };
        true
    }

    /// 应用一次历史保留结果；代号过期则忽略并返回 false。
    pub(crate) fn apply_retained(&mut self, ticket: u64, result: Result<usize, String>) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.hint.clear();
        self.phase = match result {
            Ok(count) => PreviewPhase::Retained { count },
            Err(message) => PreviewPhase::Failed {
                message: format!("保留失败：{message}"),
            },
        };
        true
    }

    /// 应用一次发布结果；代号过期则忽略并返回 false。
    pub(crate) fn apply_published(
        &mut self,
        ticket: u64,
        result: Result<(String, bool), String>,
    ) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.hint.clear();
        self.phase = match result {
            Ok((release, changed)) => PreviewPhase::Published { release, changed },
            Err(message) => PreviewPhase::Failed {
                message: format!("发布失败：{message}"),
            },
        };
        true
    }
}
