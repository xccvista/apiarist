//! fs 工具测试：图片文件作为图像块返回（C16）。

use super::common::*;
use super::*;

fn tiny_png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([12, 34, 56, 255]));
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .expect("测试内编码 PNG 不应失败");
    buf.into_inner()
}

#[tokio::test]
async fn read_file_returns_image_part_for_png() {
    let root = temp_root();
    let wd = root.join("wd");
    std::fs::create_dir_all(&wd).unwrap();
    std::fs::write(wd.join("shot.png"), tiny_png(32, 16)).unwrap();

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
        &json!({ "path": "shot.png" }),
    )
    .await;

    assert!(out.ok, "{}", out.output);
    assert_eq!(out.images.len(), 1, "应附带 1 张图像块");
    assert_eq!(out.images[0].mime_type, "image/png");
    assert_eq!((out.images[0].width, out.images[0].height), (32, 16));
    assert!(out.output.contains("图片已作为图像附加"));
    let _ = std::fs::remove_dir_all(&root);
}
