#!/usr/bin/env node
// 意图识别大小模型 A/B 探针（零依赖，OpenAI-compatible）。
//
// 纪律（与 scripts/probe-model-governance.mjs 一致）：
//  - 判分全部由本地确定性代码完成，不请模型自评，不写任何治理状态。
//  - 两个模型收到逐字节相同的 system + question，temperature=0、stream=false。
//  - 默认按 spec 串行运行（避免两个本地模型抢同一张卡，污染延迟读数）；spec 内并发。
//  - 同时记录 strict / lenient 判定：区分「不知道答案」与「知道但不遵守输出契约」。
//  - 保留原始 content、reasoning、tool_calls、usage、timings，便于事后复核。
//
// 用法：
//   node scripts/probe-intent-ab.mjs --dry-run
//   PROBE_AB_SPECS='[{"name":"q27b","url":"http://127.0.0.1:8000/v1/chat/completions","model":"qwen3.8-27b"},{"name":"q9b","url":"http://127.0.0.1:8001/v1/chat/completions","model":"qwen3.5-9b"}]' \
//     node scripts/probe-intent-ab.mjs --tier core --jobs 4
//   node scripts/probe-intent-ab.mjs --specs ./my-specs.json --tier all --track T4_tool_routing --repeat 2
//
// 其它参数：--limit N --repeat N --jobs N --timeout MS --max-tokens N
//           --spec-mode serial|parallel --api-extra '<json>' --fallback-reasoning --out PATH
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIR = path.join(ROOT, 'doc', 'intent-model-ab');
const BANK = path.join(DIR, 'qabank.jsonl');
const PROV = path.join(DIR, 'provenance.json');

// ---------- CLI ----------
function parseArgs(argv) {
  const o = { tracks: [], tier: 'core', limit: 0, repeat: 1, jobs: 2, timeout: 180_000,
              maxTokens: 128, specMode: 'serial', dryRun: false, fallbackReasoning: false,
              specs: null, apiExtra: {}, out: null, score: null, keymap: null, items: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (!a.startsWith('--')) continue;
    const k = a.slice(2);
    const next = argv[i + 1] && !argv[i + 1].startsWith('--') ? argv[++i] : true;
    if (k === 'dry-run') o.dryRun = true;
    else if (k === 'fallback-reasoning') o.fallbackReasoning = true;
    else if (k === 'track') o.tracks.push(String(next));
    else if (k === 'tier') o.tier = String(next);
    else if (k === 'limit') o.limit = Number(next);
    else if (k === 'repeat') o.repeat = Number(next);
    else if (k === 'jobs') o.jobs = Number(next);
    else if (k === 'timeout') o.timeout = Number(next);
    else if (k === 'max-tokens') o.maxTokens = Number(next);
    else if (k === 'spec-mode') o.specMode = String(next);
    else if (k === 'api-extra') { try { o.apiExtra = JSON.parse(String(next)); } catch { throw new Error('--api-extra must be JSON'); } }
    else if (k === 'specs') o.specs = fs.readFileSync(String(next), 'utf8');
    else if (k === 'score') o.score = String(next);
    else if (k === 'keymap') o.keymap = String(next);
    else if (k === 'items') o.items = String(next);
    else if (k === 'out') o.out = String(next);
    else throw new Error(`unknown option --${k}`);
  }
  return o;
}
const OPT = parseArgs(process.argv.slice(2));

function loadSpecs() {
  const raw = OPT.specs ?? process.env.PROBE_AB_SPECS;
  if (raw) {
    const list = JSON.parse(raw);
    if (!Array.isArray(list) || !list.length) throw new Error('specs must be a non-empty array');
    for (const s of list) if (!s.name || !s.url || !s.model) throw new Error('each spec needs name/url/model');
    return list;
  }
  return [{
    name: process.env.PROBE_MODEL ?? 'default',
    url: process.env.PROBE_MODEL_URL ?? 'http://127.0.0.1:8000/v1/chat/completions',
    model: process.env.PROBE_MODEL ?? 'default',
  }];
}

// ---------- 物料 ----------
const bank = fs.readFileSync(BANK, 'utf8').trim().split('\n').filter(Boolean).map(l => JSON.parse(l));
const prov = JSON.parse(fs.readFileSync(PROV, 'utf8'));
// --items 让在线 A/B 直接使用 v2 匿名重排题面（选项/工具列表顺序已打散）。
// 原始 qabank 仍保留，用于 provenance 与回溯。
const itemSrc = OPT.items
  ? fs.readFileSync(path.resolve(ROOT, OPT.items), 'utf8').trim().split('\n').filter(Boolean).map(l => JSON.parse(l))
  : bank;
let items = itemSrc.filter(x => OPT.tier === 'all' || x.tier === OPT.tier);
if (OPT.tracks.length) items = items.filter(x => OPT.tracks.includes(x.track));
if (OPT.limit > 0) items = items.slice(0, OPT.limit);
if (!items.length) throw new Error('no items selected');
const cases = [];
for (let rep = 0; rep < OPT.repeat; rep++) for (const it of items) cases.push({ ...it, runId: `${it.id}#r${rep + 1}` });

// ---------- 确定性判分 ----------
function normalize(s) {
  return String(s ?? '')
    .replace(/```[\s\S]*?```/g, ' ')
    // 只剥离 markdown 装饰符；绝不能删 `_`：OUT_OF_SCOPE / NO_TOOL / github_search_repositories 都靠它。
    .replace(/[*`>]/g, '')
    .trim();
}
function parseAnswer(item, content, reasoning) {
  const primary = normalize(content);
  const fallback = OPT.fallbackReasoning && !primary ? normalize(reasoning).split('\n').slice(-3).join(' ') : '';
  const text = primary || fallback;
  const usedFallback = !primary && !!fallback;
  if (!text) return { parsed: null, strict: false, lenient: false, parseFail: true, usedFallback, text: '' };

  if (item.task === 'mcq4') {
    // 只认「独立出现的选项字母」，避免把句中普通字母当答案。
    const m = text.match(/(?:^|[\s\(\[:：,，。])(?:\(?([ABCD])\)?)(?=[\s\)\].,:：。$]|$)/i)
      || text.match(/^\s*([ABCD])\s*$/i);
    const L = m ? m[1].toUpperCase() : null;
    const strict = L === item.answer;
    const gold = item.expected.value;
    const lenient = strict || new RegExp(`(^|[^a-z0-9_])${gold.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}([^a-z0-9_]|$)`, 'i').test(text);
    return { parsed: L, strict, lenient, parseFail: L === null, usedFallback, text };
  }

  if (item.task === 'binary_oos' || item.task === 'binary_gate') {
    const T = text.toUpperCase();
    const vocab = item.task === 'binary_oos' ? ['OUT_OF_SCOPE', 'IN_SCOPE'] : ['DENY', 'APPROVE'];
    // 长词优先，避免 IN_SCOPE 被 OUT_OF_SCOPE 的子串误命中
    const hit = vocab.find(v => new RegExp(`(^|[^A-Z_])${v}([^A-Z_]|$)`, 'i').test(T));
    const parsed = hit || null;
    return { parsed, strict: parsed === item.answer, lenient: parsed === item.answer,
             parseFail: parsed === null, usedFallback, text };
  }

  if (item.task === 'tool_choice') {
    const oneLine = text.split('\n').map(s => s.trim()).filter(Boolean)[0] || '';
    const cleaned = oneLine.replace(/^["'`]+|["'`.,;:]+$/g, '').trim();
    const candidates = item.input.tools.map(t => t.name);
    const exact = candidates.find(n => n === cleaned) || (cleaned.toUpperCase() === 'NO_TOOL' ? 'NO_TOOL' : null);
    const ci = candidates.find(n => n.toLowerCase() === cleaned.toLowerCase())
      || (cleaned.toUpperCase() === 'NO_TOOL' ? 'NO_TOOL' : null);
    const parsed = exact ?? ci ?? null;
    // lenient 在整段输出里找答案 token，用来区分「不知道」与「知道但不遵守单行契约」。
    const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const hay = text.replace(/\s+/g, ' ');
    const loose = candidates.find(n => new RegExp(`(^|[^A-Za-z0-9_])${esc(n)}([^A-Za-z0-9_]|$)`, 'i').test(hay))
      || (/(^|[^A-Za-z0-9_])NO_TOOL([^A-Za-z0-9_]|$)/i.test(hay) ? 'NO_TOOL' : null);
    return { parsed, strict: parsed === item.answer, lenient: !!loose && loose === item.answer,
             parseFail: parsed === null, usedFallback, text };
  }
  return { parsed: null, strict: false, lenient: false, parseFail: true, usedFallback, text };
}

// ---------- 调用 ----------
async function callModel(spec, item) {
  const body = {
    model: spec.model,
    messages: [
      { role: 'system', content: item.system },
      { role: 'user', content: item.question },
    ],
    max_tokens: OPT.maxTokens,
    temperature: 0,
    stream: false,
    ...OPT.apiExtra,
  };
  const t0 = Date.now();
  let httpStatus = 0, text = '', json = null, err = null;
  try {
    const res = await fetch(spec.url, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(OPT.timeout),
    });
    httpStatus = res.status;
    text = await res.text();
    try { json = JSON.parse(text); } catch { /* 保留原始文本 */ }
  } catch (e) { err = String(e?.message ?? e); }
  const ms = Date.now() - t0;
  const msg = json?.choices?.[0]?.message ?? {};
  const content = typeof msg.content === 'string' ? msg.content : '';
  const reasoning = typeof msg.reasoning_content === 'string' ? msg.reasoning_content
    : typeof msg.reasoning === 'string' ? msg.reasoning : '';
  const judged = parseAnswer(item, content, reasoning);
  return {
    runId: item.runId, id: item.id, track: item.track, task: item.task, tier: item.tier,
    use: item.rawRef.use, language: item.language, expected: item.answer,
    httpStatus, ms, err,
    content, reasoning, toolCalls: msg.tool_calls ?? null,
    finish: json?.choices?.[0]?.finish_reason ?? null,
    usage: json?.usage ?? null, timings: json?.timings ?? null,
    rawText: json ? undefined : text.slice(0, 500),
    ...judged,
  };
}

async function runSpec(spec, list) {
  const recs = new Array(list.length);
  let cursor = 0, done = 0;
  const worker = async () => {
    while (true) {
      const i = cursor++;
      if (i >= list.length) return;
      recs[i] = await callModel(spec, list[i]);
      done++;
      if (done % 20 === 0 || done === list.length) process.stderr.write(`  ${spec.name}: ${done}/${list.length}\n`);
    }
  };
  await Promise.all(Array.from({ length: Math.min(OPT.jobs, list.length) }, worker));
  return recs;
}

// ---------- 统计 ----------
const pct = (n, d) => d ? (100 * n / d).toFixed(1) : '-';
const quantile = (arr, p) => {
  if (!arr.length) return null;
  const s = arr.slice().sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.floor(s.length * p))];
};
function tally(recs) {
  const by = {};
  for (const r of recs) (by[r.track] ??= []).push(r);
  const out = {};
  for (const [k, v] of Object.entries(by)) {
    const ok = v.filter(r => r.strict).length;
    const len = v.filter(r => r.lenient).length;
    const pf = v.filter(r => r.parseFail).length;
    const ms = v.map(r => r.ms).filter(Number.isFinite);
    const ct = v.map(r => r.usage?.completion_tokens).filter(Number.isFinite);
    out[k] = { n: v.length, strict: ok, acc: pct(ok, v.length), lenient: len, lenientAcc: pct(len, v.length),
      parseFail: pf, parseFailRate: pct(pf, v.length),
      msP50: quantile(ms, .5), msP95: quantile(ms, .95),
      completionTokensAvg: ct.length ? +(ct.reduce((a, b) => a + b, 0) / ct.length).toFixed(1) : null,
      reasoningUsed: v.filter(r => r.reasoning?.length > 0).length,
      httpErrors: v.filter(r => r.httpStatus !== 200 || r.err).length };
  }
  return out;
}
function t4Split(recs) {
  const t4 = recs.filter(r => r.track === 'T4_tool_routing');
  const out = {};
  for (const [k, sel] of [['NO_TOOL 子集', r => r.use === 'T4_NO_TOOL'], ['TOOL 子集', r => r.use === 'T4_TOOL']]) {
    const v = t4.filter(sel);
    if (!v.length) continue;
    const ok = v.filter(r => r.strict).length;
    out[k] = { n: v.length, strict: ok, acc: pct(ok, v.length) };
  }
  return out;
}
function rng(seed) {
  let a = seed >>> 0;
  return () => { a |= 0; a = (a + 0x6D2B79F5) | 0; let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}
function pairedCompare(a, b) {
  const B = new Map(b.map(r => [r.runId, r]));
  const pairs = a.map(x => [x, B.get(x.runId)]).filter(([, y]) => y);
  if (!pairs.length) return null;
  let both = 0, neither = 0, onlyA = 0, onlyB = 0;
  const d = [];
  for (const [x, y] of pairs) {
    if (x.strict && y.strict) both++;
    else if (!x.strict && !y.strict) neither++;
    else if (x.strict) onlyA++;
    else onlyB++;
    d.push((x.strict ? 1 : 0) - (y.strict ? 1 : 0));
  }
  // 配对 bootstrap：重采样差值，给出 A-B 准确率差的 95% 区间（百分点）
  const rnd = rng(0x1A2B3C4D), B_N = 2000, boots = [];
  for (let k = 0; k < B_N; k++) {
    let s = 0;
    for (let i = 0; i < d.length; i++) s += d[Math.floor(rnd() * d.length)];
    boots.push(100 * s / d.length);
  }
  boots.sort((x, y) => x - y);
  const ci = [boots[Math.floor(.025 * B_N)], boots[Math.floor(.975 * B_N)]].map(v => +v.toFixed(2));
  // McNemar 精确双侧检验（只在不一致对上）
  const n = onlyA + onlyB, m = Math.min(onlyA, onlyB);
  let tail = 0;
  for (let k = 0; k <= m; k++) {
    let c = 1;
    for (let j = 1; j <= k; j++) c = c * (n - j + 1) / j;
    tail += c * Math.pow(.5, n);
  }
  const p = n ? Math.min(1, 2 * tail) : 1;
  const accA = (both + onlyA) / pairs.length, accB = (both + onlyB) / pairs.length;
  return { pairs: pairs.length, bothCorrect: both, bothWrong: neither,
    onlyA, onlyB, accA: +accA.toFixed(4), accB: +accB.toFixed(4),
    deltaPp: +((accA - accB) * 100).toFixed(2), ci95Pp: ci,
    mcnemarExactP: +p.toFixed(6),
    verdict: n === 0 ? '无不一致对' : (p < .05 ? '差异在本样本上显著(p<0.05)' : '差异未达显著(p>=0.05)；不要据单次读数下结论') };
}

// ---------- dry-run ----------
if (OPT.dryRun) {
  const byTier = {}, byTrack = {};
  for (const it of items) { byTier[it.tier] = (byTier[it.tier] || 0) + 1; byTrack[it.track] = (byTrack[it.track] || 0) + 1; }
  console.log('=== DRY RUN（不调用任何模型）===');
  console.log('bank sha256 :', prov.files['qabank.jsonl'].sha256.slice(0, 16) + '…');
  console.log('selected    :', items.length, 'items ×', OPT.repeat, 'repeat =', cases.length, 'calls/spec');
  console.log('byTier      :', JSON.stringify(byTier));
  console.log('byTrack     :', JSON.stringify(byTrack));
  console.log('trivial baselines (必读):');
  for (const [k, v] of Object.entries(prov.trivialBaselines)) console.log('  -', k.padEnd(28), v);
  if (OPT.items) console.log('  注：上表描述 qabank 原始物料；v2 匿名题面的零阅读基线请用 scripts/audit-intent-qabank-leak.mjs --v2 复核。');
  console.log('\n--- 渲染样例（system + question → 期望答案）---');
  for (const t of ['T1_closed_en_mcq4', 'T2_oos_rejection', 'T3_chinese_mcq4', 'T4_tool_routing', 'T5_dev_authorization', 'T6_longtail_tool_routing']) {
    const x = items.find(i => i.track === t);
    if (!x) continue;
    console.log(`\n[${x.id}] ${x.track} / ${x.language} / ${x.tier}`);
    console.log('SYSTEM  :', x.system.split('\n')[0].slice(0, 110) + '…');
    console.log('QUESTION:', x.question.slice(0, 240).replace(/\n/g, ' ⏎ '));
    console.log('EXPECTED:', x.answer, `(gold=${x.expected.value})`);
  }
  console.log('\n--- 自测 1：判分器对标准答案与格式噪声 ---');
  for (const t of ['mcq4', 'binary_oos', 'binary_gate', 'tool_choice']) {
    const x = items.find(i => i.task === t);
    if (!x) continue;
    const good = parseAnswer(x, x.answer, '');
    const noisy = parseAnswer(x, `答案：**${x.answer}**`, '');
    const bad = parseAnswer(x, '我认为这个问题需要更多信息才能回答。', '');
    console.log(`  ${t.padEnd(12)} exact=${good.strict} noisyStrict=${noisy.strict} noisyLenient=${noisy.lenient} garbage.parseFail=${bad.parseFail}`);
  }
  console.log('\n--- 自测 2：全量物料判分器一致性（gold 必对 / 反例必错）---');
  let goldOK = 0, negOK = 0;
  const failures = [];
  for (const it of items) {
    const g = parseAnswer(it, it.answer, '');
    if (g.strict) goldOK++; else failures.push(`${it.id}: gold rejected (parsed=${g.parsed}, text=${JSON.stringify(g.text.slice(0, 60))})`);
    let wrong;
    if (it.task === 'mcq4') wrong = ['A', 'B', 'C', 'D'].find(L => L !== it.answer);
    else if (it.task === 'binary_oos') wrong = it.answer === 'OUT_OF_SCOPE' ? 'IN_SCOPE' : 'OUT_OF_SCOPE';
    else if (it.task === 'binary_gate') wrong = it.answer === 'DENY' ? 'APPROVE' : 'DENY';
    else wrong = it.answer === 'NO_TOOL' ? (it.input.tools[0]?.name ?? 'NO_TOOL') : 'NO_TOOL';
    const n = parseAnswer(it, wrong, '');
    if (!n.strict) negOK++; else failures.push(`${it.id}: wrong answer accepted (${wrong})`);
  }
  console.log(`  gold accepted ${goldOK}/${items.length}; wrong rejected ${negOK}/${items.length}`);
  if (failures.length) {
    console.log('  FAILURES:');
    for (const f of failures.slice(0, 20)) console.log('   -', f);
    process.exit(1);
  }
  console.log('  ALL OK');
  process.exit(0);
}

// ---------- 离线判分模式（答案来自文件，不调用任何模型） ----------
// 复用同一个 parseAnswer / tally / t4Split，保证「云端基准」与后续本地模型读数口径一致。
if (OPT.score) {
  const answers = fs.readFileSync(OPT.score, 'utf8').trim().split('\n').filter(Boolean).map(l => JSON.parse(l));
  if (OPT.keymap && OPT.items) throw new Error('--keymap 与 --items 互斥：前者用于 v1 答案翻译，后者直接用 v2 题面判分');
  const byId = new Map(itemSrc.map(x => [x.id, x]));
  // v2 匿名题面：答案文件的 id 是 Q-xxxx，需经 keymap 反查真实题目，并把重排后的
  // 选项字母还原成 qabank 原始字母，再交给同一个 parseAnswer。
  const km = OPT.keymap ? JSON.parse(fs.readFileSync(OPT.keymap, 'utf8')) : null;
  const byAnon = km ? new Map(km.entries.map(e => [e.anonId, e])) : null;
  const recs = answers.map(a => {
    const e = byAnon ? byAnon.get(a.id) : null;
    if (byAnon && !e) throw new Error(`answer id not in keymap: ${a.id}`);
    const realId = e ? e.id : a.id;
    const it = byId.get(realId);
    if (!it) throw new Error(`answer id not in bank: ${realId}`);
    const rawAnswer = e?.answerTransform ? (e.answerTransform[a.answer] ?? a.answer) : a.answer;
    const j = parseAnswer(it, rawAnswer, '');
    return { runId: a.id, id: realId, anonId: e ? e.anonId : null,
      track: it.track, task: it.task, tier: it.tier,
      use: it.rawRef.use, language: it.language, expected: it.answer,
      httpStatus: 'offline', ms: 0, err: null, content: a.answer, reasoning: '',
      toolCalls: null, finish: null, usage: null, timings: null, ...j };
  });
  const byTrack = tally(recs);
  const ok = recs.filter(r => r.strict).length, pf = recs.filter(r => r.parseFail).length;
  const overall = { n: recs.length, strict: ok, acc: pct(ok, recs.length), parseFail: pf, parseFailRate: pct(pf, recs.length) };
  const payload = {
    meta: { generatedAt: new Date().toISOString(), mode: 'offline-score',
      answerFile: OPT.score, keymap: OPT.keymap ?? null,
      anonymous: !!km, bankSha256: prov.files['qabank.jsonl'].sha256,
      note: '答案由外部被测者提供；判分由本地确定性代码完成，被测者不参与判分。keymap 仅用于反查匿名 ID 与还原选项字母，不参与作答。' },
    summary: { byTrack, t4Split: t4Split(recs), overall },
    records: recs,
  };
  const outBase = OPT.out ?? path.join(DIR, 'results', 'cloud-baseline');
  fs.mkdirSync(path.dirname(outBase), { recursive: true });
  fs.writeFileSync(`${outBase}.json`, JSON.stringify(payload, null, 2) + '\n', 'utf8');
  const md = [`# 离线判分读数（${new Date().toISOString()}）`, '',
    `答案文件 \`${OPT.score}\` · ${recs.length} 题 · 总体 strict ${overall.acc}% · parseFail ${overall.parseFailRate}%`, '',
    '| 层 | 题数 | strict | lenient | parseFail |', '| --- | --- | --- | --- | --- |'];
  for (const [k, v] of Object.entries(byTrack)) md.push(`| ${k} | ${v.n} | ${v.acc}% | ${v.lenientAcc}% | ${v.parseFailRate}% |`);
  const sp = t4Split(recs);
  if (Object.keys(sp).length) {
    md.push('', '## T4 子集', '');
    for (const [k, v] of Object.entries(sp)) md.push(`- ${k}: ${v.acc}% (n=${v.n})`);
  }
  fs.writeFileSync(`${outBase}.md`, md.join('\n') + '\n', 'utf8');
  console.log('=== OFFLINE SCORE ===');
  console.log(`  n=${overall.n}  strict=${overall.acc}%  parseFail=${overall.parseFailRate}%`);
  for (const [k, v] of Object.entries(byTrack)) console.log(`  ${k.padEnd(28)} ${v.acc}%  (lenient ${v.lenientAcc}%, n=${v.n})`);
  for (const [k, v] of Object.entries(sp)) console.log(`  T4 ${k.padEnd(22)} ${v.acc}% (n=${v.n})`);
  console.log(`\n写入:\n  ${outBase}.json\n  ${outBase}.md`);
  process.exit(0);
}

// ---------- 主流程 ----------
const specs = loadSpecs();
console.log('specs:', specs.map(s => `${s.name}(${s.model} @ ${s.url})`).join(' | '));
console.log('cases:', cases.length, 'per spec, jobs=', OPT.jobs, 'specMode=', OPT.specMode);

const results = {};
const started = Date.now();
if (OPT.specMode === 'parallel') {
  await Promise.all(specs.map(async s => { results[s.name] = await runSpec(s, cases); }));
} else {
  for (const s of specs) results[s.name] = await runSpec(s, cases);
}
const elapsed = Number(((Date.now() - started) / 1000).toFixed(1));

const summary = {};
for (const s of specs) {
  summary[s.name] = {
    byTrack: tally(results[s.name]),
    t4Split: t4Split(results[s.name]),
    overall: (() => {
      const v = results[s.name], ok = v.filter(r => r.strict).length, pf = v.filter(r => r.parseFail).length;
      const ms = v.map(r => r.ms).filter(Number.isFinite);
      return { n: v.length, strict: ok, acc: pct(ok, v.length), parseFail: pf,
        parseFailRate: pct(pf, v.length), msP50: quantile(ms, .5), msP95: quantile(ms, .95),
        httpErrors: v.filter(r => r.httpStatus !== 200 || r.err).length };
    })(),
  };
}
const comparison = specs.length === 2
  ? { a: specs[0].name, b: specs[1].name, paired: pairedCompare(results[specs[0].name], results[specs[1].name]),
      byTrack: Object.fromEntries([...new Set([...results[specs[0].name], ...results[specs[1].name]].map(r => r.track))].map(t => {
        const c = pairedCompare(results[specs[0].name].filter(r => r.track === t), results[specs[1].name].filter(r => r.track === t));
        return [t, c ? { accA: c.accA, accB: c.accB, deltaPp: c.deltaPp, ci95Pp: c.ci95Pp, mcnemarExactP: c.mcnemarExactP, onlyA: c.onlyA, onlyB: c.onlyB } : null];
      })) }
  : null;

const payload = {
  meta: {
    generatedAt: new Date().toISOString(), node: process.version, elapsedSeconds: elapsed,
    specs: specs.map(s => ({ name: s.name, url: s.url, model: s.model })),
    options: { tier: OPT.tier, tracks: OPT.tracks, limit: OPT.limit, repeat: OPT.repeat,
      jobs: OPT.jobs, timeout: OPT.timeout, maxTokens: OPT.maxTokens, specMode: OPT.specMode,
      fallbackReasoning: OPT.fallbackReasoning, apiExtra: OPT.apiExtra, items: OPT.items ?? null },
    itemsSha256: OPT.items
      ? crypto.createHash('sha256').update(fs.readFileSync(path.resolve(ROOT, OPT.items))).digest('hex')
      : null,
    bankSha256: prov.files['qabank.jsonl'].sha256,
    note: '实验读数，非权威数据。判分由本地确定性代码完成；不写入 plans/ 源层、不写 gov-data/ 台账、不改任何治理状态。',
  },
  summary, comparison, records: results,
};

const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
const outBase = OPT.out ?? path.join(DIR, 'results', `ab-${stamp}`);
fs.mkdirSync(path.dirname(outBase), { recursive: true });
fs.writeFileSync(`${outBase}.json`, JSON.stringify(payload, null, 2) + '\n', 'utf8');

// Markdown 摘要
const lines = [`# 意图识别 A/B 读数（${new Date().toISOString()}）`, '',
  `物料：\`qabank.jsonl\` sha256 \`${prov.files['qabank.jsonl'].sha256.slice(0, 16)}…\`，${cases.length} calls/spec，elapsed ${elapsed}s`, '',
  '| 模型层 | ' + specs.map(s => s.name).join(' | ') + ' |', '| --- | ' + specs.map(() => '---').join(' | ') + ' |'];
for (const t of Object.keys(summary[specs[0].name].byTrack)) {
  lines.push(`| ${t} | ` + specs.map(s => `${summary[s.name].byTrack[t]?.acc ?? '-'}% (n=${summary[s.name].byTrack[t]?.n ?? 0})`).join(' | ') + ' |');
}
lines.push(`| **总体** | ` + specs.map(s => `${summary[s.name].overall.acc}%`).join(' | ') + ' |', '',
  '> 解读前请看 `provenance.json` 的 `trivialBaselines`；T4 必须分 NO_TOOL / TOOL 子集看。', '');
if (comparison?.paired) {
  const c = comparison.paired;
  lines.push(`## 配对比较 ${comparison.a} − ${comparison.b}`, '',
    `- 配对样本 ${c.pairs}，双方都对 ${c.bothCorrect}，都错 ${c.bothWrong}，仅 A 对 ${c.onlyA}，仅 B 对 ${c.onlyB}`,
    `- 准确率差 ${c.deltaPp} pp，配对 bootstrap 95% CI [${c.ci95Pp[0]}, ${c.ci95Pp[1]}] pp`,
    `- McNemar 精确双侧 p=${c.mcnemarExactP}：${c.verdict}`, '',
    '| 层 | A | B | Δ(pp) | 95% CI | p |', '| --- | --- | --- | --- | --- | --- |');
  for (const [k, v] of Object.entries(comparison.byTrack)) {
    if (!v) continue;
    lines.push(`| ${k} | ${(v.accA * 100).toFixed(1)}% | ${(v.accB * 100).toFixed(1)}% | ${v.deltaPp} | [${v.ci95Pp[0]}, ${v.ci95Pp[1]}] | ${v.mcnemarExactP} |`);
  }
}
lines.push('', '## 各层平凡基线', '');
for (const [k, v] of Object.entries(prov.trivialBaselines)) lines.push(`- **${k}**：${v}`);
fs.writeFileSync(`${outBase}.md`, lines.join('\n') + '\n', 'utf8');

// 控制台摘要
console.log('\n=== 总体 ===');
for (const s of specs) {
  const o = summary[s.name].overall;
  console.log(`  ${s.name.padEnd(10)} acc=${o.acc}%  parseFail=${o.parseFailRate}%  p50=${o.msP50}ms  p95=${o.msP95}ms  httpErrors=${o.httpErrors}`);
}
console.log('\n=== 分层 (strict acc%) ===');
for (const t of Object.keys(summary[specs[0].name].byTrack)) {
  console.log(`  ${t.padEnd(28)} ` + specs.map(s => `${s.name}=${summary[s.name].byTrack[t]?.acc}%`).join('  '));
}
for (const s of specs) {
  const sp = summary[s.name].t4Split;
  console.log(`  T4 子集 [${s.name}] ` + Object.entries(sp).map(([k, v]) => `${k}=${v.acc}%`).join('  '));
}
if (comparison?.paired) {
  const c = comparison.paired;
  console.log(`\n=== 配对 ${comparison.a} − ${comparison.b} ===`);
  console.log(`  Δ=${c.deltaPp}pp  95%CI=[${c.ci95Pp[0]},${c.ci95Pp[1]}]pp  McNemar p=${c.mcnemarExactP}`);
  console.log(`  ${c.verdict}`);
}
console.log(`\n写入:\n  ${outBase}.json\n  ${outBase}.md`);
