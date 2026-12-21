//! `apiarist_models` 工具声明：模型目录、能力画像、并发约束与变更通知。

use super::{object_schema, optional, Capability, ToolSpec};
use serde_json::json;

pub(super) fn models_tool_spec() -> ToolSpec {
    ToolSpec {
        name: "apiarist_models",
        title: "列出可用模型与能力画像",
        description: "列出内核当前可用模型（能力画像、推荐角色、并发上限与互斥组）、角色解析结果、默认路由、catalogRevision 与 notices。已下线模型不在 models[]，通知仅含 model/replacedBy。可选 sinceRevision 只取更新通知；地址已脱敏。",
        capability: Capability::Always,
        schema: object_schema(
            json!({ "sinceRevision": optional(json!({ "type": "integer", "minimum": 0 })) }),
            &[],
        ),
    }
}
