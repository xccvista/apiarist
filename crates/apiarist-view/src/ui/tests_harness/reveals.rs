//! 「点 X 出现 Y」表：按条件才出现的节点由哪个触发器点开、再点哪里收回。
//!
//! 与 [`survey`](super::survey) 的默认态清单同一份职责，只是这里每项要多点几下。
//! 用例见 `ui/tests_view_surfaces.rs::revealed_nodes_open_and_close`。

/// 「点 X 出现 Y」表的一条：在 `view` 视图、`scene` 场景下，先点完 `pre`，
/// 再点 `trigger`，`appears` 必须出现；点 `close` 后 `gone` 必须消失。
pub(crate) struct Reveal {
    pub view: &'static str,
    /// `session_two` 或 `rail_only`（与场景 JSON 的 `scene` 同名）。
    pub scene: &'static str,
    pub pre: &'static [&'static str],
    pub trigger: &'static str,
    pub appears: &'static [&'static str],
    pub close: &'static str,
    pub gone: &'static [&'static str],
}

const S2: &str = "session_two";
const S1: &str = "rail_only";

/// 单条构造，省掉结构体字面量的噪声。
const fn r(
    view: &'static str,
    scene: &'static str,
    pre: &'static [&'static str],
    trigger: &'static str,
    appears: &'static [&'static str],
    close: &'static str,
    gone: &'static [&'static str],
) -> Reveal {
    Reveal {
        view,
        scene,
        pre,
        trigger,
        appears,
        close,
        gone,
    }
}

#[rustfmt::skip]
pub(crate) const REVEALS: &[Reveal] = &[
    // —— 会话：弹窗族（开 → 关，关完根节点收回）——
    r("chat", S2, &[], "new-session", &[ "modal-card", "new-session-cancel", "new-session-submit", "dir-pick-new-session", ], "new-session-cancel", &["modal-card"]),
    r("chat", S2, &["session-s1"], "chat-rename", &["modal-card", "rename-session-save", "rename-session-cancel"], "rename-session-cancel", &["modal-card"]),
    r("chat", S2, &["session-s1"], "apiarist-end-session", &["modal-card", "end-session-confirm", "end-session-cancel"], "end-session-cancel", &["modal-card"]),
    r("chat", S2, &["session-s1"], "cfg-model", &["modal-card", "switch-model-close"], "switch-model-close", &["modal-card"]),
    r("chat", S2, &["session-s1"], "chat-model-pill", &["modal-card", "switch-model-close"], "switch-model-close", &["modal-card"]),
    r("chat", S2, &["session-s1"], "chat-dir-pill", &[ "modal-card", "rebind-save", "rebind-cancel", "dir-pick-rebind-session", ], "rebind-cancel", &["modal-card"]),
    r("chat", S2, &["session-s1"], "chat-spec-pill", &["modal-card", "spec-picker-close"], "spec-picker-close", &["modal-card"]),
    r("chat", S2, &["session-s1"], "insp-dir-rebind", &["modal-card", "rebind-save"], "rebind-cancel", &["modal-card"]),
    r("chat", S2, &[], "project-pill", &["modal-card", "project-switch-close"], "project-switch-close", &["modal-card"]),
    // —— 会话：两栏折叠（收起后出现展开条，再点收回）——
    r("chat", S2, &[], "apiarist-sess-col-collapse", &["apiarist-sess-col-expand"], "apiarist-sess-col-expand", &["apiarist-sess-col-expand"]),
    r("chat", S2, &["session-s1"], "apiarist-insp-collapse", &["apiarist-insp-expand"], "apiarist-insp-expand", &["apiarist-insp-expand"]),
    // —— 其余视图：新增表单的展开 / 收起 ——
    r("knowledge", S1, &[], "kn-new-card", &["kn-new-card-confirm"], "kn-new-card", &["kn-new-card-confirm"]),
    r("knowledge", S1, &[], "kn-new-src", &["kn-new-src-confirm"], "kn-new-src", &["kn-new-src-confirm"]),
    // 知识页 spec 页签：切过去「新建需求」入口出现，切回概览即收回。
    r("knowledge", S1, &[], "kn-tab-spec", &["kn-new-spec"], "kn-tab-overview", &["kn-new-spec"]),
    r("orchestration", S1, &[], "orch-create-toggle", &["orch-create-submit", "orch-task-add"], "orch-create-toggle", &["orch-create-submit", "orch-task-add"]),
    r("orchestration", S1, &[], "orch-new-sched", &["orch-new-sched-confirm"], "orch-new-sched", &["orch-new-sched-confirm"]),
    r("assets", S1, &[], "asset-register-toggle", &["asset-register-confirm", "dir-pick-asset-file"], "asset-register-toggle", &["asset-register-confirm"]),
    // 设置页角色区块：点「新建角色」展开编辑器，空编辑器（未修改）点取消直接收回。
    r("settings", S1, &[], "role-create", &["role-editor", "role-editor-name", "role-editor-model", "role-editor-prompt", "role-editor-save"], "role-editor-cancel", &["role-editor", "role-editor-save"]),
];
