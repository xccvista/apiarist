//! provider：思维链过滤。

/// 把 content 流里的 `<think>…</think>` 段落路由为思考增量。
/// 标签可能被切块拆开（跨 chunk），用状态机处理。
#[derive(Default)]
pub(crate) struct ThinkFilter {
    in_think: bool,
    /// 疑似标签前缀的暂存字符
    maybe: String,
}

pub(crate) enum ThinkOut {
    Reasoning(String),
    Content(String),
}

impl ThinkFilter {
    pub(crate) fn feed(&mut self, text: &str) -> Vec<ThinkOut> {
        let mut reasoning = String::new();
        let mut content = String::new();
        for ch in text.chars() {
            if !self.maybe.is_empty() {
                self.maybe.push(ch);
                if self.maybe == "<think>" {
                    self.in_think = true;
                    self.maybe.clear();
                } else if self.maybe == "</think>" {
                    self.in_think = false;
                    self.maybe.clear();
                } else if "<think>".starts_with(&self.maybe) || "</think>".starts_with(&self.maybe)
                {
                    // 还可能是标签前缀，继续攒
                } else {
                    // 不是标签：暂存内容按当前通道吐出
                    if self.in_think {
                        reasoning.push_str(&self.maybe);
                    } else {
                        content.push_str(&self.maybe);
                    }
                    self.maybe.clear();
                }
                continue;
            }
            if ch == '<' {
                self.maybe.push(ch);
                continue;
            }
            if self.in_think {
                reasoning.push(ch);
            } else {
                content.push(ch);
            }
        }
        let mut out = Vec::new();
        if !reasoning.is_empty() {
            out.push(ThinkOut::Reasoning(reasoning));
        }
        if !content.is_empty() {
            out.push(ThinkOut::Content(content));
        }
        out
    }

    /// 流结束时吐出 maybe 里残留的字符（未闭合的半标签）。
    pub(crate) fn flush(&mut self) -> Vec<ThinkOut> {
        let rest = std::mem::take(&mut self.maybe);
        if rest.is_empty() {
            return Vec::new();
        }
        vec![if self.in_think {
            ThinkOut::Reasoning(rest)
        } else {
            ThinkOut::Content(rest)
        }]
    }
}
