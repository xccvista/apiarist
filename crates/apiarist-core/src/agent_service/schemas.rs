//! MCP 工具清单与输入 Schema（对外稳定契约）。

use serde_json::{json, Value};

mod models_tool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Always,
    TaskSubmit,
    TaskControl,
    KnowledgeQuery,
    KnowledgePropose,
}

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub capability: Capability,
    pub schema: Value,
}

pub(super) fn object_schema(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

/// 可选字段：与运行时一致——省略等价于 null；显式传 `""`/空白串仍由运行时拒绝。
pub(super) fn optional(mut schema: Value) -> Value {
    match schema.get_mut("type") {
        Some(Value::String(kind)) => {
            schema["type"] = json!([kind.clone(), "null"]);
        }
        Some(Value::Array(kinds)) => kinds.push(Value::String("null".to_string())),
        _ => {}
    }
    if let Some(Value::Array(values)) = schema.get_mut("enum") {
        if !values.iter().any(Value::is_null) {
            values.push(Value::Null);
        }
    }
    schema
}

fn id_string(description: &str) -> Value {
    json!({
        "type": "string",
        "minLength": 1,
        "pattern": "\\S",
        "description": description
    })
}

fn req_id_field() -> Value {
    json!({
        "type": "string",
        "minLength": 1,
        "maxLength": 128,
        "pattern": "\\S",
        "description": "调用方生成的幂等键；同一键重放返回同一回执"
    })
}

fn ask_branch_task_schema() -> Value {
    object_schema(
        json!({
            "title": id_string("后续任务标题"),
            "kind": { "type": "string", "enum": ["llm", "command"], "default": "llm" },
            "command": id_string("仅 kind=command 必填"),
            "model": id_string("可选；显式模型名")
        }),
        &["title"],
    )
}

fn ask_schema() -> Value {
    let branches = json!({
        "type": "object",
        "additionalProperties": {
            "type": "array",
            "minItems": 1,
            "items": ask_branch_task_schema()
        }
    });
    let properties = json!({
        "question": id_string("问题文本"),
        "options": { "type": "array", "minItems": 1, "items": id_string("选项文案") },
        "multi": { "type": "boolean" },
        "default_choice": id_string("默认选项，必须属于 options"),
        "human_timeout_ms": { "type": "integer", "minimum": 1 },
        "branches": branches
    });
    optional(object_schema(
        properties,
        &["question", "options", "branches"],
    ))
}

pub fn tool_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "apiarist_capabilities",
            title: "服务能力与策略",
            description: "查看当前外部调用者身份、已授权项目、已开启能力、限制与可引用知识授权名。不返回内核 token、路径或密钥。",
            capability: Capability::Always,
            schema: object_schema(json!({}), &[]),
        },
        ToolSpec {
            name: "apiarist_project_list",
            title: "列出已授权项目",
            description: "列出本调用者被允许访问的项目（只含 id/名称/状态等公开字段，不含本地路径）。",
            capability: Capability::Always,
            schema: object_schema(json!({}), &[]),
        },
        models_tool::models_tool_spec(),
        ToolSpec {
            name: "apiarist_task_submit",
            title: "提交任务（创建编排）",
            description: "按 requestId 幂等提交一组子任务到内核编排。返回受理回执；回执不等于完成，需轮询 task_status / task_result。",
            capability: Capability::TaskSubmit,
            schema: object_schema(
                json!({
                    "requestId": req_id_field(),
                    "projectId": id_string("已授权项目 id"),
                    "title": { "type": "string", "minLength": 1, "maxLength": 200, "pattern": "\\S", "description": "工作流标题" },
                    "tasks": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 5,
                        "items": {
                            "type": "object",
                            "properties": {
                                "title": { "type": "string", "minLength": 1, "maxLength": 200, "pattern": "\\S" },
                                "description": optional(json!({ "type": "string", "maxLength": 20000 })),
                                "kind": optional(json!({ "type": "string", "enum": ["llm", "command", "human"], "default": "llm" })),
                                "model": optional(id_string("可选；显式模型名")),
                                "role": optional(id_string("可选；角色绑定名")),
                                "command": optional(json!({ "type": "string", "minLength": 1, "pattern": "\\S", "description": "仅 kind=command 且策略允许时可用" })),
                                "deps": optional(json!({ "type": "array", "items": { "type": "integer", "minimum": 0 } })),
                                "ask": ask_schema()
                            },
                            "required": ["title"],
                            "additionalProperties": false
                        }
                    },
                    "mode": optional(json!({ "type": "string", "enum": ["fanout", "pipeline", "copilot", "custom"] })),
                    "joinSemantics": optional(json!({ "type": "string", "enum": ["all", "any", "quorum"] })),
                    "concurrency": optional(json!({ "type": "integer", "minimum": 1, "maximum": 5 })),
                    "isolation": optional(json!({ "type": "string", "enum": ["none", "worktree"] })),
                    "knowledgeRef": optional(id_string("本地受信策略登记的受控知识授权名")),
                    "localOnly": optional(json!({ "type": "boolean", "description": "要求所有模型解析结果保持在本地端点" })),
                    "budgetMs": optional(json!({ "type": "integer", "minimum": 1000, "maximum": 600000 }))
                }),
                &["requestId", "projectId", "title", "tasks"],
            ),
        },
        ToolSpec {
            name: "apiarist_task_status",
            title: "查询任务与工作流状态",
            description: "按项目查询工作流 / 任务状态、终态判定与 epoch；不含大段产物。",
            capability: Capability::Always,
            schema: {
                let mut schema = object_schema(
                    json!({
                        "projectId": id_string("已授权项目 id"),
                        "workflowId": optional(id_string("编排 scope id")),
                        "taskId": optional(id_string("任务 id"))
                    }),
                    &["projectId"],
                );
                schema["anyOf"] = json!([
                    { "required": ["workflowId"] },
                    { "required": ["taskId"] }
                ]);
                schema
            },
        },
        ToolSpec {
            name: "apiarist_task_result",
            title: "获取任务结果",
            description: "读取任务终态后的声明、证据与产物（受大小上限截断）；未终态时返回 terminal=false。",
            capability: Capability::Always,
            schema: {
                let mut schema = object_schema(
                    json!({
                        "projectId": id_string("已授权项目 id"),
                        "taskId": optional(id_string("任务 id")),
                        "workflowId": optional(id_string("编排 scope id"))
                    }),
                    &["projectId"],
                );
                schema["anyOf"] = json!([
                    { "required": ["taskId"] },
                    { "required": ["workflowId"] }
                ]);
                schema
            },
        },
        ToolSpec {
            name: "apiarist_events",
            title: "读取编排事件与模型目录事件",
            description: "按 seq 游标增量读取项目编排事件，可用 waitSeconds 做有界长轮询；返回新游标与 hasMore。可选 afterRevision（非负整数）开启模型目录事件通道：同时返回 modelEvents[]（model.added/model.retired/model.changed，仅 revision/type/endpointId/model/replacedBy）、catalogRevision、modelCursor 与 modelHasMore；退役事件不携带画像或观测字段。",
            capability: Capability::Always,
            schema: object_schema(
                json!({
                    "projectId": id_string("已授权项目 id"),
                    "workflowId": optional(id_string("编排 scope id")),
                    "taskId": optional(id_string("任务 id")),
                    "afterSeq": optional(json!({ "type": "integer", "minimum": 0, "default": 0 })),
                    "afterRevision": optional(json!({ "type": "integer", "minimum": 0, "description": "模型目录 revision 游标；传入后返回 modelEvents/catalogRevision/modelCursor/modelHasMore" })),
                    "limit": optional(json!({ "type": "integer", "minimum": 1, "maximum": 200, "default": 50 })),
                    "waitSeconds": optional(json!({ "type": "integer", "minimum": 0, "maximum": 60, "default": 0 }))
                }),
                &["projectId"],
            ),
        },
        ToolSpec {
            name: "apiarist_task_control",
            title: "取消或重试任务",
            description: "对已授权项目内的任务发起取消（cancel）或重试（retry）；未开启该能力时一律拒绝。",
            capability: Capability::TaskControl,
            schema: object_schema(
                json!({
                    "requestId": req_id_field(),
                    "projectId": id_string("已授权项目 id"),
                    "taskId": id_string("任务 id"),
                    "action": { "type": "string", "enum": ["cancel", "retry"] }
                }),
                &["requestId", "projectId", "taskId", "action"],
            ),
        },
        ToolSpec {
            name: "apiarist_knowledge_query",
            title: "查询外部可见知识投影",
            description: "只返回本地策略允许对外节点的已发布当前句子；剔除内部路径、行号、哈希与证据元数据，受字节上限约束。",
            capability: Capability::KnowledgeQuery,
            schema: object_schema(
                json!({
                    "projectId": id_string("已授权项目 id"),
                    "specId": id_string("需求 id"),
                    "nodeIds": optional(json!({ "type": "array", "minItems": 1, "items": { "type": "string", "minLength": 1, "pattern": "\\S" }, "description": "必须是已授权节点的子集" })),
                    "maxBytes": optional(json!({ "type": "integer", "minimum": 256, "description": "可选；不超过策略上限" }))
                }),
                &["projectId", "specId"],
            ),
        },
        ToolSpec {
            name: "apiarist_knowledge_propose",
            title: "提交知识候选",
            description: "仅创建待人工裁定的草稿候选卡，不修改已发布结论、快照或裁决；返回候选 id。",
            capability: Capability::KnowledgePropose,
            schema: object_schema(
                json!({
                    "requestId": req_id_field(),
                    "projectId": id_string("已授权项目 id"),
                    "specId": id_string("需求 id"),
                    "title": { "type": "string", "minLength": 1, "maxLength": 200, "pattern": "\\S" },
                    "body": { "type": "string", "minLength": 1, "pattern": "\\S" },
                    "snapshotId": optional(id_string("可选；省略取该需求最新快照"))
                }),
                &["requestId", "projectId", "specId", "title", "body"],
            ),
        },
    ]
}

pub fn spec_by_name(name: &str) -> Option<ToolSpec> {
    tool_specs().into_iter().find(|s| s.name == name)
}

/// 按策略判定能力开关（MCP 工具清单与 CLI 清单共用同一口径）。
pub fn capability_enabled(config: &super::config::ServiceConfig, cap: Capability) -> bool {
    match cap {
        Capability::Always => true,
        Capability::TaskSubmit => config.policy.allow_task_submit,
        Capability::TaskControl => config.policy.allow_task_control,
        Capability::KnowledgeQuery => config.policy.allow_knowledge_query,
        Capability::KnowledgePropose => config.policy.allow_knowledge_propose,
    }
}

/// 当前策略下对调用方可见的工具。
pub fn enabled_tool_specs(config: &super::config::ServiceConfig) -> Vec<ToolSpec> {
    tool_specs()
        .into_iter()
        .filter(|spec| capability_enabled(config, spec.capability))
        .collect()
}
