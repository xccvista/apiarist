//! 文档正文的行切分（#91）：把整篇文本切成 `(行号, 行文本)` 供逐行渲染。

/// 文档正文一次最多渲染的行数：再多就只做「行号 + 一行文本」的 gpui 节点，实测会拖住重绘。
pub(crate) const DOC_BODY_MAX_LINES: usize = 1000;

/// 把文档正文切成 `(行号, 行文本)`，行号从 1 起（#91）。
/// 空行保留以维持行号连续；空正文返回空列表。
/// `limit` 非 0 时只取前 `limit` 行并把第二个返回值置 `true`——GUI 不能画无上限的行数。
pub(crate) fn doc_line_rows(text: &str, limit: usize) -> (Vec<(usize, String)>, bool) {
    if text.is_empty() {
        return (Vec::new(), false);
    }

    let mut rows = Vec::new();
    let mut truncated = false;

    for (idx, line) in text.lines().enumerate() {
        let row_no = idx + 1;

        if limit != 0 && row_no > limit {
            truncated = true;
            break;
        }

        rows.push((row_no, line.to_string()));
    }

    (rows, truncated)
}

#[cfg(test)]
mod tests {
    use super::doc_line_rows;

    #[test]
    fn empty_text_yields_no_rows() {
        let (rows, truncated) = doc_line_rows("", 0);
        assert!(rows.is_empty());
        assert!(!truncated);
    }

    #[test]
    fn row_numbers_start_at_one_and_keep_blank_lines() {
        let (rows, truncated) = doc_line_rows("a\n\nb", 0);
        assert_eq!(
            rows,
            vec![
                (1, "a".to_string()),
                (2, "".to_string()),
                (3, "b".to_string())
            ]
        );
        assert!(!truncated);
    }

    #[test]
    fn limit_truncates_and_flags() {
        let (rows, truncated) = doc_line_rows("a\nb\nc", 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].0, 2);
        assert!(truncated);
    }

    #[test]
    fn limit_zero_means_unlimited() {
        let text = "x\n".repeat(10);
        let (rows, truncated) = doc_line_rows(&text, 0);
        assert_eq!(rows.len(), 10);
        assert!(!truncated);
    }
}
