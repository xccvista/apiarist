//! `apiarist.toml` 端点级/模型级显式覆盖解析（启动与热重载共用）。

use crate::config::ProviderConfig;

use super::providers::StartOverrides;

pub(super) fn warn(warnings: &mut Vec<String>, message: String) {
    log::warn!("{message}");
    warnings.push(message);
}

/// 解析端点级与模型级的窗口/视觉/档位覆盖，写入 `StartOverrides`。
pub(super) fn apply_endpoint_flags(
    out: &mut StartOverrides,
    p: &ProviderConfig,
    warnings: &mut Vec<String>,
) {
    use crate::tool_profile::ToolCallProfile;
    if let Some(s) = p.tool_profile.as_deref() {
        if let Some(v) = ToolCallProfile::from_config(s) {
            log::info!(
                "端点 {} 工具调用档位：{}（配置显式指定）",
                p.name,
                v.label()
            );
            out.profile_overrides.insert(p.name.clone(), v);
        } else if !s.trim().is_empty() && !s.trim().eq_ignore_ascii_case("auto") {
            warn(
                warnings,
                format!(
                    "端点 {} 的 tool_profile = {:?} 无法识别，回退为自动探测",
                    p.name, s
                ),
            );
        }
    }
    let min_window = crate::endpoint::context_guard::MIN_WINDOW;
    if let Some(n) = p.context_window {
        if n >= min_window {
            out.windows.insert(p.name.clone(), n);
            log::info!("端点 {} 上下文窗口：{n} token（配置显式指定）", p.name);
        } else {
            warn(
                warnings,
                format!(
                    "端点 {} 的 context_window = {n} 过小（< {min_window} token），忽略并改用自动探测",
                    p.name
                ),
            );
        }
    }
    if let Some(v) = p.vision {
        out.visions.insert(p.name.clone(), v);
        log::info!("端点 {} 视觉能力：{v}（配置显式指定）", p.name);
    }
    for m in &p.model {
        let name = m.name.trim();
        if name.is_empty() {
            continue;
        }
        if let Some(n) = m.context_window.filter(|n| *n >= min_window) {
            out.model_windows
                .insert((p.name.clone(), name.to_string()), n);
        }
        if let Some(v) = m.vision {
            out.model_visions
                .insert((p.name.clone(), name.to_string()), v);
        }
    }
}
