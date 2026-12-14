//! markdown 渲染的中间表示：pulldown-cmark 的事件流先折成这棵小树，
//! 渲染层只认这棵树、不认事件流——解析与渲染因此可以各自单测。
//!
//! 与 CommonMark 的两处有意偏差：
//! 1. 段内软换行（SoftBreak）保留为 [`MdInline::Break`] 而不是折叠成空格。
//!    聊天输出里单换行多是有意排版（且中文没有词间空格，折成空格会把相邻
//!    两行粘在一起），主流聊天界面同样按换行渲染。
//! 2. 行内 HTML 降级为纯文本（[`MdInline::Text`]）：展示层不解析不执行 HTML。

/// 一个块级元素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MdBlock {
    /// 普通段落；软换行以 [`MdInline::Break`] 留在行内序列里。
    Paragraph(Vec<MdInline>),
    /// ATX / setext 标题，`level` 为 1–6。
    Heading { level: u8, inlines: Vec<MdInline> },
    /// 围栏或缩进代码块：`lang` 为围栏信息串首词（可空），`code` 是**原文**，
    /// 渲染时不做任何行内解析（代码内容不得被反引号/星号打碎）。
    Code { lang: String, code: String },
    /// 引用块，内含任意块（可再套引用 / 列表）。
    Quote(Vec<MdBlock>),
    /// 列表：`start` 为起始编号（有序列表才有意义）。
    List {
        ordered: bool,
        start: u64,
        items: Vec<MdItem>,
    },
    /// GFM 表格：`head` 是表头行（每格一段行内内容），`rows` 是表体行。
    /// 无表头的表格 head 为空。
    Table {
        alignments: Vec<MdAlign>,
        head: Vec<Vec<MdInline>>,
        rows: Vec<Vec<Vec<MdInline>>>,
    },
    /// 分隔线（`---` / `***` / `___`）。
    ThematicBreak,
    /// 原始 HTML 块：按纯文本降级显示，不执行不吞掉。
    Html(String),
}

/// 列表项：`checked` 仅任务列表（`- [x]`）为 Some，普通列表项为 None。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MdItem {
    pub(crate) checked: Option<bool>,
    pub(crate) blocks: Vec<MdBlock>,
}

/// 表格列对齐（与 pulldown-cmark `Alignment` 同构，AST 不背外部类型）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MdAlign {
    #[default]
    None,
    Left,
    Center,
    Right,
}

/// 一段行内内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MdInline {
    Text(String),
    /// 行内代码（单反引号）。
    Code(String),
    Strong(Vec<MdInline>),
    Emphasis(Vec<MdInline>),
    Strike(Vec<MdInline>),
    /// 链接：`url` 原样保留（复制走整条消息原文，这里只影响显示）。
    Link {
        url: String,
        inlines: Vec<MdInline>,
    },
    /// 图片占位：本期不做图片渲染，alt 文案降级为文字提示。
    Image {
        alt: String,
    },
    /// 段内换行（软换行与硬换行同效，见模块注释）。
    Break,
}

impl MdBlock {
    /// 整棵树一句可见文字都没有时，渲染侧直接跳过该块。
    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Self::Paragraph(inlines) | Self::Heading { inlines, .. } => {
                inlines.is_empty() || inlines.iter().all(MdInline::is_blank)
            }
            Self::Code { code, .. } => code.is_empty(),
            Self::Quote(blocks) => blocks.iter().all(Self::is_empty),
            Self::List { items, .. } => items.iter().all(|it| it.blocks.iter().all(Self::is_empty)),
            Self::Table { .. } => false,
            Self::ThematicBreak => false,
            Self::Html(s) => s.trim().is_empty(),
        }
    }
}

impl MdInline {
    /// 是否「不含任何可见字符」（空白文本与换行）。
    fn is_blank(&self) -> bool {
        match self {
            Self::Text(s) => s.trim().is_empty(),
            Self::Break => true,
            Self::Code(s) => s.is_empty(),
            Self::Image { alt } => alt.is_empty(),
            Self::Strong(v) | Self::Emphasis(v) | Self::Strike(v) => v.iter().all(Self::is_blank),
            Self::Link { inlines, .. } => inlines.iter().all(Self::is_blank),
        }
    }
}
