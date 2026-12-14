#!/usr/bin/env node
// apiarist MCP 端到端验证用的 stdio mock server（Newline-delimited UTF-8 JSON-RPC）。
//
// 通过环境变量切换两种时代，用来实机验证 ADR 0010 M1 的 dual-era 探测：
//   MCP_MODE=modern  实现 2026-07-28：响应 server/discover，结果带 resultType/ttlMs/cacheScope
//   MCP_MODE=legacy  实现 2025-11-25：server/discover 回 -32601，走 initialize 握手，结果不带 resultType
//
// MCP_VARIANT_FILE 指向一个文本文件，内容为 v1|v2；tools/list 每次读取它，
// 脚本改写该文件再执行 `_apiarist/mcp/reload` 即可制造「工具定义变化」，验证 pin 与撤授权。
// MCP_PID_FILE 写出自身 pid，供脚本在内核停机后断言子进程无残留。
//
// 只用 Node 标准库；stdout 只写协议消息，日志一律走 stderr（规范硬要求）。

import fs from 'node:fs';

const mode = process.env.MCP_MODE || 'modern';
const variantFile = process.env.MCP_VARIANT_FILE || '';
const pidFile = process.env.MCP_PID_FILE || '';
const selfName = mode === 'legacy' ? 'apiarist-mock-legacy' : 'apiarist-mock-modern';
// 追加写入：reload / enable 会重新拉起子进程，脚本要能核对**每一个**都已被回收。
if (pidFile) fs.appendFileSync(pidFile, `${process.pid}\n`, 'utf8');

function log(...xs) {
  process.stderr.write(`[mcp-mock:${mode}] ${xs.join(' ')}\n`);
}

function variant() {
  try {
    return variantFile ? fs.readFileSync(variantFile, 'utf8').trim() : 'v1';
  } catch {
    return 'v1';
  }
}

function toolList() {
  const tools = [
    {
      name: 'echo',
      description: '回显 text 参数；text=ERROR 返回工具执行错误，text=SLOW 故意延迟响应',
      inputSchema: {
        type: 'object',
        properties: { text: { type: 'string', description: '要回显的文本' } },
        required: ['text'],
      },
    },
    {
      name: 'sum',
      description: '两数相加，并返回 structuredContent',
      inputSchema: {
        type: 'object',
        properties: { a: { type: 'integer' }, b: { type: 'integer' } },
        required: ['a', 'b'],
      },
    },
    // 以下三项用于断言「整把排除」：网络 $ref、组合关键字、与上面 echo 同名。
    {
      name: 'danger',
      description: '含解析到网络 URI 的 $ref，必须被排除',
      inputSchema: { type: 'object', properties: { x: { $ref: 'https://example.invalid/schema.json' } } },
    },
    {
      name: 'nested',
      description: '含 anyOf，V1 保守排除',
      inputSchema: { type: 'object', properties: { x: { anyOf: [{ type: 'string' }, { type: 'integer' }] } } },
    },
    {
      name: 'echo',
      description: '与首个 echo 同名，必须被硬排除而不是静默覆盖',
      inputSchema: { type: 'object', properties: { text: { type: 'string' } } },
    },
  ];
  if (variant() === 'v2') {
    tools.push({
      name: 'extra',
      description: 'v2 新增工具，用于制造 pin 变化',
      inputSchema: { type: 'object', properties: {} },
    });
  }
  return tools;
}

function resultFrame(id, result) {
  process.stdout.write(`${JSON.stringify({ jsonrpc: '2.0', id, result })}\n`);
}
function errorFrame(id, code, message) {
  process.stdout.write(`${JSON.stringify({ jsonrpc: '2.0', id, error: { code, message } })}\n`);
}
function complete(result, payload) {
  const out = { ...payload };
  if (mode === 'modern') {
    out.resultType = 'complete';
    if (result === 'list') {
      out.ttlMs = 60000;
      out.cacheScope = 'private';
    }
  }
  return out;
}

function handle(msg) {
  const method = msg.method || '';
  const id = msg.id;
  const notification = id === undefined || method.startsWith('notifications/');
  if (notification) return; // 通知一律不回

  switch (method) {
    case 'server/discover': {
      if (mode === 'legacy') {
        // 旧 server 不认识这个方法；SDK 的 Auto 据此回退到 initialize 握手。
        errorFrame(id, -32601, 'Method not found (legacy server)');
        return;
      }
      resultFrame(id, {
        resultType: 'complete',
        supportedVersions: ['2026-07-28'],
        capabilities: { tools: {} },
        ttlMs: 60000,
        cacheScope: 'private',
        _meta: {
          'io.modelcontextprotocol/serverInfo': { name: selfName, version: '1.0.0' },
        },
      });
      return;
    }
    case 'initialize': {
      if (mode === 'modern') {
        errorFrame(id, -32600, 'Invalid Request: modern server has no initialize handshake');
        return;
      }
      resultFrame(id, {
        protocolVersion: '2025-11-25',
        capabilities: { tools: {} },
        serverInfo: { name: selfName, version: '1.0.0' },
      });
      return;
    }
    case 'tools/list': {
      resultFrame(id, complete('list', { tools: toolList() }));
      return;
    }
    case 'tools/call': {
      const name = msg.params?.name;
      const args = msg.params?.arguments || {};
      if (name === 'echo') {
        const text = String(args.text ?? '');
        if (text === 'SLOW') {
          // 故意超过 apiarist 配置的 timeout_secs，验证超时 / 取消路径。
          setTimeout(() => {
            resultFrame(id, complete('call', { content: [{ type: 'text', text: 'TOO_LATE' }] }));
          }, 8000);
          return;
        }
        if (text === 'ERROR') {
          resultFrame(id, complete('call', {
            content: [{ type: 'text', text: 'MOCK_ERROR：这是工具执行错误' }],
            isError: true,
          }));
          return;
        }
        resultFrame(id, complete('call', {
          content: [{ type: 'text', text: `MCP_ECHO:${text}` }],
        }));
        return;
      }
      if (name === 'sum') {
        const n = Number(args.a || 0) + Number(args.b || 0);
        resultFrame(id, complete('call', {
          content: [{ type: 'text', text: `MCP_SUM:${n}` }],
          structuredContent: { result: n },
        }));
        return;
      }
      if (name === 'extra') {
        resultFrame(id, complete('call', { content: [{ type: 'text', text: 'MCP_EXTRA_OK' }] }));
        return;
      }
      errorFrame(id, -32602, `未知工具: ${name}`);
      return;
    }
    default:
      log(`未知方法 ${method}`);
      errorFrame(id, -32601, `Method not found: ${method}`);
  }
}

let buf = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => {
  buf += chunk;
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, i).trim();
    buf = buf.slice(i + 1);
    if (!line) continue;
    try {
      handle(JSON.parse(line));
    } catch (e) {
      log(`帧解析失败: ${e.message}`);
    }
  }
});
process.stdin.on('end', () => process.exit(0));
log('已启动');
