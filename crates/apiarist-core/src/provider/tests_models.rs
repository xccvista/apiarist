use super::*;

/// 观测字段按 `/models` 实际结构解析：窗口、能力、推理强度与就绪状态；
/// 部署内部信息（owned_by / 显卡 / 槽位）不进描述符。
#[test]
fn parse_descriptors_keeps_only_observable_fields() {
    let body = r#"{"object":"list","data":[
            {"id":"qwen4-35b-a3b-iq8r","owned_by":"local","max_model_len":262144,
             "state":"resident","gpu":"cuda:0",
             "capabilities":{"image":true,"tools":true,"reasoning":true,
                             "reasoning_efforts":["none","minimal","low","high","xhigh"]}},
            {"id":"nemochonk-nano","max_model_len":1048576,"state":"cold",
             "capabilities":{"image":true,"tools":true,"reasoning":true,
                             "reasoning_efforts":["none","low","max"]}}
        ]}"#;
    let list = parse_model_descriptors(body).expect("应可解析");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "qwen4-35b-a3b-iq8r");
    assert_eq!(list[0].context_window, Some(262_144));
    assert_eq!(list[0].state.as_deref(), Some("resident"));
    assert_eq!(list[0].vision, Some(true));
    assert_eq!(list[0].tool_calling, Some(true));
    assert_eq!(list[0].reasoning, Some(true));
    assert_eq!(list[0].reasoning_efforts.len(), 5);
    assert_eq!(list[1].context_window, Some(1_048_576));
    assert_eq!(list[1].state.as_deref(), Some("cold"));
    let json = serde_json::to_string(&list[0]).expect("序列化");
    assert!(
        !json.contains("owned_by") && !json.contains("gpu"),
        "部署内部信息不得进描述符: {json}"
    );
}

/// 缺失或异常字段留空不猜：过小窗口丢弃、非字符串 id 跳过、空体返回空清单。
#[test]
fn parse_descriptors_does_not_guess_missing_fields() {
    let list = parse_model_descriptors(
        r#"{"data":[{"id":"bare"},{"id":"  "},{"id":"tiny","max_model_len":16},
                        {"id":"odd","capabilities":{"image":"yes"}}]}"#,
    )
    .expect("应可解析");
    let ids: Vec<&str> = list.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, vec!["bare", "tiny", "odd"]);
    assert_eq!(list[0].context_window, None);
    assert_eq!(list[0].vision, None);
    assert_eq!(list[1].context_window, None, "低于 MIN_WINDOW 的窗口不当真");
    assert_eq!(list[2].vision, None, "非布尔能力不猜");
    assert!(parse_model_descriptors("{}").expect("空对象").is_empty());
    assert!(parse_model_descriptors("not json").is_err());
}
