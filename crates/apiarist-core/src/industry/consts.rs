//! industry：consts。

pub const DECLARATION_GROUPS: [&str; 14] = [
    "identity",
    "entities",
    "lifecycle",
    "flows",
    "artifact",
    "evidence",
    "claims",
    "gates",
    "checkers",
    "toolgen",
    "actions",
    "sources",
    "surfaces",
    "permissions",
];

/// 内核能力 9 项（需求 §8.2.1）。
pub const KERNEL_CAPABILITIES: [&str; 9] = [
    "会话与上下文装配",
    "写裁决（唯一写句柄）",
    "审计账本",
    "资产与回收区",
    "授权与记忆",
    "模型路由",
    "编排调度",
    "知识投影账本",
    "视图宿主（webview 隔离）",
];

/// 接入 10 步（需求 §8.2.3）。
pub const ONBOARDING_STEPS: [&str; 10] = [
    "写 manifest：身份 / 行业 / 版本 / 依赖",
    "定义实体：跟踪什么 + 各自状态机",
    "声明生命周期：阶段 / 产出 / 进入条件",
    "声明业务流程：固定步骤 / 节奏 / 产物",
    "定义产物契约：格式 / 字段 / 语义 / 校验",
    "声明证据与检查工具：机械校验 + 跨模型比对",
    "声明裁定语义：claim / unknown / 冲突 / RTM",
    "配置阶段门与权限：阻断还是提示，哪些需确认",
    "补齐缺失工具：缺口 → 生成 / 沙箱 / 审批",
    "绑定数据源与界面：三档边界 + 隔离 surface",
];
