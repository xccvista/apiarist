//! intent 的文本资产与能力位：判定提示词文件、内置能力的登记与开关。

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use serde_json::json;

use crate::state::{CapabilityInput, Store};

/// 内置能力 id：`capabilities` 表主键的一部分，改不得。
pub(crate) const INTENT_CAPABILITY_ID: &str = "intent";

/// 判定提示词与词表。用户可改 `<data_dir>/intent/PROMPT.md`，改一字即生效。
const INTENT_PROMPT_MD: &str = r#"# 意图判定提示词（第一方能力 `intent`）

> 本文件影响**首轮对话的第一次模型调用**；改这里等于改所有新会话的首次判定。
> 词表必须与内核 `INTENT_VOCAB` 一致，词表外的值会被当作解析失败丢弃。

你是 apiarist 的意图判定器。阅读用户本轮输入，判断它属于下面哪一类，**只输出一个 JSON 对象**。

## 词表

- `coding-task`：要求改动代码或产出改动（实现、修复、重构、补测试）
- `explain`：只要解释、定位、评估、比对，不要求动文件
- `file-op`：以读 / 写 / 列目录为主的操作
- `run-cmd`：以执行命令、构建、跑测试为主
- `scope`：先要方案、任务拆分、范围与边界的界定
- `chat`：寒暄、致谢等与工程任务无关的内容
- `NONE`：信息不足，无法归入上述任一类

## 输出格式（严格 JSON：无代码围栏、无解释文字、不加别的字段）

{"intent":"coding-task","confidence":0.0,"reason":"不超过 60 字"}

`confidence` 取 0 到 1；判不准就给低分，**不要为了给出结论而勉强选一类**。
"#;

/// 在给定数据目录下定位提示词文件（参数化便于测试，口径同内置编排 skill）。
fn prompt_path_in(data_dir: &Path) -> PathBuf {
    data_dir.join("intent").join("PROMPT.md")
}

/// 提示词文件路径：`<data_dir>/intent/PROMPT.md`，与内置编排 skill 同一口径。
pub(super) fn intent_prompt_path() -> PathBuf {
    prompt_path_in(&crate::paths::data_dir())
}

/// 首次运行写入模板，返回文件路径；已存在不覆盖（保护用户改过的提示词）。
pub(super) fn ensure_prompt_file_at(data_dir: &Path) -> Result<PathBuf> {
    let path = prompt_path_in(data_dir);
    if path.exists() {
        return Ok(path);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("创建意图提示词目录失败：{}", parent.display()))?;
    }
    std::fs::write(&path, INTENT_PROMPT_MD)
        .with_context(|| format!("写入意图提示词模板失败：{}", path.display()))?;
    Ok(path)
}

/// 判定用的提示词：文件优先，读不到回落常量（回落必须告警，否则用户改了却没生效却无感）。
pub(super) fn intent_prompt() -> String {
    let path = intent_prompt_path();
    match std::fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => text,
        Ok(_) => {
            log::warn!("意图提示词文件为空，回落内置模板：{}", path.display());
            INTENT_PROMPT_MD.to_string()
        }
        Err(e) => {
            log::warn!(
                "读取意图提示词失败（回落内置模板）：{}：{e}",
                path.display()
            );
            INTENT_PROMPT_MD.to_string()
        }
    }
}

/// 登记能力位并显式启用；已登记则原样返回（不覆盖用户的启停选择）。
///
/// `kind` 必须是 `plugin`：`capability::assemble` 对 `kind=="skill"` 必挂一条
/// 斜杠命令，会把 `/intent` 凭空塞进命令面板。
pub(super) fn register_intent(store: &Store) -> Result<()> {
    if store
        .get_capability("plugin", INTENT_CAPABILITY_ID)?
        .is_some()
    {
        return Ok(());
    }
    let manifest = json!({
        "slug": INTENT_CAPABILITY_ID,
        "title": "意图识别",
        "description": "首轮与压缩后用当前会话模型判定任务类型，结论只作上下文注入",
    });
    store.register_capability(CapabilityInput {
        kind: "plugin",
        id: INTENT_CAPABILITY_ID,
        name: "意图识别",
        version: Some("1.0.0"),
        description: Some("主轮前用当前会话模型判定任务类型，结论只注入上下文，不参与判定。"),
        scope: "builtin",
        project_id: None,
        path: None,
        manifest: &manifest,
        triggers: &[],
        source: "builtin",
    })?;
    // 内置能力：注册即启用（类比内置编排 skill 与内置行业包）。FR-CAP-13 只约束
    // **第三方**能力的自动激活；第一方默认开启的理由与边界见 ADR 0018。
    store.set_capability_enabled("plugin", INTENT_CAPABILITY_ID, true)?;
    Ok(())
}

/// 启动时确保第一方意图能力就位：文本资产落 `data_dir`，能力位注册即启用。
pub(crate) fn ensure_intent_capability(store: &Store) -> Result<()> {
    // 文本资产先行：能力位在能力中心可见时，提示词文件必须已经可改。
    ensure_prompt_file_at(&crate::paths::data_dir())?;
    register_intent(store)
}

/// 开关位：关掉即整条旁路 no-op（能力中心页 `capability/enable` 即时生效）。
pub(super) fn intent_enabled(store: &Store) -> bool {
    match store.get_capability("plugin", INTENT_CAPABILITY_ID) {
        Ok(Some(row)) => row.enabled && row.status == "valid",
        Ok(None) => false,
        Err(e) => {
            log::warn!("读取意图能力开关失败（本轮按关闭处理）：{e}");
            false
        }
    }
}
