#!/usr/bin/env bash
# UI 测试资产盘点：无头语义层的覆盖面度量。
#
# 防的是「selector 覆盖面悄悄缩水」与资产被无声挪用。注意：测试的唯一要求是
# 准确可靠覆盖功能（2026-12-11 用户裁定），删除不可靠用例是正当修复，
# 本门禁只提示基线变化、由人复核删得是否有理，不禁止缩减。
# 口径（与 AGENTS.md 一致）：测试数以 cargo test 为准，这里只盘点结构性资产。
#
# 用法：
#   bash scripts/ui_test_inventory.sh          # 打表
#   bash scripts/ui_test_inventory.sh --gate   # 低于基线即失败（基线在下方 BASELINE_*）
set -euo pipefail
cd "$(dirname "$0")/.."

VIEW=crates/apiarist-view/src

gpui_tests=$(grep -rn "#\[gpui::test\]" "$VIEW" --include="*.rs" | wc -l | tr -d ' ')
# 真实视图测试基座：文件被改名/挪走时不能静默计 0，逐个显式探测（`ls` 缺文件会
# 直接让脚本在 set -e 下退出，历史上就因 tests_scenario.rs 拆成目录模块而整脚本失败）。
real_view_files=0
for f in "$VIEW"/ui/tests_real_view.rs \
         "$VIEW"/ui/tests_selector_contract.rs \
         "$VIEW"/ui/tests_scenario/mod.rs; do
  if [ -f "$f" ]; then real_view_files=$((real_view_files + 1)); fi
done
selectors=$(grep -c "pub(crate) const" "$VIEW"/ui/test_selectors.rs | tr -d ' ')
selector_sites=$(grep -rn "debug_selector" crates --include="*.rs" | grep -v tests | wc -l | tr -d ' ')
scenarios=$(ls crates/apiarist-view/tests/ui/scenarios/*.json 2>/dev/null | wc -l | tr -d ' ')

echo "UI 测试资产盘点"
echo "  #[gpui::test] 用例          : $gpui_tests"
echo "  真实视图测试文件            : $real_view_files / 3"
echo "  selector 契约表常量         : $selectors"
echo "  生产侧 debug_selector 挂点  : $selector_sites"
echo "  JSON 场景文件               : $scenarios"

# 基线：低于即说明覆盖被删/被改坏。只许上调。
# 2026-12-06 盘点（「点 X 出现 Y」用例落地后）：gpui::test 34、契约常量 16、场景 18。
# 2026-12-07 盘点（D9b/C5c 及编排波落盘后）：gpui::test 35、契约常量 23、场景 24。
# 生产侧挂点不设基线——它会随界面自然涨落，只作观测。
BASELINE_GPUI_TESTS=35
BASELINE_SELECTORS=23
BASELINE_SCENARIOS=24

gate=${1:-}
if [ "$gate" = "--gate" ]; then
  fail=0
  [ "$gpui_tests" -lt "$BASELINE_GPUI_TESTS" ] && { echo "FAIL: #[gpui::test] $gpui_tests < 基线 $BASELINE_GPUI_TESTS"; fail=1; }
  [ "$selectors" -lt "$BASELINE_SELECTORS" ] && { echo "FAIL: selector 常量 $selectors < 基线 $BASELINE_SELECTORS"; fail=1; }
  [ "$scenarios" -lt "$BASELINE_SCENARIOS" ] && { echo "FAIL: 场景文件 $scenarios < 基线 $BASELINE_SCENARIOS"; fail=1; }
  if [ "$fail" -eq 0 ]; then echo "PASS: UI 测试资产不低于基线"; else exit 1; fi
fi
