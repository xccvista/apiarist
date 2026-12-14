// 探测内网 Strata 0.1.58 / Qwen3.8-Flash-Next-UD-IQ4_XS 的 function calling 真实契约。
//
// 用法：node scripts/probe-strata-function-calling.mjs [base_url]
// 产物：docs/research/probes/2026-11-10-strata-function-calling/{PROBE.md,raw/*.json}
//
// 说明：只发 chat 请求，不执行任何工具；服务端是共享部署（4 slots），
//       探测用 reasoning_effort=low 缩短思考、并把每个场景超时设为 90s。
//       Node fetch 不走 shell 的 http_proxy 环境变量，直连内网地址。

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const baseUrl = (process.argv.slice(2).find((a) => !a.startsWith('--')) || 'http://localhost:8000/v1').replace(/\/$/, '');
const rootUrl = baseUrl.replace(/\/v1$/, '');
const outDir = path.join(root, 'docs', 'research', 'probes', '2026-11-10-strata-function-calling');
const rawDir = path.join(outDir, 'raw');
fs.mkdirSync(rawDir, { recursive: true });
// 模型名：2026-12 起该端点由 radiance 网关改挂 qwen3.8-27b / qwen4-35b-a3b-iq8r，
// 原硬编码 'radiance' 已失效；默认打 qwen3.8-27b（strata 档目标模型，见 ADR 0008）。
const MODEL = process.env.PROBE_MODEL || 'qwen3.8-27b';
// --quick：只跑「模板渲染期就能判定」的契约场景（历史回灌参数形态、effort 白名单、
// 模板异常对照组），超时 25s，避开共享部署满载时的推理排队。
const QUICK = process.argv.includes('--quick');
// --retest：只跑 ADR 0008 §5 待办的复测清单（真实工具调用 / 并行归属 / effort 实码 /
// 流式分片），产物写 PROBE-RETEST.md，不覆盖历史 PROBE*.md。
const RETEST = process.argv.includes('--retest');
const TIMEOUT = QUICK ? 25000 : RETEST ? 150000 : 90000;
const RETEST_SCENES = new Set([
  'S1 流式 · tools + tool_choice=auto（apiarist 当前请求形状）',
  'S8 并行两个工具调用 + 两条 tool 结果回灌',
  'S11 并行结果回灌 · 带 [工具 名 的结果] 前缀（apiarist strata 档实际形态）',
  'S12 并行结果回灌 · 无前缀对照组（验证前缀缓解的必要性）',
  'S6 reasoning_effort=off（apiarist /effort 允许值）',
  'S13 reasoning_effort=xhigh（apiarist strata 档默认值）',
]);
const QUICK_SCENES = new Set([
  'S0 服务端自述（/props 关键字段）',
  'S3 回灌 assistant.tool_calls（arguments 为 JSON 字符串，OpenAI 标准形态）',
  'S4 回灌 assistant.tool_calls（arguments 为对象，模板要求的形态）',
  'S6 reasoning_effort=off（apiarist /effort 允许值）',
  'S10 模板异常对照组（system 不在开头）',
]);

const lines = [];
function log(s = '') { console.log(s); lines.push(s); }
function save(name, v) {
  fs.writeFileSync(path.join(rawDir, name), typeof v === 'string' ? v : JSON.stringify(v, null, 2));
}

const TOOLS = [
  { type: 'function', function: {
    name: 'get_weather',
    description: '查询指定城市的当前天气。',
    parameters: { type: 'object', properties: { city: { type: 'string', description: '城市名' } }, required: ['city'] },
  } },
  { type: 'function', function: {
    name: 'read_file',
    description: '读取文本文件内容。',
    parameters: { type: 'object', properties: { path: { type: 'string', description: '文件路径' } }, required: ['path'] },
  } },
];
const SYS = '你是一个可以使用工具的助手。';
const USER = '北京天气怎么样？必须调用 get_weather 工具，不要编造。';
const MSGS = [{ role: 'system', content: SYS }, { role: 'user', content: USER }];

// S2 实测到的真实 tool_call（arguments 是 OpenAI 形态的 JSON 字符串）
const REAL_CALL = {
  id: 'call_6e0eced0e11247f1b8cdaad5', type: 'function',
  function: { name: 'get_weather', arguments: '{"city":"\\u5317\\u4eac"}' },
};

async function call(suffix, body, extra = {}) {
  const t0 = Date.now();
  try {
    const res = await fetch(baseUrl + suffix, {
      method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body), signal: AbortSignal.timeout(Math.min(extra.timeout || TIMEOUT, TIMEOUT)),
    });
    const text = await res.text();
    return { status: res.status, text, ms: Date.now() - t0 };
  } catch (e) {
    return { status: 0, text: 'ERROR: ' + String(e), ms: Date.now() - t0 };
  }
}
const base = (extra) => ({
  model: MODEL, stream: false, max_tokens: 512, temperature: 0.2,
  reasoning_effort: 'low', ...extra,
});

function msgOf(r) {
  try { return JSON.parse(r.text).choices?.[0]?.message || {}; } catch { return {}; }
}
function brief(r) {
  const m = msgOf(r);
  return `HTTP ${r.status} (${r.ms}ms) · content=${JSON.stringify((m.content || '').slice(0, 300))} · tool_calls=${JSON.stringify(m.tool_calls ?? null)} · err=${r.status >= 400 ? JSON.stringify(r.text.slice(0, 400)) : '-'}`;
}
function parseSse(text) {
  const evs = [];
  for (const block of text.split(/\r?\n\r?\n/)) {
    for (const line of block.split(/\r?\n/)) {
      const p = line.trim();
      if (!p.startsWith('data:')) continue;
      const payload = p.slice(5).trim();
      if (!payload || payload === '[DONE]') continue;
      try { evs.push(JSON.parse(payload)); } catch { evs.push({ unparsed: payload.slice(0, 200) }); }
    }
  }
  return evs;
}
function streamBrief(r) {
  const evs = parseSse(r.text);
  let content = '', reasoning = '', finish = null;
  const tcs = [], deltaKeys = new Set(), otherTopKeys = new Set();
  for (const e of evs) {
    for (const k of Object.keys(e)) otherTopKeys.add(k);
    const c = e.choices?.[0] || {}, d = c.delta || {};
    for (const k of Object.keys(d)) deltaKeys.add(k);
    if (typeof d.content === 'string') content += d.content;
    if (typeof d.reasoning_content === 'string') reasoning += d.reasoning_content;
    if (d.tool_calls) for (const t of d.tool_calls) tcs.push(t);
    if (c.finish_reason) finish = c.finish_reason;
  }
  return [
    `HTTP ${r.status} (${r.ms}ms) · SSE 事件 ${evs.length} 个 · finish_reason=${JSON.stringify(finish)}`,
    `  delta 键=${JSON.stringify([...deltaKeys])}`,
    `  合并 content=${JSON.stringify(content.slice(0, 400))}`,
    `  合并 reasoning_content=${JSON.stringify(reasoning.slice(0, 300))}`,
    `  tool_calls 分片 ${tcs.length} 个 → ${JSON.stringify(tcs).slice(0, 1400)}`,
  ].join('\n');
}

const results = [];
async function scenario(name, fn) {
  console.log(`\n--- ${name} ---`);
  if (QUICK && !QUICK_SCENES.has(name)) {
    console.log('(quick 模式跳过：需要完整推理)');
    return;
  }
  if (RETEST && !RETEST_SCENES.has(name)) {
    console.log('(retest 模式跳过：不在复测清单)');
    return;
  }
  const detail = await fn();
  results.push({ name, detail });
  log(`\n### ${name}\n\n${detail}`);
}

log(`# Strata / Qwen3.8-Flash-Next 函数调用契约实机探测`);
log(`\n- 时间：${new Date().toISOString()}`);
log(`- 端点：\`${baseUrl}\` · 模型：\`${MODEL}\`（PROBE_MODEL 可覆盖）`);
log(`- 模式：${QUICK ? '**quick**（仅模板渲染期可判定的契约场景）' : '完整'}；单场景超时 ${TIMEOUT / 1000}s。`);
log(`- 说明：共享部署 4 slots 且常有其他长请求占满，探测用 \`reasoning_effort=low\` 缩短思考；`);
log(`  超时且服务端 \`output_tokens=0 / first_engine_token=null\` 属**排队未准入**，不得据此判定契约不兼容。`);
log(`- 边界：只发 chat 请求，工具不执行；结论是「服务端请求/响应契约」，不是工具执行结果。`);

await scenario('S0 服务端自述（/props 关键字段）', async () => {
  // 多模型网关必须带 model 参数，否则 400（与 apiarist.toml context_window 注释同源）。
  const p = await (await fetch(rootUrl + `/props?model=${encodeURIComponent(MODEL)}`, { signal: AbortSignal.timeout(20000) })).json();
  save('props.json', p);
  save('chat_template.jinja', p.chat_template || '');
  const t = p.chat_template || '';
  const toolLines = t.split('\n').map((l, i) => `${i + 1}: ${l}`).filter((l) => /tool|function|think|reasoning_effort/i.test(l));
  save('chat_template_tool_lines.txt', toolLines.join('\n'));
  return [
    `- build_info: \`${p.build_info}\``,
    `- model_path: \`${p.model_path}\``,
    `- model_alias: \`${p.model_alias}\` · total_slots: ${p.total_slots} · n_ctx: ${p.default_generation_settings?.n_ctx}`,
    `- chat_template_caps: \`${JSON.stringify(p.chat_template_caps)}\``,
    `- chat_template 长度 ${t.length}；原生工具格式片段：`,
    '```text',
    ...(t.match(/<tool_call>[\s\S]{0,380}/)?.[0] || '').split('\n').slice(0, 8),
    '```',
  ].join('\n');
});

// ------------------------------------------------------ 流式（apiarist 实际用的路径）
await scenario('S1 流式 · tools + tool_choice=auto（apiarist 当前请求形状）', async () => {
  const r = await call('/chat/completions', base({ messages: MSGS, tools: TOOLS, tool_choice: 'auto', stream: true }));
  save('s1-stream-auto.json', { ...r, events: parseSse(r.text) });
  return streamBrief(r) + `\n  SSE 原文前 900 字：\`${r.text.slice(0, 900)}\``;
});

await scenario('S2 流式 · tools 但不传 tool_choice', async () => {
  const r = await call('/chat/completions', base({ messages: MSGS, tools: TOOLS, stream: true }));
  save('s2-stream-no-choice.json', { ...r, events: parseSse(r.text) });
  return streamBrief(r);
});

// ------------------------------------------------------ 历史回灌（多轮能不能跑起来）
const followup = (callObj, toolContent) => [
  ...MSGS,
  { role: 'assistant', content: '', tool_calls: [callObj] },
  { role: 'tool', tool_call_id: callObj.id, name: callObj.function.name, content: toolContent },
  { role: 'user', content: '根据工具结果，用一句话回答天气。' },
];

await scenario('S3 回灌 assistant.tool_calls（arguments 为 JSON 字符串，OpenAI 标准形态）', async () => {
  const body = base({ messages: followup(REAL_CALL, '{"city":"北京","temperature":21,"condition":"晴"}'), tools: TOOLS, tool_choice: 'auto' });
  const r = await call('/chat/completions', body);
  save('s3-followup-args-string.json', { request: body, ...r });
  return brief(r) + `\n  请求中的 tool_calls：\`${JSON.stringify(REAL_CALL)}\``;
});

await scenario('S4 回灌 assistant.tool_calls（arguments 为对象，模板要求的形态）', async () => {
  const obj = { id: REAL_CALL.id, type: 'function', function: { name: 'get_weather', arguments: { city: '北京' } } };
  const body = base({ messages: followup(obj, '{"city":"北京","temperature":21,"condition":"晴"}'), tools: TOOLS, tool_choice: 'auto' });
  const r = await call('/chat/completions', body);
  save('s4-followup-args-object.json', { request: body, ...r });
  return brief(r);
});

await scenario('S5 回灌 assistant 带 reasoning_content（preserve_thinking 能力）', async () => {
  const msgs = followup(REAL_CALL, '{"temperature":21}');
  msgs[2].reasoning_content = '用户要求查询北京天气，应调用 get_weather。';
  const body = base({ messages: msgs, tools: TOOLS, tool_choice: 'auto' });
  const r = await call('/chat/completions', body);
  save('s5-followup-reasoning.json', { request: body, ...r });
  return brief(r);
});

// ------------------------------------------------------ 思考强度的取值边界
await scenario('S6 reasoning_effort=off（apiarist /effort 允许值）', async () => {
  const body = base({ messages: [{ role: 'user', content: '只回复 OK' }], tools: TOOLS, tool_choice: 'auto', reasoning_effort: 'off', max_tokens: 64 });
  const r = await call('/chat/completions', body, { timeout: 45000 });
  save('s6-effort-off.json', { request: body, ...r });
  return brief(r) + `\n  原始响应：\`${r.text.slice(0, 600)}\``;
});

await scenario('S7 关闭思考的三种写法（enable_thinking / chat_template_kwargs / effort=low）', async () => {
  const cases = [
    ['top-enable-thinking', { enable_thinking: false }],
    ['chat-template-kwargs', { chat_template_kwargs: { enable_thinking: false } }],
    ['effort-low-baseline', { reasoning_effort: 'low' }],
  ];
  const out = [];
  for (const [name, extra] of cases) {
    const body = base({ messages: [{ role: 'user', content: '只回复 OK 两个字' }], max_tokens: 96, ...extra });
    const r = await call('/chat/completions', body, { timeout: 60000 });
    const m = msgOf(r);
    save(`s7-${name}.json`, { request: body, ...r });
    out.push(`- ${name}: HTTP ${r.status} · reasoning_content=${JSON.stringify((m.reasoning_content || '').slice(0, 120))} · content=${JSON.stringify((m.content || '').slice(0, 80))}`);
  }
  return out.join('\n');
});

// ------------------------------------------------------ 并行调用与结果对应
await scenario('S8 并行两个工具调用 + 两条 tool 结果回灌', async () => {
  const calls = [
    { ...REAL_CALL, id: 'call_parallel_0' },
    { id: 'call_parallel_1', type: 'function', function: { name: 'read_file', arguments: '{"path":"a.txt"}' } },
  ];
  const msgs = [
    ...MSGS,
    { role: 'assistant', content: '', tool_calls: calls },
    { role: 'tool', tool_call_id: 'call_parallel_0', name: 'get_weather', content: '{"temperature":21}' },
    { role: 'tool', tool_call_id: 'call_parallel_1', name: 'read_file', content: '文件第一行' },
    { role: 'user', content: '把两个工具结果各用一句话复述。' },
  ];
  const body = base({ messages: msgs, tools: TOOLS, tool_choice: 'auto' });
  const r = await call('/chat/completions', body);
  save('s8-parallel.json', { request: body, ...r });
  return brief(r);
});

// S11/S12：并行结果归属的「缓解形态 vs 对照形态」。apiarist strata 档 shape_messages
// 对连续 ≥2 条 tool 结果加 `[工具 <name> 的结果]` 前缀（tool_profile/mod.rs），
// S11 复刻该实际发送形态；S12 去掉前缀作对照，验证前缀缓解是否必要、是否有效。
// 两个工具的结果刻意做到可判别（温度/晴天 vs 苹果），归属错误一眼可辨。
const PARALLEL_CALLS = [
  { ...REAL_CALL, id: 'call_parallel_0' },
  { id: 'call_parallel_1', type: 'function', function: { name: 'read_file', arguments: '{"path":"a.txt"}' } },
];
const PARALLEL_RESULTS = [
  { role: 'tool', tool_call_id: 'call_parallel_0', name: 'get_weather', content: '{"temperature":21,"condition":"晴"}' },
  { role: 'tool', tool_call_id: 'call_parallel_1', name: 'read_file', content: '文件第一行：苹果' },
];
function parallelBody(prefix) {
  const results = PARALLEL_RESULTS.map((r) =>
    prefix ? { ...r, content: `[工具 ${r.name} 的结果]\n${r.content}` } : r,
  );
  return base({
    messages: [
      ...MSGS,
      { role: 'assistant', content: '', tool_calls: PARALLEL_CALLS },
      ...results,
      { role: 'user', content: '分别复述两个工具的结果，并说明各自来自哪个工具。' },
    ],
    tools: TOOLS, tool_choice: 'auto',
  });
}

await scenario('S11 并行结果回灌 · 带 [工具 名 的结果] 前缀（apiarist strata 档实际形态）', async () => {
  const body = parallelBody(true);
  const r = await call('/chat/completions', body);
  save('s11-parallel-prefixed.json', { request: body, ...r });
  return brief(r);
});

await scenario('S12 并行结果回灌 · 无前缀对照组（验证前缀缓解的必要性）', async () => {
  const body = parallelBody(false);
  const r = await call('/chat/completions', body);
  save('s12-parallel-raw.json', { request: body, ...r });
  return brief(r);
});

await scenario('S13 reasoning_effort=xhigh（apiarist strata 档默认值）', async () => {
  // radiance 2.6.0 模板白名单 ('xhigh','medium','low')：xhigh 应 200；
  // 与 S6（off）对照，补齐 effort 取值的实机响应码。
  const body = base({ messages: [{ role: 'user', content: '只回复 OK' }], tools: TOOLS, tool_choice: 'auto', reasoning_effort: 'xhigh' });
  const r = await call('/chat/completions', body);
  save('s13-effort-xhigh.json', { request: body, ...r });
  return brief(r) + `\n  原始响应：\`${r.text.slice(0, 600)}\``;
});

await scenario('S9 未知字段容忍度（parallel_tool_calls / strict / tool_choice=none）', async () => {
  const out = [];
  for (const [name, extra] of [
    ['parallel+strict', { tools: [{ ...TOOLS[0], function: { ...TOOLS[0].function, strict: true } }], tool_choice: 'auto', parallel_tool_calls: false }],
    ['tool-choice-none', { tools: TOOLS, tool_choice: 'none' }],
    ['empty-tools', { tools: [], tool_choice: 'auto' }],
  ]) {
    const body = base({ messages: [{ role: 'user', content: '只回复 OK' }], max_tokens: 64, ...extra });
    const r = await call('/chat/completions', body, { timeout: 60000 });
    save(`s9-${name}.json`, { request: body, ...r });
    out.push(`- ${name}: ${brief(r)}`);
  }
  return out.join('\n');
});

await scenario('S10 模板异常对照组（system 不在开头）', async () => {
  // 模板 109-110 行：中间出现 system/developer 角色会立刻 raise_exception。
  // 用它确认「模板渲染期异常」是否不占推理槽位、能立即返回，从而验证 S3/S4/S6 的可判定性。
  const body = base({
    messages: [
      { role: 'user', content: 'hi' },
      { role: 'system', content: 'late system' },
    ],
    max_tokens: 16,
  });
  const r = await call('/chat/completions', body);
  save('s10-template-error-control.json', { request: body, ...r });
  return brief(r) + `\n  原始响应：\`${r.text.slice(0, 500)}\``;
});

log(`\n## 汇总${QUICK ? '（quick 模式：仅模板契约场景）' : ''}\n`);
log(`| # | 场景 | HTTP |`);
log(`|---|---|---|`);
for (const [i, r] of results.entries()) {
  const codes = [...String(r.detail).matchAll(/HTTP (\d+)/g)].map((m) => m[1]);
  log(`| ${i + 1} | ${r.name} | ${[...new Set(codes)].join(',') || '-'} |`);
}
const outFile = QUICK ? 'PROBE-QUICK.md' : RETEST ? 'PROBE-RETEST.md' : 'PROBE.md';
fs.writeFileSync(path.join(outDir, outFile), lines.join('\n') + '\n');
console.log(`\n证据已写入 ${outDir}`);
