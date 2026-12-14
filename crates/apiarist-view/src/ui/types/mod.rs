//! 视图内部共享的数据模型。

pub(crate) mod doc;
pub(crate) mod selection;
pub(crate) mod session;

pub(crate) use doc::*;
pub(crate) use selection::*;
pub(crate) use session::*;
