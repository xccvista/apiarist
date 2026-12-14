//! 模型服务与设置（需求 §13）。
//!
//! 设置项持久化在 `settings` 表；读取时与默认值合并，写入前校验范围，
//! 变更写审计（FR-SET-01）。`auth.persistGrants` 已由 U17 / ADR 0013 D2 裁定：
//! 授权记忆随会话落库，跨重启续用默认关闭、显式 opt-in 且重启后生效（FR-SET-02）。

use crate::audit::{self, AuditEvent};
use crate::state::Store;
use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::{json, Map, Value};

/// 推送唤醒全局开关（台账 D9）：编排收敛后自动让收件人会话起一轮读取结果。
/// 默认关；relay（endpoint::wake）与设置页共用本键。
pub(crate) const AUTO_WAKE_KEY: &str = "orch.autoWake";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Int {
        min: i64,
        max: i64,
    },
    Bool,
    /// JSON 对象类设置（当前仅 orch.roleBindings，校验委托 settings_roles::validate）。
    Json,
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingSpec {
    pub key: &'static str,
    pub kind: &'static str,
    pub default: String,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub open: bool,
    pub note: &'static str,
}

struct Spec {
    key: &'static str,
    kind: Kind,
    default: Value,
    open: bool,
    note: &'static str,
}

fn specs() -> Vec<Spec> {
    vec![
        Spec {
            key: "assets.trashWindowDays",
            kind: Kind::Int { min: 1, max: 30 },
            default: json!(7),
            open: false,
            note: "软删除回收窗口（天）",
        },
        Spec {
            key: "assets.coldArchiveDays",
            kind: Kind::Int { min: 7, max: 90 },
            default: json!(30),
            open: false,
            note: "冷归档保留期（天）",
        },
        Spec {
            key: "assets.coldCapacityGb",
            kind: Kind::Int { min: 1, max: 10 },
            default: json!(2),
            open: false,
            note: "冷归档容量上限（GB，演示值）",
        },
        Spec {
            key: "auth.persistGrants",
            kind: Kind::Bool,
            default: json!(false),
            open: false,
            note: "跨内核重启续用授权记忆（默认关闭；开启后重启生效，ADR 0013 D2）",
        },
        Spec {
            key: "assets.sessionManifest",
            kind: Kind::Bool,
            default: json!(true),
            open: false,
            note: "会话结束生成资产清单",
        },
        Spec {
            key: AUTO_WAKE_KEY,
            kind: Kind::Bool,
            default: json!(false),
            open: false,
            note: "编排收敛后自动唤醒收件人会话起一轮读取结果（默认关闭；每编排至多唤醒一次，台账 D9）",
        },
        Spec {
            key: crate::settings_roles::KEY,
            kind: Kind::Json,
            default: crate::settings_roles::builtin(),
            open: false,
            note: "编排角色 → 模型绑定（经 orchestration/roles RPC 维护，设置页不渲染）",
        },
    ]
}

pub fn schema() -> Vec<SettingSpec> {
    specs()
        .into_iter()
        // 设置页只渲染 int/bool 控件；JSON 类设置走专用 RPC 维护，不进 schema 投影
        .filter(|s| !matches!(s.kind, Kind::Json))
        .map(|s| SettingSpec {
            key: s.key,
            kind: match s.kind {
                Kind::Int { .. } => "int",
                Kind::Bool => "bool",
                Kind::Json => "json",
            },
            default: s.default.to_string(),
            min: match s.kind {
                Kind::Int { min, .. } => Some(min),
                Kind::Bool => None,
                Kind::Json => None,
            },
            max: match s.kind {
                Kind::Int { max, .. } => Some(max),
                Kind::Bool => None,
                Kind::Json => None,
            },
            open: s.open,
            note: s.note,
        })
        .collect()
}

fn spec_for(key: &str) -> Result<Spec> {
    specs()
        .into_iter()
        .find(|s| s.key == key)
        .ok_or_else(|| anyhow!("未知设置项: {key}"))
}

/// 有效设置：已写入值覆盖默认值。
pub fn effective(store: &Store) -> Result<Value> {
    let mut values = Map::new();
    for spec in specs() {
        let value = store
            .settings_get(spec.key)?
            .unwrap_or_else(|| spec.default.clone());
        values.insert(spec.key.to_string(), value);
    }
    Ok(json!({
        "values": Value::Object(values),
        "schema": schema(),
        "open": [],
    }))
}

/// 更新设置：校验范围 → 落库 → 写审计（FR-SET-01）。
///
/// `author_source` 标注 author 的身份来源（`client` = 客户端自报 / `default` = 内核
/// 兜底值 / `server` = 服务端可信注入）。本地单用户应用暂无身份基础设施，
/// 但审计必须能甄别自报身份，见 aggregate 缺口 #4。
///
/// # Errors
///
/// - `patch` 不是对象或为空对象；
/// - 某个 key 未知、类型不符或超出允许范围（**先整体校验再写入，不会部分生效**）；
/// - 落库或写审计失败。
pub fn update(store: &Store, patch: &Value, author: &str, author_source: &str) -> Result<Value> {
    let obj = patch
        .as_object()
        .ok_or_else(|| anyhow!("设置补丁必须是对象"))?;
    anyhow::ensure!(!obj.is_empty(), "设置补丁不能为空");
    // 先完整校验，再写入，避免部分生效。
    let checked: Vec<(&str, Value)> = obj
        .iter()
        .map(|(key, value)| {
            let spec = spec_for(key)?;
            match spec.kind {
                Kind::Int { min, max } => {
                    let n = value.as_i64().ok_or_else(|| anyhow!("{key} 必须是整数"))?;
                    anyhow::ensure!((min..=max).contains(&n), "{key} 取值 {min}–{max}，收到 {n}");
                }
                Kind::Bool => {
                    anyhow::ensure!(value.is_boolean(), "{key} 必须是布尔值");
                }
                Kind::Json => {
                    crate::settings_roles::validate(value)?;
                }
            }
            Ok((spec.key, value.clone()))
        })
        .collect::<Result<Vec<_>>>()?;
    // 多键写入走单事务（settings_set_many）：落库层原子，IO 失败不留半套。
    let refs: Vec<(&str, &Value)> = checked.iter().map(|(k, v)| (*k, v)).collect();
    store.settings_set_many(&refs)?;
    let mut ev = AuditEvent::new(None, "settings.update");
    ev.detail = Some(json!({
        "patch": patch,
        "keys": checked.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
        "author": author,
        "author_source": author_source,
    }));
    audit::record(store, ev);
    effective(store)
}

#[cfg(test)]
mod tests;
