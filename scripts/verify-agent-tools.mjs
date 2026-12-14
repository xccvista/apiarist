#!/usr/bin/env node
// apiarist 会话工作目录 / 工具循环 / 授权治理 的端到端验证（自包含，只用 Node 标准库）。
//
// 做法：起一个 OpenAI 兼容的 mock 模型服务（按「用户消息文本」给出预设 tool_calls），
// 起一个独立数据目录的内核进程，再用 WS 客户端跑真实协议。所有授权请求由脚本
// 模拟用户裁定并记录次数，最后逐条断言：
//   目录内免确认 / 目录外授权与分级记忆 / 脚本与环境变量授权 / 跨会话硬拒绝 /
//   工具消息落库与上下文回灌 / 工作目录自动分配与改绑边界。
//
// 用法：node scripts/verify-agent-tools.mjs
// 产物：docs/research/probes/2026-11-10-agent-tools/RESULT.md（证据可回读）

import http from 'node:http';
import net from 'node:net';
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const stamp = new Date().toISOString().replace(/[:.]/g, '-');
const base = path.join(root, 'tmp', `verify-agent-${stamp}`);
const dataDir = path.join(base, 'data');
const outsideDir = path.join(base, 'outside');
const boundDir = path.join(base, 'bound');
const specifiedDir = path.join(base, 'specified');
const probeDoc = path.join(root, 'docs', 'research', 'probes', '2026-11-10-agent-tools');
for (const d of [dataDir, outsideDir, boundDir, specifiedDir, probeDoc]) {
  fs.mkdirSync(d, { recursive: true });
}
fs.writeFileSync(path.join(outsideDir, 'a.txt'), 'OUT_A', 'utf8');
fs.writeFileSync(path.join(outsideDir, 'b.txt'), 'OUT_B', 'utf8');

const checks = [];
const notes = [];
const kernelLog = [];
const chatRequests = []; // 记录每次模型请求的 messages，用于核对上下文回灌
let s2wd = '';
let callSeq = 0;

function check(name, ok, detail = '') {
  checks.push({ name, ok: !!ok, detail });
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ` —— ${detail}` : ''}`);
}

// ---------------------------------------------------------------------------
// mock 模型服务：第一次请求给 tool_calls，看到 tool 结果后给收尾文本
// ---------------------------------------------------------------------------
function plan(script) {
  switch (script) {
    case 'A-内写免确认':
      return [{ name: 'write_file', args: { path: 'probe.txt', content: 'hello-apiarist' } }];
    case 'B-目录外读授权':
      return [{ name: 'read_file', args: { path: path.join(outsideDir, 'a.txt') } }];
    case 'B2-目录外读记忆':
      return [{ name: 'read_file', args: { path: path.join(outsideDir, 'b.txt') } }];
    case 'C-脚本授权':
    case 'C2-脚本再次授权':
      return [{ name: 'run_script', args: { command: "Write-Output 'PS_OK'" } }];
    case 'D-环境变量拒绝':
    case 'D2-环境变量允许':
      return [{ name: 'get_env', args: { name: 'APIARIST_VERIFY_SECRET' } }];
    case 'E-跨会话硬拒绝':
      return [{ name: 'write_file', args: { path: path.join(s2wd, 'evil.txt'), content: 'x' } }];
    case 'F-环境变量名免授权':
      return [{ name: 'list_env', args: {} }];
    case 'G-改绑后写入':
      return [{ name: 'write_file', args: { path: 'after-rebind.txt', content: 'rebound' } }];
    case 'H-终端授权':
      return [{ name: 'run_script', args: { command: "Write-Output 'CLI_PS_OK'" } }];
    default:
      return [{ name: 'list_dir', args: { path: '.' } }];
  }
}

function sse(res, events) {
  for (const ev of events) {
    res.write(`data: ${JSON.stringify({ choices: [ev] })}\n\n`);
  }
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
    try {
      body = JSON.parse(raw);
    } catch {
      res.writeHead(400).end();
      return;
    }
    chatRequests.push(body.messages || []);
    const msgs = body.messages || [];
    const lastUser = [...msgs].reverse().find((m) => m.role === 'user');
    const script = (lastUser?.content || '').trim();
    // 只看「本轮用户消息之后」有没有 tool 结果：历史里也有 tool 消息，
    // 用全历史判断会把后续 prompt 的第一轮请求误判成收尾。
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
    sse(res, [{ delta: { tool_calls: calls }, finish_reason: 'tool_calls' }]);
    return;
  }
  res.writeHead(404).end();
});

await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const port = server.address().port;
notes.push(`mock 模型服务：http://127.0.0.1:${port}/v1`);

// ---------------------------------------------------------------------------
// 内核进程（独立数据目录，不碰用户的 %LOCALAPPDATA%）
// ---------------------------------------------------------------------------
const exe = path.join(root, 'target', 'debug', process.platform === 'win32' ? 'apiarist.exe' : 'apiarist');
if (!fs.existsSync(exe)) {
  console.error(`找不到内核可执行文件：${exe}（先执行 cargo build --workspace）`);
  server.close();
  process.exit(2);
}
const kernel = spawn(exe, ['serve'], {
  cwd: root,
  env: {
    ...process.env,
    APIARIST_DATA_DIR: dataDir,
    APIARIST_CONFIG: path.join(base, 'no-such-config.toml'),
    APIARIST_VERIFY_SECRET: 'S3CR3T-VERIFY',
  },
  stdio: ['ignore', 'pipe', 'pipe'],
});
kernel.stdout.on('data', (b) => kernelLog.push(b.toString()));
kernel.stderr.on('data', (b) => kernelLog.push(b.toString()));

const endpointPath = path.join(dataDir, 'endpoint.json');
async function waitKernel() {
  for (let i = 0; i < 100; i++) {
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
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error('内核启动超时（20s）');
}

// ---------------------------------------------------------------------------
// WS / JSON-RPC 客户端：通知里的授权请求自动按策略回复
// ---------------------------------------------------------------------------
const permLog = [];
const toolEvents = [];
let policy = { fs: 'deny', exec: 'deny', env: 'deny' };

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

let rpc, ws, info;
async function main() {
  info = await waitKernel();
  ws = new WebSocket(`ws://127.0.0.1:${info.port}/ws`);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  rpc = new Rpc(ws);
  await rpc.call('initialize', { token: info.token });
  await rpc.call('_apiarist/model/add', {
    id: 'mock', name: 'mock', baseUrl: `http://127.0.0.1:${port}/v1`,
    apiKey: 'no-key', models: ['mock'], makeDefault: true,
  });

  async function prompt(sid, script, p = {}) {
    policy = { fs: 'deny', exec: 'deny', env: 'deny', ...p };
    const before = permLog.length;
    const r = await rpc.call('session/prompt', { sessionId: sid, text: script });
    const reqs = permLog.slice(before);
    const loaded = await rpc.call('session/load', { sessionId: sid });
    const tool = [...loaded.messages].reverse().find((m) => m.role === 'tool');
    return { r, reqs, out: tool?.content || '', messages: loaded.messages };
  }

  // --- 1. 自动分配独立工作目录 ---
  const n1 = await rpc.call('session/new', {});
  const s1 = n1.sessionId;
  const wd1 = n1.session?.working_dir || '';
  check('新建会话自动分配独立工作目录',
    wd1 === path.join(dataDir, 'workspaces', s1) && fs.existsSync(wd1), wd1);

  // --- 2. 目录内读写免确认 + 工具消息落库 ---
  const a = await prompt(s1, 'A-内写免确认');
  check('工作目录内 write_file 免授权', a.reqs.length === 0, `授权请求 ${a.reqs.length} 次`);
  check('工作目录内写入实际落盘',
    fs.readFileSync(path.join(wd1, 'probe.txt'), 'utf8') === 'hello-apiarist');
  const asst = [...a.messages].reverse().find((m) => m.role === 'assistant' && m.tool_json?.toolCalls);
  const toolRow = [...a.messages].reverse().find((m) => m.role === 'tool');
  check('assistant toolCalls 与 tool 结果都落库',
    !!asst && !!toolRow && toolRow.tool_json?.toolCallId === asst.tool_json.toolCalls[0].id,
    `id=${toolRow?.tool_json?.toolCallId || '-'}`);
  // 上下文回灌：模型第二次请求里应带 tool 结果，且 id 与 assistant 的调用一致
  const rehydrated = chatRequests.some((msgs) => {
    const tc = msgs.find((m) => m.role === 'assistant' && m.tool_calls?.length);
    const tr = msgs.find((m) => m.role === 'tool');
    return tc && tr && tc.tool_calls[0].id === tr.tool_call_id;
  });
  check('工具结果回灌下一轮模型上下文（配对完整）', rehydrated);
  check('工具循环产生多个回合', a.r.toolRounds >= 1, `toolRounds=${a.r.toolRounds}`);

  // --- 3. 目录外访问授权 + 分级记忆（路径前缀） ---
  const b = await prompt(s1, 'B-目录外读授权', { fs: 'allow_session' });
  check('目录外 read_file 触发授权且 kind=fs',
    b.reqs.length === 1 && b.reqs[0].kind === 'fs', `授权请求 ${b.reqs.length} 次`);
  check('批准后能读到目录外内容', b.out.includes('OUT_A'), b.out.slice(0, 80));
  const b2 = await prompt(s1, 'B2-目录外读记忆', { fs: 'deny' });
  check('同目录前缀内的后续访问免问（分级记忆）',
    b2.reqs.length === 0 && b2.out.includes('OUT_B'), `授权请求 ${b2.reqs.length} 次`);

  // --- 4. 脚本执行授权（allow_once 不记忆） ---
  const c = await prompt(s1, 'C-脚本授权', { exec: 'allow_once' });
  check('run_script 触发授权且 kind=exec',
    c.reqs.length === 1 && c.reqs[0].kind === 'exec', `授权请求 ${c.reqs.length} 次`);
  check('PowerShell 脚本实际执行并返回输出', c.out.includes('PS_OK'), c.out.slice(0, 120));
  const c2 = await prompt(s1, 'C2-脚本再次授权', { exec: 'deny' });
  check('allow_once 不会记住脚本执行类别', c2.reqs.length === 1, `授权请求 ${c2.reqs.length} 次`);
  check('用户拒绝后工具给出拒绝说明、脚本未执行',
    c2.out.includes('用户拒绝') && !c2.out.includes('PS_OK'), c2.out.slice(0, 120));

  // --- 5. 环境变量读取授权；list_env 只给名称、免授权 ---
  const d = await prompt(s1, 'D-环境变量拒绝', { env: 'deny' });
  check('get_env 触发授权且 kind=env',
    d.reqs.length === 1 && d.reqs[0].kind === 'env', `授权请求 ${d.reqs.length} 次`);
  check('拒绝读取时不泄漏变量值', !d.out.includes('S3CR3T-VERIFY'), d.out.slice(0, 120));
  const d2 = await prompt(s1, 'D2-环境变量允许', { env: 'allow_once' });
  check('允许后能读到环境变量值', d2.out.includes('S3CR3T-VERIFY'), d2.out.slice(0, 120));
  const f = await prompt(s1, 'F-环境变量名免授权', {});
  check('list_env 只给名称且免授权',
    f.reqs.length === 0 && f.out.includes('APIARIST_VERIFY_SECRET'), `授权请求 ${f.reqs.length} 次`);

  // --- 6. 跨会话写硬拒绝（ADR 0004 D2），且不进授权流程 ---
  const n2 = await rpc.call('session/new', {});
  const s2 = n2.sessionId;
  s2wd = n2.session?.working_dir || '';
  const e = await prompt(s1, 'E-跨会话硬拒绝', { fs: 'allow_session' });
  check('写其他会话目录不弹授权、直接硬拒绝',
    e.reqs.length === 0 && e.out.includes('禁止写入其他会话'), `授权请求 ${e.reqs.length} 次`);
  check('其他会话目录没有被写入', !fs.existsSync(path.join(s2wd, 'evil.txt')));
  check('两个会话目录互不相同', wd1 !== s2wd, s2wd);

  // --- 7. 改绑：自动分配 + 可改绑，且守住硬边界 ---
  const bind = await rpc.call('_apiarist/session/workspace', { sessionId: s1, workingDir: boundDir });
  check('可改绑到已存在的绝对目录', bind.ok === true && bind.workingDir === boundDir, bind.workingDir || '');
  const overlap = await rpc.call('_apiarist/session/workspace', { sessionId: s1, workingDir: s2wd }).catch((x) => ({ error: x.message }));
  check('改绑到其他会话目录被拒绝', !!overlap.error, overlap.error || '意外成功');
  const dataBind = await rpc.call('_apiarist/session/workspace', { sessionId: s1, workingDir: dataDir }).catch((x) => ({ error: x.message }));
  check('改绑到内核数据目录被拒绝', !!dataBind.error, dataBind.error || '意外成功');
  // logs 在 data_dir 下但不属于任何会话：单独验证「内核数据目录」那条规则
  const logsDir = path.join(dataDir, 'logs');
  const logsBind = await rpc.call('_apiarist/session/workspace', { sessionId: s1, workingDir: logsDir }).catch((x) => ({ error: x.message }));
  check('改绑到数据目录下的非会话目录被拒绝',
    !!logsBind.error && logsBind.error.includes('内核数据目录'), logsBind.error || '意外成功');
  const g = await prompt(s1, 'G-改绑后写入');
  check('改绑后相对路径写入落在新工作目录',
    fs.readFileSync(path.join(boundDir, 'after-rebind.txt'), 'utf8') === 'rebound' && g.reqs.length === 0);

  // --- 8. 新建会话时直接指定工作目录 ---
  const n3 = await rpc.call('session/new', { workingDir: specifiedDir });
  check('新建会话可指定工作目录', n3.session?.working_dir === specifiedDir, n3.session?.working_dir || '');

  // --- 9. /workspace 内置命令 ---
  const wcmd = await rpc.call('session/prompt', { sessionId: s1, text: '/workspace' });
  check('/workspace 可查询当前绑定目录',
    (wcmd.output || '').includes(boundDir), (wcmd.output || '').slice(0, 120));

  // --- 10. CLI 终端授权：同一条 WS 连接在等 prompt 结果期间回 permission/reply ---
  const cliEnv = {
    ...process.env,
    APIARIST_DATA_DIR: dataDir,
    APIARIST_CONFIG: path.join(base, 'no-such-config.toml'),
    APIARIST_VERIFY_SECRET: 'S3CR3T-VERIFY',
  };
  const cli = spawn(exe, ['chat', '--session', s1, 'H-终端授权'], {
    cwd: root, env: cliEnv, stdio: ['pipe', 'pipe', 'pipe'],
  });
  let cliOut = '';
  let replied = false;
  cli.stdout.on('data', (b) => {
    cliOut += b.toString();
    if (!replied && cliOut.includes('请选择：')) {
      replied = true;
      cli.stdin.write('2\n'); // 本会话允许
    }
  });
  cli.stderr.on('data', (b) => { cliOut += b.toString(); });
  const cliExit = await Promise.race([
    new Promise((r) => cli.on('close', r)),
    new Promise((r) => setTimeout(() => { cli.kill(); r(-1); }, 40000)),
  ]);
  check('CLI 终端显示授权提示并回传裁定',
    cliOut.includes('===== 需要授权 =====') && replied && cliExit === 0, `exit=${cliExit}`);
  check('CLI 授权后能看到脚本执行结果',
    cliOut.includes('CLI_PS_OK'), cliOut.slice(-160).replace(/\n/g, ' '));
}

let failure = null;
try {
  await main();
} catch (e) {
  failure = e;
  check('验证流程无异常', false, e.stack || String(e));
} finally {
  const passed = checks.filter((c) => c.ok).length;
  const lines = [
    '# 会话工作目录 / 工具循环 / 授权治理 · 端到端实机证据',
    '',
    `日期：2026-11-10 · 状态：**${failure || passed !== checks.length ? '部分通过 / 失败' : '全部通过'}** · 证据等级：本机实机（C）`,
    '',
    '## 方法',
    '',
    '`scripts/verify-agent-tools.mjs`：Node 标准库起一个 OpenAI 兼容 mock 服务（按用户消息文本返回预设 tool_calls），',
    '以独立 `APIARIST_DATA_DIR` 启动 `target/debug/apiarist.exe serve`，通过真实 loopback WS / JSON-RPC 跑完整链路；',
    '脚本模拟用户裁定 `permission/reply` 并统计请求次数，断言全部基于可回读的落盘文件、状态库消息与模型请求内容。',
    '',
    `- 临时数据目录：\`${base}\``,
    `- mock 模型服务：\`http://127.0.0.1:${port}/v1\``,
    `- 内核可执行文件：\`${exe}\``,
    `- 断言：${passed} / ${checks.length} 通过`,
    '',
    '## 断言结果',
    '',
    '| # | 断言 | 结果 | 观察 |',
    '|---|---|---|---|',
    ...checks.map((c, i) => `| ${i + 1} | ${c.name} | ${c.ok ? 'PASS' : 'FAIL'} | ${(c.detail || '').replace(/\|/g, '\\|').replace(/[\r\n]+/g, ' ').slice(0, 200)} |`),
    '',
    '## 内核启动日志（摘）',
    '',
    '```',
    ...kernelLog.join('').split(/\r?\n/).slice(0, 25),
    '```',
    '',
    '## 边界说明',
    '',
    '- 本验证使用 **mock 模型服务**返回预设 `tool_calls`；真实模型服务的 function calling 兼容性',
    '  （`tools` / `tool_choice` / 流式分片 / `tool_call_id`）未实测，不得据此宣称已在内网真实模型上跑通。',
    '- 本验证用的是**进程内约定级**门控（路径解析 + 授权 broker），不是 OS 级沙箱；',
    '  `run_script` 获批后由 PowerShell 执行，可触达工作目录之外，这是已明示的残余风险（ADR 0004 第 5 节仍 `OPEN`）。',
    '- GUI 授权面板**未做像素级人工取证**（代码已编译通过、协议层已验证）；CLI 终端确认已由断言覆盖（文本输出级，非人工交互取证）。',
    '',
  ];
  fs.writeFileSync(path.join(probeDoc, 'RESULT.md'), lines.join('\n'), 'utf8');
  console.log(`\n断言 ${passed}/${checks.length} 通过；证据已写入 ${path.join(probeDoc, 'RESULT.md')}`);
  try { ws?.close(); } catch {}
  try { server.close(); } catch {}
  try { kernel.kill(); } catch {}
  process.exit(failure || passed !== checks.length ? 1 : 0);
}
