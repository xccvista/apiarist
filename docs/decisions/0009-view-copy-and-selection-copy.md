# ADR 0009：消息复制与选区复制

状态：已接受 · 日期：2026-11-10
相关：[ADR 0005（L3 视图框架）](0005-ui-framework-gpui-kit.md) · [ADR 0003（原生 GUI 与参考定位）](0003-native-gui-and-reference-only.md)

## 1. 背景

用户裁定：**「每个对话的内容应该都可以进行复制操作，也可以选择部分文字进行复制。」**

这条裁定落在原生视图（`crates/apiarist-view`）上，拆成两个彼此独立的能力：

| 能力 | 语义 | 触发方式 |
|---|---|---|
| 整条复制 | 把一条消息的**原文**（`raw_content`）整个放进剪贴板 | 消息下方的「复制」按钮 |
| 部分复制 | 把消息里**选中的一段**放进剪贴板 | 鼠标拖选 → `Ctrl+C` |

两条都必须在 Windows 真机上可用，且不能互相干扰：
**没有选区时 `Ctrl+C` 不能劫持剪贴板**（输入框里选中的文字仍要能正常复制）。

视图用的是 GPUI Kit 0.9.0（底层 gpui-base 0.9.0），窗口级文本选区由
`gpui_base::TextSelection` 提供。本 ADR 记录的是**怎么把 gpui-base 的选区能力
用对**，以及为此付出的一笔「探针」代价。

## 2. 决策

### 2.1 整条复制：消息下方的「复制」按钮

每条消息（用户 / 助手 / 工具 / 思考过程）下方渲染一个「复制」按钮，
点击把 `raw_content` 写进系统剪贴板，顶栏给一条短时提示「已复制 N 字到剪贴板」。

- **复制原文而不是界面上的预览**：工具消息界面上只显示 800 字预览，
  复制必须给全文。
- **按钮而不是快捷键**：整条复制的目标对象是「一条消息」，
  消息流里没有稳定的「当前消息」概念，快捷键无法定位；按钮天然无歧义。

### 2.2 部分复制：全局 `Ctrl+C` 拦截器

```rust
let copy_interceptor = cx.intercept_keystrokes(move |event, window, cx| {
    // 只认 Ctrl+C（macOS 上是 Cmd+C）
    let text = base::TextSelection::selected_text(window, cx);
    if text.is_empty() { return; }        // 无选区：放行，交给输入框
    weak_view.update(cx, |this, cx| this.copy_to_clipboard(text, cx));
    cx.stop_propagation();
});
```

**为什么必须自己拦一层**（而不是直接用 gpui-base 的 Root 复制）：

- gpui-base 的 `Root` 在 `"Root"` 上下文绑了 `ctrl-c → Copy`；
  但输入框在 `"Input"` 上下文绑了**同名 action**，而
  `InputBaseState::copy` 在空选区时直接 `return` 且**不调用 `cx.propagate()`**
  → 焦点在输入框时，Root 的复制逻辑**永远轮不到**。
- `App::intercept_keystrokes` 在 **action 分发之前**触发，
  拦截器里先写剪贴板再 `cx.stop_propagation()` 掐断后续分发，
  就**既不用抢输入框的焦点，也不依赖焦点落在哪**。

**明确不做「复制选中」按钮**：gpui-base 在**鼠标按下**时就会清掉窗口选区
（`prepare_for_mouse_down` 在 capture 阶段清空所有参与者状态），
所以「点一下按钮把选中的复制走」在鼠标语义上不可靠。改用快捷键。

**明确不抢焦点**：`SelectableText` 的 `on_focus` 不设置时不会抢走输入框焦点；
抢焦点反而会把用户正在输入的内容弄丢。

### 2.3 选区提示条：字数必须来自 **paint 阶段**的探针

拖选后，消息区底部、输入区上方出现一条提示条：
「已选中 N 字 / 按 Ctrl+C 复制选中内容」。

`N` 的取值**不能**在 render 阶段直接读 `TextSelection::selected_text`——
这是本 ADR 最重要的一条。gpui-base 的投影时序是：

| 阶段 | 发生了什么 |
|---|---|
| prepaint | 参与者 `register`：快照变了就 `set_snapshot_quietly` → **把精确投影清成 `None`** |
| paint | `SelectableText::paint` 调 `update_runs` → **写入当帧的精确投影** |
| render（= 下一帧的 prepaint 之前） | 快照若已失效，读到的是 **fallback**（`fallback_copy_text`） |

而 render **排在 paint 之前**，所以 render 阶段读 `selected_text`
必然落在「投影已被清空」的窗口里 → 命中 fallback。

早期实现把 fallback 设成整条消息全文，于是提示条显示 **277 字**，
而实际高亮只有 **31 字**（`bravo charlie delta echo foxtrot`）。

**决策：引入一个「选区探针」（`SelectionProbe`）**——一个自绘的元素，
挂在消息区**之后**（GPUI 按子元素顺序绘制，只有排在最后才读得到当帧刚写下的投影），
在 `paint` 末尾读一次 `TextSelection::selected_text`，
把结果写进与视图共享的 `SelectionState`，并通知视图重绘提示条。

同时把参与者的 `fallback_copy_text` **改成空串**：

- fallback 的语义是「投影还不可用时复制的内容」，
  填成全文会让任何在失效窗口里读选区的代码**复制到整条消息**——
  宁可不复制，也不能复制错的东西；
- 空串让「无选区」与「投影失效」在复制语义上同义，负例（无选区不劫持剪贴板）自动成立。

### 2.4 paint 阶段**不能**直接更新视图（踩过的坑）

探针拿到新选区后要通知视图重绘提示条。**不能**在 paint 里直接
`entity.update(cx, |_, cx| cx.notify())`：

> `Entity::update` 会立刻 `flush_effects()`，
> 把 gpui-base 排在 prepaint 阶段入队的「选区收尾」回调
> （`schedule_selection_frame` 的 defer）**提前到 paint 中途执行**。
> 那一刻参与者还没重新登记，`stale_participants` 会把它们误判成失效 participant，
> `endpoint_departed` 命中 → `clear_state` → **锚点所在的整条选区被清掉**。
>
> 症状：第一次拖选正常，第二次拖选在鼠标抬起后约 1 秒整条选区消失，
> 提示条跟着消失。定位过程见 §3。

**正确做法**：`cx.defer(...)` 延到 effect 阶段（帧画完之后）再通知视图。
既不打断绘制，投影也仍是当帧的。

### 2.5 跨消息选区：必须显式给 `document_order`

gpui-base 复制跨消息选区时，各段的文本按 `document_order` 排序后用 `\n` 拼接：

```rust
fn resolve_copy_items(mut items: Vec<CopyItem>, cx: &mut App) -> String {
    items.sort_by_key(|item| item.document_order);   // ← 排序键
    ...
    .join("\n")
}
```

`SelectableText::with_handle(id, handle, text)` **不设** `document_order`，
默认是 0。而 `TextSelectionRegistration::in_paint_order()` 是 crate-private，
外部拿不到「按绘制顺序自动编号」的能力。

于是所有段的排序键**全同**，`sort_by_key` 是稳定排序 → 保持输入顺序，
而输入顺序来自 `participants: HashMap<EntityId, …>` 的**迭代序**——
`HashMap` 的随机种子**每进程不同**。

**症状**：跨消息拖选后复制，剪贴板里两段的顺序**每次启动都不一样**。
实测 6 次独立进程：3 次「用户在前」、3 次「助手在前」。

**决策**：按消息在列表中的位置**显式编号**（`selectable()` 多一个 `order` 参数）：

- 思考块 `m_idx * 2`（渲染在正文**上面**）
- 消息正文 `m_idx * 2 + 1`
- 流式气泡接在所有已落库消息之后

消息列表顺序 = 视觉自上而下顺序，所以编号即**阅读顺序**，
复制出来的多段文本也就按「先上后下」拼接。

### 2.6 短时提示的清除定时器只清**自己那条**

顶栏「已复制 N 字到剪贴板」2.5 秒后自动消失。原先的实现是：

```rust
cx.spawn(async move |this, cx| {
    timer(2500ms).await;
    this.update(cx, |this, cx| { this.notice = None; cx.notify(); })  // ← 无条件清
}).detach();
```

每次复制都起一个定时器，到点就**无条件**把 `notice` 清空。
于是**先前的**定时器会把**后一次**复制的提示提前清掉：
连续复制两次时，第二条提示可能一闪就没。

**决策**：给提示加一个自增代号 `notice_seq`，定时器只清自己那条：

```rust
if this.notice_seq == seq { this.notice = None; cx.notify(); }
```

## 3. 证据与边界

证据包：`docs/research/probes/2026-11-10-view-copy/`
（`RESULT.md` 断言表 + `artifacts/` 截图；验证脚本 `scripts/verify-view-copy.py`）。

**已实机证实（28/28 断言通过）**：

- **整条复制**：助手消息 277 字、用户消息 23 字，逐条与 `raw_content` 一致；
- **部分复制**：拖选 31 字 → `Ctrl+C` → 剪贴板恰好是
  `'bravo charlie delta echo foxtrot'`（全文的真子串）；
- **负例**：无选区时 `Ctrl+C` **不**劫持剪贴板（哨兵值原样保留）；
- **提示条**：拖选后出现，面板底色行 27 行、深色笔画 834 个；
- **提示条字数跟着选区长度走**（C5 断言）：短选区（31 字，2 位数）提示条右缘 352px，
  长选区（277 字，3 位数）右缘 359px —— 数字多一位，条子就宽 7px。
  这条断言就是为了守住「字数固定成整条消息长度」这个回归。
- **跨消息选区**（F 组）：从用户消息拖到助手消息 → 剪贴板切成 2 段共 125 字，
  第 0 段是用户消息、第 1 段是助手消息，**按阅读顺序拼接**；
  同进程内重复拖选结果一致。
- **跨进程稳定性**：8 次独立进程启动，第 0 段**全部**是用户消息
  （修复前 6 次里 3 次相反）。
- **连续复制的提示**（G 组）：连点两次「复制」，第二次的提示仍在，
  未被先前那个定时器提前清掉。

**已定位并修掉的真实缺陷（累计三个）**：

1. **提示条字数显示的是 fallback 全文**（277）而不是真实选区（31）。
2. **第二次拖选的选区在鼠标抬起后被清空**——根因是 §2.4 的 paint 期提前
   `flush_effects`。修复前 C1 断言失败，修复后全绿。
3. **跨消息复制的拼接顺序每进程随机**（§2.5）——`document_order` 全为 0
   导致排序退化到 HashMap 迭代序。
4. **连续复制时后一条提示被先前的定时器清掉**（§2.6）。

**未覆盖（如实登记）**：

- **macOS 路径未实测**：拦截器按平台区分 `Cmd+C` / `Ctrl+C`，
  但证据全部来自 Windows 真机。
- **提示条字数的像素级判定是间接的**：脚本无法 OCR「已选中 N 字」里的数字，
  只能用「换更长的选区 → 条子应变宽」来间接守住；数字的**绝对值**由
  §2.3 的构造保证（提示条与 `Ctrl+C` 复制的是**同一份** `SelectionState`）。
- **跨消息的「语义」只断言了顺序与分段**：各段之间的分隔符是 `\n`
  （gpui-base 的既有约定），本轮未改变它，也未断言「跨消息时字数是否含分隔符」。
- **流式气泡的 `document_order`** 按「排在所有已落库消息之后」编号，
  但流式期间没有实机断言过（需要与真实模型流式对跑）。


## 4. 后果

**正面**：

- 一条消息的**整条**与**其中一段**都能复制，且两者互不干扰；
- `Ctrl+C` 在**焦点在输入框**时也能复制消息里选中的文字（不需要先点一下消息区）；
- 提示条给出「已选多少字」与「按什么键」，选区是可发现、可预期的；
- fallback 留空，杜绝了「复制到整条消息」这种静默错误。

**代价 / 风险**：

- 多了一个自绘元素（`SelectionProbe`）和一个共享状态（`SelectionState`），
  它们**必须**排在可选正文之后、并且**不得**在 paint 里直接更新视图——
  这两条约束写在代码注释里，改动时不要踩。
- 提示条的刷新比选区本身**滞后一帧**（探针 → defer → 通知 → 重绘），
  这是有意接受的：为了不在 paint 里打断绘制。
- 选区在**鼠标按下**时会被清空（gpui-base 既有行为），
  所以「复制选中」只能是快捷键，不能是按钮。

**回滚**：把 `selectable()` 里的 fallback 改回 `text.clone()`、
去掉 `SelectionProbe`、提示条改回 render 阶段读 `selected_text` 即可回到旧行为
（代价是字数显示错误重新出现）。

## 5. 待办

- 补一次 **macOS 实机验证**（拦截器的修饰键判定与选区探针的绘制顺序）。
- 「跨消息选中」的语义与字数归属尚未单独断言。
- 提示条目前只显示字数与快捷键；若后续要展示选区**预览文本**，
  需要先确定多段选区时的拼接与截断规则。
