//! 判定输出的严格解析：宁可判失败也不猜测。

use super::super::parse::parse_intent;

#[test]
fn parse_accepts_plain_and_fenced_json() {
    let ok = parse_intent(r#"{"intent":"coding-task","confidence":0.81,"reason":"要求改代码"}"#)
        .unwrap();
    assert!(ok.as_context_note().contains("coding-task"));
    assert!(ok.as_context_note().contains("不作为授权"));

    let fenced = parse_intent("```json\n{\"intent\":\"explain\",\"confidence\":2}\n```").unwrap();
    // 围栏要剥掉，越界的 confidence 夹回 1.0
    assert_eq!(fenced.confidence(), 1.0);
    assert!(!fenced.is_unrecognized());
}

#[test]
fn parse_rejects_anything_the_model_invented() {
    // 空文本 / 没有 JSON / 缺 intent / 词表外的值 / 闭合括号缺失
    for bad in [
        "",
        "这是一段自然语言，没有大括号",
        r#"{"confidence":0.5,"reason":"没给 intent"}"#,
        r#"{"intent":"refactor-code","confidence":0.9,"reason":"词表外"}"#,
        r#"{"intent":"chat","confidence":0.9"#,
    ] {
        let e = parse_intent(bad).expect_err("必须判为失败，不能猜测");
        assert!(!e.to_string().is_empty());
    }
    // NONE 是合法取值（主动拒识），不是解析失败
    let none = parse_intent(r#"{"intent":"NONE","confidence":0.2,"reason":""}"#).unwrap();
    assert!(none.is_unrecognized());
}
