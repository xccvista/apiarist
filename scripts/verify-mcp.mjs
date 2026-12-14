#!/usr/bin/env node
// apiarist MCP client 端到端验证（自包含，只用 Node 标准库）。
//
// 做法：一个 OpenAI 兼容 mock 模型服务 + 两个 Node 写的 stdio mock MCP server
// （modern 2026-07-28 / legacy 2025-11-25）+ 独立数据目录的真实内核。
// 所有授权请求由脚本模拟用户裁定并记录次数，逐条断言 ADR 0010 的裁定是否被落实：
//   dual-era 探测 / 白名单 / 名称冲突 / schema 排除 / 授权三态与单工具记忆 /
//   isError / 结果回灌 / 超时 / pin 变化撤授权 / enable / /mcp / 停机无残留 /
//   无 MCP 配置时通用档请求体零回归。
//
// 用法：node scripts/verify-mcp.mjs   （前置：cargo build --workspace）
// 产物：docs/research/probes/2026-11-10-mcp/RESULT.md

import http from 'node:http';
import net from 'node:net';
import fs from 'node:fs';
import path from 'node:path';
import { spawn, spawnSync, execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const stamp = new Date().toISOString().replace(/[:.]/g, '-');
const base = path.join(root, 'tmp', `verify-mcp-${stamp}`);
const dataDir = path.join(base, 'data');
const dataDir2 = path.join(base, 'data-no-mcp');
const probeDoc = path.join(root, 'docs', 'research', 'probes', '2026-11-10-mcp');
const mockServer = path.join(root, 'scripts', 'fixtures', 'mcp-mock-server.mjs');
const variantFile = path.join(base, 'variant.txt');
const pidModern = path.join(base, 'pid-modern.txt');
const pidLegacy = path.join(base, 'pid-legacy.txt');
const configPath = path.join(base, 'apiarist.toml');
const configPath2 = path.join(base, 'apiarist-no-mcp.toml');
for (const d of [dataDir, dataDir2, probeDoc]) fs.mkdirSync(d, { recursive: true });
fs.writeFileSync(variantFile, 'v1', 'utf8');

const checks = [];
const notes = [];
const kernelLog = [];
const chatRequests = []; // { messages, tools }
let callSeq = 0;

function check(name, ok, detail = '') {
  checks.push({ name, ok: !!ok, detail });
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ` —— ${String(detail).slice(0, 220)}` : ''}`);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---------------------------------------------------------------------------
// mock 模型服务：按用户消息给出预设 tool_calls，看到 tool 结果后收尾
// ---------------------------------------------------------------------------
function plan(script) {
  const P = (name, args) => [{ name, args }];
  switch (script) {
    case 'MCP-DENY': return P('probe__echo', { text: 'SHOULD_NOT_RUN' });
    case 'MCP-ECHO': return P('probe__echo', { text: 'HELLO_MCP' });
    case 'MCP-ECHO2': return P('probe__echo', { text: 'ONCE_AGAIN' });
    case 'MCP-SESSION': return P('probe__echo', { text: 'SESSION_ONE' });
    case 'MCP-SESSION2': return P('probe__echo', { text: 'SESSION_TWO' });
    case 'MCP-ECHO3': return P('probe__echo', { text: 'AFTER_RELOAD' });
    case 'MCP-OTHER': return P('probe__sum', { a: 3, b: 4 });
    case 'MCP-SUM': return P('probe__sum', { a: 2, b: 5 });
    case 'MCP-ERROR': return P('probe__echo', { text: 'ERROR' });
    case 'MCP-SLOW': return P('probe__echo', { text: 'SLOW' });
    case 'MCP-LEGACY': return P('legacy__echo', { text: 'LEGACY_OK' });
    case 'MCP-EXTRA': return P('probe__extra', {});
    default: return [];
  }
}

function sse(res, events) {
  for (const ev of events) res.write(`data: ${JSON.stringify({ choices: [ev] })}\n\n`);
  res.write('data: [DONE]\n\n');
  res.end();
}

const server = http.createServer(async (req, res) => {
  if (req.url === '/v1/models') {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ data: [{ id: 'mock' }] }));
    return;
  }
  if (req.url === '/v1/chat/completions') {
    let raw = '';
    for await (const chunk of req) raw += chunk;
    let body;
    try { body = JSON.parse(raw); } catch { res.writeHead(400).end(); return; }
    chatRequests.push({ messages: body.messages || [], tools: body.tools || [] });
    const msgs = body.messages || [];
    const lastUser = [...msgs].reverse().find((m) => m.role === 'user');
    const script = (lastUser?.content || '').trim();
    const lastUserIdx = msgs.map((m) => m.role).lastIndexOf('user');
    const hasToolResult = msgs.slice(lastUserIdx + 1).some((m) => m.role === 'tool');
    res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache' });
    if (hasToolResult) {
      sse(res, [{ delta: { content: '工具处理完毕' }, finish_reason: 'stop' }]);
      return;
    }
    const calls = plan(script).map((c, i) => ({
      index: i,
      id: `call_${++callSeq}`,
      type: 'function',
      function: { name: c.name, arguments: JSON.stringify(c.args) },
    }));
    sse(res, calls.length
      ? [{ delta: { tool_calls: calls }, finish_reason: 'tool_calls' }]
      : [{ delta: { content: '没有工具调用' }, finish_reason: 'stop' }]);
    return;
  }
  // /props 探测失败 → 工具调用契约档位降级为 Generic（通用档）
  res.writeHead(404).end();
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const port = server.address().port;
notes.push(`mock 模型服务：http://127.0.0.1:${port}/v1`);

// ---------------------------------------------------------------------------
// apiarist.toml：两个 server 分别是 modern / legacy，protocol_version 都用 auto
// ---------------------------------------------------------------------------
const q = JSON.stringify;
fs.writeFileSync(configPath, `
[[provider]]
name = "mock"
base_url = "http://127.0.0.1:${port}/v1"
models = ["mock"]
default = true

[[mcp]]
name = "probe"
enabled = true
transport = "stdio"
command = ${q(process.execPath)}
args = [${q(mockServer)}]
env = { MCP_MODE = "modern", MCP_VARIANT_FILE = ${q(variantFile)}, MCP_PID_FILE = ${q(pidModern)} }
available_tools = ["echo", "sum", "danger", "nested", "extra"]
timeout_secs = 2
protocol_version = "auto"

[[mcp]]
name = "legacy"
enabled = true
transport = "stdio"
command = ${q(process.execPath)}
args = [${q(mockServer)}]
env = { MCP_MODE = "legacy", MCP_VARIANT_FILE = ${q(variantFile)}, MCP_PID_FILE = ${q(pidLegacy)} }
available_tools = ["echo", "sum"]
timeout_secs = 2
protocol_version = "auto"
`, 'utf8');
fs.writeFileSync(configPath2, `
[[provider]]
name = "mock"
base_url = "http://127.0.0.1:${port}/v1"
models = ["mock"]
default = true
`, 'utf8');

// ---------------------------------------------------------------------------
// 内核进程（独立数据目录，不碰用户的 %LOCALAPPDATA%）
// ---------------------------------------------------------------------------
const exe = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'apiarist.exe' : 'apiarist');
if (!fs.existsSync(exe)) {
  console.error(`找不到内核可执行文件：${exe}（先执行 cargo build --workspace）`);
  server.close();
  process.exit(2);
}
function startKernel(dir, cfg) {
  const k = spawn(exe, ['serve'], {
    cwd: root,
    env: { ...process.env, APIARIST_DATA_DIR: dir, APIARIST_CONFIG: cfg },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  k.stdout.on('data', (b) => kernelLog.push(b.toString()));
  k.stderr.on('data', (b) => kernelLog.push(b.toString()));
  return k;
}
async function waitKernel(dir) {
  const endpointPath = path.join(dir, 'endpoint.json');
  for (let i = 0; i < 120; i++) {
    if (fs.existsSync(endpointPath)) {
      const info = JSON.parse(fs.readFileSync(endpointPath, 'utf8'));
      const alive = await new Promise((resolve) => {
        const s = net.connect(info.port, '127.0.0.1');
        s.on('connect', () => { s.destroy(); resolve(true); });
        s.on('error', () => resolve(false));
        setTimeout(() => { s.destroy(); resolve(false); }, 300);
      });
      if (alive) return info;
    }
    await sleep(200);
  }
  throw new Error('内核启动超时（24s）');
}

// ---------------------------------------------------------------------------
// WS / JSON-RPC 客户端：授权通知按策略自动回复
// ---------------------------------------------------------------------------
const permLog = [];
const toolEvents = [];
let policy = { fs: 'deny', exec: 'deny', env: 'deny', mcp: 'deny' };

class Rpc {
  constructor(ws) {
    this.ws = ws;
    this.id = 0;
    this.pending = new Map();
    ws.addEventListener('message', (e) => {
      const v = JSON.parse(e.data);
      if (v.method) {
        if (v.method === 'permission/request') {
          permLog.push(v.params);
          const decision = policy[v.params.kind] || 'deny';
          this.send('permission/reply', { requestId: v.params.requestId, decision });
        } else if (v.method === 'tool/update') {
          toolEvents.push(v.params);
        }
        return;
      }
      const p = this.pending.get(v.id);
      if (!p) return;
      this.pending.delete(v.id);
      if (v.error) p.reject(new Error(v.error.message));
      else p.resolve(v.result);
    });
  }
  send(method, params) {
    this.ws.send(JSON.stringify({ jsonrpc: '2.0', id: ++this.id, method, params }));
  }
  call(method, params) {
    return new Promise((resolve, reject) => {
      const id = ++this.id;
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ jsonrpc: '2.0', id, method, params }));
      setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`${method} 超时（90s）`));
        }
      }, 90000);
    });
  }
}
async function connect(info) {
  const ws = new WebSocket(`ws://127.0.0.1:${info.port}/ws`);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  const rpc = new Rpc(ws);
  await rpc.call('initialize', { token: info.token });
  return { ws, rpc };
}

function pids(file) {
  return fs.existsSync(file)
    ? fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map(Number).filter(Number.isFinite)
    : [];
}
function alive(pid) {
  if (process.platform !== 'win32') {
    try { process.kill(pid, 0); return true; } catch { return false; }
  }
  try {
    const out = execFileSync('tasklist', ['/FI', `PID eq ${pid}`, '/NH'], { encoding: 'utf8', timeout: 10000 });
    return out.includes(String(pid));
  } catch { return false; }
}

let kernel, kernel2, ws, ws2;
try {
  kernel = startKernel(dataDir, configPath);
  const info = await waitKernel(dataDir);
  const conn = await connect(info);
  ws = conn.ws;
  const rpc = conn.rpc;
  notes.push(`内核端口：${info.port}`);

  async function prompt(sid, script, p = {}) {
    policy = { fs: 'deny', exec: 'deny', env: 'deny', mcp: 'deny', ...p };
    const before = permLog.length;
    const r = await rpc.call('session/prompt', { sessionId: sid, text: script });
    const reqs = permLog.slice(before);
    const loaded = await rpc.call('session/load', { sessionId: sid });
    const tool = [...loaded.messages].reverse().find((m) => m.role === 'tool');
    return { r, reqs, out: tool?.content || '', messages: loaded.messages };
  }

  // --- 1. dual-era 探测与工具发现 ---
  const list = await rpc.call('_apiarist/mcp/list', {});
  const probe = list.servers.find((s) => s.name === 'probe');
  const legacy = list.servers.find((s) => s.name === 'legacy');
  check('内核启动并加载 2 个 MCP server', list.servers.length === 2, JSON.stringify(list.servers.map((s) => s.name)));
  check('modern server 走 server/discover（era=modern, 2026-07-28）',
    probe?.status === 'ready' && probe.era === 'modern' && probe.version === '2026-07-28',
    `status=${probe?.status} era=${probe?.era} version=${probe?.version}`);
  check('legacy server 回退 initialize（era=legacy, 2025-11-25）',
    legacy?.status === 'ready' && legacy.era === 'legacy' && legacy.version === '2025-11-25',
    `status=${legacy?.status} era=${legacy?.era} version=${legacy?.version}`);
  check('schema 排除 + 名称冲突：probe 只放行 2 个工具',
    probe?.toolCount === 2 && probe.excluded.length === 3,
    `工具 ${probe?.toolCount} 个，排除 ${probe?.excluded.length} 个：${(probe?.excluded || []).join(' | ')}`);
  check('排除原因含网络 $ref / 组合关键字 / 同名三类',
    (probe?.excluded || []).some((x) => x.includes('$ref'))
    && (probe?.excluded || []).some((x) => x.includes('anyOf'))
    && (probe?.excluded || []).some((x) => x.includes('同名')));
  check('白名单生效：legacy 只放行 echo / sum', legacy?.toolCount === 2, `工具 ${legacy?.toolCount} 个`);

  // --- 2. 工具定义注入 ChatRequest.tools ---
  const s1 = (await rpc.call('session/new', {})).sessionId;
  const denied = await prompt(s1, 'MCP-DENY');
  const toolDefs = chatRequests.find((r) => r.messages.some((m) => m.role === 'user' && m.content === 'MCP-DENY'))?.tools || [];
  const names = toolDefs.map((d) => d.function?.name);
  check('MCP 工具前缀化注入请求体', names.includes('probe__echo') && names.includes('legacy__echo'),
    `共 ${names.length} 个工具：${names.join(', ')}`);
  check('被排除的工具不进请求体',
    !names.includes('probe__danger') && !names.includes('probe__nested') && names.filter((n) => n === 'probe__echo').length === 1);
  check('用户拒绝时不执行外部工具', denied.reqs.length === 1 && denied.out.includes('用户拒绝') && !denied.out.includes('MCP_ECHO'),
    denied.out.slice(0, 120));
  const req0 = denied.reqs[0] || {};
  check('授权详情展示 server id + 工具名 + 完整参数 JSON',
    req0.kind === 'mcp' && req0.detail?.includes('probe') && req0.detail?.includes('echo') && req0.detail?.includes('SHOULD_NOT_RUN'),
    req0.detail?.slice(0, 160));

  // --- 3. 授权三态与「单工具」会话记忆 ---
  const a = await prompt(s1, 'MCP-ECHO', { mcp: 'allow_once' });
  check('allow_once 调用成功且结果回灌', a.reqs.length === 1 && a.out.includes('MCP_ECHO:HELLO_MCP'), a.out.slice(0, 120));
  const a2 = await prompt(s1, 'MCP-ECHO2', { mcp: 'deny' });
  check('allow_once 不记忆：同一工具再次调用仍需询问', a2.reqs.length === 1 && a2.out.includes('用户拒绝'));
  const b = await prompt(s1, 'MCP-SESSION', { mcp: 'allow_session' });
  check('allow_session 批准后本会话免问', b.reqs.length === 1 && b.out.includes('MCP_ECHO:SESSION_ONE'), b.out.slice(0, 120));
  const b2 = await prompt(s1, 'MCP-SESSION2', { mcp: 'deny' });
  check('allow_session 记住该工具：后续调用不再询问', b2.reqs.length === 0 && b2.out.includes('MCP_ECHO:SESSION_TWO'), b2.out.slice(0, 120));
  const other = await prompt(s1, 'MCP-OTHER', { mcp: 'allow_once' });
  check('授权不按整个 server 记忆：换工具仍要询问（M4）', other.reqs.length === 1 && other.out.includes('MCP_SUM:7'), other.out.slice(0, 120));

  // --- 4. 结果转换 / isError / legacy 实机 / 超时 ---
  const sum = await prompt(s1, 'MCP-SUM', { mcp: 'allow_once' });
  check('structuredContent 以 JSON 文本追加', sum.out.includes('MCP_SUM:7') && sum.out.includes('structuredContent'), sum.out.slice(0, 160));
  const err = await prompt(s1, 'MCP-ERROR', { mcp: 'allow_once' });
  const errEvent = [...toolEvents].reverse().find((e) => e.phase === 'result' && e.name === 'probe__echo' && e.output?.includes('MOCK_ERROR'));
  check('isError=true 转成执行错误并交给模型自纠正',
    err.out.includes('MOCK_ERROR') && err.out.includes('执行错误') && errEvent?.ok === false, err.out.slice(0, 140));
  const leg = await prompt(s1, 'MCP-LEGACY', { mcp: 'allow_once' });
  check('legacy server 的 tools/call 实机跑通（resultType 缺省按 complete）',
    leg.out.includes('MCP_ECHO:LEGACY_OK'), leg.out.slice(0, 140));
  const slow = await prompt(s1, 'MCP-SLOW', { mcp: 'allow_once' });
  check('tools/call 超时按错误收尾（不挂起工具循环）', slow.out.includes('超时'), slow.out.slice(0, 140));

  // --- 5. pin 变化 → 撤授权；enable；/mcp ---
  fs.writeFileSync(variantFile, 'v2', 'utf8');
  const reloaded = await rpc.call('_apiarist/mcp/reload', { name: 'probe' });
  const probeAfter = reloaded.list.servers.find((s) => s.name === 'probe');
  check('reload 重算 pin：新增工具被放行且状态标 changed',
    probeAfter?.status === 'changed' && probeAfter?.toolCount === 3,
    `status=${probeAfter?.status} 工具 ${probeAfter?.toolCount} 个`);
  const afterReload = await prompt(s1, 'MCP-ECHO3', { mcp: 'deny' });
  check('工具定义变化撤销该 server 的全部 MCP 授权', afterReload.reqs.length === 1 && afterReload.out.includes('用户拒绝'),
    `授权请求 ${afterReload.reqs.length} 次`);
  const off = await rpc.call('_apiarist/mcp/enable', { name: 'legacy', enabled: false });
  check('enable(false) 停用 server 并撤下其工具',
    off.servers.find((s) => s.name === 'legacy')?.status === 'disabled' && off.mcpToolCount === 3,
    `mcpToolCount=${off.mcpToolCount}`);
  const on = await rpc.call('_apiarist/mcp/enable', { name: 'legacy', enabled: true });
  check('enable(true) 重新连接并恢复工具',
    ['ready', 'changed'].includes(on.servers.find((s) => s.name === 'legacy')?.status) && on.mcpToolCount === 5,
    `mcpToolCount=${on.mcpToolCount}`);
  const mcpCmd = await rpc.call('session/prompt', { sessionId: s1, text: '/mcp' });
  check('/mcp 内置命令列出 server 与工具',
    mcpCmd.output?.includes('probe') && mcpCmd.output?.includes('legacy') && mcpCmd.output?.includes('probe__echo'),
    (mcpCmd.output || '').slice(0, 160));

  // --- 6. 通用档零回归：无 MCP 配置的内核，请求体仍是 6 个内建工具 ---
  kernel2 = startKernel(dataDir2, configPath2);
  const info2 = await waitKernel(dataDir2);
  const conn2 = await connect(info2);
  ws2 = conn2.ws;
  const rpc2 = conn2.rpc;
  const s2 = (await rpc2.call('session/new', {})).sessionId;
  await rpc2.call('session/prompt', { sessionId: s2, text: 'NO-MCP' });
  const plain = chatRequests.find((r) => r.messages.some((m) => m.role === 'user' && m.content === 'NO-MCP'))?.tools || [];
  check('无 MCP 配置时请求体零回归（通用档仍为 6 个内建工具）',
    plain.length === 6 && plain.every((d) => !d.function?.name.includes('__')),
    `工具 ${plain.length} 个`);
  await rpc2.call('kernel/shutdown', {});

  // --- 7. 停机：子进程无残留 ---
  await rpc.call('kernel/shutdown', {});
  await Promise.race([new Promise((r) => kernel.on('exit', r)), sleep(10000)]);
  await sleep(1200);
  const allPids = [...pids(pidModern), ...pids(pidLegacy)];
  const left = allPids.filter(alive);
  check('内核停机后所有 MCP 子进程均已回收',
    allPids.length >= 2 && left.length === 0,
    `曾启动 ${allPids.length} 个，残留 ${left.length} 个（${left.join(',')}）`);
  check('停机清理 endpoint.json', !fs.existsSync(path.join(dataDir, 'endpoint.json')));

  // --- 8. 复用既有档位验证脚本 ---
  const profile = spawnSync(process.execPath, [path.join(root, 'scripts', 'verify-tool-profile.mjs')], {
    cwd: root, encoding: 'utf8', timeout: 240000, env: { ...process.env },
  });
  const tail = (profile.stdout || '').trim().split('\n').slice(-3).join(' / ');
  check('工具调用契约档位回归（verify-tool-profile.mjs）', profile.status === 0, tail || `status=${profile.status}`);
} catch (e) {
  check('验证流程未抛异常', false, e.stack || String(e));
} finally {
  try { ws?.close(); } catch {}
  try { ws2?.close(); } catch {}
  try { kernel2?.kill(); } catch {}
  server.close();

  const pass = checks.filter((c) => c.ok).length;
  const lines = [
    '# apiarist MCP client 端到端验证（2026-11-10）',
    '',
    `断言：**${pass}/${checks.length} 通过**`,
    '',
    '## 环境',
    '',
    ...notes.map((n) => `- ${n}`),
    `- 内核：${exe}`,
    `- mock MCP server：${mockServer}（modern / legacy 两种时代）`,
    `- 配置：\`tmp/verify-mcp-${stamp}/apiarist.toml\`（protocol_version = auto）`,
    '',
    '## 断言明细',
    '',
    '| # | 断言 | 结果 | 细节 |',
    '|---|---|---|---|',
    ...checks.map((c, i) => `| ${i + 1} | ${c.name} | ${c.ok ? 'PASS' : 'FAIL'} | ${String(c.detail).replace(/\|/g, '\\|').replace(/\n/g, ' ').slice(0, 300)} |`),
    '',
    '## 边界（如实登记）',
    '',
    '- 本轮验证的是**协议与内核行为**：mock 模型服务、Node 写的 stdio mock MCP server。',
    '- **不是隔离强度**：MCP server 是独立进程，获批后可绕过 `gate_fs` / 工作目录门控；ADR 0006 纪律偏离条款原样适用。',
    '- 真实第三方 MCP server、真实模型 function calling、Windows 中文路径 UTF-8 stdio、Job Object 继承行为、`outputSchema` 严格校验、MRTR / elicitation 均未实测。',
    '',
    '## 内核日志（摘录）',
    '',
    '```',
    ...kernelLog.join('').split('\n').filter((l) => /MCP|警告|提示|配置文件|已启动/.test(l)).slice(0, 40),
    '```',
  ];
  fs.writeFileSync(path.join(probeDoc, 'RESULT.md'), `${lines.join('\n')}\n`, 'utf8');
  console.log(`\n${pass}/${checks.length} 断言通过 → ${path.join(probeDoc, 'RESULT.md')}`);
  if (pass !== checks.length) process.exitCode = 1;
}
