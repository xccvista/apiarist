param(
    [string]$Apiarist = "target/debug/apiarist.exe",
    [Parameter(Mandatory = $true)][string]$Config
)
# 对外 Agent 服务冒烟自检：要求内核已启动（apiarist serve 或桌面版）。
# 用法：pwsh scripts/agent-service-smoke.ps1 -Config D:/apiarist-data/agent-service.toml
$ErrorActionPreference = "Stop"
if (-not (Test-Path -LiteralPath $Apiarist)) { throw "找不到 apiarist 可执行文件: $Apiarist" }
if (-not (Test-Path -LiteralPath $Config)) { throw "找不到策略文件: $Config" }

$toolsRaw = & $Apiarist agent tools --config $Config
if ($LASTEXITCODE -ne 0) { throw "agent tools 退出码 $LASTEXITCODE" }
$tools = $toolsRaw | ConvertFrom-Json
if (-not $tools.ok) { throw "agent tools 失败: $($tools.error.code)" }
if (@($tools.result.tools).Count -lt 1) { throw "agent tools 未返回任何工具" }

$capRaw = '{}' | & $Apiarist agent call apiarist_capabilities --json - --config $Config
if ($LASTEXITCODE -ne 0) { throw "agent call apiarist_capabilities 退出码 $LASTEXITCODE" }
$cap = $capRaw | ConvertFrom-Json
if (-not $cap.ok) { throw "capabilities 失败: $($cap.error.code) $($cap.error.message)" }

$allowed = @($cap.result.policy.allowedProjects)
if ($allowed.Count -lt 1) { throw "capabilities.policy.allowedProjects 为空：策略未授权任何项目" }

[pscustomobject]@{
    ok = $true
    callerId = $cap.result.callerId
    serviceVersion = $cap.result.serviceVersion
    taskVisibility = $cap.result.policy.taskVisibility
    explicitModel = $cap.result.policy.capabilities.explicitModel
    allowedProjects = $allowed.Count
    toolCount = @($tools.result.tools).Count
    tools = @($tools.result.tools | ForEach-Object { $_.name })
} | ConvertTo-Json -Depth 4 -Compress