//! 非当前会话的流式增量累积（#124）：切走的会话继续攒预览，切回时原样回填。

use std::collections::HashMap;

/// 单个会话的后台流式缓冲。
#[derive(Default, Debug, Clone)]
pub(crate) struct StreamAccum {
    /// 助手正文。
    pub(crate) text: String,
    /// 思考过程。
    pub(crate) reasoning: String,
}

impl StreamAccum {
    /// 把增量追加到助手正文。
    pub(crate) fn push_text(&mut self, delta: &str) {
        self.text.push_str(delta);
    }

    /// 把增量追加到思考过程。
    pub(crate) fn push_reasoning(&mut self, delta: &str) {
        self.reasoning.push_str(delta);
    }

    /// 当且仅当两个字段都为空串时返回 true。
    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty() && self.reasoning.is_empty()
    }
}

/// 把一条会话的流式缓冲存回或清出 map。
pub(crate) fn stash_stream(
    map: &mut HashMap<String, StreamAccum>,
    session_id: &str,
    text: Option<String>,
    reasoning: Option<String>,
) {
    let acc = StreamAccum {
        text: text.unwrap_or_default(),
        reasoning: reasoning.unwrap_or_default(),
    };
    if acc.is_empty() {
        map.remove(session_id);
    } else {
        map.insert(session_id.to_string(), acc);
    }
}

/// 把会话的流式缓冲取回并从 map 中移除。
pub(crate) fn restore_stream(
    map: &mut HashMap<String, StreamAccum>,
    session_id: &str,
) -> (Option<String>, Option<String>) {
    match map.remove(session_id) {
        Some(acc) => (
            (!acc.text.is_empty()).then_some(acc.text),
            (!acc.reasoning.is_empty()).then_some(acc.reasoning),
        ),
        None => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::{restore_stream, stash_stream, StreamAccum};
    use std::collections::HashMap;

    #[test]
    fn push_text_accumulates_deltas() {
        let mut acc = StreamAccum::default();
        assert!(acc.is_empty());
        acc.push_text("你");
        acc.push_text("好");
        assert_eq!(acc.text, "你好");
        assert!(!acc.is_empty());
    }

    #[test]
    fn push_reasoning_is_separate_from_text() {
        let mut acc = StreamAccum::default();
        acc.push_reasoning("思");
        acc.push_reasoning("考");
        assert_eq!(acc.reasoning, "思考");
        assert_eq!(acc.text, "");
    }

    #[test]
    fn stash_then_restore_roundtrip() {
        let mut map = HashMap::new();
        stash_stream(&mut map, "s1", Some("正文".into()), Some("思考".into()));
        assert_eq!(map.len(), 1);
        let restored = restore_stream(&mut map, "s1");
        assert_eq!(
            restored,
            (Some("正文".to_string()), Some("思考".to_string()))
        );
    }

    #[test]
    fn stash_tolerates_missing_half() {
        let mut map = HashMap::new();
        stash_stream(&mut map, "s2", Some("只有正文".into()), None);
        assert_eq!(
            restore_stream(&mut map, "s2"),
            (Some("只有正文".to_string()), None)
        );
    }

    #[test]
    fn stash_drops_empty_entry() {
        let mut map = HashMap::new();
        stash_stream(&mut map, "s3", None, Some("".into()));
        assert_eq!(map.len(), 0);

        stash_stream(&mut map, "s4", Some("x".into()), None);
        assert_eq!(map.len(), 1);
        stash_stream(&mut map, "s4", None, None);
        assert_eq!(map.len(), 0);
    }

    #[test]
    fn restore_removes_entry_and_unknown_is_none() {
        let mut map = HashMap::new();
        stash_stream(&mut map, "s5", Some("x".into()), Some("y".into()));
        assert_eq!(
            restore_stream(&mut map, "s5"),
            (Some("x".to_string()), Some("y".to_string()))
        );
        assert_eq!(restore_stream(&mut map, "s5"), (None, None));
        assert_eq!(map.len(), 0);
        assert_eq!(restore_stream(&mut map, "ghost"), (None, None));
    }
}
