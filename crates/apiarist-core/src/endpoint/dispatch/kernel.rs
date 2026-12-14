//! dispatch 分支：kernel（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_kernel_1(
    app: &Arc<App>,
    method: &str,
    _params: &Value,
    id: Value,
) -> String {
    match method {
        "kernel/shutdown" => {
            let tx = app.shutdown.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                // 通知路径：接收端已退出说明停机流程已在进行，刻意静默。
                let _ = tx.send(true);
            });
            result_frame(id, json!({ "ok": true }))
        }

        _ => UNHANDLED.to_string(),
    }
}
