//! 设置页数值控件（W27f 对标）：可键入输入框 + 档位预设 + −/+ 步进。
//!
//! 对标结论见 `docs/research/agent-ux-benchmarks.md` §3：大范围或需要精确值的设置项
//! 必须**可键入优先**，滑杆只能当辅助且禁止覆盖大范围。本仓不引 Slider，改为
//! 「可键入 + 档位预设」：输入框负责精确值，预设按钮负责常用档位，−/+ 负责微调。
//!
//! 范围与默认值的唯一真值在内核（`apiarist_core::settings`），视图只做**夹取**与**非法回退**，
//! 不自己发明边界；非法输入绝不提交（内核也会拒绝，见 `settings::update`）。

use gpui_kit::component::input::{InputEvent, InputState};
use serde_json::{json, Value};

use crate::ui::*;

/// 把输入框文本解析成可提交值：非法（空、非整数）返回 `None` 让调用方回退当前值；
/// 合法但越界则夹取到边界——与 −/+ 步进到边界时的表现一致。
pub(crate) fn parse_setting_int(raw: &str, min: i64, max: i64) -> Option<i64> {
    raw.trim().parse::<i64>().ok().map(|n| n.clamp(min, max))
}

/// 常用档位（预设按钮）。按设置项语义给定，不按 min/max 现算——现算会给出 48 天
/// 这类没有业务含义的档位。内核新增数值项时在此登记；未登记的键不显示预设，
/// 只保留输入框与 −/+，不会静默给出错误档位。
pub(crate) fn preset_tiers(key: &str, min: i64, max: i64) -> Vec<i64> {
    let tiers: &[i64] = match key {
        "assets.trashWindowDays" => &[1, 3, 7, 14, 30],
        "assets.coldArchiveDays" => &[7, 30, 60, 90],
        "assets.coldCapacityGb" => &[1, 2, 5, 10],
        _ => &[],
    };
    tiers
        .iter()
        .copied()
        .filter(|t| *t >= min && *t <= max)
        .collect()
}

impl ApiaristView {
    /// 数值项输入框：按 key 懒建（schema 来自内核，键集不固定），建时挂一次
    /// Enter/失焦提交订阅。订阅随 `_subscriptions` 存活，故每个 key 只挂一次。
    pub(crate) fn setting_input(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(state) = self.settings.inputs.get(key) {
            return state.clone();
        }
        let state = cx.new(|cx| InputState::new(window, cx).placeholder("键入数值"));
        // 建框当场就播种当前镜像值：`sync_setting_inputs` 在渲染**开头**跑，而输入框是
        // 渲染行时才懒建的——等下一轮同步的框永远停在空占位符上，用户看到的是
        // 「键入数值」而不是 7/30/2，既读不到现值也容易把 0 当成当前值提交。
        if let Some(current) = self.settings.values.get(key).and_then(Value::as_i64) {
            let seed = current.to_string();
            state.update(cx, |state, cx| {
                state.set_value(seed, window, cx);
            });
        }
        let subscribed_key = key.to_string();
        let subscription = cx.subscribe_in(
            &state,
            window,
            move |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } | InputEvent::Blur => {
                    this.commit_setting_input(&subscribed_key, window, cx);
                }
                _ => {}
            },
        );
        self._subscriptions.push(subscription);
        self.settings.inputs.insert(key.to_string(), state.clone());
        state
    }

    /// 把内核镜像写回输入框（夹取结果、恢复默认、别处改值都走这里对齐）。
    /// 只在内核回包后执行一次，否则会把用户正在键入的半截数字吃掉。
    pub(crate) fn sync_setting_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.inputs_stale {
            return;
        }
        self.settings.inputs_stale = false;
        for (key, state) in &self.settings.inputs {
            let current = self.settings.values.get(key).and_then(Value::as_i64);
            let Some(current) = current else { continue };
            let want = current.to_string();
            state.update(cx, |state, cx| {
                if state.value().as_str() != want.as_str() {
                    state.set_value(want.clone(), window, cx);
                }
            });
        }
    }

    /// 提交数值输入框：非法输入回退当前值并提示，越界夹取，值未变化不写审计。
    pub(crate) fn commit_setting_input(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.settings.inputs.get(key).cloned() else {
            return;
        };
        let spec = self
            .settings
            .schema
            .iter()
            .find(|s| s["key"].as_str() == Some(key));
        let min = spec.and_then(|s| s["min"].as_i64()).unwrap_or(i64::MIN);
        let max = spec.and_then(|s| s["max"].as_i64()).unwrap_or(i64::MAX);
        let current = self
            .settings
            .values
            .get(key)
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let raw = state.read(cx).value().to_string();
        let resolved = match parse_setting_int(&raw, min, max) {
            None => {
                self.status = format!("{key}：「{raw}」不是整数，已回到当前值 {current}");
                current
            }
            Some(next) => {
                if next != current {
                    self.update_setting(key.to_string(), json!(next), cx);
                }
                next
            }
        };
        // 比较用原文而不是 `raw.trim()`：`" 30 "` 与当前值 30 等值时不提交，但框里必须
        // 归一成 "30"，否则界面显示的和内核存的是两个东西。
        if raw != resolved.to_string() {
            state.update(cx, |state, cx| {
                state.set_value(resolved.to_string(), window, cx);
            });
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_setting_int, preset_tiers};

    #[test]
    fn parses_typed_value_and_clamps_out_of_range() {
        assert_eq!(parse_setting_int("14", 1, 30), Some(14));
        assert_eq!(parse_setting_int("  999 ", 1, 30), Some(30));
        assert_eq!(parse_setting_int("-5", 1, 30), Some(1));
        assert_eq!(parse_setting_int("+7", 1, 30), Some(7));
    }

    #[test]
    fn rejects_empty_and_non_integer_input() {
        assert_eq!(parse_setting_int("", 1, 30), None);
        assert_eq!(parse_setting_int("  ", 1, 30), None);
        assert_eq!(parse_setting_int("7天", 1, 30), None);
        assert_eq!(parse_setting_int("7.5", 1, 30), None);
        assert_eq!(parse_setting_int("1e3", 1, 30), None);
    }

    #[test]
    fn tiers_match_registered_setting_keys() {
        assert_eq!(
            preset_tiers("assets.trashWindowDays", 1, 30),
            vec![1, 3, 7, 14, 30]
        );
        assert_eq!(
            preset_tiers("assets.coldArchiveDays", 7, 90),
            vec![7, 30, 60, 90]
        );
        assert_eq!(
            preset_tiers("assets.coldCapacityGb", 1, 10),
            vec![1, 2, 5, 10]
        );
    }

    #[test]
    fn tiers_are_filtered_to_the_current_range() {
        assert_eq!(preset_tiers("assets.trashWindowDays", 10, 40), vec![14, 30]);
        assert_eq!(
            preset_tiers("assets.trashWindowDays", 20, 25),
            Vec::<i64>::new()
        );
    }

    #[test]
    fn unregistered_key_has_no_tiers() {
        assert_eq!(
            preset_tiers("assets.unknownDays", 1, 365),
            Vec::<i64>::new()
        );
    }
}
