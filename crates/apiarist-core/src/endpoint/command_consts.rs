//! 内置斜杠命令清单与帮助文本。

pub(crate) const BUILTIN_COMMANDS: &[&str] = &[
    "/help",
    "/new",
    "/fork",
    "/workspace",
    "/compact",
    "/clear",
    "/rewind",
    "/model",
    "/temperature",
    "/effort",
    "/mcp",
];

pub(crate) fn is_builtin_command(cmd: &str) -> bool {
    BUILTIN_COMMANDS.contains(&cmd)
}

pub(crate) const HELP_TEXT: &str = "内置命令：\n\
    /new —— 新建会话（自动分配独立工作目录）\n\
    /fork [编号] —— 分叉会话：把历史复制进新会话继续聊（给编号则只保留到第 N 条用户消息）\n\
    /workspace [目录] —— 查看工作目录；给绝对路径则改绑（须已存在、且与其他会话不重叠）\n\
    /compact —— 把本会话历史压缩成一条摘要（调用当前模型总结）\n\
    /clear —— 清空本会话全部消息\n\
    /rewind [编号] —— 回滚会话：列出可回滚边界；给编号则删除该条用户消息及之后内容，并还原被覆盖的文件\n\
    /model <名称> —— 切换本会话模型（同一端点）\n\
    /temperature <0.0~2.0> —— 设置采样温度\n\
    /effort <off|low|medium|high> —— 设置思考强度（模板有白名单时自动归一化）\n\
    /mcp —— 列出当前接入的 MCP server 与可用工具\n\
    /help —— 显示本帮助";
