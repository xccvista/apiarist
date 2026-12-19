//! 工作台外壳：标题栏、左侧 rail、视图枚举与占位页。

mod placeholder;
mod project;
mod rail;
mod titlebar;
mod types;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod ui_tests;

pub(crate) use placeholder::placeholder;
pub(crate) use project::{dot, project_pill};
pub(crate) use rail::{bottom_rail, rail, RailBadges};
pub(crate) use titlebar::{titlebar, TitleStatus};
pub use types::*;
