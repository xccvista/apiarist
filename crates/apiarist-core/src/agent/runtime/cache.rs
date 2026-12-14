//! 端点级缓存：显式配置 → 进程内缓存 → `/props` 探测。
//!
//! # 为什么两类缓存的键不同
//!
//! - **档位与视觉能力**按 `(端点, 模型)` 键控。多模型网关（radiance 这类）上不同模型
//!   的模板与工具契约可以不同，且不带 model 探测会直接 400。此前主会话探测传
//!   `model=None`、worker 传 `Some(model)`，共用一张按端点键控的表就是互相投毒。
//! - **上下文窗口**按端点键控。`/props` 的 `default_generation_settings.n_ctx` 通常是
//!   llama.cpp / Strata 服务端级属性，同端点各模型一致（当前部署 qwen3.8-27b 与
//!   qwen4-35b 同为 262144）。注意探测请求**必须带 `model`**：多模型网关不带会 400、
//!   探测落空退回兜底窗口（见 `context_guard::window::probe_window_tokens`）。若未来
//!   同端点混挂不同窗口的模型，需把窗口缓存键升级为 `(端点, 模型)`。
//!
//! 显式配置（apiarist.toml）两类都按端点名——用户写的是端点名，一个端点一条。

use std::collections::HashMap;
use std::sync::Mutex;

use crate::sync_ext::MutexExt;
use crate::tool_profile::ToolCallProfile;

use super::ProviderOverrides;

/// 探测缓存的键：`(端点 id, 模型名)`。理由见模块文档。
pub(crate) type EndpointModel = (String, String);

/// 端点级缓存。锁粒度与改造前一致（每个 Map 一把锁），毒化恢复统一走
/// [`MutexExt::lock_recover`]。
pub struct EndpointCache {
    /// apiarist.toml 显式档位（按端点名）。
    profile_overrides: Mutex<HashMap<String, ToolCallProfile>>,
    /// apiarist.toml 显式视觉能力（按端点名）。
    vision_overrides: Mutex<HashMap<String, bool>>,
    /// apiarist.toml 显式上下文窗口（按端点名）。
    window_overrides: Mutex<HashMap<String, u32>>,
    /// 探测到的工具调用档位（按端点 + 模型）。
    profiles: Mutex<HashMap<EndpointModel, ToolCallProfile>>,
    /// 探测到的视觉能力（按端点 + 模型）。
    visions: Mutex<HashMap<EndpointModel, bool>>,
    /// 探测到的上下文窗口与来源标注（**按端点**：它是服务端属性，与模型无关）。
    windows: Mutex<HashMap<String, (u32, &'static str)>>,
}

impl EndpointCache {
    pub fn new(overrides: ProviderOverrides) -> Self {
        Self {
            profile_overrides: Mutex::new(overrides.profiles),
            vision_overrides: Mutex::new(overrides.visions),
            window_overrides: Mutex::new(overrides.windows),
            profiles: Mutex::new(HashMap::new()),
            visions: Mutex::new(HashMap::new()),
            windows: Mutex::new(HashMap::new()),
        }
    }

    /// apiarist.toml 显式档位；没有则 `None`。
    pub fn profile_override(&self, endpoint_id: &str) -> Option<ToolCallProfile> {
        self.profile_overrides
            .lock_recover()
            .get(endpoint_id)
            .copied()
    }

    /// apiarist.toml 显式视觉能力；没有则 `None`。
    pub fn vision_override(&self, endpoint_id: &str) -> Option<bool> {
        self.vision_overrides
            .lock_recover()
            .get(endpoint_id)
            .copied()
    }

    /// 已缓存的档位（不触发探测）；显式配置优先于探测值。
    pub fn cached_profile(&self, endpoint_id: &str, model: &str) -> Option<ToolCallProfile> {
        self.profile_override(endpoint_id).or_else(|| {
            self.profiles
                .lock_recover()
                .get(&(endpoint_id.to_string(), model.to_string()))
                .copied()
        })
    }

    /// 已缓存的视觉能力（不触发探测）；显式配置优先于探测值。
    pub fn cached_vision(&self, endpoint_id: &str, model: &str) -> Option<bool> {
        self.vision_override(endpoint_id).or_else(|| {
            self.visions
                .lock_recover()
                .get(&(endpoint_id.to_string(), model.to_string()))
                .copied()
        })
    }

    /// 回写探测到的档位与视觉能力。
    pub fn remember_caps(
        &self,
        endpoint_id: &str,
        model: &str,
        profile: ToolCallProfile,
        vision: bool,
    ) {
        let key = (endpoint_id.to_string(), model.to_string());
        self.profiles.lock_recover().insert(key.clone(), profile);
        self.visions.lock_recover().insert(key, vision);
    }

    /// apiarist.toml 显式窗口；没有则 `None`。
    pub fn window_override(&self, endpoint_id: &str) -> Option<u32> {
        self.window_overrides
            .lock_recover()
            .get(endpoint_id)
            .copied()
    }

    /// 已缓存的窗口与来源（不触发探测）。窗口按端点键控，故不需要 model。
    pub fn cached_window(&self, endpoint_id: &str) -> Option<(u32, &'static str)> {
        self.window_override(endpoint_id)
            .map(|v| (v, "配置"))
            .or_else(|| self.windows.lock_recover().get(endpoint_id).copied())
    }

    /// 回写探测到的窗口与来源标注。
    pub fn remember_window(&self, endpoint_id: &str, window: (u32, &'static str)) {
        self.windows
            .lock_recover()
            .insert(endpoint_id.to_string(), window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overrides() -> ProviderOverrides {
        ProviderOverrides {
            profiles: HashMap::from([("ep1".to_string(), ToolCallProfile::Qwen3Strata)]),
            windows: HashMap::from([("ep1".to_string(), 262_144u32)]),
            visions: HashMap::default(),
        }
    }

    /// 显式配置按端点命中，且优先于任何探测值。
    #[test]
    fn explicit_config_wins_and_ignores_model() {
        let cache = EndpointCache::new(overrides());
        assert_eq!(
            cache.cached_profile("ep1", "model-a"),
            Some(ToolCallProfile::Qwen3Strata)
        );
        assert_eq!(
            cache.cached_profile("ep1", "model-b"),
            Some(ToolCallProfile::Qwen3Strata),
            "显式配置配的是端点，换模型也应命中"
        );
        assert_eq!(cache.cached_window("ep1"), Some((262_144, "配置")));
    }

    /// 探测值按 (端点, 模型) 隔离：同端点不同模型不得互相投毒。
    #[test]
    fn probed_caps_are_isolated_per_model() {
        let cache = EndpointCache::new(ProviderOverrides::default());
        cache.remember_caps("ep1", "qwen3-27b", ToolCallProfile::Qwen3Strata, true);
        cache.remember_caps("ep1", "other-model", ToolCallProfile::Generic, false);

        assert_eq!(
            cache.cached_profile("ep1", "qwen3-27b"),
            Some(ToolCallProfile::Qwen3Strata)
        );
        assert_eq!(
            cache.cached_profile("ep1", "other-model"),
            Some(ToolCallProfile::Generic)
        );
        assert_eq!(cache.cached_vision("ep1", "qwen3-27b"), Some(true));
        assert_eq!(cache.cached_vision("ep1", "other-model"), Some(false));
        assert_eq!(
            cache.cached_profile("ep1", "未探过的模型"),
            None,
            "没探过的模型不能蹭别人的缓存"
        );
    }

    /// 窗口按**端点**键控（`/props` 的 n_ctx 是服务端属性），来源标注跟着值一起走。
    #[test]
    fn probed_window_is_per_endpoint_and_keeps_its_source() {
        let cache = EndpointCache::new(ProviderOverrides::default());
        cache.remember_window("ep1", (32_768, "props 探测"));
        assert_eq!(cache.cached_window("ep1"), Some((32_768, "props 探测")));
        assert_eq!(cache.cached_window("ep2"), None, "端点之间不得互蹭");
    }
}
