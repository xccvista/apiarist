//! 文档区（tab 栏 + 正文 + 侧栏）的视图态（#91）。

use serde_json::Value;

/// 会话区顶部文档区的全部状态。与会话 tab 分开，**不持久化**：资产可能已被移走，
/// 重开窗口时以内核 `asset/list` 为准重新打开，不在本地留悬空 tab。
#[derive(Default)]
pub(crate) struct DocPaneState {
    /// 打开的文档 tab（资产 id），最近激活优先。
    pub(crate) tabs: Vec<String>,
    /// 当前激活的文档 tab（资产 id）。
    pub(crate) active: Option<String>,
    /// 激活文档的详情（`asset/get` 应答里的 `detail`）+ 它属于哪个资产 id。
    /// 详情是异步回填的，必须带 id：切了 tab 之后，上一个文档的详情不能当这个的用。
    pub(crate) detail: Option<(String, Value)>,
}
