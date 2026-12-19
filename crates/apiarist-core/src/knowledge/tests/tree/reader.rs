use super::*;
use crate::knowledge::{publication::Catalog, reader::call};
use serde_json::Value;
const GET: &str = "knowledge/reader/get";
const CHANGE: &str = "knowledge/reader/change";
const PUBLISH: &str = "knowledge/reader/publish";
fn params(f: &Case, r: Value) -> Value {
    json!({"projectId":"default","specId":f.spec,"request":r})
}

pub(super) fn capture(f: &Case, step: usize, request: Value, expected: &Catalog) {
    let mut query = params(f, request);
    if step != 19 {
        query["specId"] = Value::Null;
    }
    let result = call(&f.store, GET, &query).unwrap();
    assert_eq!(result["specId"], f.spec);
    assert_eq!(result["page"]["catalog"], json!(expected));
    if step != 19 {
        super::delivery::replay(f, step, &result);
    }
    if f.automatic == std::env::var_os("APIARIST_K08_AUTO").is_some()
        && std::env::var_os("APIARIST_K05_CAPTURE").is_some()
    {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/k05-replay");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{step}.json")), result.to_string()).unwrap();
    }
}
#[test]
fn adoption_needs_separate_confirmation_of_the_same_plan() {
    let f = Case::new();
    let id = f.submit(Change::Propose(proposal(&f.root, "all", Kind::Goal)));
    let get = |action: &str| {
        call(&f.store, GET, &params(&f, json!({"action":action}))).unwrap()["page"].clone()
    };
    let review = get("review");
    assert_eq!(review["items"][0]["id"], id);
    let adopt = params(
        &f,
        json!({"action":"change","baseline":review["revision"],"key":review["key"],"change":{"Adopt":id}}),
    );
    let plan = get("prepare");
    let publish = |p: &Value| {
        call(
            &f.store,
            PUBLISH,
            &params(
                &f,
                json!({"action":"publish","key":p["key"],"plan":p["plan"]}),
            ),
        )
    };
    assert!(call(&f.store, GET, &adopt).is_err());
    let receipt = call(&f.store, CHANGE, &adopt).unwrap();
    assert_eq!(call(&f.store, CHANGE, &adopt).unwrap(), receipt);
    assert!(publish(&plan).is_err());
    assert_eq!(get("current")["state"], "empty");
    let plan = get("prepare");
    let release = publish(&plan).unwrap();
    assert_eq!(publish(&plan).unwrap(), release);
    assert_eq!(get("current")["catalog"]["sentences"][&id]["text"], "all");
}
#[test]
fn refuses_spoofed_identity_and_foreign_scope() {
    let f = Case::new();
    let mut p = params(&f, json!({"action":"review"}));
    p["actor"] = json!("User");
    assert!(call(&f.store, GET, &p).is_err());
    let mut p = params(&f, json!({"action":"current"}));
    p["projectId"] = json!("elsewhere");
    assert!(call(&f.store, GET, &p).is_err());
    p["request"] = json!({"action":"history","version":"other"});
    assert!(call(&f.store, GET, &p).is_err());
}
