//! 独立进程运行，见 scripts/knowledge_live.py。真实 WS 收发，测试线程同步等回包。
mod reshape;
mod source;
mod workbench;
use super::*;
use apiarist_core::client::{EventClient, KernelClient};
use std::{env, fs, path::PathBuf, sync::Arc};

struct Live(EventClient, tokio::runtime::Runtime);
impl Live {
    fn rpc(&self, method: &str, params: Value) -> Value {
        self.1
            .block_on(self.0.call(method, params))
            .unwrap_or_else(|e| panic!("{method}: {e}"))
    }
    fn root(&self, project: &str, name: &str) -> (String, String) {
        let spec = self.rpc(
            "knowledge/spec/create",
            json!({"name":name,"projectId":project}),
        )["spec"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let req = json!({"action":"change","baseline":0,"key":"root","change":{"Create":{"parent":null,"environment":"demo","title":name}}});
        let node = self.rpc(
            "knowledge/reader/change",
            json!({"projectId":project,"specId":spec,"request":req}),
        )["page"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        (spec, node)
    }
}
impl KernelClient for Live {
    fn call<'a>(
        &'a self,
        method: &'a str,
        params: Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<Value>> + Send + 'a>>
    {
        let result = self.1.block_on(self.0.call(method, params));
        Box::pin(std::future::ready(result))
    }
}
fn page(h: &mut UiHarness<'_>) -> Value {
    h.vcx.update(|_, cx| h.view.read(cx).reader.page.clone())
}
fn press(h: &mut UiHarness<'_>, key: &str) {
    assert!(shown(h, key), "缺少 {key}，页面 {}", page(h));
    h.try_scroll_to("kn-reader-scroll", &format!("kn-reader-{key}"))
        .unwrap();
    click(h, key);
}
fn select(h: &mut UiHarness<'_>, spec: &str) {
    h.click(&format!("kn-spec-{spec}"));
    h.park();
    assert_eq!(
        h.vcx.update(|_, cx| h.view.read(cx).reader.spec.clone()),
        spec
    );
}
fn publish(h: &mut UiHarness<'_>) {
    press(h, "prepare-open");
    press(h, "publish");
    assert!(shown(h, "current"), "发布后未回读 {}", page(h));
}

#[gpui::test]
#[ignore = "由 scripts/knowledge_live.py 提供独立内核和回环服务"]
fn live_knowledge_roundtrip(cx: &mut TestAppContext) {
    let base = PathBuf::from(env::var_os("APIARIST_LIVE_FIXTURE").expect("请用 knowledge_live.py"));
    assert_eq!(
        base.join("data"),
        PathBuf::from(env::var_os("APIARIST_DATA_DIR").unwrap())
    );
    let root = base.join("project").canonicalize().unwrap();
    let (client, mut rx) = EventClient::spawn().unwrap();
    let live = Arc::new(Live(
        client,
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap(),
    ));
    let p = live.rpc(
        "project/create",
        json!({"name":"demo","rootDir":base.join("project")}),
    )["project"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    live.rpc("project/select", json!({"projectId":p}));
    let (a, n) = live.root(&p, "来源问题");
    let (b, other) = live.root(&p, "接收问题");
    let sid = live.rpc(
        "session/new",
        json!({"projectId":p,"workingDir":base.join("project")}),
    )["sessionId"]
        .as_str()
        .unwrap()
        .to_owned();
    let prompt = |text: &str| live.rpc("session/prompt", json!({"sessionId":sid,"text":text}));
    let read = |action: &str| {
        live.rpc(
            GET,
            json!({"projectId":p,"specId":a,"request":{"action":action}}),
        )["page"]
            .clone()
    };
    prompt("目标：开启前");
    let mut scene = Scene::new();
    scene.client = live.clone();
    let mut h = UiHarness::open(cx, scene);
    // GPUI 要求在测试线程唤醒视图。按请求边界转交真实 WS 事件。
    let mut deliver = |h: &mut UiHarness<'_>| {
        while let Ok(event) = rx.try_recv() {
            h.emit(event);
        }
        h.park();
    };
    deliver(&mut h);
    h.click(&format!("session-{sid}"));
    h.park();
    h.click("rail-knowledge");
    h.park();
    select(&mut h, &a);
    press(&mut h, "review-open");
    assert_eq!(page(&mut h)["items"], json!([]));
    press(&mut h, "watch-open");
    press(&mut h, &format!("watch-{n}"));
    assert_eq!(read("review")["watches"][&sid]["node"], n);
    h.click("rail-chat");
    h.park();
    h.type_text("composer-input", "目标：保留原句");
    if h.state_snapshot()["model_online"].is_null() {
        h.click("composer-send");
        h.park();
        assert_eq!(h.state_snapshot()["composer_value"], "目标：保留原句");
    }
    assert_eq!(
        h.state_snapshot()["model_online"],
        true,
        "{}",
        h.state_snapshot()
    );
    h.click("composer-send");
    h.park();
    deliver(&mut h);
    assert_eq!(
        read("review")["items"][0]["origin"]["quote"],
        "目标：保留原句"
    );
    h.click("rail-knowledge");
    h.park();
    select(&mut h, &a);
    press(&mut h, "review-open");
    press(&mut h, "watch-open");
    press(&mut h, "watch-off");
    assert_eq!(read("review")["watches"], json!({}));
    prompt("目标：停止后");
    deliver(&mut h);
    press(&mut h, "current-read");
    press(&mut h, "review-open");
    let review = page(&mut h);
    let items = review["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["origin"]["quote"], "目标：保留原句");
    let id = items[0]["id"].as_str().unwrap();
    assert!(shown(&mut h, &format!("quote-{id}")));
    press(&mut h, &format!("adopt-{id}"));
    assert_eq!(read("current")["state"], "empty");
    press(&mut h, "prepare-open");
    assert_eq!(read("current")["state"], "empty");
    press(&mut h, "publish");
    assert!(page(&mut h)["catalog"]["sentences"]
        .to_string()
        .contains("保留原句"));
    select(&mut h, &b);
    for key in [
        "review-open",
        "links-open",
        &format!("browse-{a}"),
        &format!("link-{n}"),
        "links-open",
        &format!("follow-{n}"),
    ] {
        press(&mut h, key);
    }
    assert!(shown(&mut h, "reference") && !shown(&mut h, "export-open"));
    assert_eq!(page(&mut h)["owner"], a);
    press(&mut h, "review-open");
    publish(&mut h);
    press(&mut h, "export-open");
    let preview = page(&mut h);
    let plan = &preview["plan"];
    let body = plan["content"].as_str().unwrap();
    assert!(body.contains(&other) && !body.contains(&n) && !body.contains("保留原句"));
    let dest = PathBuf::from(plan["destination"].as_str().unwrap());
    let backup = PathBuf::from(plan["recovery"].as_str().unwrap());
    assert_eq!(dest.parent(), Some(root.as_path()));
    assert_eq!(
        backup.parent(),
        Some(base.join("data").canonicalize().unwrap().as_path())
    );
    assert!(!dest.exists() && !backup.exists());
    fs::write(&dest, "手改").unwrap();
    press(&mut h, "export-confirm");
    assert!(shown(&mut h, "error"), "{}", page(&mut h));
    assert!(page(&mut h)["error"].as_str().unwrap().contains("手改"));
    assert!(!backup.exists());
    assert_eq!(fs::read_to_string(&dest).unwrap(), "手改");
    press(&mut h, "current-read");
    select(&mut h, &b);
    press(&mut h, "export-open");
    assert!(shown(&mut h, "export-conflict") && !shown(&mut h, "export-confirm"));
    fs::rename(&dest, root.join("manual.md")).unwrap();
    for key in ["current-read", "export-open", "export-confirm"] {
        press(&mut h, key);
    }
    assert!(shown(&mut h, "export-result"));
    for path in [dest, backup] {
        assert_eq!(fs::read_to_string(path).unwrap(), body);
    }
    source::exercise(&mut h, &live, &p, &a, &sid);
    reshape::exercise(&mut h, &live, &p, &a, &n, &other);
    workbench::exercise(&mut h, &live, &base, &p, &sid);
}
