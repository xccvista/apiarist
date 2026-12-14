#!/usr/bin/env node
// 生成「盲测题面」：从 qabank.jsonl 只抽取 id / system / question 三个字段。
// 代码层面用显式白名单对象构造，任何 answer / expected / input.options 的 gold 信息都不会进入输出。
//
// 用法：
//   node scripts/make-blind-set.mjs --tier core --exclude T1_CLINC-0001,T2_OOS_POS-0001
//   node scripts/make-blind-set.mjs --tier extended --limit 60
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIR = path.join(ROOT, 'doc', 'intent-model-ab');
const BANK = path.join(DIR, 'qabank.jsonl');
const BLIND = path.join(DIR, 'blind');

const argv = process.argv.slice(2);
const opt = { tier: 'core', exclude: [], limit: 0, out: null, manifest: null };
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  if (!a.startsWith('--')) continue;
  const k = a.slice(2), v = argv[i + 1] && !argv[i + 1].startsWith('--') ? argv[++i] : true;
  if (k === 'tier') opt.tier = String(v);
  else if (k === 'exclude') opt.exclude = String(v).split(',').map(s => s.trim()).filter(Boolean);
  else if (k === 'limit') opt.limit = Number(v);
  else if (k === 'out') opt.out = String(v);
  else if (k === 'manifest') opt.manifest = String(v);
  else throw new Error(`unknown --${k}`);
}

const bank = fs.readFileSync(BANK, 'utf8').trim().split('\n').filter(Boolean).map(l => JSON.parse(l));
const excluded = new Set(opt.exclude);
let sel = bank.filter(x => (opt.tier === 'all' || x.tier === opt.tier) && !excluded.has(x.id));
if (opt.limit > 0) sel = sel.slice(0, opt.limit);
if (!sel.length) throw new Error('empty selection');

// 白名单：只保留三个字段。此处刻意在类型上丢弃 answer / expected / input / source 的 gold 部分。
const safe = sel.map(it => ({ id: it.id, system: it.system, question: it.question }));

const lines = [
  '# 盲测题面', '',
  '> 本文件由 `scripts/make-blind-set.mjs` 生成，**只含 id / system / question**。',
  '> 不含 answer、expected、gold、干扰项标注或任何答案提示。',
  `> 共 ${safe.length} 题。作答时严格按 SYSTEM 的输出契约，每题只给一个 token。`, '',
];
for (const s of safe) {
  lines.push(`### ${s.id}`, '', `SYSTEM: ${s.system.replace(/\n/g, ' ')}`, '', 'Q:', '', '```text', s.question, '```', '');
}
const text = lines.join('\n') + '\n';

// 断言：输出中不出现预览文件的答案标记，也不出现任一被选题的 gold 标签名标签式提示。
for (const marker of ['**A**：', 'gold=', 'EXPECTED', '"answer"', '"expected"']) {
  if (text.includes(marker)) throw new Error(`leak guard tripped: ${marker}`);
}

const outFile = opt.out ?? path.join(BLIND, `${opt.tier}-questions.md`);
const manFile = opt.manifest ?? path.join(BLIND, `${opt.tier}-manifest.json`);
fs.mkdirSync(path.dirname(outFile), { recursive: true });
fs.writeFileSync(outFile, text, 'utf8');

const manifest = {
  generatedAt: new Date().toISOString(),
  generator: 'scripts/make-blind-set.mjs',
  tier: opt.tier,
  excludedIds: opt.exclude,
  count: safe.length,
  ids: safe.map(s => s.id),
  questionsSha256: crypto.createHash('sha256').update(text).digest('hex'),
  bytes: Buffer.byteLength(text),
  bankSha256: crypto.createHash('sha256').update(fs.readFileSync(BANK)).digest('hex'),
  leakGuard: 'only id/system/question projected; markers **A** / gold= / EXPECTED / "answer" / "expected" asserted absent',
};
fs.writeFileSync(manFile, JSON.stringify(manifest, null, 2) + '\n', 'utf8');
console.log('written', outFile, safe.length, 'questions,', Buffer.byteLength(text), 'bytes');
console.log('written', manFile);
console.log('sha256:', manifest.questionsSha256.slice(0, 20) + '…');
