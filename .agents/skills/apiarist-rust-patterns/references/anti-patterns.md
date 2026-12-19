# 反模式与安全红线防线

来源：rust-idioms skill 的 patterns-and-anti-patterns 参考 + rust-unofficial 书反模式章，
按 apiarist 仓惯例裁剪。review 或交付前逐节过一遍。

## 1. apiarist 顶级红线（AGENTS.md，优先级最高）

- 生产代码零 `unwrap()` / `expect()` / `panic!` / `todo!` / `unimplemented!`（测试内允许）。
- 零新增 `unsafe`；已登记 8 处平台 FFI 之外不加，新增必须 `// SAFETY:` 论证并单独向用户说明。
- 所有 `Result` 显式处理：`?` / `match` / `if let Err`；禁止 `let _ =` 丢弃 must_use 值。
  可容忍的次要失败用 `.ignore_with_log("中文短句")`；失败语义即「对端已消失」
  （如 `out_tx.send`）才保留 `let _ =` 并写一行注释。
  **检测口径**（`scripts/pattern_scan.py` W3）：前一行或行尾有 `//` 注释即视为已说明；
  2026-12-08 盘点生产代码 78 处 `let _ =` 仅 17 处带注释，属规则新立后的系统性存量债，
  新代码一律按规则执行，存量补注释随 touched 文件顺带做。
- 新代码禁止 `rgb(常量)`，颜色必须先入语义 token 表。
- 禁止新增 `#[allow(clippy::too_many_arguments)]`（除非注释写明字段集为何不重合）。
- 禁止 `misc.rs` / `helpers.rs` / `utils.rs` / `xxx_1.rs` 命名。

## 2. 并发与锁

### `let _ = mutex.lock()` —— guard 当场死亡（本仓最高频陷阱）

wildcard `_` 立即 drop 右侧临时值，锁在这一行就释放了，临界区完全裸奔：

```rust
// ❌ 锁立刻被释放
let _ = mutex.lock();

// ✅ guard 绑定具名变量，块结束才释放
let _guard = mutex.lock();
```

apiarist 决策：锁中毒恢复只走 `sync_ext`（`MutexExt::lock_recover` / `RwLockExt::read_recover` /
`write_recover`），业务代码不要手写 `unwrap_or_else(|e| e.into_inner())`。

### 其他并发反模式

| 反模式 | 问题 | 正确做法 |
|---|---|---|
| `Arc<RefCell<T>>` / `Arc<Cell<T>>` | `RefCell` 非 `Sync`，跨线程非法 | `Arc<Mutex<T>>` / `Arc<RwLock<T>>` |
| `const COUNTER: AtomicUsize` | `const` 每处引用生成独立原子实例 | `static`，全线程共享同一地址 |
| `OnceCell<Mutex<T>>` 包全局锁 | 1.63+ 无必要 | `static M: Mutex<T> = Mutex::new(...)` |
| `Arc<RwLock<HashMap>>` 高并发 | 整表锁竞争 | 分片并发 map（如 DashMap，引入需按 AGENTS.md 说明） |
| 数据单向流动却用共享锁 | 锁开销 + 死锁面 | channel（mpsc）消息传递 |
| 不可变共享数据加锁 | 无谓开销 | `Arc<T>` 无锁 |
| `Copy` 类型调 `.clone()` | 误导（暗示堆分配） | 直接赋值 |
| 空 `loop {}` 忙等 | 烧满一核 | sleep / notify / park |

### async 上下文（apiarist 的 endpoint/内核层适用；UI 层同步为主）

- async fn 里禁同步 I/O 与重 CPU：`std::fs`、`std::thread::sleep`、重解析一律
  `tokio::task::spawn_blocking`；经验阈值——操作 >10µs 或任何同步 I/O 就 offload。
- `let _ = async_op();` 丢弃 future = 什么都不执行，必须 `.await` 或 `spawn`。
- 取消安全：优先 mpsc 而非 broadcast（除非真需要扇出）；跨 `.await` 持资源的 fn 要注明取消行为。
- 静态分发优先；`dyn Trait` 只在明确需要运行期多态时用。
- **豁免边界（2026-12-08 review 校准）**：CLI 一次性进程（apiarist-cli commands，无 runtime
  并发可阻塞）与服务收尾路径（server shutdown 后的 remove_file，进程即将退出）命中了
  模式但无害，人工复核后可豁免；**内核侧工具执行与编排路径（tools/fs、worktree 等）
  跑在 tokio 上，命中即应 offload**。机器扫描见 `scripts/pattern_scan.py` W1（启发式，
  按 async fn 边界追踪，输出需人工复核语境）。

## 3. I/O、文件系统与路径安全

### 整缓冲操作

`write()` / `read()` 不保证一次完成，忽略返回字节数会造成部分写入损坏。
用 `write_all()` / `read_exact()`，除非故意实现流式分块。

### 跨平台行分割

`.split('\n')` 在 CRLF 输入下留 trailing `\r`，用 `.lines()`。

### TOCTOU 与路径穿越（apiarist 高危区：资产路径、write_intents、worktree 注册表）

用户可控路径直接开文件/递归删除 = 路径穿越 + 符号链接竞态。
**先 canonicalize 再验证边界**：

```rust
let canonical_target = target.canonicalize()?;
let canonical_base = base_dir.canonicalize()?;
if !canonical_target.starts_with(&canonical_base) {
    bail!("路径越权：拒绝访问");
}
```

apiarist 决策：写意图路径必须限定在会话工作目录内，拒绝绝对路径、盘符、`..`、控制字符；
worktree 只落 `<data_dir>/worktrees/<projectId>/`，不进用户源码根目录。

### Unix 权限必须写八进制字面量

`mode(755)` 是十进制 755 = 八进制 0o1363，权限完全错乱。写 `0o755` / `0o644`。
`set_readonly(false)` 会得到 world-writable（0o777），禁用。
apiarist 决策：项目数据目录、数据库文件、备份文件按此设严格权限。

## 4. 内存安全与智能指针

### 双重间接

| ❌ | ✅ |
|---|---|
| `Box<String>` / `Box<Vec<T>>` | `String` / `Vec<T>` 或 `Box<str>` / `Box<[T]>` |
| `Arc<Box<T>>` / `Rc<Box<T>>` | `Arc<T>` / `Rc<T>` |
| `Box<&str>` | `Box<str>` |

### 禁 `mem::transmute`，用安全转换

- 整数 ↔ 字节：`u64::to_le_bytes()` / `u64::from_le_bytes()`。
- 原始指针转换：`as *const U`（仍属 unsafe 语境，只在 FFI 边界）。
- 字节 ↔ UTF-8：`str::from_utf8` 校验，不裸转。
- `*const T` → `*mut T` 改写不可变来源 = UB；需要共享可变就用内部可变性类型。

### `mem::drop` / `mem::forget` 的误用

`mem::drop(&mut x)` drop 的是引用本身，不是数据；`Copy` 类型上是 no-op。
显式释放只传 owned 非 Copy 值。取空语义用 `mem::take` / `Option::take`，
不要 `mem::replace(&mut v, Default::default())` 冗长写法。

## 5. rust-unofficial 书三大反模式

1. **Clone to satisfy the borrow checker** —— 用 clone 绕过借用检查是「让编译器闭嘴」
   而不是解决问题。正确做法：调整数据结构（拆字段、重排借用顺序）、改传引用、
   或用内部可变性。确需 clone 时写注释说明为什么。
2. **`#![deny(warnings)]`** —— 会把未来编译器新版本的新 lint 变成构建失败。
   本仓门禁用 `clippy -D warnings` 在 **CI/门禁层**执行，源码里不写 deny(warnings)。
3. **Deref 多态** —— 用 `Deref` 模拟继承制造迷惑 API。`Deref` 只用于真「is-a」的
   智能指针类型（Box/Arc/MutexGuard）；普通组合用显式委托方法。

## 6. 错误处理反模式（anyhow 语境）

apiarist 统一 `anyhow::Result`（thiserror 已删除，不要加回来）：

- ❌ `Result<(), String>` —— 字符串化错误不可匹配、无上下文。
- ❌ `Box<dyn Error>` 出现在公开 API —— 泄漏具体错误类型进公共接口。
- ❌ `unwrap_or(default())` —— fallback 涉及函数调用时用 `unwrap_or_else(|| ...)` 惰性求值。
- ❌ `expect(&format!(...))` —— expect 消息必须是字符串字面量。
- ✅ `.context()` / `.with_context()` 给 anyhow 错误补中文上下文，错误文案面向用户。
- ✅ 非 Result 返回值且调用方必须处理的函数标 `#[must_use]`；
  `Result` 本身已带 must_use，不要重复标注。

## 7. 测试反模式

- `assert!(a == b)` → `assert_eq!(a, b)`（错误信息更好）。
- `assert!(true)` 删掉；`assert!(false)` 换 `unreachable!("原因")`。
- 枚举变体检查用 `assert!(matches!(result, Ok(_)))`。
- 测试命名 `test_<函数>_<场景>_<期望>`；新 `pub fn` / 新分支必须有测试触达，
  不允许「以后再补」。
- 本仓计数以 `cargo test --workspace` 为准，不要用 `grep -c "#\[test\]"`
  （还有 `#[gpui::test]`）。

## 8. 工程流程反模式

- 修 bug 时顺手重构（分开做，先修再单独重构）。
- 重构回滚到 HEAD 而不是跑前快照（本仓常年脏，见 AGENTS.md §4 事故）。
- 用 `git commit --no-verify` 绕门禁。
- 依赖「能编译 + 字面验收标记」就判定任务完成——必须人工核验语义完整性与调用链路
  （本地模型派发教训）。
- 引入新依赖不写清 crate 名、版本、用途与新构建面（AGENTS.md §4）。
