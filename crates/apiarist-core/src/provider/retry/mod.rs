//! provider：统一重试预算（A1）——瞬时失败在预算内静默重发，耗尽后抛错。
//!
//! 为什么需要：429 限流、5xx 上游抖动、连接抖动此前都直接抛给用户，
//! 一轮工作白费。重试只针对「瞬时」失败；预算的存在是为了接住偶发抖动，
//! 不是为了让用户多等——次数与 overflow 降级的 MAX_RESENDS=2 同构。
//!
//! 四条裁定（证据：台账 §A1 行、client.rs 超时注释、ADR「判活看有没有输出」）：
//! 1. **首 token 前才可重试**：重试循环只覆盖「请求阶段」（建连 → 拿到状态码）；
//!    拿到 2xx 响应后流就交给 spawned task，中途断开不重发——请求可能已被
//!    部分处理，重发会造成重复生成。流中断语义沿用 A2 裁定（保留已收内容 +
//!    显式报中断），见 `agent/turn.rs`。
//! 2. **预算与超窗降级预算相互独立**：`endpoint::overflow` 的 MAX_RESENDS 是
//!    「降级重发」（裁历史/压缩），这里是「瞬时失败重发」，互不占用；429/5xx
//!    从不带超窗标记，两条路径不干扰。
//! 3. **服务端指示的等待超上限就不重试**：`Retry-After` / reset 头的值超过
//!    [`RETRY_WAIT_CAP_SECS`] 时视为不可重试，错误直接抛给用户（文案已含
//!    「稍后重试」），避免一轮对话为限流干等几十秒。
//! 4. **读超时不重试**：按 [`UPSTREAM_READ_SECS`] 的裁定它只在「真 stalls」
//!    时触发，重发只会双倍等待；建连类失败（拒绝/DNS/建连超时）才算抖动。
//!
//! 重试等待用 `tokio::sleep`：调用方取消（drop 未来式）即中止等待，无需额外通道。

use std::time::{Duration, SystemTime};

use anyhow::{anyhow, Result};

use super::classify_status;
use super::UPSTREAM_CONNECT_SECS;

mod wait_hint;

#[cfg(test)]
mod tests;

/// 最多重试次数（不含首次请求）。
const MAX_RETRIES: usize = 2;
/// 指数退避基数（秒）：第 1 次重试等 1s、第 2 次等 2s。不加随机抖动——
/// 单客户端没有惊群问题，确定性调度可测试。
const BACKOFF_BASE_SECS: u64 = 1;
/// 服务端指示等待的上限（秒）：超过即视为不可重试（见模块顶裁定 3）。
const RETRY_WAIT_CAP_SECS: u64 = 10;

/// 按统一重试预算发起请求：仅 2xx 返回；非 2xx 或连接失败时在预算内重试，
/// 耗尽后返回归类好的错误。`make` 每轮重建一个全新 RequestBuilder
/// （reqwest 的 builder 发出后不能复用；client 已烘焙在 builder 里）。
pub(crate) async fn send_with_retry(
    make: impl Fn() -> reqwest::RequestBuilder,
) -> Result<reqwest::Response> {
    send_checked(|| Ok(make())).await
}
/// 权限检查失败直接停止，不按连接失败重试。
pub(super) async fn send_checked(
    make: impl Fn() -> Result<reqwest::RequestBuilder>,
) -> Result<reqwest::Response> {
    let mut attempt = 0usize;
    loop {
        match make()?.send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    return Ok(resp);
                }
                let code = status.as_u16();
                match status_wait(code, resp.headers(), attempt) {
                    Some(wait) => {
                        attempt += 1;
                        log::warn!("上游返回 {code}，{wait:?} 后重试（{attempt}/{MAX_RETRIES}）");
                        tokio::time::sleep(wait).await;
                    }
                    None => {
                        let body = resp.text().await.unwrap_or_default();
                        return Err(exhausted(classify_status(code, &body), attempt));
                    }
                }
            }
            Err(e) => match transport_wait(&e, attempt) {
                Some(wait) => {
                    attempt += 1;
                    log::warn!("连接抖动（{e}），{wait:?} 后重试（{attempt}/{MAX_RETRIES}）");
                    tokio::time::sleep(wait).await;
                }
                None => return Err(map_transport_error(&e)),
            },
        }
    }
}

/// 响应层面的重试判定：值得重试时返回应等待的时长；None = 不可重试或预算已尽。
fn status_wait(
    code: u16,
    headers: &reqwest::header::HeaderMap,
    attempt: usize,
) -> Option<Duration> {
    if attempt >= MAX_RETRIES || !is_retryable_status(code) {
        return None;
    }
    match wait_hint::server_wait(headers, SystemTime::now()) {
        // 服务端给了明确指示：遵守，但超上限就不重试（模块顶裁定 3）。
        Some(w) => (w <= Duration::from_secs(RETRY_WAIT_CAP_SECS)).then_some(w),
        // 没有指示：指数退避。
        None => Some(backoff(attempt)),
    }
}

/// 429 与 5xx 属瞬时失败；其余 4xx（鉴权/参数/超窗/模型不存在）重发无益。
fn is_retryable_status(code: u16) -> bool {
    code == 429 || code >= 500
}

/// 传输层面的重试判定：只有「连接抖动」才重试（见模块顶裁定 4）。
fn transport_wait(e: &reqwest::Error, attempt: usize) -> Option<Duration> {
    if attempt >= MAX_RETRIES || !is_connection_jitter(e) {
        return None;
    }
    Some(backoff(attempt))
}

fn is_connection_jitter(e: &reqwest::Error) -> bool {
    // 读超时不算抖动：它是「真 stalls」信号，重发只会双倍等待；
    // 建连超时属于抖动（reqwest 把它计为 is_connect）。
    if e.is_timeout() {
        return e.is_connect();
    }
    e.is_connect() || e.is_request()
}

/// 指数退避：attempt 从 0 起，第 1 次重试等 1s、第 2 次等 2s。
fn backoff(attempt: usize) -> Duration {
    Duration::from_secs(BACKOFF_BASE_SECS * 2u64.saturating_pow(attempt as u32))
}

/// 预算耗尽后抛错。没发生过重试时原样返回（保住超窗标记等控制流信息）；
/// 重试过则在文案上追加次数，让用户知道「试过了」。能走到这里的只有
/// 429/5xx（其余状态不重试、attempt 恒 0），重写文案不影响超窗判定。
fn exhausted(err: anyhow::Error, attempt: usize) -> anyhow::Error {
    if attempt == 0 {
        return err;
    }
    anyhow!("{err}（已自动重试 {attempt} 次，仍失败）")
}

/// 传输错误翻译为面向用户的文案（原先散落在 stream/client 两处，统一到这里）。
fn map_transport_error(e: &reqwest::Error) -> anyhow::Error {
    if e.is_timeout() {
        anyhow!("连接失败（建连超时 {UPSTREAM_CONNECT_SECS}s）：{e}")
    } else {
        anyhow!("连接失败：{e}")
    }
}
