#!/usr/bin/env node
/**
 * research 产物 ↔ plans 源文 忠实度比对器（落地前核验闸门）
 *
 * 用途：把备份 research/ 的模型派生文档逐篇与对应源文比对，派生「无幻觉」核验数据，
 *       供人工逐篇裁定后再清理口径落地。判定全部来自真实比对，非硬编码。
 *
 * 检查项：
 *  - 占位符泄漏：模板 <...> 未填（应填实或标「（源文档未覆盖）」）
 *  - 诚实缺口：「（源文档未覆盖）」计数（越多越说明模型未编造）
 *  - 读数追溯：产物中的读数级数字（小数/百分比/带单位/≥3位整数）是否能在源文找到
 *  - claim 块：产物/源文 claim 计数 + 产物 claim key 清单
 *  - 旧口径普查：v0.3 / V03 / pi-sdlc / pi-more / workflow/ 等出现次数（供清理方案）
 *  - 结构：三锚点 ## 0/1/2 是否齐全
 *  - 篇幅比：产物正文/源文（仅信息项，篇幅≠幻觉）
 *
 * 用法：node scripts/verify-research.mjs [--only <src子串>] [--json]
 * 数据根：默认备份 D:/codes/_hamburger-cleanup-backup-20261111（可用 RESEARCH_BACKUP 覆盖）
 */
import fs from 'node:fs';
import path from 'node:path';

const BK = process.env.RESEARCH_BACKUP ?? 'D:/codes/_hamburger-cleanup-backup-20261111';
const CAT_NAMES = { knowledge: '知识系统', governance: '文档治理', agent: '智能体与意图', mcp: 'MCP协议与集成', roadmap: '演进路线', review: '评审与验证' };

// 从备份原始 build-research.mjs 解析权威 MANIFEST（src→cat→fn），避免手抄漂移
const manifestText = fs.readFileSync(path.join(BK, 'scripts', 'build-research.mjs'), 'utf8');
const MANIFEST = [...manifestText.matchAll(/\{\s*src:\s*'([^']+)',\s*cat:\s*'([^']+)',\s*fn:\s*'([^']+)'\s*\}/g)]
  .map((m) => ({ src: m[1], cat: m[2], fn: m[3] }));

const args = process.argv.slice(2);
const ONLY = args.includes('--only') ? args[args.indexOf('--only') + 1] : null;
const AS_JSON = args.includes('--json');

const norm = (s) => s
  .replace(/[０-９]/g, (d) => String.fromCharCode(d.charCodeAt(0) - 0xfee0))
  .replace(/(\d),(\d)/g, '$1$2')
  .toLowerCase();

function stripFrontmatter(md) {
  const m = /^---\n[\s\S]*?\n---\n?/.exec(md);
  return m ? md.slice(m[0].length) : md;
}
function stripMermaid(md) {
  return md.replace(/```mermaid[\s\S]*?```/g, '');
}
function stripDates(md) {
  return md.replace(/\d{4}-\d{2}-\d{2}(?:[T ]\d{2}:\d{2}(?::\d{2})?(?:\.\d+)?Z?)?/g, ' ');
}

/** 提取读数级数字（去 frontmatter/mermaid/日期/章节号/版本标签后），返回去重列表。
 *  章节号(## 3.1)、§引用、表格分隔线、v0.3 版本号都不是读数，必须先剔除避免假阳性。 */
function readingNumbers(content) {
  let body = stripDates(stripMermaid(stripFrontmatter(content)));
  body = body
    .replace(/^#{1,6}\s[^\n]*$/gm, '')        // 整行标题（含 ## 0. / ### 3.1 章节号）
    .replace(/§+\s*\d+(?:\.\d+)*/g, ' ')      // §3.9 / §4.2 交叉引用
    .replace(/(?:回填|参见|详见|见|升入|升|转入|转|入|第|参)\s*\d{1,2}(?:\.\d+)*/g, ' ') // 回填 8.2 / 第2节 等章节引用
    .replace(/第\s*\d+(?:\.\d+)*\s*[节章]/g, ' ')
    .replace(/\d{1,2}(?:\.\d+)?\s*[节章]/g, ' ')
    .replace(/v0\.3/gi, ' ')                  // 版本标签里的 0.3
    .replace(/^\|[\s:|-]+\|$/gm, '');         // 表格分隔线
  const out = new Set();
  const patterns = [
    /\d+\.\d+/g,
    /\d+(?:\.\d+)?\s*%/g,
    /\d+(?:\.\d+)?\s*(?:ms|毫秒|秒|s|字符|字节|次|条|个|篇|张|tokens?|kb|mb|gb|tb|万|亿)\b/gi,
    /\b\d{3,}\b/g,
  ];
  for (const re of patterns) {
    for (const m of body.matchAll(re)) {
      const raw = m[0].trim();
      const num = raw.replace(/\s*(%|ms|毫秒|秒|s|字符|字节|次|条|个|篇|张|tokens?|kb|mb|gb|tb|万|亿)$/i, '');
      if (num && num !== '0') out.add(raw);
    }
  }
  return [...out];
}

function claimBlocks(md) {
  return [...md.matchAll(/```claim\n([\s\S]*?)```/g)].map((m) => {
    const fields = {};
    for (const line of m[1].split('\n')) {
      const kv = /^(\w+):\s*(.*)$/.exec(line.trim());
      if (kv) fields[kv[1]] = kv[2];
    }
    return fields;
  });
}

function verify(item) {
  const rPath = path.join(BK, 'research', CAT_NAMES[item.cat], item.src);
  const sPath = path.join(BK, 'plans', item.src);
  if (!fs.existsSync(rPath)) return { item, error: `产物缺失 ${rPath}` };
  if (!fs.existsSync(sPath)) return { item, error: `源文缺失 ${sPath}` };
  const R = fs.readFileSync(rPath, 'utf8');
  const S = fs.readFileSync(sPath, 'utf8');
  const rBody = stripFrontmatter(R);
  const Sn = norm(S);

  // 占位符泄漏（去 mermaid 后残留的 <...>，排除 html 标签/比较箭头）
  const placeholders = [...stripMermaid(rBody).matchAll(/<[^>\n]{1,50}>/g)]
    .map((m) => m[0]).filter((t) => !/^<\/?(?:br|hr|b|i|em|strong|code|pre|span|div|sup|sub)>$/i.test(t) && !t.includes('--'));

  const uncovered = (rBody.match(/（源文档未覆盖）/g) || []).length;

  const nums = readingNumbers(R);
  const untraceable = nums.filter((n) => !Sn.includes(norm(n).replace(/\s*(%|ms|毫秒|秒|s|字符|字节|次|条|个|篇|张|tokens?|kb|mb|gb|tb|万|亿)$/i, '')));

  const rClaims = claimBlocks(R);
  const sClaims = claimBlocks(S);

  const brandingRe = /v0\.3|v03|pi-sdlc|pi-more|workflow\/|pi-native|pi 原生/gi;
  const brandingHits = [...rBody.matchAll(brandingRe)].map((m) => m[0]);
  const brandingCounts = {};
  for (const h of brandingHits) { const k = h.toLowerCase(); brandingCounts[k] = (brandingCounts[k] ?? 0) + 1; }

  const anchors = {
    goal: /^##\s*0\.\s*目标/m.test(rBody),
    decision: /^##\s*1\.\s*决策/m.test(rBody),
    conclusion: /^##\s*2\.\s*结论/m.test(rBody),
  };

  return {
    item,
    researchPath: path.relative(BK, rPath),
    sourcePath: path.relative(BK, sPath),
    bytes: { research: Buffer.byteLength(R), source: Buffer.byteLength(S) },
    ratio: +(rBody.length / Math.max(1, S.length)).toFixed(2),
    anchors,
    anchorsOk: anchors.goal && anchors.decision && anchors.conclusion,
    placeholders,
    uncovered,
    numbers: { total: nums.length, untraceable },
    claims: { research: rClaims.length, source: sClaims.length, researchKeys: rClaims.map((c) => c.key).filter(Boolean) },
    branding: { total: brandingHits.length, counts: brandingCounts },
  };
}

let list = MANIFEST;
if (ONLY) list = list.filter((m) => m.src.includes(ONLY) || (CAT_NAMES[m.cat] ?? '').includes(ONLY));
const results = list.map(verify);

if (AS_JSON) {
  console.log(JSON.stringify(results, null, 2));
} else {
  for (const r of results) {
    if (r.error) { console.log(`✖ ${r.item.src}: ${r.error}`); continue; }
    const flag = [];
    if (!r.anchorsOk) flag.push('锚点缺');
    if (r.placeholders.length) flag.push(`占位符${r.placeholders.length}`);
    if (r.numbers.untraceable.length) flag.push(`读数疑点${r.numbers.untraceable.length}`);
    console.log(`\n=== ${r.researchPath} ===`);
    console.log(`  源文 ${r.sourcePath} | 篇幅比 ${r.ratio}x | 锚点${r.anchorsOk ? '齐' : '缺'} | 未覆盖${r.uncovered} | claim 产${r.claims.research}/源${r.claims.source}`);
    console.log(`  旧口径 ${r.branding.total} 处: ${JSON.stringify(r.branding.counts)}`);
    console.log(`  读数 ${r.numbers.total} 个，源文不可追溯 ${r.numbers.untraceable.length}: ${JSON.stringify(r.numbers.untraceable.slice(0, 20))}`);
    if (r.placeholders.length) console.log(`  占位符泄漏: ${JSON.stringify(r.placeholders.slice(0, 10))}`);
    console.log(`  ${flag.length ? '⚠ 疑点: ' + flag.join(' / ') : '✓ 无硬伤信号（仍需人工读源文↔产物确认忠实度）'}`);
  }
  const hard = results.filter((r) => !r.error && (!r.anchorsOk || r.placeholders.length || r.numbers.untraceable.length));
  console.log(`\n汇总：${results.length} 篇，硬伤信号 ${hard.length} 篇，无硬伤 ${results.length - hard.length} 篇（无硬伤≠已确认忠实，需逐篇人工核验）`);
}