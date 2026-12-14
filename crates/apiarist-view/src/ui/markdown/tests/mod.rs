//! markdown 模块测试。
//!
//! 用例清单（2026-12-12 方案 B 落地，基准 = CommonMark 语义 + 排版异常
//! 分析结论的四条根因）：
//! - `parse_blocks` / `parse_blocks_containers`：块级解析 P1–P18
//!   （标题 / 围栏与缩进代码 / 行内结构 / 软换行 / 列表嵌套 / 任务列表 /
//!   引用 / 分隔线 / 表格 / HTML / 图片 / 参考链接）
//! - `flatten_lines`：行内拍平与切行 F1–F3（样式继承 / 首尾空行裁剪 / 空行保留）
//!
//! 视图层用例（markdown 消息渲染冒烟、流式不崩）在 `tests_real_view.rs`。

mod flatten_lines;
mod parse_blocks;
mod parse_blocks_containers;
