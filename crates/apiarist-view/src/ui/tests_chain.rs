//! 链路视图测试。

#![cfg(test)]

#[cfg(test)]
mod chain_view_tests {
    use crate::ui::chain_view::chain_segment_lines;
    use serde_json::json;

    #[test]
    fn null_projection_yields_all_eight_segments_as_absent() {
        let lines = chain_segment_lines(&serde_json::Value::Null);
        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0].id, "intent");
        assert_eq!(lines[7].id, "trace");
        for line in &lines {
            assert_eq!(line.status, "absent");
            assert!(line.summary.contains("缺少"));
            assert!(line.items.is_empty());
        }
    }

    #[test]
    fn missing_segments_are_filled_without_presetting_done() {
        let projection = json!({
            "segments": [{
                "id": "intent",
                "name": "意图 INTENT",
                "status": "done",
                "summary": "1 条需求定义",
                "items": [{
                    "requirement_key": "REQ-01",
                    "kind": "spec",
                    "label": "支持导入",
                    "status": "defined"
                }]
            }]
        });
        let lines = chain_segment_lines(&projection);
        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0].status, "done");
        assert_eq!(lines[0].items.len(), 1);
        assert!(!lines[0].items[0].missing);
        // 投影未提供的段必须显式标 absent，而不是默认完成。
        for line in &lines[1..] {
            assert_eq!(line.status, "absent", "段 {} 不得预置完成", line.id);
        }
    }

    #[test]
    fn missing_reference_is_flagged_and_empty_segment_kept() {
        let projection = json!({
            "segments": [
                {
                    "id": "execute",
                    "name": "执行 EXECUTE",
                    "status": "warn",
                    "summary": "1 条执行记录，存在未完成或已失效引用",
                    "items": [
                        {"requirement_key": "REQ-02", "kind": "task", "label": "任务 t1（已清除或不存在）", "status": "missing"},
                        {"requirement_key": "REQ-02", "kind": "task", "label": "执行导入", "status": "running"}
                    ]
                },
                {
                    "id": "change",
                    "name": "改动 CHANGE",
                    "status": "empty",
                    "summary": "本需求尚无「改动 CHANGE」记录",
                    "items": []
                }
            ]
        });
        let lines = chain_segment_lines(&projection);
        let execute = lines.iter().find(|l| l.id == "execute").unwrap();
        assert_eq!(execute.status, "warn");
        assert!(execute.items[0].missing);
        assert!(!execute.items[1].missing);
        let change = lines.iter().find(|l| l.id == "change").unwrap();
        assert_eq!(change.status, "empty");
        assert!(change.summary.contains("尚无"));
        assert!(change.items.is_empty());
    }
}
