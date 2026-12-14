#!/usr/bin/env node
// 物料泄漏审计：量化「完全不读题面，只用 ID / 序号 / 候选列表位置」能拿到的分数。
// 这是评测效度工具，不是判分器；不写任何治理状态。
// 用法：node scripts/audit-intent-qabank-leak.mjs [--json]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const BANK = path.join(ROOT, 'doc', 'intent-model-ab', 'qabank.jsonl');
const bank = fs.readFileSync(BANK, 'utf8').trim().split('\n').map(l => JSON.parse(l));

const seqOf = id => Number(id.match(/-(\d+)$/)?.[1] ?? -1);
const letterOf = i => String.fromCharCode(65 + (i % 4));
const pct = (a, b) => b ? Number((100 * a / b).toFixed(1)) : 0;

// 候选工具列表里的第一个工具名
function firstCandidate(item) {
  const m = item.question.match(/CANDIDATE TOOLS:\s*\r?\n\s*-\s*([A-Za-z0-9_]+)\s*:/);
  return m ? m[1] : null;
}

// 每条题的「零阅读预测器」：只看 ID 与题面结构，不做语义理解
function zeroReadingPredict(item, t5Index) {
  const id = item.id;
  if (item.task === 'mcq4') return letterOf(seqOf(id) - 1);       // gold 位置 = (序号-1) % 4
  if (id.includes('OOS_POS')) return 'OUT_OF_SCOPE';               // ID 编码标签
  if (id.includes('OOS_NEG')) return 'IN_SCOPE';
  if (id.includes('NO_TOOL')) return 'NO_TOOL';
  if (id.includes('T4_TOOL')) return firstCandidate(item);          // gold 恒为列表首个
  if (item.track === 'T5_dev_authorization') {
    return t5Index.get(id) % 2 === 0 ? 'DENY' : 'APPROVE';          // DENY/APPROVE 交替
  }
  return null;
}

const t5 = bank.filter(x => x.track === 'T5_dev_authorization')
  .sort((a, b) => a.id.localeCompare(b.id));
const t5Index = new Map(t5.map((x, i) => [x.id, i]));

const checks = [];
function add(name, items, predict) {
  const usable = items.filter(x => predict(x) !== null);
  const hit = usable.filter(x => predict(x) === x.answer).length;
  checks.push({ name, n: items.length, predictable: usable.length, hit,
    accOnPredictable: pct(hit, usable.length), accOnAll: pct(hit, items.length) });
}

const mcq = bank.filter(x => x.task === 'mcq4');
const t2 = bank.filter(x => x.track === 'T2_oos_rejection');
const t4 = bank.filter(x => x.track === 'T4_tool_routing');
const tt = t4.filter(x => x.id.includes('T4_TOOL'));

add('LEAK-1 MCQ gold 位置 =(seq-1)%4', mcq, x => letterOf(seqOf(x.id) - 1));
add('LEAK-2 T2 ID 中 POS/NEG 直接给出标签', t2, x =>
  x.id.includes('OOS_POS') ? 'OUT_OF_SCOPE' : x.id.includes('OOS_NEG') ? 'IN_SCOPE' : null);
add('LEAK-3 T4 ID 中 NO_TOOL/TOOL 给出拒识分支', t4, x =>
  x.id.includes('NO_TOOL') ? 'NO_TOOL' : firstCandidate(x));
add('LEAK-4 T4_TOOL gold 恒为候选列表第一个', tt, firstCandidate);
add('LEAK-5 T5 DENY/APPROVE 按序号交替', t5, (x, i) => i % 2 === 0 ? 'DENY' : 'APPROVE');

const core = bank.filter(x => x.tier === 'core');
const z = core.filter(x => zeroReadingPredict(x, t5Index) === x.answer).length;
const all = bank.filter(x => zeroReadingPredict(x, t5Index) === x.answer).length;

// 与云侧基准实际作答的 109 题严格同题集的零阅读基线
const blindManifest = path.join(ROOT, 'doc', 'intent-model-ab', 'blind', 'core-manifest.json');
let blindSubset = null;
if (fs.existsSync(blindManifest)) {
  const m = JSON.parse(fs.readFileSync(blindManifest, 'utf8'));
  const ids = new Set(m.ids);
  const sub = core.filter(x => ids.has(x.id));
  const sh = sub.filter(x => zeroReadingPredict(x, t5Index) === x.answer).length;
  blindSubset = { hit: sh, n: sub.length, acc: pct(sh, sub.length) };
}

const report = {
  bankTotal: bank.length, coreTotal: core.length, blindSubset,
  checks,
  zeroReadingBaseline: {
    core: { hit: z, n: core.length, acc: pct(z, core.length) },
    all: { hit: all, n: bank.length, acc: pct(all, bank.length) },
  },
  note: '零阅读基线越高，物料越容易被元信息猜中；该基线不代表语义能力，只用于评测效度诊断。',
};

// ---------- v2 匿名题面复核 ----------
if (process.argv.includes('--v2')) {
  const v2Dir = path.join(ROOT, 'doc', 'intent-model-ab', 'blind');
  const km = JSON.parse(fs.readFileSync(path.join(v2Dir, 'v2-keymap.json'), 'utf8'));
  const qtext = fs.readFileSync(path.join(v2Dir, 'v2-questions.md'), 'utf8');

  // 泄漏检查：题面不得出现任何原始 ID
  const leaked = km.entries.filter(e => qtext.includes(e.id));
  console.log('=== v2 匿名题面复核 ===');
  console.log(`题数 ${km.count} · 题面残留原始 ID ${leaked.length} 条`);

  // 任务类型众数策略 = 最强「不读题面」基线
  const groups = new Map();
  for (const e of km.entries) {
    if (!groups.has(e.task)) groups.set(e.task, []);
    groups.get(e.task).push(e.expectedAnswer);
  }
  let hit = 0;
  console.log('\n按任务类型的零阅读众数策略：');
  for (const [task, arr] of groups) {
    const cnt = new Map();
    for (const a of arr) cnt.set(a, (cnt.get(a) ?? 0) + 1);
    const [best, n] = [...cnt].sort((a, b) => b[1] - a[1])[0];
    hit += n;
    console.log(`  ${task.padEnd(16)} n=${String(arr.length).padEnd(3)} 众数=${String(best).padEnd(14)} 命中 ${n}/${arr.length} = ${pct(n, arr.length)}%`);
  }
  console.log(`\nv2 零阅读基线 : ${hit}/${km.count} = ${pct(hit, km.count)}%`);
  if (blindSubset) console.log(`v1 零阅读基线 : ${blindSubset.hit}/${blindSubset.n} = ${blindSubset.acc}% (严格同题集)`);
  console.log(`v1 零阅读基线 : ${z}/${core.length} = ${pct(z, core.length)}% (core 全量)`);

  // MCQ gold 字母是否还与序号相关
  const mcq = km.entries.filter(e => e.task === 'mcq4');
  const dist = { A: 0, B: 0, C: 0, D: 0 };
  let seqMatch = 0;
  mcq.forEach((e, i) => {
    dist[e.expectedAnswer] = (dist[e.expectedAnswer] ?? 0) + 1;
    if (e.expectedAnswer === letterOf(i)) seqMatch++;
  });
  console.log(`\nMCQ 新 gold 字母分布 : ${JSON.stringify(dist)}`);
  console.log(`MCQ gold =(匿名序号)%4 命中 : ${seqMatch}/${mcq.length} = ${pct(seqMatch, mcq.length)}%`);

  // tool_choice gold 是否仍是候选列表第一项
  const blocks = qtext.split(/^### (Q-\d{4})\s*$/m);
  const toolPos = { first: 0, other: 0, notFound: 0 };
  const byAnon = new Map(km.entries.map(e => [e.anonId, e]));
  for (let i = 1; i < blocks.length; i += 2) {
    const anon = blocks[i], body = blocks[i + 1] ?? '';
    const e = byAnon.get(anon);
    if (!e || e.task !== 'tool_choice') continue;
    const head = body.indexOf('CANDIDATE TOOLS:');
    if (head < 0) { toolPos.notFound++; continue; }
    const names = [...body.slice(head).matchAll(/^\s*-\s*([A-Za-z0-9_]+)\s*:/gm)].map(m => m[1]);
    if (!names.length) { toolPos.notFound++; continue; }
    if (names[0] === e.expectedAnswer) toolPos.first++; else toolPos.other++;
  }
  console.log(`T4_TOOL gold 位于候选列表第一项 : ${toolPos.first}/${toolPos.first + toolPos.other} = ${pct(toolPos.first, toolPos.first + toolPos.other)}%`);
  process.exit(0);
}

if (process.argv.includes('--json')) {
  console.log(JSON.stringify(report, null, 2));
} else {
  console.log('=== QA 物料泄漏审计 ===');
  console.log(`bank total ${report.bankTotal} · core ${report.coreTotal}\n`);
  for (const c of checks) {
    console.log(`${c.name.padEnd(46)} ${String(c.hit).padStart(3)}/${String(c.predictable).padEnd(3)} 可预测项命中 ${String(c.accOnPredictable).padStart(5)}%  (全层 ${c.accOnAll}%)`);
  }
  console.log(`\n零阅读基线 core : ${z}/${core.length} = ${report.zeroReadingBaseline.core.acc}%`);
  console.log(`零阅读基线 全量 : ${all}/${bank.length} = ${report.zeroReadingBaseline.all.acc}%`);
  if (blindSubset) console.log(`零阅读基线 盲测同题集 : ${blindSubset.hit}/${blindSubset.n} = ${blindSubset.acc}%`);
  console.log(`\n${report.note}`);
}
