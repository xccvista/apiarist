//! Store：模型目录对账（'reconcile_catalog'）——把 /models 发现结果与目录做 diff。
//!
//! - 新增 → model_added；缺失/声明退役 → model_retired（detail 记 'replacedBy'）；
//!   观测或画像变化 → model_changed；对账后把 active 模型名写回 model_endpoints.models_json。
//! - 旧库兼容：目录为空时先把端点行 models_json 当作 active 导入，再走同一套 diff。

use super::model_catalog_rows::{
    changed_profile, import_legacy_models, insert_change, insert_row, load_entries,
    sync_endpoint_models, update_row,
};
use super::*;
use crate::catalog::{
    CatalogEntry, CatalogProfile, ModelMeta, ReconcileOutcome, CHANGE_ADDED, CHANGE_CHANGED,
    CHANGE_RETIRED, STATUS_ACTIVE, STATUS_RETIRED,
};
use crate::provider::ModelDescriptor;
use anyhow::Result;
use chrono::Utc;
use std::collections::{BTreeMap, HashMap, HashSet};
impl Store {
    /// 目录对账。
    ///
    /// - `discovered = Some(list)`：`/models` 最新清单（调用方保证非空）。清单内 → active；
    ///   原 active 但不在清单内或出现在 `declared_retired` → retired；新出现的 → added。
    /// - `discovered = None`：发现失败，不改「缺失即退役」判定，只更新已有条目的画像并
    ///   执行 `declared_retired` 的显式退役。
    pub fn reconcile_catalog(
        &self,
        endpoint_id: &str,
        discovered: Option<&[ModelDescriptor]>,
        profiles: &HashMap<String, CatalogProfile>,
        declared_retired: &[String],
    ) -> Result<ReconcileOutcome> {
        let now = Utc::now().to_rfc3339();
        let retired_set: HashSet<&str> = declared_retired.iter().map(String::as_str).collect();
        let mut conn = self.conn();
        let tx = conn.transaction()?;

        let mut existing = load_entries(&tx, endpoint_id)?;
        if existing.is_empty() {
            import_legacy_models(&tx, endpoint_id, &now)?;
            existing = load_entries(&tx, endpoint_id)?;
        }
        let original_models: HashSet<String> = existing.iter().map(|e| e.model.clone()).collect();
        let mut by_model: BTreeMap<String, CatalogEntry> =
            existing.into_iter().map(|e| (e.model.clone(), e)).collect();
        let mut outcome = ReconcileOutcome::default();
        let mut active_order: Vec<String> = Vec::new();
        let mut touched: HashSet<String> = HashSet::new();

        if let Some(list) = discovered {
            for d in list {
                let model = d.id.trim();
                if model.is_empty()
                    || retired_set.contains(model)
                    || !touched.insert(model.to_string())
                {
                    continue;
                }
                active_order.push(model.to_string());
                let meta = ModelMeta::from_descriptor(d);
                match by_model.remove(model) {
                    None => {
                        let profile = changed_profile(profiles, model, CatalogProfile::default());
                        insert_row(
                            &tx,
                            &CatalogEntry {
                                endpoint_id: endpoint_id.to_string(),
                                model: model.to_string(),
                                status: STATUS_ACTIVE.to_string(),
                                meta,
                                profile,
                                first_seen: now.clone(),
                                last_seen: now.clone(),
                                retired_at: None,
                            },
                        )?;
                        insert_change(
                            &tx,
                            CHANGE_ADDED,
                            endpoint_id,
                            model,
                            &serde_json::json!({}),
                        )?;
                        outcome.added.push(model.to_string());
                    }
                    Some(mut row) => {
                        // 本次未声明的画像字段沿用目录里已有的（预检/探测触发的对账不带配置画像）。
                        let profile = changed_profile(profiles, model, row.profile.clone());
                        let was_retired = row.status != STATUS_ACTIVE;
                        let changed = was_retired || row.meta != meta || row.profile != profile;
                        row.status = STATUS_ACTIVE.to_string();
                        row.meta = meta;
                        row.profile = profile;
                        row.last_seen = now.clone();
                        row.retired_at = None;
                        update_row(&tx, &row)?;
                        if was_retired {
                            insert_change(
                                &tx,
                                CHANGE_ADDED,
                                endpoint_id,
                                model,
                                &serde_json::json!({ "restored": true }),
                            )?;
                            outcome.added.push(model.to_string());
                        } else if changed {
                            insert_change(
                                &tx,
                                CHANGE_CHANGED,
                                endpoint_id,
                                model,
                                &serde_json::json!({}),
                            )?;
                            outcome.changed.push(model.to_string());
                        }
                    }
                }
            }
        }

        for (model, mut row) in by_model {
            let declared = retired_set.contains(model.as_str());
            let absent = discovered.is_some() && !touched.contains(&model);
            let mut profile = changed_profile(profiles, &model, row.profile.clone());
            if row.status == STATUS_ACTIVE && (declared || absent) {
                if profile.replaced_by.is_empty() {
                    profile.replaced_by = row.profile.replaced_by.clone();
                }
                row.status = STATUS_RETIRED.to_string();
                row.profile = profile;
                row.retired_at = Some(row.retired_at.unwrap_or_else(|| now.clone()));
                update_row(&tx, &row)?;
                insert_change(
                    &tx,
                    CHANGE_RETIRED,
                    endpoint_id,
                    &model,
                    &serde_json::json!({ "replacedBy": row.profile.replaced_by }),
                )?;
                outcome.retired.push(model);
            } else if row.profile != profile {
                row.profile = profile;
                update_row(&tx, &row)?;
            }
        }

        // 声明退役但目录里从来没有过的模型：落一条 retired 存根并发出退役通知。
        for model in declared_retired {
            let model = model.trim();
            if model.is_empty() || original_models.contains(model) || touched.contains(model) {
                continue;
            }
            let profile = changed_profile(profiles, model, CatalogProfile::default());
            insert_row(
                &tx,
                &CatalogEntry {
                    endpoint_id: endpoint_id.to_string(),
                    model: model.to_string(),
                    status: STATUS_RETIRED.to_string(),
                    meta: ModelMeta::default(),
                    profile: profile.clone(),
                    first_seen: now.clone(),
                    last_seen: now.clone(),
                    retired_at: Some(now.clone()),
                },
            )?;
            insert_change(
                &tx,
                CHANGE_RETIRED,
                endpoint_id,
                model,
                &serde_json::json!({ "replacedBy": profile.replaced_by }),
            )?;
            outcome.retired.push(model.to_string());
        }

        sync_endpoint_models(&tx, endpoint_id, discovered.is_some(), &active_order)?;
        let revision: i64 = tx.query_row(
            "SELECT COALESCE(MAX(revision), 0) FROM model_catalog_changes",
            [],
            |r| r.get(0),
        )?;
        outcome.revision = revision;
        tx.commit()?;
        Ok(outcome)
    }
}
