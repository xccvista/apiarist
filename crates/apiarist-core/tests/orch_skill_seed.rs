//! C8+D6/OD6A 行为验收：SKILL.md 落盘的版本比较（经 pub 面 `ensure_orch_skill`）。
//!
//! 不写内联单测的原因：`builtin_skill.rs` 行数余量已被 1.3.0 正文用满（门禁 <300），
//! 且标记解析 / 按段比较 / 备份覆盖都是内部实现，公开函数行为可全覆盖。

use apiarist_core::capability::{
    ensure_orch_skill, orch_skill_dir, ORCH_SKILL_MD, ORCH_SKILL_VERSION,
};
use std::path::{Path, PathBuf};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "apiarist-orch-skill-{}-{}",
        tag,
        std::process::id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

fn skill_md(dir: &Path) -> PathBuf {
    orch_skill_dir(dir).join("SKILL.md")
}

fn bak(dir: &Path) -> PathBuf {
    orch_skill_dir(dir).join("SKILL.md.bak")
}

fn write(dir: &Path, content: &str) {
    std::fs::create_dir_all(orch_skill_dir(dir)).expect("建 skill 目录");
    std::fs::write(skill_md(dir), content).expect("写 SKILL.md");
}

/// 首装：写入内置全文，不产生备份。
#[test]
fn fresh_seed_writes_builtin_md() {
    let dir = temp_dir("fresh");
    ensure_orch_skill(&dir).expect("首装落盘");
    assert_eq!(
        std::fs::read_to_string(skill_md(&dir)).unwrap(),
        ORCH_SKILL_MD
    );
    assert!(!bak(&dir).exists(), "首装不应产生备份");
    std::fs::remove_dir_all(&dir).ok();
}

/// 标记版本 = 内置版本：用户改过的文件原样保留（保护用户修改），不产生备份。
#[test]
fn current_marker_keeps_user_edits() {
    let dir = temp_dir("current");
    let edited = format!("{}\n\n用户补充的一行。\n", ORCH_SKILL_MD);
    write(&dir, &edited);
    ensure_orch_skill(&dir).expect("启动落盘");
    assert_eq!(std::fs::read_to_string(skill_md(&dir)).unwrap(), edited);
    assert!(!bak(&dir).exists());
    std::fs::remove_dir_all(&dir).ok();
}

/// 标记缺失（1.3.0 之前的存量种子 / 用户手建）：以内置全文覆盖，旧文件备份为 .bak。
#[test]
fn legacy_without_marker_is_replaced_with_backup() {
    let dir = temp_dir("legacy");
    write(&dir, "旧版种子内容（无标记）\n");
    ensure_orch_skill(&dir).expect("启动落盘");
    assert_eq!(
        std::fs::read_to_string(skill_md(&dir)).unwrap(),
        ORCH_SKILL_MD
    );
    assert_eq!(
        std::fs::read_to_string(bak(&dir)).unwrap(),
        "旧版种子内容（无标记）\n",
        "覆盖前必须备份，用户修改可回溯"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 标记版本更低（含用户改动）：覆盖为内置全文 + 备份；
/// 标记 "1.0.0" 与 "99.0.0" 相对内置版本一低一高——按段数值比较，不是字符串比较
/// （字符串比较会把 "1.10.0" 误判成小于 "1.3.1"）。
#[test]
fn version_compare_is_segment_wise() {
    let dir = temp_dir("versions");
    let marker = |v: &str| format!("<!-- apiarist-orch-skill: {v} -->");
    let older = ORCH_SKILL_MD.replace(
        &marker(ORCH_SKILL_VERSION),
        &marker(&format!("{}.0.0", semver_first(ORCH_SKILL_VERSION) - 1)),
    );
    assert_ne!(older, ORCH_SKILL_MD, "旧版标记应确实被替换掉了");
    write(&dir, &older);
    ensure_orch_skill(&dir).expect("启动落盘");
    assert_eq!(
        std::fs::read_to_string(skill_md(&dir)).unwrap(),
        ORCH_SKILL_MD
    );
    assert_eq!(std::fs::read_to_string(bak(&dir)).unwrap(), older);

    // 高于内置版本的标记不覆盖——用户手改的高版本号不能被内核盖回去。
    let newer = ORCH_SKILL_MD.replace(
        &marker(ORCH_SKILL_VERSION),
        &marker(&format!("{}.0.0", semver_first(ORCH_SKILL_VERSION) + 1)),
    );
    write(&dir, &newer);
    ensure_orch_skill(&dir).expect("启动落盘");
    assert_eq!(std::fs::read_to_string(skill_md(&dir)).unwrap(), newer);
    std::fs::remove_dir_all(&dir).ok();
}

/// 取版本号首段（主版本）用于构造「比内置低 / 高一位」的标记。
fn semver_first(v: &str) -> u64 {
    v.split('.').next().unwrap_or("0").parse().unwrap_or(0)
}
