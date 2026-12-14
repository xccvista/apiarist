#!/usr/bin/env node
// 生成「无元信息泄漏」的 v2 盲测题面。
//
// 背景：v1 盲测只去掉答案字段，但 ID 里带 T2_OOS_POS / T4_NO_TOOL 等标签提示，
// MCQ 的 gold 位置按 (序号-1)%4 轮转，T4_TOOL 的 gold 恒为候选列表第一项，
// T5 前段 DENY/APPROVE 交替。scripts/audit-intent-qabank-leak.mjs 实测零阅读基线
// core 91.2% / 全量 81.9%，评测效度不足。
//
// v2 的修复：
//   1. 匿名 ID（Q-0001...），题序按 sha256(id) 确定性打乱；
//   2. MCQ 四个选项按 sha256(id) 确定性重排，gold 位置不再与序号相关；
//   3. tool_choice 候选工具列表确定性重排，破掉「gold 恒为第一项」；
//   4. 原始 ID / gold / 置换映射写入独立 keymap，判分时使用，绝不进入题面。
//
// 用法：
//   node scripts/make-blind-set-v2.mjs --tier core
//   node scripts/make-blind-set-v2.mjs --tier core --translate blind/cloud-answers.jsonl
//   node scripts/probe-intent-ab.mjs --score blind/v2-answers.jsonl --keymap blind/v2-keymap.json
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIR = path.join(ROOT, 'doc', 'intent-model-ab');
const BLIND = path.join(DIR, 'blind');
const BANK = path.join(DIR, 'qabank.jsonl');

function parseArgs(argv) {
  const o = { tier: 'core', exclude: [], translate: null, salt: 'hamburger-intent-v2' };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i], next = argv[i + 1];
    if (a === '--tier') o.tier = String(next), i++;
    else if (a === '--exclude') o.exclude = String(next).split(',').filter(Boolean), i++;
    else if (a === '--translate') o.translate = String(next), i++;
    else if (a === '--salt') o.salt = String(next), i++;
  }
  return o;
}
const OPT = parseArgs(process.argv.slice(2));
const sha = s => crypto.createHash('sha256').update(s).digest('hex');

function rng(hexSeed) {
  let a = parseInt(hexSeed.slice(0, 8), 16) >>> 0;
  return () => {
    a |= 0; a = (a + 0x6D2B79F5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
function shuffled(arr, rand) {
  const a = arr.slice();
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

const bank = fs.readFileSync(BANK, 'utf8').trim().split('\n').map(l => JSON.parse(l));
const excluded = new Set(OPT.exclude);
const sel = bank
  .filter(x => OPT.tier === 'all' || x.tier === OPT.tier)
  .filter(x => !excluded.has(x.id))
  // 确定性打乱题序：破掉「题号奇偶 / 相邻同类」规律
  .sort((a, b) => sha(a.id + ':' + OPT.salt).localeCompare(sha(b.id + ':' + OPT.salt)));

const entries = [];
const v2Items = [];
const sections = [];

sel.forEach((it, i) => {
  const anonId = `Q-${String(i + 1).padStart(4, '0')}`;
  let question = it.question;
  let answerTransform = null;    // 新字母 -> 原字母（仅 MCQ）
  let expectedAnswer = it.answer; // 新题面下的正确答案

  if (it.task === 'mcq4') {
    const lines = question.split('\n');
    const idx = [];
    lines.forEach((l, k) => { if (/^\s*[A-D]\.\s/.test(l)) idx.push(k); });
    if (idx.length !== 4) throw new Error(`${it.id}: expected 4 option lines, got ${idx.length}`);
    const orig = idx.map(k => ({
      letter: lines[k].trim()[0],
      text: lines[k].replace(/^\s*[A-D]\.\s*/, ''),
    }));
    const goldOption = orig.find(o => o.letter === it.answer);
    if (!goldOption) throw new Error(`${it.id}: gold letter ${it.answer} not among options`);
    const order = shuffled([0, 1, 2, 3], rng(sha(it.id + ':opts:' + OPT.salt)));
    const newLines = lines.slice();
    order.forEach((src, j) => { newLines[idx[j]] = `${String.fromCharCode(65 + j)}. ${orig[src].text}`; });
    question = newLines.join('\n');
    answerTransform = {};
    order.forEach((src, j) => { answerTransform[String.fromCharCode(65 + j)] = orig[src].letter; });
    const newPos = order.findIndex(src => orig[src].text === goldOption.text);
    expectedAnswer = String.fromCharCode(65 + newPos);
  }

  if (it.task === 'tool_choice') {
    const lines = question.split('\n');
    const head = lines.findIndex(l => l.includes('CANDIDATE TOOLS:'));
    if (head < 0) throw new Error(`${it.id}: CANDIDATE TOOLS header missing`);
    const idx = [];
    lines.forEach((l, k) => {
      if (k > head && /^\s*-\s*[A-Za-z0-9_]+\s*:/.test(l)) idx.push(k);
    });
    if (idx.length >= 2) {
      const orig = idx.map(k => lines[k]);
      const order = shuffled([...orig.keys()], rng(sha(it.id + ':tools:' + OPT.salt)));
      order.forEach((src, j) => { lines[idx[j]] = orig[src]; });
      question = lines.join('\n');
      // 答案是工具名本身，与列表顺序无关，不需要字母变换
    }
  }

  entries.push({
    anonId, id: it.id, track: it.track, task: it.task, tier: it.tier,
    originalAnswer: it.answer, expectedAnswer, answerTransform,
  });
  // 可被在线 A/B 探针直接消费的题目文件：题面已重排、答案为新字母，
  // expected.value 保留原标签名，判分器 lenient 分支仍可用。
  v2Items.push({
    ...it,
    id: anonId, anonId, originalId: it.id,
    question, answer: expectedAnswer,
    rawRef: { ...it.rawRef, originalId: it.id },
  });
  sections.push(`### ${anonId}\n\nSYSTEM: ${it.system}\n\nQ:\n\n\`\`\`text\n${question}\n\`\`\`\n`);
});

const text = [
  '# 盲测题面 v2（匿名 / 无元信息泄漏）', '',
  '> 由 `scripts/make-blind-set-v2.mjs` 生成。只含匿名 ID / system / question。',
  '> 题序、MCQ 选项顺序、候选工具列表顺序均已确定性打乱；原始 ID 与答案在独立 keymap 中，不参与作答。',
  `> 共 ${sel.length} 题。作答时严格按 SYSTEM 的输出契约，每题只给一个 token。`, '',
  ...sections,
].join('\n');

// 泄漏断言：题面里不得出现任何原始 ID，也不得出现答案提示
const ID_PATTERN = /\bT[1-6]_[A-Z0-9_]+-\d{4}\b/;
if (ID_PATTERN.test(text)) throw new Error('leak guard tripped: original qabank id present in v2 questions');
for (const marker of ['**A**：', 'gold=', 'EXPECTED', '"answer"', '"expected"', 'originalAnswer']) {
  if (text.includes(marker)) throw new Error(`leak guard tripped: ${marker}`);
}
for (const e of entries) {
  if (text.includes(e.id)) throw new Error(`leak guard tripped: ${e.id} appears in questions`);
}

fs.mkdirSync(BLIND, { recursive: true });
const qPath = path.join(BLIND, 'v2-questions.md');
fs.writeFileSync(qPath, text, 'utf8');

const bankSha = sha(fs.readFileSync(BANK));
const keymap = {
  generatedAt: new Date().toISOString(),
  generator: 'scripts/make-blind-set-v2.mjs',
  tier: OPT.tier,
  excludedIds: OPT.exclude,
  salt: OPT.salt,
  count: entries.length,
  questionsSha256: sha(Buffer.from(text)),
  bytes: Buffer.byteLength(text),
  bankSha256: bankSha,
  warning: '判分用密钥映射，不得提供给被测者，也不得与题面一起放入模型上下文。',
  entries,
};
fs.writeFileSync(path.join(BLIND, 'v2-keymap.json'), JSON.stringify(keymap, null, 2) + '\n', 'utf8');
fs.writeFileSync(
  path.join(BLIND, 'v2-answer-template.jsonl'),
  entries.map(e => JSON.stringify({ id: e.anonId, answer: '' })).join('\n') + '\n', 'utf8');
fs.writeFileSync(
  path.join(BLIND, 'v2-items.jsonl'),
  v2Items.map(x => JSON.stringify(x)).join('\n') + '\n', 'utf8');

console.log(`written ${qPath} ${keymap.count} questions, ${keymap.bytes} bytes`);
console.log(`written ${path.join(BLIND, 'v2-keymap.json')} (判分用，勿提供给被测者)`);
console.log(`written ${path.join(BLIND, 'v2-answer-template.jsonl')}`);
console.log(`written ${path.join(BLIND, 'v2-items.jsonl')} (供 --items 在线 A/B 直接使用)`);
console.log(`sha256(questions): ${keymap.questionsSha256}`);

// 可选：把 v1 格式的答案文件翻译成 v2 匿名格式，用于端到端验证判分链路
if (OPT.translate) {
  const old = fs.readFileSync(path.resolve(ROOT, OPT.translate), 'utf8').trim().split('\n').map(l => JSON.parse(l));
  const byId = new Map(old.map(x => [x.id, x.answer]));
  const eById = new Map(entries.map(e => [e.id, e]));
  const translated = entries.map(e => {
    const raw = byId.get(e.id);
    if (raw === undefined) throw new Error(`missing old answer for ${e.id}`);
    let answer = raw;
    if (e.answerTransform) {
      // answerTransform 是 新字母->原字母；此处反向求 原字母->新字母
      const inverse = Object.fromEntries(Object.entries(e.answerTransform).map(([k, v]) => [v, k]));
      answer = inverse[raw] ?? raw;
    }
    return { id: e.anonId, answer };
  });
  const out = path.join(BLIND, 'v2-answers.jsonl');
  fs.writeFileSync(out, translated.map(x => JSON.stringify(x)).join('\n') + '\n', 'utf8');
  console.log(`translated ${translated.length} answers -> ${out}`);
}
