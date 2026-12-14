> **历史资料 · 未采纳为接口契约**。字段名和方法仅属旧提案，不作为实现依据或待办。见[文档地图](../../README.md)。

方案（E4，不改代码）

1. 数据来源
- 输入 Change 后解析当前 token：以 `/` 开头则取 query。
- 并行调用 `client.call("capability/list", json!({}))` 与 `client.call("knowledge/spec/list", json!({}))`。
- 若内核按项目过滤，则参数改为 `{"project_id": current_project_id}`；候选统一映射为 SlashCandidate。

2. 状态字段
- `slash_menu_open: bool`
- `slash_query: String`
- `slash_trigger_start: Option<usize>`
- `slash_candidates: Vec<SlashCandidate>`
- `slash_selected: usize`
- `slash_loading: bool`
- `slash_request_id: u64`

3. 渲染位置
- 在会话输入框外层容器内渲染小浮层，不使用命令面板遮罩。
- 使用 `.absolute().bottom(px(56.)).left(px(16.)).w(px(320.))` 定位到输入框上方。
- 候选项用 `div().id("slash-menu")...`，选中项高亮 ACCENT/BORDER。

4. 键盘事件归属
- Enter：仍在 `InputEvent::PressEnter` 回调里优先判断 `slash_menu_open`；打开时选择候选并插入，return，不发送消息。
- ArrowUp/ArrowDown/Esc：由输入框外层容器或现有 `intercept_keystrokes` 分支接管；未打开时不拦截，保持 Input 默认行为。
- 选择后更新 InputState 的 value，关闭菜单并 `cx.notify()`。

5. 与现有 intercept_keystrokes 的关系
- 优先级：命令面板 Ctrl+K 遮罩 > 斜杠菜单 > 普通输入。
- 在现有 `intercept_keystrokes` 中新增 `if slash_menu_open` 分支，返回 true 阻止默认；命令面板打开时直接忽略 slash。
- 不复用遮罩，只复用“拦截并返回 true”的模式。

6. 风险点
- gpui-kit Input 可能不暴露 caret，无法精确到光标；退化为替换最后一个 `/` token。
- 方向键可能被 Input 消费，需确认 `intercept_keystrokes` 能在输入框聚焦时收到。
- absolute 无 relative，定位依赖父容器/窗口坐标，需固定 bottom offset。
- 异步请求需 request_id 防竞态；候选插入后需同步 InputState。
