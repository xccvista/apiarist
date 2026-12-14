//! 斜杠命令菜单的开启判定（#42）：整段文本无空白时「`/命令`」才算命令。

/// 返回 `None` 表示斜杠菜单应当关闭。
pub(crate) fn slash_query(text: &str) -> Option<String> {
    if !text.starts_with('/') || text.chars().any(|c| c.is_whitespace()) {
        return None;
    }
    Some(text[1..].to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::slash_query;

    #[test]
    fn bare_slash_yields_empty_query() {
        assert_eq!(slash_query("/"), Some(String::new()));
    }

    #[test]
    fn slug_is_lowercased() {
        assert_eq!(slash_query("/SPEC"), Some("spec".to_string()));
    }

    #[test]
    fn space_closes_menu() {
        assert_eq!(slash_query("/spec foo"), None);
        assert_eq!(slash_query("/spec\u{3000}"), None);
    }

    #[test]
    fn newline_closes_menu() {
        assert_eq!(slash_query("/spec\n正文"), None);
        assert_eq!(slash_query("/spec\r\n"), None);
    }

    #[test]
    fn non_slash_and_empty_closes_menu() {
        assert_eq!(slash_query(""), None);
        assert_eq!(slash_query("spec"), None);
    }
}
