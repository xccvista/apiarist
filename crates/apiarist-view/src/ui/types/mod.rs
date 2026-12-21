//! 视图内部共享的数据模型。

pub(crate) mod doc;
pub(crate) mod pages;
pub(crate) mod roles;
pub(crate) mod selection;
pub(crate) mod session;

pub(crate) use doc::*;
// PagePane 由页面栏动作/渲染接入时按 `types::pages::PagePane` 引用，接入后再决定是否 re-export。
pub(crate) use roles::*;
pub(crate) use selection::*;
pub(crate) use session::*;
