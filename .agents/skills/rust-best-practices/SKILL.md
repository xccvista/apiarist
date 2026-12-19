---
name: rust-best-practices
description: apiarist Rust 新写、重构、审查前必读。覆盖所有权、错误处理、性能、测试、文档与本地模型派卡规则。
license: MIT
metadata:
  upstream: apollographql/skills
  upstream-version: "1.1.2"
---

# Rust 最佳实践（apiarist）

1. 先读仓根 [AGENTS.md](../../../AGENTS.md) 和[派卡规则](references/card.md)。仓内红线、测试规范和门禁优先于上游示例，包括第 4 章的错误类型建议。
2. 按任务选读下表相关章节。涉及模块拆分时读 [Rust 模式](../apiarist-rust-patterns/SKILL.md)，写测试前先按[用例设计](../apiarist-test-case-design/SKILL.md)列清单，再按[测试规范](../../../docs/design/rust-test-authoring-spec.md)实现。
3. 编排者向无仓库读取能力的模型提供派卡规则正文及必要的脱敏摘录，按卡片限制交付。验收时逐项填写[自查表](references/checklist.md)。

## 按需查阅

- [Chapter 1 - Coding Styles and Idioms](references/chapter_01.md): Borrowing vs cloning, Copy trait, Option/Result handling, iterators, comments, when to extract a function (duplication vs. wrong abstraction)
- [Chapter 2 - Clippy and Linting](references/chapter_02.md): Clippy configuration, important lints, workspace lint setup
- [Chapter 3 - Performance Mindset](references/chapter_03.md): Profiling, avoiding redundant clones, stack vs heap, zero-cost abstractions
- [Chapter 4 - Error Handling](references/chapter_04.md): Result vs panic, thiserror vs anyhow, error hierarchies
- [Chapter 5 - Automated Testing](references/chapter_05.md): Test naming, one assertion per test, snapshot testing
- [Chapter 6 - Generics and Dispatch](references/chapter_06.md): Static vs dynamic dispatch, trait objects
- [Chapter 7 - Type State Pattern](references/chapter_07.md): Compile-time state safety, when to use it
- [Chapter 8 - Comments vs Documentation](references/chapter_08.md): When to comment, doc comments, rustdoc
- [Chapter 9 - Understanding Pointers](references/chapter_09.md): Thread safety, Send/Sync, pointer types

## 来源与维护

基于 [Apollo GraphQL 的 rust-best-practices](https://github.com/apollographql/skills/tree/7bb6475737811c4e20d6cee177d582b091ad44e0/skills/rust-best-practices) 1.1.2，保留[MIT 许可](LICENSE)及原版九章。入口改为中文项目流程，派卡规则与自查表为本仓新增。升级时核对固定提交、许可及仓内差异，保留本地适配。
