//! 由视图提交标记和提议，独立 RPC 核对持久化及正式链路。
use super::*;
fn tap(h: &mut UiHarness<'_>, container: &str, key: &str) {
    assert!(
        h.bounds_of(key).is_some(),
        "缺少 {key}，状态 {}",
        h.state_snapshot()
    );
    h.try_scroll_to(container, key).unwrap();
    h.click(key);
    h.park();
}
pub(super) fn exercise(h: &mut UiHarness<'_>, live: &Live, project: &str, spec: &str, sid: &str) {
    let list = || live.rpc("chain/source/list", json!({"projectId":project}));
    assert_eq!(list()["items"], json!([]));
    let messages = live.rpc("session/load", json!({"sessionId":sid}));
    let text = "目标：停止后";
    let msg = messages["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "user" && m["content"] == text)
        .unwrap();
    h.click("rail-chat");
    h.park();
    let local = h.vcx.update(|_, cx| {
        h.view
            .read(cx)
            .messages
            .iter()
            .find(|m| m.role == "user" && m.key.starts_with("local-"))
            .unwrap()
            .key
            .clone()
    });
    tap(
        h,
        "apiarist-message-scroll",
        &format!("source-reload-{local}"),
    );
    let mid = msg["id"].as_i64().unwrap();
    for op in ["open", "whole"] {
        tap(h, "apiarist-message-scroll", &format!("source-{op}-{mid}"));
    }
    let rows = list();
    let source = &rows["items"][0];
    let id = source["id"].as_str().unwrap();
    assert_eq!(source["quote"], text);
    let request = json!({"sessionId":sid,"messageId":mid,"hash":apiarist_core::audit::sha256_hex(text.as_bytes()),"start":0,"end":text.len()});
    let key = format!(
        "chain/source/mark-{}",
        apiarist_core::audit::sha256_hex(request.to_string().as_bytes())
    );
    let mark = json!({"projectId":project,"key":key,"request":request});
    let receipt = live.rpc("chain/source/mark", mark.clone());
    assert_eq!(receipt["id"], id);
    let req = live.rpc(
        "chain/requirement/add",
        json!({"specId":spec,"key":"R1","title":"原目标"}),
    );
    let chain = || live.rpc("chain/projection", json!({"specId":spec}));
    let current = || {
        live.rpc(
            GET,
            json!({"projectId":project,"specId":spec,"request":{"action":"current"}}),
        )
    };
    let before = chain();
    let published = current();
    assert!(published["page"]["stamp"]["version"].is_string());
    h.click("rail-industry");
    h.park();
    h.click("ind-tab-chain");
    h.park();
    tap(h, "ind-chain", &format!("ind-chain-{spec}"));
    let decide =
        |h: &mut UiHarness<'_>, op: &str| tap(h, "ind-chain", &format!("source-{op}-{id}"));
    decide(h, "ignore");
    assert_eq!(list()["items"][0]["state"], "ignored");
    decide(h, "restore");
    decide(h, "choose");
    let pending = list();
    assert_eq!(pending["items"][0]["state"], "pending");
    decide(
        h,
        &format!("target-{}", req["requirement"]["id"].as_str().unwrap()),
    );
    let request = json!({"id":id,"revision":pending["items"][0]["revision"],"action":{"associate":{"requirementId":req["requirement"]["id"],"specRevisionId":before["projection"]["revision"]["id"]}}});
    let key = format!(
        "chain/source/decide-{}",
        apiarist_core::audit::sha256_hex(request.to_string().as_bytes())
    );
    let repeat = json!({"projectId":project,"key":key,"request":request});
    assert_eq!(list()["items"][0]["state"], "proposed");
    let proposal = live.rpc("chain/source/decide", repeat.clone());
    assert_eq!(live.rpc("chain/source/mark", mark), receipt);
    let rows = list();
    assert_eq!(rows["items"].as_array().unwrap().len(), 1);
    assert_eq!(rows["items"][0]["state"], "proposed");
    assert_eq!(proposal["revision"], rows["items"][0]["revision"]);
    assert_eq!(rows["items"][0]["requirementId"], req["requirement"]["id"]);
    assert_eq!(chain(), before);
    assert_eq!(current(), published);
    decide(h, "remove");
    assert_eq!(live.rpc("chain/source/decide", repeat), proposal);
    assert_eq!(list()["items"][0]["state"], "pending");
    assert_eq!(chain(), before);
    assert_eq!(current(), published);
    h.click("rail-knowledge");
    h.park();
}
