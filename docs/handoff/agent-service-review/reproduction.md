# 交接：最小复现步骤

前提：Windows（PowerShell 7 / pwsh）或 Linux；仓库 `D:\codes\apiarist`。所有命令在仓库根执行；策略文件与 journalDir 放仓库外。全量测试前清空 `APIARIST_CONFIG`。

## 1. 构建与启动隔离内核

```powershell
cargo build -p apiarist-cli
$env:APIARIST_DATA_DIR = "C:\Users\dev\AppData\Local\apiarist\data-orch-20261219"   # 独立数据目录（已有项目绑定）
# 或新建目录并先建项目：.\dist\apiarist-new.exe project new --name <name> --root-dir D:\codes\apiarist
Start-Process -FilePath dist\apiarist.exe -ArgumentList @("serve") -WindowStyle Hidden
# 等待 <data_dir>\endpoint.json 出现（port+token）
```

## 2. 准备仓库外策略（复制并修改 `docs/examples/agent-service.toml`）

最少字段：`callerId`、`journalDir`（仓库外）、`[policy] allowedProjects = ["<project-id>"]`、需要的 `allowTaskSubmit/allowTaskControl/...`、`allowExplicitModel`（默认 false）、`[models] localEndpoints = ["local-lan"]`（与内核模型端点 id 一致）。参考本轮实验策略：`C:\Users\dev\AppData\Local\apiarist\remediation-2026-12-19\efficiency-policy.toml`（不要提交）。

## 3. 发现与调用

```powershell
$env:APIARIST_DATA_DIR = "C:\Users\dev\AppData\Local\apiarist\data-orch-20261219"
$policy = "<仓库外策略.toml>"
.\dist\apiarist-new.exe agent tools --config $policy
.\dist\apiarist-new.exe agent call apiarist_capabilities --json '{}' --config $policy
.\dist\apiarist-new.exe agent call apiarist_project_list --json '{"projectId":"<project-id>"}' --config $policy
.\dist\apiarist-new.exe agent call apiarist_models --json '{}' --config $policy
# 提交（stdin JSON；显式 model 需 allowExplicitModel=true；localOnly=true 要求本地端点）
Get-Content -Raw -Encoding UTF8 .\target\remediation-2026-12-19\eff-submit-request.json | .\dist\apiarist-new.exe agent call apiarist_task_submit --json - --config $policy
.\dist\apiarist-new.exe agent call apiarist_task_status --json '{"projectId":"<id>","workflowId":"<wf>"}' --config $policy
.\dist\apiarist-new.exe agent call apiarist_task_result --json '{"projectId":"<id>","workflowId":"<wf>"}' --config $policy
.\dist\apiarist-new.exe agent call apiarist_task_control --json '{"projectId":"<id>","workflowId":"<wf>","taskId":"<tid>","action":"cancel","requestId":"c-1"}' --config $policy
.\dist\apiarist-new.exe agent call apiarist_events --json '{"projectId":"<id>","workflowId":"<wf>","waitSeconds":5}' --config $policy
```

## 4. MCP stdio、Python 示例与冒烟

```powershell
.\dist\apiarist-new.exe mcp serve --config $policy          # 供外部 MCP 客户端连接（stdio）
& D:\dev\python13\python.exe docs\examples\agent-service-mcp-python.py --apiarist dist\apiarist-new.exe --config $policy --list-tools
pwsh -NoProfile -File scripts\agent-service-smoke.ps1 -Apiarist dist\apiarist-new.exe -Config $policy
```

## 5. 测试与门禁

```powershell
Remove-Item Env:APIARIST_CONFIG -ErrorAction SilentlyContinue
cargo test -p apiarist-core --lib agent_service
cargo test -p apiarist-core --test agent_service -- --test-threads=1
cargo test -p apiarist-cli --test mcp_agent_service
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
& "C:\Program Files\Git\bin\bash.exe" scripts/check_rs_lines.sh
& D:\dev\python13\python.exe scripts\unwrap_scan.py --gate
& D:\dev\python13\python.exe scripts\check_docs.py --gate
& D:\dev\python13\python.exe scripts\gen_integration_manifest.py --check
```

## 6. 复现实验（§14）

见 `docs/research/agent-service-efficiency.md` §4：使用 `eff-submit-request.json` 提交同一任务、轮询 status 到终态、取 result 读 `metrics`；原始输出在 `target/remediation-2026-12-19/eff-*.json`。

## 7. GUI/内核生命周期人工步骤（§2.10）

1. 外部手动启动 `apiarist serve` 后打开桌面版并关闭窗口：外部 serve 进程应继续存活（`Get-Process apiarist`）。
2. 无外部 serve 时打开桌面版再关闭窗口：GUI 自拉的内核进程应随窗口退出消失（Windows Job Object `KILL_ON_JOB_CLOSE`）。
