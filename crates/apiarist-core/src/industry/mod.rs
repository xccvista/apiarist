//! industry 模块根。

mod brief;
mod columns;
mod consts;
mod import_export;
mod lifecycle;
mod packs;
mod scan;
mod stage;
#[cfg(test)]
mod tests;
mod validate;
mod validate_more;

pub(crate) use brief::append_industry_brief;
pub use columns::{columns_of, join_decl_item, COLUMN_GROUPS};
pub(crate) use consts::*;
pub use consts::*;
pub(crate) use import_export::*;
pub use import_export::*;
pub(crate) use lifecycle::*;
pub use lifecycle::*;
pub(crate) use packs::*;
pub use packs::*;
pub(crate) use scan::*;
pub use scan::*;
pub(crate) use stage::*;
pub use stage::*;
pub(crate) use validate::*;
pub use validate::*;
pub(crate) use validate_more::*;
pub use validate_more::*;
