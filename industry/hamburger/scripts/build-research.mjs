#!/usr/bin/env node
/**
 * 已退役：research/ 派生投影生成器。
 *
 * 该脚本曾按显式 MANIFEST 把 plans/ 下的历史调研原文重构为 research/ 镜像。
 * 源层历史文档与 research/ 镜像已在 hamburger 独立后的清理中一并移除，
 * MANIFEST 指向的源文件已不存在，管线不再可用。
 *
 * 当前源层入口见 plans/README.md；台账与投影重建用 `node src/gov/cli.mjs build`。
 * 保留此文件仅作占位，避免旧引用静默失败。
 */
console.error('[build-research] 已退役：research/ 派生投影管线随源层历史文档清理一并移除。请改用 node src/gov/cli.mjs build。');
process.exit(1);
