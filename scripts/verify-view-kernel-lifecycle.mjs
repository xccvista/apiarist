#!/usr/bin/env node
// apiarist-view ↔ apiarist.exe 生命周期绑定的实机验证（自包含，只用 Node 标准库 + PowerShell）。
//
// 验证四组事实：
//   A 冷启动：内核是视图的直接子进程、无控制台窗口、GUI 自身不弹控制台、协议可用；
//   B 正常关窗：内核随视图优雅退出、endpoint.json 清理、端口关闭；
//   C 强杀视图：Drop 来不及跑时 Job Object 仍把内核带走；
//   D 复用外部内核：视图不误杀别人手动启动的 serve，kernel/shutdown 可优雅收尾。
//
// 用法：node scripts/verify-view-kernel-lifecycle.mjs
//       APIARIST_VIEW_EXE / APIARIST_KERNEL_EXE 可指向 dist/ 等发布产物，验证实际交付的那一份
// 产物：docs/research/probes/2026-11-10-view-kernel-lifecycle/RESULT.md

import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import os from 'node:os';
import { spawn, execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
// 可指向 dist/ 等实际发布产物；APIARIST_KERNEL_EXE 同时会被 GUI 继承，用于定位内核
const viewExe = process.env.APIARIST_VIEW_EXE || path.join(root, 'target', 'debug', 'apiarist-view.exe');
const kernelExe = process.env.APIARIST_KERNEL_EXE || path.join(root, 'target', 'debug', 'apiarist.exe');
const stamp = new Date().toISOString().replace(/[:.]/g, '-');
const base = path.join(root, 'tmp', `verify-lifecycle-${stamp}`);
const dataDir = path.join(base, 'data');
const endpointFile = path.join(dataDir, 'endpoint.json');
const probeDoc = path.join(root, 'docs', 'research', 'probes', '2026-11-10-view-kernel-lifecycle');
for (const d of [dataDir, probeDoc]) fs.mkdirSync(d, { recursive: true });
const env = { ...process.env, APIARIST_DATA_DIR: dataDir };

const checks = [];
const facts = [];
const skips = [];
const spawnedPids = [];
const scenePids = [];
function check(name, ok, detail = '') {
  checks.push({ name, ok: !!ok, detail });
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ` —— ${detail}` : ''}`);
}
function skip(name, reason) {
  skips.push({ name, reason });
  console.log(`N/A   ${name} —— ${reason}`);
}
function fact(name, value) {
  facts.push({ name, value });
  console.log(`       · ${name}: ${value}`);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function waitFor(label, fn, timeoutMs = 12000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await fn()) return true;
    await sleep(150);
  }
  console.log(`       等待超时：${label}`);
  return false;
}

// ---------------------------------------------------------------------------
// PowerShell 辅助：-EncodedCommand 传脚本，规避引号 / here-string 换行问题
// ---------------------------------------------------------------------------
function ps(script) {
  // 关掉模块加载进度，否则 PowerShell 5.1 会把 CLIXML 进度记录写进输出流
  const full = `$ProgressPreference = 'SilentlyContinue';\n${script}`;
  const encoded = Buffer.from(full, 'utf16le').toString('base64');
  return execFileSync(
    'powershell.exe',
    ['-NoProfile', '-NonInteractive', '-EncodedCommand', encoded],
    { encoding: 'utf8', env, timeout: 30000 },
  ).trim();
}

const WIN_API = String.raw`
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class ApiaristWin {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  public static string AllWindows() {
    var rows = new List<string>();
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      var c = new StringBuilder(256); GetClassName(h, c, 256);
      var t = new StringBuilder(256); GetWindowText(h, t, 256);
      rows.Add(pid + "|" + (IsWindowVisible(h) ? "V" : "-") + "|" + c.ToString() + "|" + t.ToString());
      return true;
    }, IntPtr.Zero);
    return string.Join("\n", rows.ToArray());
  }
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static string ConsoleOwners() {
    var rows = new List<string>();
    EnumWindows((h, l) => {
      var sb = new StringBuilder(256);
      GetClassName(h, sb, 256);
      var cls = sb.ToString();
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (cls.IndexOf("Console", StringComparison.OrdinalIgnoreCase) >= 0 || cls.IndexOf("CASCADIA", StringComparison.OrdinalIgnoreCase) >= 0)
        rows.Add(pid + "|" + cls);
      return true;
    }, IntPtr.Zero);
    return string.Join("\n", rows.ToArray());
  }
  public static string TopWindows(uint target) {
    var rows = new List<string>();
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == target) {
        var c = new StringBuilder(256); GetClassName(h, c, 256);
        rows.Add(h.ToInt64() + "|" + (IsWindowVisible(h) ? "V" : "-") + "|" + c.ToString());
      }
      return true;
    }, IntPtr.Zero);
    return string.Join("\n", rows.ToArray());
  }
  public static bool CloseWindow(uint target) {
    bool sent = false;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == target) {
        PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero);
        sent = true;
        return false;
      }
      return true;
    }, IntPtr.Zero);
    return sent;
  }
}
"@
`;

function consoleOwners() {
  const out = ps(`${WIN_API}\n[ApiaristWin]::ConsoleOwners()`);
  return out.split(/\r?\n/).filter(Boolean).map((row) => {
    const [pid, cls] = row.split('|');
    return { pid: Number(pid), cls };
  });
}
function topWindows(pid) {
  const out = ps(`${WIN_API}\n[ApiaristWin]::TopWindows(${pid})`);
  return out.split(/\r?\n/).filter(Boolean);
}
function allWindows() {
  const out = ps(`${WIN_API}\n[ApiaristWin]::AllWindows()`);
  return out.split(/\r?\n/).filter(Boolean);
}
function closeWindow(pid) {
  return ps(`${WIN_API}\n[ApiaristWin]::CloseWindow(${pid})`).trim() === 'True';
}
function alive(pid) {
  if (!pid) return false;
  return ps(`[bool](Get-Process -Id ${pid} -ErrorAction SilentlyContinue)`).trim() === 'True';
}
function parentOf(pid) {
  const raw = ps(`(Get-CimInstance Win32_Process -Filter "ProcessId=${pid}").ParentProcessId`);
  return Number(raw.trim()) || null;
}
function kernelPids() {
  const raw = ps(`@(Get-CimInstance Win32_Process -Filter "Name='apiarist.exe'" | Select-Object -ExpandProperty ProcessId) -join ','`);
  return raw ? raw.split(',').map(Number).filter(Boolean) : [];
}
function killHard(pid) {
  if (!pid) return;
  try { ps(`Stop-Process -Id ${pid} -Force -ErrorAction SilentlyContinue`); } catch { /* 已退出 */ }
}

// PE 头 Subsystem：2 = WINDOWS_GUI，3 = WINDOWS_CUI（控制台）
function subsystem(file) {
  const b = fs.readFileSync(file);
  const pe = b.readUInt32LE(0x3c);
  if (b.toString('ascii', pe, pe + 4) !== 'PE\0\0') return -1;
  return b.readUInt16LE(pe + 24 + 68);
}

function portOpen(port) {
  return new Promise((resolve) => {
    const s = net.connect({ host: '127.0.0.1', port });
    s.setTimeout(400);
    s.on('connect', () => { s.destroy(); resolve(true); });
    s.on('error', () => resolve(false));
    s.on('timeout', () => { s.destroy(); resolve(false); });
  });
}
function endpoint() {
  try { return JSON.parse(fs.readFileSync(endpointFile, 'utf8')); } catch { return null; }
}
async function waitKernel() {
  const ok = await waitFor('内核就绪', async () => {
    const info = endpoint();
    return !!info && await portOpen(info.port);
  }, 20000);
  return ok ? endpoint() : null;
}
function startView() {
  // 不能用 windowsHide：STARTF_USESHOWWINDOW/SW_HIDE 会把 GPUI 主窗口也压成隐藏
  const c = spawn(viewExe, [], { env, detached: true, stdio: 'ignore' });
  c.unref();
  spawnedPids.push(c.pid);
  scenePids.push(c.pid);
  return c.pid;
}
function startKernel() {
  const c = spawn(kernelExe, ['serve'], { env, detached: true, stdio: 'ignore', windowsHide: true });
  c.unref();
  spawnedPids.push(c.pid);
  scenePids.push(c.pid);
  return c.pid;
}
/// 场景隔离：清掉上一场景残留的视图/内核，避免 pid 串场污染断言
async function resetScene() {
  for (const pid of scenePids) killHard(pid);
  await waitFor('场景残留进程退出', async () => scenePids.every((p) => !alive(p)), 8000);
  scenePids.length = 0;
  if (fs.existsSync(endpointFile)) fs.rmSync(endpointFile, { force: true });
}

// 最小 JSON-RPC：握手 → 一次请求（Node 24 的全局 WebSocket）
function rpc(port, token, method, params = {}) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
    const timer = setTimeout(() => { try { ws.close(); } catch { /* noop */ } reject(new Error('RPC 超时')); }, 5000);
    let authed = false;
    ws.onopen = () => ws.send(JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { token } }));
    ws.onmessage = (ev) => {
      const v = JSON.parse(String(ev.data));
      if (!authed && v.id === 1) {
        authed = true;
        ws.send(JSON.stringify({ jsonrpc: '2.0', id: 2, method, params }));
        return;
      }
      if (v.id === 2) {
        clearTimeout(timer);
        try { ws.close(); } catch { /* noop */ }
        resolve(v);
      }
    };
    ws.onerror = () => { clearTimeout(timer); reject(new Error('WebSocket 错误')); };
  });
}

// ---------------------------------------------------------------------------
// 场景
// ---------------------------------------------------------------------------
let viewPid = 0;
let kernPid = 0;
let info = null;

try {
  check('二进制齐备', fs.existsSync(viewExe) && fs.existsSync(kernelExe), `${viewExe} / ${kernelExe}`);
  check('独立数据目录且初始无运行信息', !fs.existsSync(endpointFile), dataDir);

  const viewSub = subsystem(viewExe);
  const kernSub = subsystem(kernelExe);
  check('apiarist-view.exe 是 GUI 子系统（自身不弹控制台）', viewSub === 2, `PE Subsystem=${viewSub}（2=GUI）`);
  check('apiarist.exe 仍是控制台程序（靠 CREATE_NO_WINDOW 抑制）', kernSub === 3, `PE Subsystem=${kernSub}（3=CUI）`);

  // ---- A 冷启动 -----------------------------------------------------------
  viewPid = startView();
  fact('视图 pid', viewPid);
  info = await waitKernel();
  check('打开视图后内核被自动拉起', !!info, info ? `port=${info.port} pid=${info.pid}` : 'endpoint.json / 端口未就绪');

  if (info) {
    kernPid = info.pid;
    check('视图进程仍在运行', alive(viewPid));
    check('内核进程存在', alive(kernPid));
    const parent = parentOf(kernPid);
    check('内核是视图的直接子进程（非分离进程）', parent === viewPid, `ParentProcessId=${parent}, view=${viewPid}`);

    // GPUI 窗口初始化可能晚于内核就绪，先等窗口出现再断言
    await waitFor('GUI 窗口出现', async () => topWindows(viewPid).length > 0, 20000);
    const wins = topWindows(viewPid);
    check('GUI 窗口已显示', wins.length > 0, wins.slice(0, 2).join(' ; ') || '无可见顶层窗口');
    fact('视图顶层窗口（含隐藏）', wins.join(' ; ') || '无');
    const ownedWins = allWindows().filter((r) => r.startsWith(`${viewPid}|`) || r.startsWith(`${kernPid}|`));
    fact('本组进程顶层窗口（含隐藏）', ownedWins.join(' ; ') || '无');

    const consoles = consoleOwners();
    const owned = consoles.filter((c) => c.pid === viewPid || c.pid === kernPid);
    check('视图与内核都没有控制台窗口', owned.length === 0,
      owned.length ? owned.map((c) => `${c.pid}:${c.cls}`).join(', ') : `当前系统控制台窗口 ${consoles.length} 个，均不属于本组进程`);

    const r = await rpc(info.port, info.token, 'session/list');
    check('内核协议可用（session/list）', !!r.result && Array.isArray(r.result.sessions),
      r.error ? r.error.message : `sessions=${r.result?.sessions?.length ?? '?'}`);

    // ---- B 正常关窗 -------------------------------------------------------
    const sent = closeWindow(viewPid);
    if (sent) {
      check('向视图主窗口投递 WM_CLOSE', true);
    } else {
      skip('向视图主窗口投递 WM_CLOSE（正常关窗路径）',
        '自动化会话无可见 GUI 窗口；改用强杀视图验证 Job 兜底，优雅路径由 D 场景的 kernel/shutdown 验证');
      killHard(viewPid);
    }
    const viewGone = await waitFor('视图退出', async () => !alive(viewPid), 12000);
    check('视图已退出', viewGone);
    const kernGone = await waitFor('内核退出', async () => !alive(kernPid), 8000);
    check('关闭视图后内核随之退出', kernGone);
    if (sent) {
      check('优雅停机清理了 endpoint.json', !fs.existsSync(endpointFile),
        fs.existsSync(endpointFile) ? '文件残留（可能是强杀路径）' : '已删除');
    } else {
      skip('正常关窗时优雅停机清理 endpoint.json', '本环境未走到正常关窗路径，不以强杀残留判失败');
    }
    check('端口已关闭', !(await portOpen(info.port)), `port=${info.port}`);
    fact('B 场景 endpoint.json 残留', fs.existsSync(endpointFile) ? '是' : '否');
  }

  // ---- C 强杀视图（Job Object 兜底） --------------------------------------
  await resetScene();
  viewPid = startView();
  const info2 = await waitKernel();
  check('C 场景：视图再次拉起内核', !!info2, info2 ? `port=${info2.port} pid=${info2.pid}` : '未就绪');
  if (info2) {
    const kern2 = info2.pid;
    const parent2 = parentOf(kern2);
    check('C 场景：内核仍为视图直接子进程', parent2 === viewPid, `ParentProcessId=${parent2}`);
    killHard(viewPid);
    check('C 场景：视图已被强杀（Drop 不会执行）', !alive(viewPid));
    const gone = await waitFor('强杀后内核退出', async () => !alive(kern2), 8000);
    check('强杀视图后内核也被带走（Job 兜底）', gone);
    check('C 场景：端口已关闭', !(await portOpen(info2.port)), `port=${info2.port}`);
    fact('C 场景 endpoint.json 残留', fs.existsSync(endpointFile) ? '是（强杀父进程，收尾代码未执行）' : '否');
  }

  // ---- E 强杀残留后直接再次打开（自恢复） --------------------------------
  // 刻意不删 endpoint.json：模拟用户强杀视图后直接再次双击，检验陈旧运行信息能被覆盖
  fact('E 场景：强杀后保留残留 endpoint.json', fs.existsSync(endpointFile) ? '是（保留用于验证）' : '否');
  viewPid = startView();
  const infoE = await waitKernel();
  check('E 场景：残留运行信息不妨碍再次拉起内核', !!infoE,
    infoE ? `port=${infoE.port} pid=${infoE.pid}` : '未就绪');
  if (infoE) {
    check('E 场景：新内核覆写了陈旧运行信息', endpoint()?.pid === infoE.pid,
      `endpoint.pid=${endpoint()?.pid}, 新内核 pid=${infoE.pid}`);
    const rE = await rpc(infoE.port, infoE.token, 'session/list');
    check('E 场景：新内核协议可用', !!rE.result && Array.isArray(rE.result.sessions));
    const eSent = closeWindow(viewPid);
    check('E 场景：正常关窗投递 WM_CLOSE', eSent);
    if (!eSent) killHard(viewPid);
    await waitFor('E 场景视图退出', async () => !alive(viewPid), 12000);
    const eGone = await waitFor('E 场景内核退出', async () => !alive(infoE.pid), 8000);
    check('E 场景：内核随视图退出', eGone);
    check('E 场景：endpoint.json 已清理', !fs.existsSync(endpointFile));
  }

  // ---- D 复用外部内核不误杀 ----------------------------------------------
  await resetScene();
  const externalPid = startKernel();
  const info3 = await waitKernel();
  check('D 场景：外部 apiarist serve 已就绪', !!info3 && info3.pid === externalPid,
    info3 ? `pid=${info3.pid}（预期 ${externalPid}）` : '未就绪');

  if (info3) {
    viewPid = startView();
    await sleep(2500);
    const pids = kernelPids();
    const ep = endpoint();
    check('D 场景：视图复用已有内核，没有重复拉起',
      ep?.pid === externalPid && parentOf(externalPid) !== viewPid && pids.includes(externalPid),
      `endpoint.pid=${ep?.pid}, external=${externalPid}, 全机 apiarist.exe=[${pids.join(',')}]`);
    check('D 场景：视图自身仍在运行', alive(viewPid));
    const dSent = closeWindow(viewPid);
    fact('D 场景视图关闭方式', dSent ? 'WM_CLOSE（正常关窗）' : '无可见窗口 → 强杀（仅用于验证不误杀）');
    if (!dSent) killHard(viewPid);
    await waitFor('D 场景视图退出', async () => !alive(viewPid), 12000);
    check('关闭视图后外部内核仍然存活（不误杀）', alive(externalPid), `pid=${externalPid}`);
    check('外部内核端口仍在服务', await portOpen(info3.port), `port=${info3.port}`);
    const r3 = await rpc(info3.port, info3.token, 'session/list');
    check('外部内核协议仍可用', !!r3.result && Array.isArray(r3.result.sessions));

    // kernel/shutdown 端点：验证优雅停机路径本身
    const r4 = await rpc(info3.port, info3.token, 'kernel/shutdown');
    check('kernel/shutdown 返回 ok', r4.result?.ok === true, JSON.stringify(r4.result ?? r4.error));
    const extGone = await waitFor('外部内核优雅退出', async () => !alive(externalPid), 8000);
    check('kernel/shutdown 让内核退出', extGone);
    check('优雅停机删除了 endpoint.json', !fs.existsSync(endpointFile));
    check('停机后端口关闭', !(await portOpen(info3.port)));
  }
} catch (e) {
  check('验证脚本执行未抛异常', false, e?.stack || String(e));
} finally {
  // 清理：脚本自己拉起的所有进程（避免残留污染本机）
  for (const pid of spawnedPids) killHard(pid);
  await sleep(300);
  for (const pid of spawnedPids) {
    if (alive(pid)) fact('清理后仍存活（需人工确认）', pid);
  }
}

// ---------------------------------------------------------------------------
// 证据文件
// ---------------------------------------------------------------------------
const passed = checks.filter((c) => c.ok).length;
const lines = [
  '# apiarist-view ↔ apiarist.exe 生命周期绑定 · 实机验证',
  '',
  `日期：${new Date().toISOString()}`,
  `命令：\`node scripts/verify-view-kernel-lifecycle.mjs\``,
  `二进制：\`${viewExe}\` / \`${kernelExe}\``,
  `数据目录：\`${dataDir}\`（独立于用户默认目录）`,
  '',
  `**结果：${passed}/${checks.length} 条断言通过${skips.length ? `，${skips.length} 项因环境限制标记 N/A` : ''}**`,
  '',
  '## 机制',
  '',
  '- `apiarist-view.exe`：`windows_subsystem = "windows"`，双击/启动均不带控制台；找不到内核时',
  '  以 `CREATE_NO_WINDOW` 把 `apiarist.exe serve` 作为**直接子进程**拉起（stdout/stderr 落 null）。',
  '- 子进程被放进 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 的 Windows Job Object：视图无论',
  '  正常关窗、panic、`process::exit` 还是被强杀，OS 关闭最后一个 Job 句柄时都会终止内核',
  '  及其子孙进程（含 `run_script` 拉起的 PowerShell）。',
  '- 正常关窗走 `kernel/shutdown` RPC → WS 连接主动收线 → axum graceful shutdown →',
  '  删除 `endpoint.json`；退不掉才 `Child::kill()`。',
  '- 强杀视图时 OS 直接终止内核，收尾代码来不及删 `endpoint.json`；下次启动先探测端口，',
  '  确认旧实例已死再拉起新内核并覆写该文件（E 场景实测自恢复）。',
  '- 复用外部手动 `apiarist serve` 时 guard 为借用态，视图关闭不干涉其生命周期。',
  '',
  '## 断言',
  '',
  '| # | 断言 | 结果 | 细节 |',
  '|---|---|---|---|',
  ...checks.map((c, i) => `| ${i + 1} | ${c.name} | ${c.ok ? 'PASS' : 'FAIL'} | ${String(c.detail || '').replace(/\|/g, '\\|').replace(/[\r\n]+/g, ' ').slice(0, 220)} |`),
  ...(skips.length ? [
    '',
    '## 未实测（N/A）',
    '',
    '| 项 | 原因 |',
    '|---|---|',
    ...skips.map((s) => `| ${s.name} | ${s.reason.replace(/\|/g, '\\|')} |`),
  ] : []),
  '',
  '## 观察到的事实',
  '',
  ...facts.map((f) => `- ${f.name}：${f.value}`),
  '',
  '## 边界',
  '',
  '- 本验证在宿主 Job（自动化 shell）内运行；Job 嵌套是否生效以「强杀视图后内核是否退出」的行为断言为准。',
  '- 「无控制台」由 PE Subsystem 静态检查 + 运行时 `ConsoleWindowClass` 窗口归属 pid 检查共同证明；',
  '  不排除终端复用（Windows Terminal / conhost 共享）等环境差异。',
  '- `kernel/shutdown` 只在 loopback + 握手 token 之后可达，信任边界与现有 RPC 一致；',
  '  本地任意持有 token 的进程可请求停机，未做二次确认。',
  '- 复用外部内核时**不会**随视图关闭；如需「总是关闭」，请勿预先手动启动 `apiarist serve`。',
  ...(skips.length ? [
    '- 本次自动化会话无可见 GUI 窗口，正常关窗（WM_CLOSE）路径**未实测**；用户真机上窗口可见，',
    '  建议人工关窗一次确认优雅停机与 `endpoint.json` 清理。强杀视图的回收路径已在 C 场景实测。',
  ] : []),
  '',
];
fs.writeFileSync(path.join(probeDoc, 'RESULT.md'), lines.join('\n'), 'utf8');
console.log(`\n${passed}/${checks.length} 断言通过；证据：${path.join(probeDoc, 'RESULT.md')}`);
process.exit(passed === checks.length ? 0 : 1);
