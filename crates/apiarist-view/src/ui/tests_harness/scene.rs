//! 场景：内核应答表（`FakeKernel`）+ 事件通道 + 预设场景。
//!
//! `FakeKernel` 按方法名查表回值并**记账**每次调用（方法 + 参数），
//! 供「这一路交互到底发了哪些 RPC」断言——只断言界面变化验不出交互穿透。
//! 未登记的方法返回 `Value::Null`（各 `parse_*` 对 Null 一律回落空集合）。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use apiarist_core::client::{KernelClient, KernelEvent};
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

/// `KernelClient::call` 的返回类型（`BoxFuture` 的展开式），避免为测试引新依赖别名。
type CallBox<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value>> + Send + 'a>>;

/// `when` 是否为 `params` 的子集（只比顶层键，值必须完全相等）。
///
/// 内核的列表类方法把筛选交给服务端（`audit/list` 的 `action`、`asset/list` 的
/// `state`…），假内核若无视参数就验不出「点了筛选、列表没变」这类缺陷。
fn matches(when: &Value, params: &Value) -> bool {
    match (when.as_object(), params.as_object()) {
        (Some(w), Some(p)) => w.iter().all(|(k, v)| p.get(k) == Some(v)),
        // 空 `when` 表示「任意参数都命中」；`when` 非对象是写错的规则，不命中。
        (Some(w), None) => w.is_empty(),
        _ => false,
    }
}

/// 内存假内核：查表回值 + 调用记账 + 按方法扣住应答。测试代码，`unwrap` 允许。
#[derive(Default)]
pub(crate) struct FakeKernel {
    replies: Mutex<HashMap<String, Value>>,
    /// 参数感知的应答规则 `(方法, when, 返回值)`：命中即覆盖 [`FakeKernel::replies`]，
    /// 先登记先命中。
    conditionals: Mutex<Vec<(String, Value, Value)>>,
    /// 按调用次序应答：同方法多次调用逐个消耗登记值，耗尽回落静态表。
    /// 「作答前后 orchestration/status 返回不同快照」这类时序全靠它。
    seqs: Mutex<HashMap<String, VecDeque<Value>>>,
    errors: Mutex<HashMap<String, String>>,
    calls: Mutex<Vec<(String, Value)>>,
    /// `begin_hold` 登记的接收端：下一次该方法的调用会**扣住**直到 `release`。
    holds: Mutex<HashMap<String, Vec<oneshot::Receiver<()>>>>,
    /// `begin_hold` 登记的发送端：`release` 时放行被扣住的调用。
    keepers: Mutex<HashMap<String, Vec<oneshot::Sender<()>>>>,
    /// 已完成应答的方法名（按完成顺序，可重复）：用于确定性等待在途回包落地。
    completed: Mutex<Vec<String>>,
}

impl FakeKernel {
    /// 只替换未来请求的默认值，已经挂起的调用仍携带原快照。
    pub fn set_reply(&self, method: &str, value: Value) {
        self.replies.lock().unwrap().insert(method.into(), value);
    }

    /// 已到达内核面的 RPC 方法名（按调用顺序，可重复）。
    pub fn rpc_methods(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|(m, _)| m.clone())
            .collect()
    }

    /// 是否收到过某方法的调用。
    pub fn saw_call(&self, method: &str) -> bool {
        self.calls.lock().unwrap().iter().any(|(m, _)| m == method)
    }

    /// 某方法的调用是否已完成应答（用于等待在途回包被视图处理）。
    pub fn completed(&self, method: &str) -> bool {
        self.completed.lock().unwrap().iter().any(|m| m == method)
    }

    /// 是否收到过**参数符合 `when`** 的调用（筛选/建单类交互必须带对参数）。
    pub fn saw_call_with(&self, method: &str, when: &Value) -> bool {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .any(|(m, p)| m == method && matches(when, p))
    }

    /// 扣住某方法的下一次调用：应答要等 [`FakeKernel::release`] 才返回。
    ///
    /// 流式场景的确定性全靠它：「发送 → 流式增量 → 收尾」的先后不再赌线程调度。
    pub fn begin_hold(&self, method: &str) {
        let (tx, rx) = oneshot::channel();
        self.holds
            .lock()
            .unwrap()
            .entry(method.to_string())
            .or_default()
            .push(rx);
        self.keepers
            .lock()
            .unwrap()
            .entry(method.to_string())
            .or_default()
            .push(tx);
    }

    /// 放行被 [`FakeKernel::begin_hold`] 扣住的第一次调用。
    pub fn release(&self, method: &str) {
        if let Some(tx) = self.keepers.lock().unwrap().get_mut(method).and_then(|v| {
            if v.is_empty() {
                None
            } else {
                Some(v.remove(0))
            }
        }) {
            // 接收端已被取走说明调用已发生；发送失败只可能是已释放过，忽略。
            let _ = tx.send(());
        }
    }
}

impl KernelClient for FakeKernel {
    fn call<'a>(&'a self, method: &'a str, params: Value) -> CallBox<'a> {
        // 同步记账，不等 future 被 poll：断言才有确定性。
        let params_for_match = params.clone();
        let completion = method.to_string();
        self.calls
            .lock()
            .unwrap()
            .push((method.to_string(), params));
        let err = self.errors.lock().unwrap().get(method).cloned();
        // 次序应答优先：取走队首；队列空了回落条件表 / 静态表。
        let seq_reply = self
            .seqs
            .lock()
            .unwrap()
            .get_mut(method)
            .and_then(|q| q.pop_front());
        let reply = seq_reply
            .or_else(|| {
                self.conditionals
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|(m, when, _)| m == method && matches(when, &params_for_match))
                    .map(|(_, _, v)| v.clone())
            })
            .or_else(|| self.replies.lock().unwrap().get(method).cloned());
        // 有登记扣住就把接收端取走：future 里先等放行再回值。
        let held = self.holds.lock().unwrap().get_mut(method).and_then(|v| {
            if v.is_empty() {
                None
            } else {
                Some(v.remove(0))
            }
        });
        Box::pin(async move {
            if let Some(rx) = held {
                // 发送端被丢弃（场景没 release 就结束）也照常回值，不让 future 悬死。
                let _ = rx.await;
            }
            self.completed.lock().unwrap().push(completion);
            match err {
                Some(msg) => anyhow::bail!("{msg}"),
                None => Ok(reply.unwrap_or(Value::Null)),
            }
        })
    }
}

/// 一个可驱动的测试场景：假内核 + 事件发送端（接收端建窗时取走）。
pub(crate) struct Scene {
    pub fake: Arc<FakeKernel>,
    pub client: Arc<dyn KernelClient + Send + Sync>,
    pub tx: UnboundedSender<KernelEvent>,
    rx: Option<UnboundedReceiver<KernelEvent>>,
}

impl Scene {
    /// 空场景仅提供内核默认活动项目，其余 RPC 回 Null。
    pub fn new() -> Self {
        let fake = Arc::new(FakeKernel::default());
        fake.set_reply(
            "project/list",
            json!({"activeProjectId":"default","projects":[{"id":"default","name":"默认项目"}]}),
        );
        let client: Arc<dyn KernelClient + Send + Sync> = fake.clone();
        let (tx, rx) = unbounded_channel();
        Scene {
            fake,
            client,
            tx,
            rx: Some(rx),
        }
    }

    /// 登记某方法的应答。
    pub fn fail(self, method: &str, message: &str) -> Self {
        self.fake
            .errors
            .lock()
            .unwrap()
            .insert(method.into(), message.into());
        self
    }
    pub fn reply(self, method: &str, v: Value) -> Self {
        self.fake.set_reply(method, v);
        self
    }

    /// 登记一组**按调用次序**的应答：第 1 次调用回 `values[0]`、第 2 次回
    /// `values[1]`……耗尽后回落 [`reply`](Self::reply) 静态表。用来表达
    /// 「动作前后同一方法返回不同值」的时序（如作答前后的 orchestration/status）。
    pub fn reply_seq(self, method: &str, values: Vec<Value>) -> Self {
        self.fake
            .seqs
            .lock()
            .unwrap()
            .insert(method.to_string(), values.into());
        self
    }

    /// 登记一条**按参数选择**的应答：`when` 全部命中调用参数才返回 `v`，
    /// 且优先于 [`reply`](Self::reply)。用来喂服务端筛选类方法。
    pub fn reply_when(self, method: &str, when: Value, v: Value) -> Self {
        self.fake
            .conditionals
            .lock()
            .unwrap()
            .push((method.to_string(), when, v));
        self
    }

    /// 建窗时取走事件接收端（只能取一次）。
    pub fn into_rx(mut self) -> UnboundedReceiver<KernelEvent> {
        self.rx.take().expect("事件接收端只能被取走一次")
    }
}

impl Scene {
    /// 两个会话 + 预载历史消息 + 一个在线的默认模型端点，够驱动
    /// 「选中 → 发送 → 流式 → 回复」主流程。
    ///
    /// 端点必须预置：发送被 `block_send_if_model_offline` 门禁拦着，
    /// 没有端点时产品行为就是「未配置模型端点」——场景要如实走这条路。
    ///
    /// `session/load` 不区分会话 id（假内核按方法查表），s1 / s2 载入同一份历史；
    /// 需要区分时给场景单独 `reply`。
    pub fn session_two() -> Self {
        Self::new()
            .reply(
                "_apiarist/model/list",
                json!({"endpoints": [
                    {"id": "ep1", "name": "本地", "is_default": true, "models": ["m1"]}
                ]}),
            )
            .reply(
                "_apiarist/model/check",
                json!({"online": true, "latencyMs": 3}),
            )
            .reply(
                "session/list",
                json!({"sessions": [
                    {"id": "s1", "name": "会话一", "status": "active",
                     "working_dir": "/tmp/apiarist-harness-w1", "unread_count": 0},
                    {"id": "s2", "name": "会话二", "status": "active", "unread_count": 0}
                ]}),
            )
            .reply(
                "session/load",
                json!({
                    "session": {"working_dir": "/tmp/apiarist-harness-w1"},
                    "messages": [
                        {"id": 1, "role": "user", "content": "你好"},
                        {"id": 2, "role": "assistant", "content": "你好！需要我做什么？"}
                    ]
                }),
            )
    }
}
