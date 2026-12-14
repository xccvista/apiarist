#!/usr/bin/env node
// 「工具调用契约档位」端到端验证（自包含，只用 Node 标准库）。
//
// 背景：内网 Strata 0.1.58 / Qwen3.8-Flash-Next 的 chat template 对消息序列有
// 额外硬约束（思考强度白名单、preserve_reasoning、并行结果合并）。本脚本用 mock
// 服务复刻该契约，跑真实内核 + WS 协议，验证 apiarist 的请求体整形是否按档位生效，
// 以及通用档是否保持零改动。
//
// 用法：node scripts/verify-tool-profile.mjs
// 产物：docs/research/probes/2026-11-10-strata-function-calling/VERIFY.md

import http from 'node:http';
import net from 'node:net';
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const stamp = new Date().toISOString().replace(/[:.]/g, '-');
const base = path.join(root, 'tmp', `verify-profile-${stamp}`);
const probeDoc = path.join(root, 'docs', 'research', 'probes', '2026-11-10-strata-function-calling');
fs.mkdirSync(probeDoc, { recursive: true });
fs.mkdirSync(base, { recursive: true });

const checks = [];
const notes = [];
const requests = [];   // 每次 /v1/chat/completions 的完整请求体
const kernelLogs = [];
let propsMode = 'strata';  // strata | missing
let callSeq = 0;

function check(name, ok, detail = '') {
  checks.push({ name, ok: !!ok, detail });
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ` —— ${detail}` : ''}`);
}

const PROPS = {
  build_info: 'Strata 0.1.58',
  model_alias: 'radiance',
  model_path: '/models/unsloth-UD-IQ4_XS-v31/Qwen3.8-Flash-Next-UD-IQ4_XS-00001-of-00004.gguf',
  total_slots: 4,
  chat_template_caps: {
    supports_tools: true, supports_tool_calls: true, supports_system_role: true,
    supports_parallel_tool_calls: true, supports_preserve_reasoning: true,
  },
  default_generation_settings: { n_ctx: 262144 },
};

// ---------------------------------------------------------------------------
// mock 模型服务：/props 自述 + OpenAI 兼容 chat/completions
// ---------------------------------------------------------------------------
function writeSse(res, events, { crlf = false } = {}) {
  const sep = crlf ? '\r\n\r\n' : '\n\n';
  for (const ev of events) res.write(`data: ${JSON.stringify({ choices: [ev] })}${sep}`);
  res.write(`data: [DONE]${sep}`);
  res.end();
}

function plan(script, msgs) {
  const lastUserIdx = msgs.map((m) => m.role).lastIndexOf('user');
  const hasToolResult = msgs.slice(lastUserIdx + 1).some((m) => m.role === 'tool');
  if (hasToolResult) {
    return { events: [{ delta: { content: '工具处理完毕' }, finish_reason: 'stop' }] };
  }
  switch (script) {
    case '并行调用':
      return { events: [{ delta: {
        reasoning_content: '需要同时看目录和环境变量名，可以一次发两个调用。',
        tool_calls: [
          { index: 0, id: `call_${++callSeq}`, type: 'function', function: { name: 'list_dir', arguments: '{"path":"."}' } },
          { index: 1, id: `call_${++callSeq}`, type: 'function', function: { name: 'list_env', arguments: '{}' } },
        ],
      }, finish_reason: 'tool_calls' }] };
    case '分片调用':
      // \r\n\r\n 分隔 + id/name/arguments 分片到达
      return { crlf: true, events: [
        { delta: { tool_calls: [{ index: 0, id: `call_${++callSeq}`, type: 'function', function: { name: 'list_dir' } }] } },
        { delta: { tool_calls: [{ index: 0, function: { arguments: '{"path":' } }] } },
        { delta: { tool_calls: [{ index: 0, function: { arguments: '"."}' } }] } },
        { delta: {}, finish_reason: 'tool_calls' },
      ] };
    case '对象参数':
      // 少数服务端把 arguments 直接给对象而非 JSON 字符串
      return { events: [{ delta: { tool_calls: [
        { index: 0, id: `call_${++callSeq}`, type: 'function', function: { name: 'list_env', arguments: {} } },
      ] }, finish_reason: 'tool_calls' }] };
    case '截断':
      return { events: [{ delta: { content: '' }, finish_reason: 'length' }] };
    default:
      return { events: [{ delta: { content: 'OK' }, finish_reason: 'stop' }] };
  }
}

const server = http.createServer(async (req, res) => {
  if (req.url === '/props') {
    if (propsMode === 'missing') { res.writeHead(404).end(); return; }
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify(PROPS));
    return;
  }
  if (req.url === '/v1/models') {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ data: [{ id: 'radiance' }] }));
    return;
  }
  if (req.url === '/v1/chat/completions') {
    let raw = '';
    for await (const c of req) raw += c;
    let body;
    try { body = JSON.parse(raw); } catch { res.writeHead(400).end(); return; }
    requests.push(body);
    const msgs = body.messages || [];
    const lastUser = [...msgs].reverse().find((m) => m.role === 'user');
    const { events, crlf } = plan((lastUser?.content || '').trim(), msgs);
    res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache' });
    writeSse(res, events, { crlf });
    return;
  }
  res.writeHead(404).end();
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const port = server.address().port;
notes.push(`mock 服务：http://127.0.0.1:${port}/v1（/props 可切 strata / missing）`);

const exe = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'apiarist.exe' : 'apiarist');
if (!fs.existsSync(exe)) {
  console.error(`找不到内核：${exe}（先执行 cargo build --workspace）`);
  server.close(); process.exit(2);
}

// ---------------------------------------------------------------------------
// WS / JSON-RPC 最小客户端
// ---------------------------------------------------------------------------
class Rpc {
  constructor(ws) {
    this.ws = ws; this.id = 0; this.pending = new Map();
    ws.addEventListener('message', (e) => {
      const v = JSON.parse(e.data);
      if (v.method === 'permission/request') {
        this.send('permission/reply', { requestId: v.params.requestId, decision: 'deny' });
        return;
      }
      const p = this.pending.get(v.id);
      if (!p) return;
      this.pending.delete(v.id);
      if (v.error) p.reject(new Error(v.error.message)); else p.resolve(v.result);
    });
  }
  send(method, params) { this.ws.send(JSON.stringify({ jsonrpc: '2.0', id: ++this.id, method, params })); }
  call(method, params) {
    return new Promise((resolve, reject) => {
      const id = ++this.id;
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ jsonrpc: '2.0', id, method, params }));
      setTimeout(() => {
        if (this.pending.has(id)) { this.pending.delete(id); reject(new Error(`${method} 超时`)); }
      }, 30000);
    });
  }
}

async function runScene(name, toolProfileLine, mode, extraPrompts = [], opts = {}) {
  propsMode = mode;
  const dir = path.join(base, name);
  const dataDir = path.join(dir, 'data');
  fs.mkdirSync(dataDir, { recursive: true });
  const cfgPath = path.join(dir, 'apiarist.toml');
  const mainBlock = [
    '[[provider]]',
    'name = "main"',
    `base_url = "http://127.0.0.1:${port}/v1"`,
    'api_key = "no-key"',
    'default = true',
    'models = ["radiance"]',
    toolProfileLine,
  ].filter(Boolean);
  const extraBlocks = (opts.extraProviders || []).map((lines) => lines
    .map((l) => l.replace('{BASE}', `http://127.0.0.1:${port}/v1`))
    .filter(Boolean)
    .join('\n'));
  fs.writeFileSync(cfgPath, [mainBlock.join('\n'), ...extraBlocks].join('\n\n') + '\n', 'utf8');

  const kernel = spawn(exe, ['serve'], {
    cwd: root,
    env: { ...process.env, APIARIST_DATA_DIR: dataDir, APIARIST_CONFIG: cfgPath },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const log = [];
  kernel.stdout.on('data', (b) => log.push(b.toString()));
  kernel.stderr.on('data', (b) => log.push(b.toString()));
  kernelLogs.push(`--- ${name} ---\n${log.join('')}`);

  const epPath = path.join(dataDir, 'endpoint.json');
  let info = null;
  for (let i = 0; i < 100 && !info; i++) {
    if (fs.existsSync(epPath)) {
      const v = JSON.parse(fs.readFileSync(epPath, 'utf8'));
      const alive = await new Promise((r) => {
        const s = net.connect(v.port, '127.0.0.1');
        s.on('connect', () => { s.destroy(); r(true); });
        s.on('error', () => r(false));
        setTimeout(() => { s.destroy(); r(false); }, 300);
      });
      if (alive) info = v;
    }
    if (!info) await new Promise((r) => setTimeout(r, 200));
  }
  if (!info) throw new Error(`${name}: 内核启动超时`);

  const ws = new WebSocket(`ws://127.0.0.1:${info.port}/ws`);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  const rpc = new Rpc(ws);
  await rpc.call('initialize', { token: info.token });
  const n = await rpc.call('session/new', {});
  const sid = n.sessionId;

  const from = requests.length;
  await rpc.call('session/prompt', { sessionId: sid, text: '并行调用' });
  const firstPair = requests.slice(from, from + 2);
  await rpc.call('session/prompt', { sessionId: sid, text: '/effort off' });
  const offFrom = requests.length;
  await rpc.call('session/prompt', { sessionId: sid, text: '普通对话' });
  const offReqs = requests.slice(offFrom);
  const truncFrom = requests.length;
  const trunc = await rpc.call('session/prompt', { sessionId: sid, text: '截断' });
  const truncReqs = requests.slice(truncFrom);

  const extra = {};
  for (const p of extraPrompts) {
    const f = requests.length;
    const r = await rpc.call('session/prompt', { sessionId: sid, text: p });
    extra[p] = { reqs: requests.slice(f), result: r };
  }

  // 第二个会话：显式绑定另一个端点（验证档位按端点隔离，不互相污染）
  let second = null;
  if (opts.secondProviderRef) {
    const n2 = await rpc.call('session/new', { providerRef: opts.secondProviderRef });
    const sid2 = n2.sessionId;
    const f2 = requests.length;
    await rpc.call('session/prompt', { sessionId: sid2, text: '并行调用' });
    const reqs2 = requests.slice(f2, f2 + 2);
    const loaded2 = await rpc.call('session/load', { sessionId: sid2 });
    second = { sid: sid2, reqs: reqs2, messages: loaded2.messages || [] };
  }

  const loaded = await rpc.call('session/load', { sessionId: sid });
  const profile = await rpc.call('session/profile', { sessionId: sid });

  kernelLogs.push(`--- ${name} 内核日志 ---\n${log.join('')}`);
  try { ws.close(); } catch {}
  try { kernel.kill(); } catch {}
  await new Promise((r) => setTimeout(r, 300));
  return {
    name, sid, firstPair, offReqs, truncReqs, trunc, extra, second, profile,
    messages: loaded.messages || [], log: log.join(''),
  };
}

const scenes = {};
let failure = null;
try {
  scenes.auto = await runScene('auto', '', 'strata', ['分片调用', '对象参数']);
  scenes.generic = await runScene('generic', 'tool_profile = "generic"', 'strata');
  scenes.missing = await runScene('props-missing', '', 'missing');
  // 多端点共存：main 自动探测（→qwen3_strata）、plain 显式 generic
  scenes.multi = await runScene('multi-endpoint', '', 'strata', [], {
    extraProviders: [[
      '[[provider]]',
      'name = "plain"',
      'base_url = "{BASE}"',
      'api_key = "no-key"',
      'tool_profile = "generic"',
      'models = ["radiance"]',
    ]],
    secondProviderRef: 'plain',
  });

  // ---- A 自动探测：Qwen3/Strata 档 ----
  const a = scenes.auto;
  const aFirst = a.firstPair[0] || {};
  const aFollow = a.firstPair[1] || {};
  check('A1 自动探测命中 qwen3_strata 档',
    a.log.includes('qwen3_strata'), a.log.split(/\r?\n/).filter((l) => l.includes('档位')).join(' ; '));
  check('A2 默认注入 reasoning_effort=low（避开 xhigh 吃光预算）',
    aFirst.reasoning_effort === 'low', JSON.stringify(aFirst.reasoning_effort));
  check('A3 max_tokens 提升到 ≥2048',
    (aFirst.max_tokens || 0) >= 2048, String(aFirst.max_tokens));
  check('A4 /effort off 被归一化为 low（模板白名单外的值不会发出）',
    a.offReqs.length > 0 && a.offReqs.every((r) => r.reasoning_effort !== 'off' && r.reasoning_effort === 'low'),
    JSON.stringify(a.offReqs.map((r) => r.reasoning_effort)));
  const aAssistant = (aFollow.messages || []).find((m) => m.role === 'assistant' && m.tool_calls);
  check('A5 历史 assistant 回灌 reasoning_content（preserve_thinking）',
    !!aAssistant?.reasoning_content, JSON.stringify(aAssistant?.reasoning_content || null));
  const aTools = (aFollow.messages || []).filter((m) => m.role === 'tool');
  check('A6 并行工具结果各带工具名标签（模板会合并 <tool_response>）',
    aTools.length >= 2 && aTools.every((m) => String(m.content).includes('[工具 ')),
    JSON.stringify(aTools.map((m) => String(m.content).slice(0, 40))));
  check('A7 finish_reason=length 报出 max_tokens 而非静默 end_turn',
    a.trunc.stopReason === 'max_tokens', JSON.stringify(a.trunc.stopReason));

  // ---- B 显式 generic：请求体零改动 ----
  const g = scenes.generic;
  const gFirst = g.firstPair[0] || {};
  const gFollow = g.firstPair[1] || {};
  check('B1 显式 generic 跳过自动探测',
    g.log.includes('generic') && !g.log.includes('（自动探测）'),
    g.log.split(/\r?\n/).filter((l) => l.includes('档位')).join(' ; '));
  check('B2 未设置 effort 时不发送该字段',
    !('reasoning_effort' in gFirst), JSON.stringify(gFirst.reasoning_effort));
  check('B3 max_tokens 保持默认 1024',
    gFirst.max_tokens === 1024, String(gFirst.max_tokens));
  check('B4 /effort off 原样透传（通用档不做归一化）',
    g.offReqs.length > 0 && g.offReqs.every((r) => r.reasoning_effort === 'off'),
    JSON.stringify(g.offReqs.map((r) => r.reasoning_effort)));
  const gAssistant = (gFollow.messages || []).find((m) => m.role === 'assistant' && m.tool_calls);
  check('B5 历史 assistant 不带 reasoning_content',
    !gAssistant?.reasoning_content, JSON.stringify(gAssistant?.reasoning_content || null));
  const gTools = (gFollow.messages || []).filter((m) => m.role === 'tool');
  check('B6 工具结果不加标签（保持原文）',
    gTools.length >= 2 && gTools.every((m) => !String(m.content).includes('[工具 ')),
    JSON.stringify(gTools.map((m) => String(m.content).slice(0, 40))));

  // ---- C /props 不存在：安静降级 ----
  const m = scenes.missing;
  check('C1 /props 404 时降级为 Generic 且不中断对话',
    (m.firstPair[0] || {}).reasoning_effort === undefined && m.trunc.stopReason === 'max_tokens',
    JSON.stringify({ effort: (m.firstPair[0] || {}).reasoning_effort, stop: m.trunc.stopReason }));

  // ---- D 流式解析健壮性（同一 auto 场景里追加两个剧本） ----
  const lastTool = (req) => {
    const msgs = req?.messages || [];
    return [...msgs].reverse().find((m) => m.role === 'tool')?.content || '';
  };
  const frag = a.extra['分片调用'];
  const fragOut = lastTool(frag?.reqs?.[1]);
  check('D1 CRLF 分隔 + id/name/arguments 分片被正确累积并执行工具',
    !!fragOut && !/不是合法 JSON|参数必须|缺少 path/.test(fragOut),
    fragOut.slice(0, 120).replace(/\n/g, ' '));
  const obj = a.extra['对象参数'];
  const objOut = lastTool(obj?.reqs?.[1]);
  check('D2 arguments 为对象时自动转成 JSON 字符串，不静默丢参',
    !!objOut && !/不是合法 JSON|参数必须/.test(objOut),
    objOut.slice(0, 120).replace(/\n/g, ' '));

  // ---- E 档位按端点隔离（多端点共存时不互相污染）----
  const me = scenes.multi;
  const mainFirst = (me.firstPair[0] || {});
  const plainFirst = (me.second?.reqs?.[0] || {});
  check('E1 自动探测端点走 qwen3_strata 档',
    mainFirst.reasoning_effort === 'low' && (mainFirst.max_tokens || 0) >= 2048,
    JSON.stringify({ effort: mainFirst.reasoning_effort, max: mainFirst.max_tokens }));
  check('E2 同一内核内显式 generic 的端点不受影响',
    !('reasoning_effort' in plainFirst) && plainFirst.max_tokens === 1024,
    JSON.stringify({ effort: plainFirst.reasoning_effort, max: plainFirst.max_tokens }));
  const mainAssistant = (me.firstPair[1]?.messages || []).find((x) => x.role === 'assistant' && x.tool_calls);
  const plainAssistant = (me.second?.messages || []).find((x) => x.role === 'assistant' && x.tool_calls);
  check('E3 两个端点各自按自己的档位回灌 reasoning_content',
    !!mainAssistant?.reasoning_content && !plainAssistant?.reasoning_content,
    JSON.stringify({ main: mainAssistant?.reasoning_content || null, plain: plainAssistant?.reasoning_content || null }));
  check('E4 两个端点的工具结果标签策略互不干扰',
    (me.second?.messages || []).filter((x) => x.role === 'tool').every((x) => !String(x.content).includes('[工具 ')),
    'plain 端点工具结果应保持原文');

  // ---- F session/profile：内核回报的是**实际生效**值，界面不能显示原始选择 ----
  const pa = a.profile || {};
  const pg = g.profile || {};
  check('F1 qwen3_strata 档回报档位名',
    pa.profile === 'qwen3_strata', JSON.stringify(pa.profile));
  check('F2 qwen3_strata 档把 /effort off 归一化为 low 并如实回报',
    pa.effortRequested === 'off' && pa.effortEffective === 'low',
    JSON.stringify({ req: pa.effortRequested, eff: pa.effortEffective }));
  check('F3 归一化时给出提示文案（界面不能假装 off 已生效）',
    typeof pa.note === 'string' && pa.note.includes('off') && pa.note.includes('low'),
    JSON.stringify(pa.note));
  check('F4 generic 档回报档位名且不归一化',
    pg.profile === 'generic' && pg.effortRequested === 'off' && pg.effortEffective === 'off',
    JSON.stringify({ p: pg.profile, req: pg.effortRequested, eff: pg.effortEffective }));
  check('F5 回报的 max_tokens 反映档位下限',
    pa.maxTokens >= 2048 && pg.maxTokens === 1024,
    JSON.stringify({ qwen3: pa.maxTokens, generic: pg.maxTokens }));
} catch (e) {
  failure = e;
  check('验证流程无异常', false, e.stack || String(e));
}

// ---------------------------------------------------------------------------
// 证据输出
// ---------------------------------------------------------------------------
const passed = checks.filter((c) => c.ok).length;
const lines = [
  '# 工具调用契约档位（Qwen3.8-Flash-Next / Strata）· 端到端验证',
  '',
  `日期：2026-11-10 · 结果：**${failure || passed !== checks.length ? '部分通过 / 失败' : '全部通过'}** · 断言 ${passed}/${checks.length}`,
  '',
  '## 方法',
  '',
  '`scripts/verify-tool-profile.mjs`：Node 标准库起 mock 服务（`/props` 复刻 Strata 自述、',
  '`/v1/chat/completions` 按剧本返回 SSE），以独立 `APIARIST_DATA_DIR` + `APIARIST_CONFIG` 启动真实内核，',
  '通过 loopback WS / JSON-RPC 发 prompt，抓取每次模型请求的**完整请求体**逐条断言。',
  '',
  ...notes.map((n) => `- ${n}`),
  '',
  '四个场景：`auto`（探测 `/props` → qwen3_strata）、`generic`（配置显式指定通用档）、',
  '`props-missing`（`/props` 404 → 安静降级）、`multi-endpoint`（同一内核挂两个端点，档位互不污染）。',
  '',
  '## 断言结果',
  '',
  '| # | 断言 | 结果 | 观察 |',
  '|---|---|---|---|',
  ...checks.map((c, i) => `| ${i + 1} | ${c.name} | ${c.ok ? 'PASS' : 'FAIL'} | ${String(c.detail || '').replace(/\|/g, '\\|').replace(/[\r\n]+/g, ' ').slice(0, 220)} |`),
  '',
  '## 内核启动日志（摘）',
  '',
  '```',
  ...kernelLogs.join('\n').split(/\r?\n/).filter((l) => l.includes('档位') || l.includes('端点') || l.includes('警告')).slice(0, 30),
  '```',
  '',
  '## 边界',
  '',
  '- 本脚本用 **mock 服务复刻** Strata 的请求/响应契约；真实内网服务的流式 `tool_calls` 分片形态',
  '  因共享部署 4 slots 满载、多次请求排队未准入，**尚未实机取证**（见 PROBE-QUICK.md / PROBE.md）。',
  '- 结论覆盖「apiarist 发出的请求体是否符合该部署的模板约束」与「通用档零回归」，',
  '  不覆盖「真实模型能否稳定产出符合预期的调用」。',
  '',
];
fs.writeFileSync(path.join(probeDoc, 'VERIFY.md'), lines.join('\n'), 'utf8');
console.log(`\n断言 ${passed}/${checks.length} 通过；证据已写入 ${path.join(probeDoc, 'VERIFY.md')}`);
try { server.close(); } catch {}
process.exit(failure || passed !== checks.length ? 1 : 0);
