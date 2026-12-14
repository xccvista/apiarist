use super::*;
use std::io::Cursor;

fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]));
    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .expect("测试内编码 PNG 不应失败");
    buf.into_inner()
}

#[test]
fn mime_mapping_is_extension_based() {
    assert_eq!(mime_from_path(Path::new("a.PNG")), Some("image/png"));
    assert_eq!(mime_from_path(Path::new("a.jpeg")), Some("image/jpeg"));
    assert_eq!(mime_from_path(Path::new("a.webp")), Some("image/webp"));
    assert_eq!(mime_from_path(Path::new("a.gif")), Some("image/gif"));
    assert_eq!(mime_from_path(Path::new("a.txt")), None);
    assert_eq!(mime_from_path(Path::new("noext")), None);
    assert!(is_supported_mime("IMAGE/PNG"));
    assert!(!is_supported_mime("image/svg+xml"));
}

#[test]
fn small_image_passes_through_unchanged() {
    let raw = png_bytes(100, 50);
    let img = prepare_bytes(&raw, "image/png").expect("应能解码");
    assert_eq!((img.width, img.height), (100, 50));
    assert_eq!(img.mime_type, "image/png");
    assert_eq!(img.bytes, raw.len());
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(&img.data)
        .expect("base64 应合法");
    assert_eq!(decoded, raw, "未超限时不应重编码");
}

#[test]
fn oversized_image_is_downscaled_to_max_edge() {
    let raw = png_bytes(2000, 1000);
    let img = prepare_bytes(&raw, "image/png").expect("应能解码");
    assert_eq!(img.width, MAX_EDGE);
    assert!(img.height < 1000, "应按比例缩小");
    assert_eq!(img.mime_type, "image/png");
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(&img.data)
        .expect("base64 应合法");
    let dims = image::load_from_memory(&decoded).expect("重编码结果应可解码");
    assert_eq!((dims.width(), dims.height()), (img.width, img.height));
}

#[test]
fn token_estimate_uses_anthropic_grid() {
    assert_eq!(estimate_tokens(28, 28), 1);
    assert_eq!(estimate_tokens(29, 28), 2);
    assert_eq!(estimate_tokens(1568, 784), 56 * 28);
    assert_eq!(estimate_tokens(0, 0), 1, "不得返回 0");
}

#[test]
fn persist_is_idempotent_and_reloadable() {
    let dir = std::env::temp_dir().join(format!("apiarist-mm-test-{}", std::process::id()));
    let img = prepare_bytes(&png_bytes(64, 32), "image/png").expect("应能解码");
    let p1 = persist_to(&dir, &img).expect("落盘应成功");
    let p2 = persist_to(&dir, &img).expect("重复落盘应成功");
    assert_eq!(p1, p2, "按内容哈希命名应幂等");
    assert!(p1.is_file());
    let back = from_cached(&p1, &img.mime_type).expect("回读应成功");
    assert_eq!(back.data, img.data);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replay_policy_prefers_capability_then_recency() {
    use ImageReplay::*;
    assert_eq!(replay_policy(false, true), OmitUnsupported);
    assert_eq!(replay_policy(false, false), OmitUnsupported);
    assert_eq!(replay_policy(true, false), OmitOld);
    assert_eq!(replay_policy(true, true), Attach);
}

#[test]
fn invalid_bytes_report_decode_error() {
    let err = prepare_bytes(b"not an image", "image/png").expect_err("非图片应报错");
    assert!(err.to_string().contains("图片解码失败"));
}
