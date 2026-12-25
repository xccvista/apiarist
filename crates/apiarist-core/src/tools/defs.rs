//! 内建 + 编排工具的 OpenAI 兼容定义表（T0a 自 `mod.rs` 纯搬移，内容零变化）。

use serde_json::{json, Value};

use super::{orch, web, worktree};

/// 内建工具 + 编排工具的 OpenAI 兼容定义。
pub fn definitions() -> Vec<Value> {
    let mut defs = vec![
        def(
            "read_file",
            "读取文本文件内容；png/jpeg/gif/webp 图片文件会作为图像返回。相对路径基于会话工作目录；目录内免授权，目录外需用户授权。",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "文件路径（绝对或相对工作目录）"},
                    "offset": {"type": "integer", "description": "起始行号（1 起，可选）"},
                    "limit": {"type": "integer", "description": "最多读取行数（可选，默认 2000）"}
                },
                "required": ["path"]
            }),
        ),
        def(
            "write_file",
            "写入文本文件（覆盖已有内容，自动创建父目录）。覆盖前若内容不同，旧内容会先存入会话回收区。目录内免授权，目录外需用户授权；禁止写其他会话目录。",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "文件路径"},
                    "content": {"type": "string", "description": "完整文件内容"}
                },
                "required": ["path", "content"]
            }),
        ),
        def(
            "edit_file",
            "对本地文件做精确字符串替换。path 基于会话工作目录；目录内免授权，目录外需用户授权，禁止写其他会话目录。用 read_file 或你自己成功的编辑/写入所得的当前内容；内容不可得或可能过期才重读，不要为确认编辑成功而重读。old_string 必须非空、含空白缩进逐字匹配，且除 replace_all: true 外必须唯一，否则编辑失败并给出候选行号。覆盖前旧内容自动存入会话回收区。",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "文件路径（绝对或相对工作目录）"},
                    "edits": {
                        "type": "array",
                        "description": "替换列表；全部对原始内容匹配后逆序应用，任一条失败整次不落盘",
                        "items": {"type": "object",
                            "properties": {
                                "old_string": {"type": "string", "description": "非空；与文件逐字匹配（含空白缩进），除 replace_all 外必须唯一"},
                                "new_string": {"type": "string", "description": "替换后文本；允许为空串（删除）"}
                            },
                            "required": ["old_string", "new_string"]}
                    },
                    "replace_all": {"type": "boolean", "description": "true 时 old_string 的全部出现都被替换，默认 false"}
                },
                "required": ["path", "edits"]
            }),
        ),
        def(
            "list_dir",
            "列出目录条目（名称/类型/大小）。目录内免授权，目录外需用户授权。",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "目录路径（可选，默认工作目录）"}
                },
                "required": []
            }),
        ),
        def(
            "grep",
            "在会话工作目录内做内容检索（默认正则；literal=true 时 pattern 按字面量）。ALWAYS 用本工具做内容检索——不要经 run_script 调 grep/rg（会绕过过滤、分页与敏感文件排除）。path 支持传目录或单个文件（传单个文件只搜该文件）。默认排除 .gitignore 命中、隐藏文件与依赖/构建/缓存目录；敏感文件（.env、私钥、凭据等）恒排除，include_ignored 也绕不开。结果超过一页时返回 next_offset，续读请传 offset 并保留其余搜索参数。",
            json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string", "description": "搜索模式（默认正则）"},
                    "path": {"type": "string", "description": "搜索路径：目录或单个文件（可选，默认会话工作目录）"},
                    "glob": {"type": "string", "description": "只搜匹配该 glob 的文件（可选，相对搜索根的路径形态）"},
                    "output_mode": {
                        "type": "string",
                        "enum": ["files_with_matches", "content", "count"],
                        "description": "输出模式（可选，默认 files_with_matches 只回命中文件路径；content 带行号的命中行；count 每文件命中行数）"
                    },
                    "literal": {"type": "boolean", "description": "把 pattern 当字面量（可选，默认 false）"},
                    "limit": {"type": "integer", "description": "本页最多条目数（可选，默认 200）"},
                    "offset": {"type": "integer", "description": "跳过前 offset 个条目（可选，默认 0，续读用）"},
                    "include_ignored": {"type": "boolean", "description": "放回 .gitignore 命中与隐藏文件（可选，默认 false；敏感文件仍恒排除）"}
                },
                "required": ["pattern"]
            }),
        ),
        def(
            "glob",
            "按 glob 模式列出文件路径（相对搜索根）。默认排除 .gitignore 命中、隐藏文件与依赖/构建/缓存目录；敏感文件恒排除。sort=modified 时最近修改优先（截断时保住最新文件）。结果超过一页时返回 next_offset，续读请传 offset 并保留其余搜索参数。",
            json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string", "description": "glob 模式（相对搜索根的路径形态）"},
                    "path": {"type": "string", "description": "搜索根目录（可选，默认会话工作目录）"},
                    "sort": {"type": "string", "enum": ["none", "modified"], "description": "排序（可选，默认 none；modified 按最近修改降序）"},
                    "limit": {"type": "integer", "description": "本页最多条目数（可选，默认 200）"},
                    "offset": {"type": "integer", "description": "跳过前 offset 个条目（可选，默认 0，续读用）"},
                    "include_ignored": {"type": "boolean", "description": "放回 .gitignore 命中与隐藏文件（可选，默认 false；敏感文件仍恒排除）"}
                },
                "required": ["pattern"]
            }),
        ),
        def(
            "run_script",
            "在会话工作目录中用系统 shell 执行命令并返回 stdout/stderr 与退出码（Linux: bash -lc，可用 APIARIST_SHELL 覆盖；Windows: PowerShell）。命令可触达沙箱外，每次执行需用户授权（本会话可记忆）。删除类操作优先移入回收站（gio trash / trash-put）或依赖 write_file/edit_file 的会话回收区归档，避免 rm -rf 永久删除；系统目录与凭据目录（/etc、~/.ssh 等受保护目录）的写入被内核硬拒绝，不要尝试经 shell 绕过。",
            json!({
                "type": "object",
                "properties": {
                    "command": {"type": "string", "description": "shell 命令"},
                    "timeout_secs": {"type": "integer", "description": "超时秒数（可选，默认 120，最大 600）"}
                },
                "required": ["command"]
            }),
        ),
        def(
            "get_env",
            "读取一个环境变量的值。可能含敏感信息，需用户授权（本会话可记忆）。",
            json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "环境变量名"}
                },
                "required": ["name"]
            }),
        ),
        def(
            "list_env",
            "列出所有环境变量的名称（不含值，免授权）。需要具体值时用 get_env。",
            json!({"type": "object", "properties": {}, "required": []}),
        ),
        def(
            "update_plan",
            "维护本会话的任务清单（用户实时看到的进度卡）。一次调用提交「完整」清单：内核整表替换，不做增量合并。仅在计划变化（新增、开始、完成、取消任务）时调用；每项一句话，不要塞代码或长解释；空数组表示清空清单。",
            json!({
                "type": "object",
                "properties": {
                    "tasks": {
                        "type": "array",
                        "description": "完整任务清单，按执行顺序排列，最多 40 项",
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": {"type": "string", "description": "一句话任务"},
                                "status": {
                                    "type": "string",
                                    "enum": ["pending", "in_progress", "completed", "cancelled"],
                                    "description": "任务状态：pending 待办 / in_progress 进行中 / completed 已完成 / cancelled 已取消"
                                }
                            },
                            "required": ["text"]
                        }
                    }
                },
                "required": ["tasks"]
            }),
        ),
    ];
    defs.extend(orch::definitions());
    defs.extend(web::definitions());
    defs.extend(worktree::definitions());
    defs
}

/// 单个工具定义的 OpenAI schema 包装。`pub(crate)`：`tools::worktree` 等兄弟模块
/// 定义自己的工具时复用（T0a 搬移时按仓规放宽，原为 `tools` 私有）。
pub(crate) fn def(name: &str, description: &str, parameters: Value) -> Value {
    json!({
        "type": "function",
        "function": { "name": name, "description": description, "parameters": parameters }
    })
}

/// §5.8 / A5（Q4 裁定）：只读工具元数据登记。并行化前置——核对 `qwen3_strata` 档
/// 对多 tool 消息的归属处理（ADR 0008 §1 隐患 3）——已由 A5 卡1 实机复测确认；
/// 首个生产消费方是 `agent::tools` 的只读段切分（A5 卡2）。
/// 未登记工具一律按写侧处理（fail-closed：宁可串行，不可误并行）。
const READ_ONLY_TOOLS: &[&str] = &["read_file", "grep", "glob", "list_dir", "get_env"];

/// 工具是否只读。生产消费方：`agent::tools::read_segments`（A5 卡2 只读段并行化）。
pub fn is_read_only(name: &str) -> bool {
    READ_ONLY_TOOLS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::definitions;
    use serde_json::Value;

    // 注册契约先例：orch/tests.rs、web/tests.rs 同款——新工具漏注册时模型根本
    // 看不到它，失败要在这里第一时间炸。
    #[test]
    fn edit_and_search_tools_are_registered_in_definitions() {
        let names: Vec<String> = definitions()
            .iter()
            .filter_map(|d| {
                d.pointer("/function/name")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        for expected in ["edit_file", "grep", "glob"] {
            assert!(
                names.contains(&expected.to_string()),
                "{expected} 应注册进工具定义表"
            );
        }
    }

    /// 用例 1：裁定的 5 个只读工具判只读。
    #[test]
    fn the_five_adjudicated_read_only_tools_are_marked_read_only() {
        for name in ["read_file", "grep", "glob", "list_dir", "get_env"] {
            assert!(super::is_read_only(name), "{name} 应登记为只读");
        }
    }

    /// 用例 2：写侧工具判非只读。
    #[test]
    fn write_side_tools_are_not_read_only() {
        for name in ["write_file", "edit_file", "run_script"] {
            assert!(!super::is_read_only(name), "{name} 属写侧，不得登记为只读");
        }
    }

    /// 用例 3：未登记工具 fail-closed 按写侧（含空串与 MCP 兜底名）。
    #[test]
    fn unregistered_tools_fail_closed_as_write_side() {
        for name in [
            "list_env",
            "update_plan",
            "orch_create",
            "web_search",
            "mcp_any_tool",
            "",
        ] {
            assert!(
                !super::is_read_only(name),
                "{name} 未登记，应按写侧 fail-closed"
            );
        }
    }

    /// 用例 4：登记表与定义表不漂移——只读登记名必须都能在 definitions() 找到。
    #[test]
    fn read_only_registry_only_covers_registered_definitions() {
        let names: Vec<String> = definitions()
            .iter()
            .filter_map(|d| {
                d.pointer("/function/name")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        for name in super::READ_ONLY_TOOLS {
            assert!(
                names.contains(&name.to_string()),
                "只读登记 {name} 不在工具定义表里（登记漂移）"
            );
        }
    }
}
