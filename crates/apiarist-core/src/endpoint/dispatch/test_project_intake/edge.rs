#![cfg(test)]

//! dispatch 测试：历史变化与未勾选来源变化边界。

use super::*;

#[tokio::test]
async fn confirm_rpc_rejects_changed_history_before_writing() {
    let f = fixture("MARKER_RPC_HISTORY");
    let preview = Preview::analyze_scope(&f.root, &["README.md".into()], true).unwrap();
    let params = json!({
        "projectId": f.project,
        "root": preview.root(),
        "selectedFiles": file_claims(&preview, &[1]),
        "selectedHistory": history_claims(&preview, &[1]),
    });
    git(
        &f.root,
        &[
            "commit",
            "--amend",
            "-q",
            "-m",
            "暂存前改写 MARKER_RPC_HISTORY",
        ],
    );

    let out = call(&f, "project/intake/confirm", params);

    assert!(
        out["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("历史已变化，请重新分析"),
        "{out}"
    );
    assert_eq!(count(&f, "kn_releases"), 0);
    assert_eq!(count(&f, "kn_project_history"), 0);
}

#[tokio::test]
async fn confirm_rpc_ignores_changed_unselected_file() {
    let f = fixture("MARKER_RPC_UNSELECTED");
    let preview =
        Preview::analyze_scope(&f.root, &["README.md".into(), "src.rs".into()], false).unwrap();
    let params = json!({
        "projectId": f.project,
        "root": preview.root(),
        "selectedFiles": file_claims(&preview, &[1]),
    });
    std::fs::write(f.root.join("src.rs"), "fn main() { changed }\n").unwrap();

    let out = call(&f, "project/intake/confirm", params);

    assert!(out.get("error").is_none(), "{out}");
    assert_eq!(out["result"]["published"]["changed"], true);
    assert_eq!(count(&f, "kn_project_sources"), 1);
    let path: String = f
        .app
        .store
        .conn()
        .query_row("SELECT path FROM kn_project_sources", [], |row| row.get(0))
        .unwrap();
    assert_eq!(path, "README.md");
}

#[tokio::test]
async fn intake_rpc_rejects_root_from_another_project() {
    let f = fixture("MARKER_RPC_ROOT");
    let other = temp_dir("project-intake-other-root");
    std::fs::write(other.join("doc.md"), "other project doc").unwrap();
    let preview = Preview::analyze_scope(&other, &["doc.md".into()], false).unwrap();
    let out = call(
        &f,
        "project/intake/confirm",
        json!({
            "projectId": f.project,
            "root": preview.root(),
            "selectedFiles": file_claims(&preview, &[1]),
        }),
    );

    assert!(
        out["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("来源目录与项目工作目录不一致"),
        "{out}"
    );
    assert_eq!(count(&f, "kn_releases"), 0);
    assert_eq!(count(&f, "kn_project_sources"), 0);
    assert_eq!(count(&f, "kn_project_history"), 0);
}

#[tokio::test]
async fn intake_rpc_rejects_unbound_project_before_writing() {
    let f = fixture("MARKER_RPC_UNBOUND");
    let preview = Preview::analyze_scope(&f.root, &[], true).unwrap();
    let out = call(
        &f,
        "project/intake/retain",
        json!({
            "projectId": "default",
            "root": preview.root(),
            "selectedHistory": history_claims(&preview, &[1]),
        }),
    );

    assert!(
        out["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("项目尚未绑定工作目录"),
        "{out}"
    );
    assert_eq!(count(&f, "kn_project_history"), 0);
    assert_eq!(count(&f, "specs"), 0);
}

#[tokio::test]
async fn intake_rpc_rejects_unknown_fields_without_writing() {
    let f = fixture("MARKER_RPC_UNKNOWN");
    let preview = Preview::analyze_scope(&f.root, &[], true).unwrap();
    let out = call(
        &f,
        "project/intake/retain",
        json!({
            "projectId": f.project,
            "root": preview.root(),
            "selectedHistory": history_claims(&preview, &[1]),
            "extra": true,
        }),
    );

    assert!(
        out["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("项目接入请求参数无效"),
        "{out}"
    );
    let empty = call(
        &f,
        "project/intake/status",
        json!({"projectId": f.project, "extra": true}),
    );
    assert!(
        empty["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("项目接入请求参数无效"),
        "{empty}"
    );
    assert_eq!(count(&f, "kn_project_history"), 0);
    assert_eq!(count(&f, "specs"), 0);
}
