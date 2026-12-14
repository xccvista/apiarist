//! edit_file 工具主体测试（匹配与参数容错接线）：走真实 `execute()` 分发 + 真实
//! temp IO。匹配梯 / 守卫 / 文案的纯函数层已由 `fs/edit/tests/` 覆盖，这里只测
//! 接线面。读档拒绝 / worker 边界 / 快照审计 / 写回风格见 `edit_tool_write.rs`。

use super::common::ToolFixture;
use super::*;

#[tokio::test]
async fn edit_file_replaces_unique_exact_match() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "hello world\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "edits": [{"old_string": "hello", "new_string": "hi"}]}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "hi world\n");
    assert!(out.output.contains("已替换 1 处"), "{}", out.output);
}

#[tokio::test]
async fn edit_file_replace_all_counts_every_occurrence() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "ab ab ab\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "replace_all": true,
                "edits": [{"old_string": "ab", "new_string": "X"}]}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "X X X\n");
    // 自计数回显由内核做（§5.5 第 5 条），不信模型自述。
    assert!(out.output.contains("已替换 3 处"), "{}", out.output);
}

#[tokio::test]
async fn edit_file_miss_reports_reload_hint_and_leaves_file() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "alpha\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "edits": [{"old_string": "zzz", "new_string": "Z"}]}),
    )
    .await;

    assert!(!out.ok, "未命中必须失败");
    assert!(out.output.contains("未找到匹配"), "{}", out.output);
    assert!(
        out.output.contains("read_file"),
        "未命中文案要带重读引导（§5.4）：{}",
        out.output
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "alpha\n");
}

#[tokio::test]
async fn edit_file_batch_failure_writes_nothing() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "alpha\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    // 第 1 条能命中、第 2 条未命中：整次原子（Q5），第 1 条也不落盘。
    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "edits": [
            {"old_string": "alpha", "new_string": "A"},
            {"old_string": "zzz", "new_string": "Z"}
        ]}),
    )
    .await;

    assert!(!out.ok);
    assert!(out.output.contains("第 2/2 条替换失败"), "{}", out.output);
    assert!(out.output.contains("整次未落盘"), "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "alpha\n");
}

#[tokio::test]
async fn edit_file_accepts_edits_as_json_string() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "hello world\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    // 小模型实测高频行为：edits 发成 JSON 字符串（§5.1 输入容错）。
    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt",
                "edits": r#"[{"old_string": "hello", "new_string": "hi"}]"#}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "hi world\n");
}

#[tokio::test]
async fn edit_file_requires_nonempty_edits_array() {
    let fx = ToolFixture::new();
    std::fs::write(fx.wd.join("note.txt"), "x\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt"}),
    )
    .await;
    assert!(!out.ok);
    assert!(out.output.contains("缺少 edits"), "{}", out.output);

    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "edits": []}),
    )
    .await;
    assert!(!out.ok);
    assert!(out.output.contains("不能为空"), "{}", out.output);
    assert_eq!(
        std::fs::read_to_string(fx.wd.join("note.txt")).unwrap(),
        "x\n",
        "参数校验失败不得碰文件"
    );
}

#[tokio::test]
async fn edit_file_strips_pasted_line_number_prefixes() {
    let fx = ToolFixture::new();
    let target = fx.wd.join("note.txt");
    std::fs::write(&target, "alpha\nbeta\n").unwrap();
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    // 模型把 read 输出的 `N→ ` 前缀误粘进 old_string（§5.2 高频错误）：
    // 每行都呈前缀形态才剥前缀重试，成功要如实说明。
    // 契约只剥 old_string 的前缀（mcode 证据口径），new_string 原样应用。
    let out = execute(
        &fx.env(false),
        &mut cancel_rx,
        "edit_file",
        &json!({"path": "note.txt", "edits": [
            {"old_string": "1→ alpha\n2→ beta", "new_string": "one\ntwo"}
        ]}),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert!(out.output.contains("已忽略行号前缀匹配"), "{}", out.output);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "one\ntwo\n");
}
