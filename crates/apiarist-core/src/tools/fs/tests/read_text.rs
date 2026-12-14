//! fs 工具测试：read_file 文本输出带行号前缀（T0b / Q6 裁定）。

use super::common::*;
use super::*;

#[tokio::test]
async fn read_file_text_lines_carry_number_prefix() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    std::fs::write(wd.join("a.txt"), "alpha\n\nbeta").unwrap();

    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(4);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: wd.clone(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: false,
        orch_task_id: None,
        orch_scope_id: None,
    };

    let out = execute(
        &env,
        &mut cancel_rx,
        "read_file",
        &json!({ "path": "a.txt" }),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert!(
        out.output.contains("1→ alpha"),
        "第 1 行应带前缀：{}",
        out.output
    );
    assert!(
        out.output.contains("\n2→\n"),
        "空行只出行号、无尾随空格：{}",
        out.output
    );
    assert!(
        out.output.contains("3→ beta"),
        "第 3 行应带前缀：{}",
        out.output
    );
    assert!(
        out.output.contains("（共 3 行）"),
        "尾注不变：{}",
        out.output
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn read_file_with_offset_keeps_actual_line_numbers() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    std::fs::write(wd.join("a.txt"), "alpha\n\nbeta").unwrap();

    let broker = Broker::new();
    let store = temp_store(&root);
    let (out_tx, _out_rx) = mpsc::channel::<String>(4);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);
    let env = ToolEnv {
        session_id: "s1",
        working_dir: wd.clone(),
        sandbox: Sandbox {
            workspaces_root: root.join("workspaces"),
            session_dirs: vec![wd.clone()],
            trash_root: root.join("trash"),
        },
        broker: &broker,
        out_tx: &out_tx,
        mcp: None,
        store: &store,
        audit_only: false,
        orch_task_id: None,
        orch_scope_id: None,
    };

    let out = execute(
        &env,
        &mut cancel_rx,
        "read_file",
        &json!({ "path": "a.txt", "offset": 2 }),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert!(
        !out.output.contains("alpha"),
        "offset 之前的内容不应出现：{}",
        out.output
    );
    assert!(
        out.output.contains("3→ beta"),
        "行号应是实际行号：{}",
        out.output
    );
    assert!(
        out.output.contains("共 3 行，显示第 2–3 行"),
        "尾注不变：{}",
        out.output
    );
    let _ = std::fs::remove_dir_all(&root);
}
