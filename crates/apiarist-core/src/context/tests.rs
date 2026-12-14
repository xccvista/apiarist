//! C16 历史回灌测试：`attach_images` 的四路分支（附带 / 无视觉降级 / 旧图占位 /
//! 缓存丢失占位）与单条 3 张上限。图片元数据直接指向临时目录里的真实 PNG，
//! 不依赖进程级数据目录。

use std::io::Cursor;
use std::path::Path;

use serde_json::{json, Value};

use crate::context::build_messages;
use crate::state::Store;
use crate::tool_profile::{EndpointCaps, ToolCallProfile};

fn temp_dir(tag: &str) -> crate::testkit::TempDir {
    crate::testkit::temp_dir(&format!("context-{tag}"))
}

/// 生成一张真实可解码的小 PNG 并落盘，返回文件路径（供 `tool_json.images` 引用）。
fn png_file(dir: &Path, tag: &str) -> String {
    let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 20, 30, 255]));
    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .expect("测试内编码 PNG 不应失败");
    let path = dir.join(format!("{tag}.png"));
    std::fs::write(&path, buf.into_inner()).expect("测试 PNG 应可写入");
    path.to_string_lossy().into_owned()
}

fn image_meta(path: &str) -> Value {
    json!({ "path": path, "mimeType": "image/png", "width": 8, "height": 8, "bytes": 67 })
}

fn setup() -> (Store, crate::testkit::TempDir, String) {
    let dir = temp_dir("db");
    let store = Store::open(&dir.join("apiarist.db")).expect("临时库应可打开");
    store.ensure_default_project().expect("默认项目应可创建");
    let sess = store
        .create_session("s", None, None, None, None, "main")
        .expect("会话应可创建");
    (store, dir, sess.id)
}

/// 落一条带图工具结果（tool_json 形态与 `agent/tools/batch.rs::record_tool_result` 一致）。
fn add_tool_row(store: &Store, session_id: &str, call_id: &str, images: Vec<Value>) {
    let tj = json!({
        "toolCallId": call_id,
        "name": "read_file",
        "arguments": "{}",
        "ok": true,
        "images": images,
    });
    store
        .add_message_full(
            session_id,
            "tool",
            "（图片已作为图像附加）",
            None,
            None,
            Some(&tj),
        )
        .expect("工具结果应可落库");
}

fn build(
    store: &Store,
    session_id: &str,
    work: &Path,
    vision: bool,
) -> Vec<crate::provider::ChatMessage> {
    build_messages(
        store,
        session_id,
        40,
        "你是 apiarist",
        work,
        EndpointCaps {
            profile: ToolCallProfile::Generic,
            vision,
        },
    )
    .expect("上下文应可组装")
}

fn tool_msgs(msgs: &[crate::provider::ChatMessage]) -> Vec<&crate::provider::ChatMessage> {
    msgs.iter().filter(|m| m.role == "tool").collect()
}

#[test]
fn vision_endpoint_reattaches_latest_cached_image() {
    let (store, dir, sess) = setup();
    let img_dir = temp_dir("img");
    add_tool_row(
        &store,
        &sess,
        "c1",
        vec![image_meta(&png_file(&img_dir, "a"))],
    );

    let msgs = build(&store, &sess, &dir, true);
    let tools = tool_msgs(&msgs);
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].images.len(), 1, "最近一条带图结果应重新附带图像块");
    assert!(
        !tools[0].content.contains("已省略"),
        "附带成功时不得出现降级文案：{}",
        tools[0].content
    );
}

#[test]
fn only_the_latest_image_bearing_result_keeps_its_images() {
    let (store, dir, sess) = setup();
    let img_dir = temp_dir("img");
    add_tool_row(
        &store,
        &sess,
        "c1",
        vec![image_meta(&png_file(&img_dir, "old"))],
    );
    add_tool_row(
        &store,
        &sess,
        "c2",
        vec![image_meta(&png_file(&img_dir, "new"))],
    );

    let msgs = build(&store, &sess, &dir, true);
    let tools = tool_msgs(&msgs);
    assert_eq!(tools.len(), 2);
    assert!(
        tools[0].images.is_empty(),
        "旧图不得重复计费，应替换为文本占位"
    );
    assert!(
        tools[0].content.contains("历史图片已省略"),
        "旧图占位文案缺失：{}",
        tools[0].content
    );
    assert_eq!(tools[1].images.len(), 1, "最近一条应附带图像块");
}

#[test]
fn non_vision_endpoint_omits_images_with_explicit_note() {
    let (store, dir, sess) = setup();
    let img_dir = temp_dir("img");
    add_tool_row(
        &store,
        &sess,
        "c1",
        vec![image_meta(&png_file(&img_dir, "a"))],
    );

    let msgs = build(&store, &sess, &dir, false);
    let tools = tool_msgs(&msgs);
    assert_eq!(tools.len(), 1);
    assert!(tools[0].images.is_empty(), "无视觉端点绝不携带图像块");
    assert!(
        tools[0].content.contains("该模型不支持图片输入"),
        "无视觉必须显式降级而非静默丢弃：{}",
        tools[0].content
    );
}

#[test]
fn missing_cache_file_degrades_to_placeholder() {
    let (store, dir, sess) = setup();
    add_tool_row(
        &store,
        &sess,
        "c1",
        vec![image_meta("/nonexistent/lost.png")],
    );

    let msgs = build(&store, &sess, &dir, true);
    let tools = tool_msgs(&msgs);
    assert_eq!(tools.len(), 1);
    assert!(tools[0].images.is_empty(), "缓存丢失不得报错阻断组装");
    assert!(
        tools[0].content.contains("图片缓存已丢失"),
        "缓存丢失必须留占位说明：{}",
        tools[0].content
    );
}

#[test]
fn more_than_three_images_are_capped_with_note() {
    let (store, dir, sess) = setup();
    let img_dir = temp_dir("img");
    let metas: Vec<Value> = (0..4)
        .map(|i| image_meta(&png_file(&img_dir, &format!("m{i}"))))
        .collect();
    add_tool_row(&store, &sess, "c1", metas);

    let msgs = build(&store, &sess, &dir, true);
    let tools = tool_msgs(&msgs);
    assert_eq!(
        tools[0].images.len(),
        crate::multimodal::MAX_IMAGES_PER_RESULT,
        "单条工具结果最多附带 3 张"
    );
    assert!(
        tools[0].content.contains("其余 1 张图片已省略"),
        "超出部分必须留文本说明：{}",
        tools[0].content
    );
}
