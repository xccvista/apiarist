# ADR 0023：便携（portal）形态——免安装、数据根限定释放目录（用户裁定 2026-12-12）

**状态**：`USER` 裁定 2026-12-12。用户原文（要点）：

> 如果将 apiarist 的定位，作为一个 portal，免安装的，跨平台的。配置文件，生成产物，都限制在释放的目录。需要进行怎么样的处理？

> 按照上文所用建议进行处理，然后 build 之类的先处理 linux，后续我将源码 clone 到 windows 下再做 mac 部分。

本 ADR 记录**便携形态裁定与平台矩阵**，不证明各平台产物已验证。重开 [ADR 0012](0012-ubuntu-26-platform-pivot.md) P1/P2 中「不承诺 Windows / macOS 跨平台」一条（见 D9）；0012 的其余裁定（原生 GUI、GPUI 选型、分进程 + loopback WS、内核唯一权威）不受影响。

---

## 1. 裁定

| # | 裁定 | 落地含义 |
|---|---|---|
| **D1** | 定位 = portal / 免安装：解压即用，无安装器、不写注册表、不做系统级登记 | 释放目录布局见 §2；升级 = 覆盖二进制、保留 `data/` |
| **D2** | 便携标记 = 可执行文件同目录的 `APIARIST_PORTABLE` 空标记文件 | `paths::data_dir()` 解析顺序：`APIARIST_DATA_DIR`（测试 / 逃生通道，最高）> 便携标记 > 平台默认。不用「exe 目录可写就自动用」的自动规则——开发时从 `target/debug` 启动会污染仓库 |
| **D3** | 便携模式数据根 = `<释放目录>/data` | 状态库 / endpoint.json / kernel.pid / logs / workspaces / worktrees / view-state 全部自动跟随：它们都从 `paths::data_dir()` 单点派生 |
| **D4** | 释放目录不可写 → **显式报错并写启动日志，绝不静默回落平台默认目录** | 回落即背叛隔离承诺。exFAT/FAT32 无 POSIX 权限位，`restrict_dir`/`restrict_file` 为空操作，`endpoint.json` 的握手 token 失去文件权限保护——此边界写入 README，不在代码层解决 |
| **D5** | 便携模式下 `apiarist.toml` 候选**只限释放目录内**（外加 `$APIARIST_CONFIG` 显式覆盖） | 砍掉「cwd / exe 逐级向上」搜索，杜绝捡到释放目录之外的无关配置；隔离承诺不留洞 |
| **D6** | 不自动迁移存量 `~/.apiarist` | data_dir 内部布局稳定，迁移 = 把 `~/.apiarist` 内容整体拷入 `data/`，一行文档说清；将来有批量诉求再加 `apiarist import` CLI 子命令 |
| **D7** | 第三方副作用（npm/npx 缓存、git 全局配置、OS 临时目录）**不收编**，只声明边界 | v1 只保证 apiarist 自身写入全落 `data/`。强行注入各工具缓存环境变量会引入重复下载与行为怪异，属打地鼠 |
| **D8** | 项目级 `.apiarist/` 骨架留在用户项目仓库，不并入释放目录 | 那是项目隔离语义（`project_dir::scaffold_at`），与便携形态正交 |
| **D9** | 平台矩阵分阶段：**P0 Linux x64**（本批落地）→ **P1 Windows**（用户在 Windows 机原生构建，代码 `cfg(windows)` 分支保留不删）→ **P2 macOS**（需 Apple 机器构建；签名 / 公证是独立决策点） | 构建脚本先处理 Linux（修 `build.sh` 产物命名缺口 + 新增 `package.sh`）；CI 矩阵后置到平台面扩大再引入 |

## 2. 释放目录布局（P0 Linux，`scripts/package.sh` 产出）

```
apiarist-<版本>-linux-<arch>/
├── apiarist            # apiarist-cli（含内核 serve）
├── apiarist-view       # GPUI 视图（自动拉起同目录内核）
├── APIARIST_PORTABLE   # 便携标记（空文件，D2）
├── apiarist.toml       # 配置模板（脚本内联生成，不含任何真实密钥）
├── VERSION         # 版本 + git commit + 构建日期
├── NOTICE.txt      # 许可与第三方组件声明
└── data/           # 数据根（发布包内为空；ensure_data_dir 运行时自建）
```

- 打包格式：Linux 用 `tar.gz`（保留可执行位；zip 跨平台解压常丢权限位），Windows（P1）用 `zip`。
- 每包附 `SHA256SUMS`；包内绝不含运行态产物（`apiarist.db`、`endpoint.json`、`kernel.pid`、日志）。
- 仓库根 `apiarist.toml` 是用户真实配置（可能含明文密钥），**打包脚本不得直接拷贝**，一律用内联脱敏模板。

## 3. 边界与风险（文档如实声明，不在代码层兜底）

| 面 | 边界 |
|---|---|
| Linux | 视图依赖系统层 Vulkan ICD + GPU 驱动、fontconfig 与中文字体；这些无法塞进释放目录，缺失即视图起不来（硬件 / 驱动边界） |
| Windows（P1） | MSVC 目标依赖 VC++ 运行库（现代系统自带）；未签名 exe 触发 SmartScreen 提示 |
| macOS（P2） | 未签名二进制被 Gatekeeper quarantine 拦截；从 zip 直接运行触发 App Translocation（只读随机挂载），与 D4 可写性校验冲突时显式报错。真正免安装体验需开发者账号签名 + 公证，届时单独裁定 |
| 可选依赖 | git（worktree 隔离）、Node/npx（playwright 浏览器桥）缺失时已有优雅降级，README 列明即可 |
| 多实例 | 同一释放目录只能跑一个实例（`data/endpoint.json` + `kernel.pid` 单实例判定）；同一机器可放多份释放目录，各自独立数据互不冲突 |

## 4. 与 ADR 0012 的关系

0012 P1（唯一目标 = Ubuntu 26.04）由本 ADR D9 重开为分阶段矩阵；0012 P2（Windows 后置）调整为「P1 阶段在 Windows 机原生构建」。0012 §3 登记的「build.sh 唯一入口、产物 dist/apiarist」待实现项随本批落地。0012 的历史证据口径（P5）不变。

## 5. 关联

[paths.rs](../../crates/apiarist-core/src/paths.rs) · [config/mod.rs](../../crates/apiarist-core/src/config/mod.rs) · [scripts/build.sh](../../scripts/build.sh) · [scripts/package.sh](../../scripts/package.sh) · [ADR 0012](0012-ubuntu-26-platform-pivot.md) · [ADR 0007](0007-view-kernel-lifecycle.md)（视图 ↔ 内核同目录兄弟二进制机制，便携形态直接复用）
