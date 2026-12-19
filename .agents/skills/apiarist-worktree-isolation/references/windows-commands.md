# Windows 主机命令对照（PowerShell / Git Bash）

> `.agents/skills/apiarist-worktree-isolation/SKILL.md` 的命令以 bash 写法给出。
> 本仓也支持 Windows 原生开发（见 `scripts/build.bat`、`scripts/agent-service-smoke.ps1`），Windows 主机按本文执行。

## 两种执行壳

| 壳 | 适用 | 备注 |
|---|---|---|
| **Git Bash** | SKILL.md 里的 bash 代码块可直接照抄；`.sh` 门禁脚本（`check_rs_lines.sh`、`ui_test_inventory.sh`）、`.githooks/pre-commit` 必须用它 | 用 Git for Windows 自带的 `C:\Program Files\Git\bin\bash.exe`（或开始菜单 Git Bash），**不是** `WindowsApps\bash.exe` 那个 WSL 占位 |
| **PowerShell 7** | 交互与日常操作；下文把 bash 写法换成等价 PowerShell | 本环境 PowerShell 7.6；`python3` 不可用，用 `python`（本机实测 3.13） |

在 PowerShell 里跑 `.sh` 脚本：

```powershell
& 'C:\Program Files\Git\bin\bash.exe' scripts/check_rs_lines.sh
```

## 常用语法对照

| bash（SKILL.md） | PowerShell 等价 |
|---|---|
| `REPO=<repo-root>` | `$REPO = 'D:\codes\apiarist'` |
| `export VAR=value` | `$env:VAR = 'value'`（仅当前会话；会话结束失效） |
| `mkdir -p <path>` | `New-Item -ItemType Directory -Force -Path <path> \| Out-Null` |
| `grep -qE 'pat' file` | `Select-String -Path <file> -Pattern 'pat' -Quiet` |
| `test -z "$(git ...)"` | `-not (git ...)` |
| `rm -f <file>` | `Remove-Item -LiteralPath <file> -Force -ErrorAction SilentlyContinue` |
| `mktemp -u <prefix>.XXXXXX` | `Join-Path ([IO.Path]::GetTempPath()) ("<prefix>-" + [guid]::NewGuid().ToString('N'))` |
| `nproc` | `$env:NUMBER_OF_PROCESSORS` |
| `free -g` | `[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)` |
| `df -h <path>` | `[math]::Round((Get-PSDrive D).Free / 1GB)`（盘符按仓库所在盘） |
| `python3 ...` | `python ...` |
| `bash scripts/xxx.sh` | `& 'C:\Program Files\Git\bin\bash.exe' scripts/xxx.sh` |

## S0 前置检查（PowerShell）

```powershell
$REPO = 'D:\codes\apiarist'
if (-not (Select-String -Path "$REPO\.gitignore" -Pattern '^\.worktrees/$' -Quiet)) { '缺 .worktrees/' }
if (-not (Select-String -Path "$REPO\.gitignore" -Pattern '^\.cargo-target/$' -Quiet)) { '缺 .cargo-target/' }
git -C $REPO worktree list --porcelain
git -C $REPO config --get core.hooksPath
git -C $REPO fetch origin
git -C $REPO symbolic-ref --short HEAD
git -C $REPO status --short
# 容量探测（开波前实测，不抄历史数字）
$cs = Get-CimInstance Win32_ComputerSystem
"逻辑核=$env:NUMBER_OF_PROCESSORS 内存GB=$([math]::Round($cs.TotalPhysicalMemory / 1GB, 1))"
"空闲磁盘GB=$([math]::Round((Get-PSDrive D).Free / 1GB))"
```

## S2 取基线、建 worktree（PowerShell）

```powershell
$BASE = (git -C $REPO rev-parse HEAD).Trim()
git -C $REPO worktree add -b agent/J45 "$REPO\.worktrees\wt-1" $BASE
New-Item -ItemType Directory -Force -Path "$REPO\.cargo-target\wt-1" | Out-Null
```

路径 B（临时 index 脏快照，对主线零副作用）：

```powershell
$IDX = Join-Path ([IO.Path]::GetTempPath()) ("apiarist-base-index-" + [guid]::NewGuid().ToString('N'))
$env:GIT_INDEX_FILE = $IDX
git -C $REPO read-tree HEAD
git -C $REPO add -A
$TREE = (git -C $REPO write-tree).Trim()
$BASE = (git -C $REPO commit-tree $TREE -p HEAD -m "snapshot: W28 基线").Trim()
Remove-Item Env:GIT_INDEX_FILE -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $IDX -Force -ErrorAction SilentlyContinue
$BASE
```

注意：`GIT_INDEX_FILE` 是进程级环境变量，四条 git 命令之间不要插入别的 git 命令；
退出前清掉 `Env:GIT_INDEX_FILE`，否则后续在当前会话里的 git 命令会继续用临时索引。

## S3–S5 在 worktree 内做卡（PowerShell）

```powershell
Set-Location "$REPO\.worktrees\wt-1"
git symbolic-ref --short HEAD
$env:CARGO_TARGET_DIR = "$REPO\.cargo-target\wt-1"
python scripts/run_card.py --card J45
# 门禁
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
& 'C:\Program Files\Git\bin\bash.exe' scripts/check_rs_lines.sh
python scripts/unwrap_scan.py --gate
# 提交
git -C "$REPO\.worktrees\wt-1" add -A
git -C "$REPO\.worktrees\wt-1" commit -m "feat(scope): J45 <一句话>"
```

## S6–S7 合并与回收（PowerShell）

```powershell
git -C $REPO fetch origin
git -C $REPO merge --ff-only origin/main          # 仅主线落后时
git -C "$REPO\.worktrees\wt-1" merge main          # 主线在任务期间前进过时
git -C "$REPO" rev-parse HEAD                      # 记 $PRE
git -C $REPO merge --no-ff agent/J45 -m "merge: J45 (W28)"
# 冲突：git -C $REPO merge --abort
# 回收
git -C $REPO branch -d agent/J45
$WT = "$REPO\.worktrees\wt-1"
if (git -C $WT status --porcelain) { '槽位脏，先收尾' }
git -C $WT switch --detach (git -C $REPO rev-parse HEAD)
git -C $WT switch -c agent/J46
git -C $WT clean -xfd
```

## 容易踩的坑

- **`.sh` 脚本不要用 WSL 的 `bash` 跑**：仓库在 `D:\`，WSL 默认看不到或路径不同；用 Git for Windows 的 Bash。
- **路径引号**：仓库路径带空格时 `"$REPO\.worktrees\wt-1"` 必须加引号。
- **`python3` 不存在**：Windows 上 `python3` 可能落到 Microsoft Store 占位符，统一写 `python`。
- **环境变量不跨调用**：每次新的 PowerShell 进程都要重新 `$env:CARGO_TARGET_DIR = ...`。
- **`git -C` 输出带换行**：取值时 `.Trim()`，否则拼进路径或分支名会带尾随换行。