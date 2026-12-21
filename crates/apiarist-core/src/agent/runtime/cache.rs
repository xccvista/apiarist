//! 端点级缓存：显式配置 → 进程内缓存 → `/props` 探测。
//!
//! 键控口径（模型目录 ADR 0040）：
//! - **档位**按 `(端点, 模型)` 探测缓存；显式配置是端点级 `tool_profile`（旧字段）。
//! - **视觉能力**按 `(端点, 模型)` 探测缓存；显式覆盖分端点级旧字段与
//!   `[[provider.model]] vision` 两级，模型级优先。
//! - **上下文窗口**按 `(端点, 模型)` 键控：`/models` 的 `max_model_len` 可以逐模型不同
//!   （例如同端点混合 262144 与 1048576），再也不能按端点共用一份。覆盖同样分两级：
//!   `[[provider.model]] context_window` → 端点 `context_window` → 探测缓存。

use std::collections::HashMap;
use std::sync::Mutex;

use crate::sync_ext::MutexExt;
use crate::tool_profile::ToolCallProfile;

use super::ProviderOverrides;

/// 探测缓存的键：`(端点 id, 模型名)`。
pub(crate) type EndpointModel = (String, String);

/// 端点级缓存。每个 Map 一把锁，毒化恢复统一走 [`MutexExt::lock_recover`]。
pub struct EndpointCache {
    /// apiarist.toml 显式档位（按端点名）。
    profile_overrides: Mutex<HashMap<String, ToolCallProfile>>,
    /// apiarist.toml 显式视觉能力（按端点名，旧字段）。
    vision_overrides: Mutex<HashMap<String, bool>>,
    /// apiarist.toml 显式视觉能力（按 `(端点, 模型)`，优先于端点级）。
    model_vision_overrides: Mutex<HashMap<EndpointModel, bool>>,
    /// apiarist.toml 显式上下文窗口（按端点名，旧字段）。
    window_overrides: Mutex<HashMap<String, u32>>,
    /// apiarist.toml 显式上下文窗口（按 `(端点, 模型)`，优先于端点级）。
    model_window_overrides: Mutex<HashMap<EndpointModel, u32>>,
    /// 探测到的工具调用档位（按端点 + 模型）。
    profiles: Mutex<HashMap<EndpointModel, ToolCallProfile>>,
    /// 探测到的视觉能力（按端点 + 模型）。
    visions: Mutex<HashMap<EndpointModel, bool>>,
    /// 探测到的上下文窗口与来源标注（按端点 + 模型）。
    windows: Mutex<HashMap<EndpointModel, (u32, &'static str)>>,
}

impl EndpointCache {
    pub fn new(overrides: ProviderOverrides) -> Self {
        Self {
            profile_overrides: Mutex::new(overrides.profiles),
            vision_overrides: Mutex::new(overrides.visions),
            model_vision_overrides: Mutex::new(overrides.model_visions),
            window_overrides: Mutex::new(overrides.windows),
            model_window_overrides: Mutex::new(overrides.model_windows),
            profiles: Mutex::new(HashMap::new()),
            visions: Mutex::new(HashMap::new()),
            windows: Mutex::new(HashMap::new()),
        }
    }

    /// 热重载 apiarist.toml：整体替换显式覆盖，并清空探测缓存。
    ///
    /// 探测缓存以 `(端点, 模型)` 为键、不记 base_url；端点换端口或模型换画像后必须重新探测，
    /// 否则旧端点的探测结果会继续套在新部署上。
    pub fn replace_overrides(&self, overrides: ProviderOverrides) {
        *self.profile_overrides.lock_recover() = overrides.profiles;
        *self.vision_overrides.lock_recover() = overrides.visions;
        *self.model_vision_overrides.lock_recover() = overrides.model_visions;
        *self.window_overrides.lock_recover() = overrides.windows;
        *self.model_window_overrides.lock_recover() = overrides.model_windows;
        self.profiles.lock_recover().clear();
        self.visions.lock_recover().clear();
        self.windows.lock_recover().clear();
    }

    /// apiarist.toml 显式档位；没有则 `None`。
    pub fn profile_override(&self, endpoint_id: &str) -> Option<ToolCallProfile> {
        self.profile_overrides
            .lock_recover()
            .get(endpoint_id)
            .copied()
    }

    /// apiarist.toml 端点级显式视觉能力；没有则 `None`。
    pub fn vision_override(&self, endpoint_id: &str) -> Option<bool> {
        self.vision_overrides
            .lock_recover()
            .get(endpoint_id)
            .copied()
    }

    fn vision_override_for(&self, endpoint_id: &str, model: &str) -> Option<bool> {
        self.model_vision_overrides
            .lock_recover()
            .get(&(endpoint_id.to_string(), model.to_string()))
            .copied()
            .or_else(|| self.vision_override(endpoint_id))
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

    /// 已缓存的视觉能力（不触发探测）；模型级覆盖 → 端点级覆盖 → 探测值。
    pub fn cached_vision(&self, endpoint_id: &str, model: &str) -> Option<bool> {
        self.vision_override_for(endpoint_id, model).or_else(|| {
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

    /// apiarist.toml 端点级显式窗口；没有则 `None`。
    pub fn window_override(&self, endpoint_id: &str) -> Option<u32> {
        self.window_overrides
            .lock_recover()
            .get(endpoint_id)
            .copied()
    }

    /// 已缓存的窗口与来源（不触发探测）：模型级覆盖 → 端点级覆盖 → 探测缓存。
    ///
    /// `model = None` 时只查端点级覆盖，再退回该端点任一已探测条目（旧调用方兼容）。
    pub fn cached_window(
        &self,
        endpoint_id: &str,
        model: Option<&str>,
    ) -> Option<(u32, &'static str)> {
        if let Some(m) = model {
            let key = (endpoint_id.to_string(), m.to_string());
            if let Some(v) = self.model_window_overrides.lock_recover().get(&key) {
                return Some((*v, "配置"));
            }
        }
        if let Some(v) = self.window_override(endpoint_id) {
            return Some((v, "配置"));
        }
        let windows = self.windows.lock_recover();
        match model {
            Some(m) => windows
                .get(&(endpoint_id.to_string(), m.to_string()))
                .copied(),
            None => windows
                .iter()
                .find(|((ep, _), _)| ep == endpoint_id)
                .map(|(_, v)| *v),
        }
    }

    /// 回写探测到的窗口与来源标注（键：端点 + 模型）。
    pub fn remember_window(
        &self,
        endpoint_id: &str,
        model: Option<&str>,
        window: (u32, &'static str),
    ) {
        self.windows.lock_recover().insert(
            (endpoint_id.to_string(), model.unwrap_or("").to_string()),
            window,
        );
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
            model_windows: HashMap::default(),
            model_visions: HashMap::from([(("ep1".to_string(), "m-text".to_string()), false)]),
        }
    }

    /// 显式配置按端点命中，且优先于任何探测值；模型级视觉覆盖优先于端点级。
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
        assert_eq!(
            cache.cached_window("ep1", Some("model-a")),
            Some((262_144, "配置"))
        );
        assert_eq!(
            cache.cached_vision("ep1", "m-text"),
            Some(false),
            "模型级视觉覆盖应对该模型生效"
        );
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

    /// 窗口按 `(端点, 模型)` 键控，同端点不同模型窗口可以不同；来源标注跟着值走。
    #[test]
    fn probed_window_is_per_model_and_keeps_its_source() {
        let cache = EndpointCache::new(ProviderOverrides::default());
        cache.remember_window("ep1", Some("model-a"), (32_768, "props 探测"));
        cache.remember_window("ep1", Some("model-b"), (1_048_576, "models 声明"));
        assert_eq!(
            cache.cached_window("ep1", Some("model-a")),
            Some((32_768, "props 探测"))
        );
        assert_eq!(
            cache.cached_window("ep1", Some("model-b")),
            Some((1_048_576, "models 声明")),
            "同端点另一模型窗口不得互相覆盖"
        );
        assert_eq!(
            cache.cached_window("ep2", Some("model-a")),
            None,
            "端点之间不得互蹭"
        );
    }

    /// 模型级窗口覆盖优先于端点级，且只影响声明的那个模型。
    #[test]
    fn model_window_override_beats_endpoint_override() {
        let cache = EndpointCache::new(ProviderOverrides {
            windows: HashMap::from([("ep1".to_string(), 262_144u32)]),
            model_windows: HashMap::from([(
                ("ep1".to_string(), "m-long".to_string()),
                1_048_576u32,
            )]),
            ..ProviderOverrides::default()
        });
        assert_eq!(
            cache.cached_window("ep1", Some("m-long")),
            Some((1_048_576, "配置"))
        );
        assert_eq!(
            cache.cached_window("ep1", Some("m-other")),
            Some((262_144, "配置"))
        );
    }
}
