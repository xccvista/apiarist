//! 原生视图模块根：类型与状态定义在此，impl 分散到后代模块。

use gpui_kit::*;

use crate::{palette, shell, view_state};

pub(crate) mod apiarist_view;
pub(crate) mod app;
pub(crate) mod approval_countdown;
pub(crate) mod approval_settle;
pub(crate) mod asset_format;
pub(crate) mod chain_view;
pub(crate) mod composer_ime;
pub(crate) mod constants;
pub(crate) mod ctx_meter;
pub(crate) mod helpers_parse;
pub(crate) mod helpers_view;
pub(crate) mod industry_rev;
pub(crate) mod lifecycle;
pub(crate) mod markdown;
mod navigation;
pub(crate) mod parse_session;
pub(crate) mod parse_tool;
pub(crate) mod render;
pub(crate) mod session_keys;
pub(crate) mod session_sort;
pub(crate) mod session_unread;
pub(crate) mod slash_query;
pub(crate) mod status;
#[cfg(test)]
pub(crate) mod tests_harness;

pub(crate) mod test_selectors;
#[cfg(test)]
mod tests_approval_countdown;
#[cfg(test)]
mod tests_approval_settle;
#[cfg(test)]
mod tests_card_labels;
#[cfg(test)]
mod tests_chain;
#[cfg(test)]
mod tests_composer_ime;
#[cfg(test)]
mod tests_contract;
/// C5c 提交序列化的纯函数测试（deps 解析 / 逗号切分）。
#[cfg(test)]
mod tests_create_serialize;
#[cfg(test)]
mod tests_keys;
#[cfg(test)]
mod tests_knowledge_reader;
#[cfg(test)]
mod tests_page_tabs;
mod tests_parse;
/// 窗口级授权浮层：三档裁定的 RPC 参数与按 requestId 精确消失。
#[cfg(test)]
mod tests_permission_cards;
/// V2-01 原生只读预览：显式文件清单、勾选采纳、跳过与迟到回包隔离。
#[cfg(test)]
mod tests_project_preview;
#[cfg(test)]
mod tests_real_view;
/// V2-14 设置页「Agent 角色配置」：加载、新建 / 复制 / 编辑、并发冲突、启停与项目隔离。
#[cfg(test)]
mod tests_roles;
#[cfg(test)]
mod tests_scenario;
#[cfg(test)]
mod tests_selector_contract;
#[cfg(test)]
mod tests_session;
#[cfg(test)]
mod tests_session_ui;
#[cfg(test)]
mod tests_session_unread;
/// 数值设置输入框：夹取、非法输入回退、等值不提交。
#[cfg(test)]
mod tests_settings_input;
/// 结构层守门用例：11 个一级视图的根容器与 selector 清单。
#[cfg(test)]
mod tests_view_surfaces;
#[cfg(test)]
mod tests_workbench;
pub(crate) mod types;

pub(crate) use approval_countdown::{countdown_text, has_live_countdown};
pub(crate) use approval_settle::{
    approval_status_of_decision, resolved_card_status, settle_approval_card,
};
pub(crate) use composer_ime::ime_composing;
pub(crate) use constants::*;
pub(crate) use industry_rev::pack_rev_badge;
pub(crate) use parse_session::parse_sessions;
pub(crate) use session_keys::{esc_layer, slash_keys_owned, EscLayer};
pub(crate) use session_sort::{apply_session_sort, SessionSort};
pub(crate) use session_unread::unread_badge;
pub(crate) use slash_query::slash_query;
pub(crate) use types::*;

pub(crate) use apiarist_view::ApiaristView;
