# Rust 设计模式选型目录

来源：[Rust Design Patterns（rust-unofficial）](https://rust-unofficial.github.io/patterns/)（2026-09 版目录）
+ ECC rust-patterns + rust-idioms，按 apiarist 仓惯例裁剪。每个模式给出「何时用 / apiarist 决策 / 书链接」。

## 0. YAGNI 先行

> The best code I ever wrote was code I never wrote.

Rust 的所有权、trait、枚举、类型系统消灭了大量传统 GoF 模式。**先问语言特性是否已经解决**：

| GoF 模式 | Rust 里的等价物 | 还要不要单独写 |
|---|---|---|
| Strategy | `dyn Trait` 或泛型参数 | 不要，trait 就是 |
| Iterator | `IntoIterator` | 不要，stdlib 就是 |
| Singleton | `static` + `OnceLock`（或本仓内核单例架构） | 谨慎，优先消息传递 |
| Factory Method | `From` / `TryFrom` + 具名构造函数 | 多数不需要 |
| Observer | channel / 事件账本（本仓知识投影即此） | 不要引入回调注册表 |

## 1. 创建型（Creational）

### Builder
- **何时用**：可选字段多的类型；字段间有校验依赖。
- **apiarist 决策**：本仓创建/落库类 ≥7 参数走 `*Input` 具名结构体（`state/types_inputs.rs`），
  函数体首行解构——**不是**链式 Builder。只有对外 API 需要渐进构造时才用 Builder，
  `build()` 返回 `Result<T, E>` 而非 `T`。
- 书：[Builder](https://rust-unofficial.github.io/patterns/patterns/creational/builder.html)

### Fold（折叠构造）
- **何时用**：从迭代器/解析结果一次性聚合出不可变对象。
- **apiarist 决策**：解析类代码（toml/json/cron 表达式）优先 `fold` / `collect::<Result<_, _>>()`
  短路错误，不要手写循环 + 中间 Vec。

### Constructor / Default
- 已知类型用 `Vec::new()` / `String::new()` 显式构造；泛型上下文和结构体更新语法
  （`..Default::default()`）才用 `Default`。
- 书：[Constructor](https://rust-unofficial.github.io/patterns/idioms/ctor.html)、[The Default Trait](https://rust-unofficial.github.io/patterns/idioms/default.html)

## 2. 结构型（Structural）

### Newtype
- **何时用**：同构原始值传参（多个 `u64` ID、多个 `String` 路径）易错位时。
- **apiarist 决策**：项目/会话/任务 ID 跨模块传递处优先 newtype；只有 truly is-a 内层类型
  才实现 `Deref`（见反模式「Deref 多态」）。
- 书：[Newtype](https://rust-unofficial.github.io/patterns/patterns/behavioural/newtype.html)

### Compose Structs（组合优于继承）
- **何时用**：类型需要「扩展」行为时，组合字段 + 委托方法，不要 `Deref` 模拟继承。

### Contain unsafety in small modules
- **apiarist 决策**：unsafe 只允许出现在已登记的 8 处平台 FFI（`client/job.rs`、`client/guard.rs`、
  `client/ensure.rs`、`runtime/mod.rs`、`view/ui/lifecycle.rs`），每处 `// SAFETY:` 论证。
  新增 unsafe 必须收敛到独立小模块并单独向用户说明。
- 书：[Contain unsafety in small modules](https://rust-unofficial.github.io/patterns/patterns/structural/unsafe-mods.html)

### Avoid complex type bounds with custom traits
- **何时用**：泛型约束链长到编译报错难读时，抽一个自定义 trait 收拢约束。
- 书：[trait-for-bounds](https://rust-unofficial.github.io/patterns/patterns/structural/trait-for-bounds.html)（2025-12 新增）

### Prefer Small Crates / 模块最小 pub
- 内部共享一律 `pub(crate)`，re-export 只放 `lib.rs` / `mod.rs` 的公开面。
- **apiarist 决策**：目录模块（`X/mod.rs`）下子模块可直接读祖先私有字段，**不需要**批量升
  `pub(crate)`（AGENTS.md §3）。

## 3. 行为型（Behavioral）

### Command
- **何时用**：把「动作」建模为数据（可排队、可审计、可撤销）。
- **apiarist 决策**：写意图（write_intents）、插件命令 `effect` 声明（none / write-intent /
  workflow-action）本质都是 Command 模式——动作是声明，执行权在内核。

### RAII Guards
- **何时用**：资源获取即初始化，drop 时自动清理（锁、临时文件、进程组）。
- **apiarist 决策**：guard 必须绑定具名变量（`let _guard = ...`），**禁止 `let _ = mutex.lock()`**
  （wildcard 当场 drop guard，见 anti-patterns.md §2）。锁恢复只走 `sync_ext`。
- 书：[RAII Guards](https://rust-unofficial.github.io/patterns/patterns/behavioural/RAII.html)

### Strategy（经 trait）
- **何时用**：运行期可替换的算法/实现（核对 worker、检索 provider）。
- **apiarist 决策**：trait 抽象 + 注入（如 Worker 执行与 LLM 核对的独立 trait，未注入时保持
  确定性逻辑），不要 if/else 分支表。

### Typestate
- **何时用**：状态机迁移非法时想让编译期拦截。
- **apiarist 决策**：资产状态机（scratch → artifact → archived → deleted → tombstone）当前用
  枚举 + 穷尽 match + 落库校验即可；只有迁移组合爆炸时才升级 typestate。
- 通用原则：业务关键枚举**禁止 `_ =>` 通配**，新增变体必须强制处理（穷尽匹配）。

### Visitor / Interpreter
- 少用。AST/脚本解释需求出现时再回书查阅，当前 apiarist 无此场景。

## 4. FFI 模式（仅平台层）

- **Object-Based APIs / Type Consolidation into Wrappers**：C 侧句柄在 Rust 侧包成
  newtype + safe wrapper，`unsafe` 只在 wrapper 边界，公开 API 必须 safe。
- 书：[FFI patterns](https://rust-unofficial.github.io/patterns/patterns/ffi/intro.html)、
  [Idiomatic Errors](https://rust-unofficial.github.io/patterns/idioms/ffi/errors.html)

## 5. 惯用法精选（Idioms）

按本仓使用频率排序，全文见书的 [Idioms 章](https://rust-unofficial.github.io/patterns/idioms/index.html)：

| 惯用法 | 要点 | apiarist 关联 |
|---|---|---|
| 借用参数 | `&str` / `&[T]` 优先，`Cow` 处理可能不变更 | 工具链、渲染层大量适用 |
| `format!` 拼串 | 不要 `+` 连加 | 中文文案拼接 |
| 迭代 Option | `for x in opt`（1.54+） | — |
| `mem::take` / `replace` | 取空语义显式化 | 状态快照区 |
| Privacy for Extensibility | 字段默认私有，扩展靠方法 | `pub(crate)` 纪律 |
| Temporary mutability | `Cell`/`RefCell` 仅限单线程 | 跨线程用 `Arc<Mutex<T>>` |
| Return consumed arg on error | 错误时把吞掉的参数还回去 | `Result<T, (E, T)>` 场景 |
| On-stack dynamic dispatch | 小对象 `dyn` 免堆分配 | 插件视图装配 |

## 6. 函数式补充

- **Generics as Type Classes**：多实现共享行为用 trait bound 表达，不为每种组合写重复代码。
- **解析而非验证（parse, don't validate）**：边界处一次性把非结构化数据转成类型化结构体
  （toml 解析、cron 校验、JSON RPC 入参），内部逻辑只对类型化数据工作，不再重复校验。
- 书：[Functional Programming](https://rust-unofficial.github.io/patterns/functional/index.html)
