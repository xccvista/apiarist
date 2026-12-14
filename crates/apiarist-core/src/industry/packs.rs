//! industry：packs。

use anyhow::{anyhow, Result};
use serde_json::{json, Value};

use crate::audit::{self, AuditEvent};
use crate::state::{IndustryPackRow, PackDraftRow, Store};

use super::*;

pub const BUILTIN_PACK_ID: &str = "general";

/// 保证内置通用底座包存在；已存在则直接返回（软删过则恢复）。
pub fn ensure_builtin_pack(store: &Store) -> Result<IndustryPackRow> {
    if let Some(pack) = store.get_industry_pack(BUILTIN_PACK_ID)? {
        if pack.deleted {
            store.set_industry_pack_deleted(BUILTIN_PACK_ID, false)?;
        }
        return Ok(pack);
    }
    let data = json!({
        "id": BUILTIN_PACK_ID,
        "name": "通用底座",
        "version": "0.1.0",
        "summary": "未绑定具体行业的通用底座，供首次上手使用；可在行业页注册自己的包后改绑",
    });
    register(store, &data, "system", Some("空库首次启动自动注册"))
}

/// 编辑已发布包：生成 / 更新草稿，正式修订不变（FR-IND-11）。
pub fn edit(
    store: &Store,
    pack_id: &str,
    data: &Value,
    author: &str,
    note: Option<&str>,
) -> Result<PackDraftRow> {
    let data = normalize(data)?;
    anyhow::ensure!(
        data.get("id").and_then(|v| v.as_str()) == Some(pack_id),
        "草稿 id 必须与目标包一致: {pack_id}"
    );
    let pack = store
        .get_industry_pack(pack_id)?
        .ok_or_else(|| anyhow!("行业包不存在: {pack_id}"))?;
    anyhow::ensure!(!pack.deleted, "行业包已删除，不能编辑: {pack_id}");
    let base = store
        .get_pack_revision(pack_id, pack.rev)?
        .ok_or_else(|| anyhow!("正式修订不存在: {pack_id} rev {}", pack.rev))?;
    let changes = diff(&base.data, &data);
    let digest = digest(&data);
    let draft = store.upsert_pack_draft(pack_id, &data, &digest, &changes, author, note)?;
    let mut ev = AuditEvent::new(None, "industry.pack.draft");
    ev.detail = Some(json!({
        "pack_id": pack_id,
        "base_rev": draft.base_rev,
        "rev": draft.rev,
        "digest": draft.digest,
        "changed_count": changes.get("changedCount"),
        "author": author,
    }));
    audit::record(store, ev);
    Ok(draft)
}

/// 字段级编辑：在现有草稿（无草稿则基于正式修订）上按 JSON Pointer 改一个字段。
/// 只改已有字段，不允许新增 / 删除；结果必须通过校验才写入草稿。
pub fn patch_draft(
    store: &Store,
    pack_id: &str,
    pointer: &str,
    value: &Value,
    author: &str,
) -> Result<PackDraftRow> {
    let pack = store
        .get_industry_pack(pack_id)?
        .ok_or_else(|| anyhow!("行业包不存在: {pack_id}"))?;
    anyhow::ensure!(!pack.deleted, "行业包已删除，不能编辑: {pack_id}");
    let base = store
        .get_pack_revision(pack_id, pack.rev)?
        .ok_or_else(|| anyhow!("正式修订不存在: {pack_id} rev {}", pack.rev))?;
    let pointer = normalize_pointer(pointer)?;
    anyhow::ensure!(pointer != "/id", "包 id 不可通过字段编辑修改");
    let mut data = match store.get_pack_draft(pack_id)? {
        Some(draft) => draft.data,
        None => base.data.clone(),
    };
    let slot = data
        .pointer_mut(&pointer)
        .ok_or_else(|| anyhow!("字段不存在: {pointer}（字段编辑不允许新增）"))?;
    *slot = value.clone();
    let errors = validate(&data);
    anyhow::ensure!(errors.is_empty(), "字段值未通过校验：{}", errors.join("；"));
    let changes = diff(&base.data, &data);
    let digest = digest(&data);
    let draft =
        store.upsert_pack_draft(pack_id, &data, &digest, &changes, author, Some("字段编辑"))?;
    let mut ev = AuditEvent::new(None, "industry.pack.draft.field");
    ev.detail = Some(json!({
        "pack_id": pack_id,
        "pointer": pointer,
        "value": value,
        "base_rev": draft.base_rev,
        "rev": draft.rev,
        "changed_count": changes.get("changedCount"),
        "author": author,
    }));
    audit::record(store, ev);
    Ok(draft)
}

/// 设置 toolgen 声明：允许新增 toolgen 字段，写入草稿并写审计。
pub fn set_toolgen(
    store: &Store,
    pack_id: &str,
    tools: Vec<Value>,
    author: &str,
) -> Result<PackDraftRow> {
    let pack = store
        .get_industry_pack(pack_id)?
        .ok_or_else(|| anyhow!("行业包不存在: {pack_id}"))?;
    anyhow::ensure!(!pack.deleted, "行业包已删除，不能编辑: {pack_id}");
    let base = store
        .get_pack_revision(pack_id, pack.rev)?
        .ok_or_else(|| anyhow!("正式修订不存在: {pack_id} rev {}", pack.rev))?;
    let mut data = match store.get_pack_draft(pack_id)? {
        Some(draft) => draft.data,
        None => base.data.clone(),
    };
    let obj = data
        .as_object_mut()
        .ok_or_else(|| anyhow!("草稿数据必须是对象: {pack_id}"))?;
    obj.insert("toolgen".to_string(), Value::Array(tools.clone()));
    let errors = validate(&data);
    anyhow::ensure!(
        errors.is_empty(),
        "toolgen 未通过校验：{}",
        errors.join("；")
    );
    let changes = diff(&base.data, &data);
    let digest = digest(&data);
    let draft = store.upsert_pack_draft(
        pack_id,
        &data,
        &digest,
        &changes,
        author,
        Some("toolgen 提交"),
    )?;
    let mut ev = AuditEvent::new(None, "industry.pack.draft.toolgen");
    ev.detail = Some(json!({
        "pack_id": pack_id,
        "tool_count": tools.len(),
        "base_rev": draft.base_rev,
        "rev": draft.rev,
        "changed_count": changes.get("changedCount"),
        "author": author,
    }));
    audit::record(store, ev);
    Ok(draft)
}

pub(crate) fn normalize_pointer(input: &str) -> Result<String> {
    let p = input.trim();
    anyhow::ensure!(!p.is_empty(), "字段路径不能为空");
    if p.starts_with('/') {
        Ok(p.to_string())
    } else {
        Ok(format!("/{}", p.split('.').collect::<Vec<_>>().join("/")))
    }
}
