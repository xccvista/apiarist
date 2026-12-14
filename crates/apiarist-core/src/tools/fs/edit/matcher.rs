//! edit_file 匹配纯函数层（MC3 精确梯 × MC4 受控模糊回退）：无 IO。
//!
//! 设计契约：docs/design/edit-file-tool-surface-design.md §5.2（两级匹配 + 保真/膨胀
//! 双守卫 + 行号前缀剥离重试）、§8 Q1（护栏代码保留，回退路径留配置开关——
//! `MatchOptions.fuzzy`）。批量语义与写回风格保留在 `apply`，守卫阈值在 `guard`。
//! 工具主体（gate_fs / 原子写 / 审计 / 文案矩阵）由后续卡接入，本层不实现、不留占位。

use super::guard;
use super::normalize::{normalize_fragment, NormalizedView};

/// 单条编辑请求（edit_file 入参的一对一映射）。
#[derive(Debug, Clone)]
pub struct EditSpec<'a> {
    pub old_string: &'a str,
    pub new_string: &'a str,
    pub replace_all: bool,
}

/// 匹配梯选项（设计文档 §8 Q1：回退路径留配置开关；工具主体接配置后从这里进）。
#[derive(Debug, Clone)]
pub struct MatchOptions {
    /// 是否允许受控模糊回退；false 时只走精确梯（含行号前缀剥离重试）。
    pub fuzzy: bool,
}

impl Default for MatchOptions {
    fn default() -> Self {
        Self { fuzzy: true }
    }
}

/// 单条匹配失败（对应设计文档 §5.4 失败场景；文案由调用方渲染，本层只给语义）。
#[derive(Debug)]
pub enum EditFail {
    EmptyOld,
    NotFound,
    Ambiguous {
        count: usize,
        lines: Vec<usize>,
    },
    /// 保真守卫拦截：span 原文重归一化后无法复现 old_string 的归一化形（fail-closed）。
    Unfaithful,
    /// 膨胀守卫拦截：模糊跨度行数或字符数超过按 old_string 折算的阈值。
    Disproportionate {
        span_lines: usize,
        max_lines: usize,
        span_chars: usize,
        max_chars: usize,
    },
}

/// 单条匹配成功。
#[derive(Debug)]
pub struct EditOk {
    /// 命中区间（字节偏移 start, end），升序；replace_all 时为全部出现。
    pub spans: Vec<(usize, usize)>,
    /// 替换次数（== spans.len()）。
    pub replacement_count: usize,
    /// 本次命中是否来自行号前缀剥离重试（设计文档 §5.2：成功时如实说明「已忽略行号前缀匹配」）。
    pub stripped_prefix: bool,
}

/// 匹配梯入口（默认选项：精确 → 受控模糊 → 前缀剥离重试）。
pub fn match_edit(content: &str, spec: &EditSpec<'_>) -> Result<EditOk, EditFail> {
    match_edit_with(content, spec, &MatchOptions::default())
}

/// 匹配梯入口（带选项）。行号前缀剥离重试：精确与模糊都未命中、且 old_string
/// **每一行**都呈 `^\d+→` 形态时，剥前缀重试一次完整梯（只重试一次，避免放大错误）。
pub fn match_edit_with(
    content: &str,
    spec: &EditSpec<'_>,
    opts: &MatchOptions,
) -> Result<EditOk, EditFail> {
    let r = match_ladder(content, spec.old_string, spec.replace_all, opts.fuzzy);
    if r.is_err() && has_line_number_prefix(spec.old_string) {
        // 未命中且每一行都呈 `^\d+→` 形态：剥前缀（前缀 + 其后可选一个空格）重试一次。
        let stripped = strip_line_number_prefix(spec.old_string);
        if stripped.is_empty() {
            // 剥离后为空串：fail-closed，按 EmptyOld 处理。
            return Err(EditFail::EmptyOld);
        }
        return match_ladder(content, &stripped, spec.replace_all, opts.fuzzy).map(|mut ok| {
            ok.stripped_prefix = true;
            ok
        });
    }
    r
}

/// 两级匹配：精确优先；仅 NotFound 才回退受控模糊（Ambiguous/EmptyOld 不回退——
/// 多处命中要给候选行号，空串要 fail-closed，放宽只会放大错误）。
fn match_ladder(
    content: &str,
    old: &str,
    replace_all: bool,
    fuzzy: bool,
) -> Result<EditOk, EditFail> {
    match match_exact(content, old, replace_all) {
        Ok(ok) => Ok(ok),
        Err(EditFail::NotFound) if fuzzy => match_fuzzy(content, old, replace_all),
        Err(other) => Err(other),
    }
}

/// 精确 find 梯：空串 → EmptyOld；唯一命中 → EditOk；多处命中 →
/// replace_all 时带全部 spans 的 EditOk，否则 Ambiguous（前 3 处候选行号）。
fn match_exact(content: &str, old: &str, replace_all: bool) -> Result<EditOk, EditFail> {
    if old.is_empty() {
        return Err(EditFail::EmptyOld);
    }
    let mut spans = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = content[from..].find(old) {
        spans.push((from + rel, from + rel + old.len()));
        from += rel + old.len();
    }
    match spans.len() {
        0 => Err(EditFail::NotFound),
        1 => Ok(EditOk {
            replacement_count: 1,
            spans,
            stripped_prefix: false,
        }),
        n => {
            if replace_all {
                Ok(EditOk {
                    replacement_count: n,
                    spans,
                    stripped_prefix: false,
                })
            } else {
                let lines = spans
                    .iter()
                    .take(3)
                    .map(|&(start, _)| line_of(content, start))
                    .collect();
                Err(EditFail::Ambiguous { count: n, lines })
            }
        }
    }
}

/// 受控模糊回退（设计文档 §5.2 第 2 级）：归一化空间定位 → 换算回原文 span →
/// 过保真与膨胀双守卫才放行；任一守卫拦截即整条 fail-closed。
/// replace_all 时全部 span 都要过守卫——任何一处不可信即拒绝，不挑着改。
fn match_fuzzy(content: &str, old: &str, replace_all: bool) -> Result<EditOk, EditFail> {
    let needle = normalize_fragment(old);
    if needle.is_empty() {
        // old_string 归一化后为空（纯空白/BOM）：空针会匹配到所有位置，必须拦截。
        return Err(EditFail::NotFound);
    }
    let view = NormalizedView::new(content);
    let mut spans = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = view.text()[from..].find(&needle) {
        let (start, end) = (from + rel, from + rel + needle.len());
        from = end;
        // 映射不回原文 span 即视为不保真，fail-closed。
        let span = view.orig_span(start, end).ok_or(EditFail::Unfaithful)?;
        spans.push(span);
    }
    match spans.len() {
        0 => Err(EditFail::NotFound),
        1 => {
            guard_span(content, spans[0], old)?;
            Ok(EditOk {
                replacement_count: 1,
                spans,
                stripped_prefix: false,
            })
        }
        n if replace_all => {
            for &span in &spans {
                guard_span(content, span, old)?;
            }
            Ok(EditOk {
                replacement_count: n,
                spans,
                stripped_prefix: false,
            })
        }
        n => {
            // 多命中且未开 replace_all：不会有 span 落盘，不必过守卫，直接报候选行号。
            let lines = spans
                .iter()
                .take(3)
                .map(|&(start, _)| line_of(content, start))
                .collect();
            Err(EditFail::Ambiguous { count: n, lines })
        }
    }
}

/// 单个 span 的双守卫校验（设计文档 §5.2）：先保真、后膨胀。
fn guard_span(content: &str, span: (usize, usize), old: &str) -> Result<(), EditFail> {
    let span_text = &content[span.0..span.1];
    if !guard::faithful(span_text, old) {
        return Err(EditFail::Unfaithful);
    }
    guard::check_bloat(span_text, old).map_err(|b| EditFail::Disproportionate {
        span_lines: b.span_lines,
        max_lines: b.max_lines,
        span_chars: b.span_chars,
        max_chars: b.max_chars,
    })
}

/// 命中起点所在行号（1 起）：content[..start] 里 '\n' 的个数 + 1。
fn line_of(content: &str, start: usize) -> usize {
    content[..start].matches('\n').count() + 1
}

/// old_string 是否**每一行**都呈 `^\d+→` 形态（空串视为否，不触发重试）。
pub(super) fn has_line_number_prefix(old: &str) -> bool {
    !old.is_empty()
        && old.split('\n').all(|line| {
            line.split_once('→').is_some_and(|(head, _)| {
                !head.is_empty() && head.bytes().all(|b| b.is_ascii_digit())
            })
        })
}

/// 剥掉每一行的 `^\d+→` 前缀及其后可选的一个空格。
pub(super) fn strip_line_number_prefix(old: &str) -> String {
    old.split('\n')
        .map(|line| {
            let rest = line.split_once('→').map(|(_, r)| r).unwrap_or(line);
            rest.strip_prefix(' ').unwrap_or(rest)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
