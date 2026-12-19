//! 先鉴权和查回执，派生完成后重新取得写事务，复查全部输入后才切换。
use super::*;

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub(crate) enum Phase {
    BeforeWrite,
    Staged,
    BeforeCommit,
    Committed,
}

impl Publications<'_> {
    fn plan_on(&self, scope: &Scope<'_>) -> Result<Plan> {
        self.check(Right::Read)?;
        let previous = scope.head()?;
        if let Some(id) = &previous {
            let m = scope.release(id)?;
            self.authorize(&m.catalog)?;
        }
        let (revision, catalog) = Catalog::capture(scope)?;
        ensure!(!catalog.nodes.is_empty(), "请先建立问题树");
        self.authorize(&catalog)?;
        Ok(Plan {
            project: self.project.into(),
            spec: self.spec.into(),
            previous,
            revision,
            fingerprint: hash(&(1, &catalog))?,
            catalog,
        })
    }
    pub fn prepare(&self) -> Result<Plan> {
        let mut guard = self.store.conn();
        let tx = guard.transaction()?;
        let scope = self.scope(&tx, Right::Publish)?;
        let plan = self.plan_on(&scope)?;
        tx.commit()?;
        Ok(plan)
    }
    pub fn publish(&self, key: &str, plan: &Plan) -> Result<Published> {
        self.publish_with(key, plan, |_| Ok(()))
    }
    pub(crate) fn publish_guarded_with(
        &self,
        key: &str,
        plan: &Plan,
        guard: impl Fn() -> Result<()>,
        checkpoint: impl FnMut(Phase) -> Result<()>,
    ) -> Result<Published> {
        self.publish_inner(key, plan, checkpoint, &guard)
    }
    fn check_request(
        &self,
        scope: &Scope<'_>,
        key: &str,
        plan: &Plan,
        request: &str,
    ) -> Result<Option<Published>> {
        self.check(Right::Read)?;
        ensure!(
            plan.project == self.project && plan.spec == self.spec && !key.trim().is_empty(),
            "无效的发布请求"
        );
        self.authorize(&plan.catalog)?;
        if let Some(receipt) = scope.receipt(key, request)? {
            return Ok(Some(receipt));
        }
        ensure!(
            &self.plan_on(scope)? == plan,
            "发布基线或依据已变化，请保留草稿重新比对"
        );
        Ok(None)
    }
    pub(in crate::knowledge) fn publish_with(
        &self,
        key: &str,
        plan: &Plan,
        checkpoint: impl FnMut(Phase) -> Result<()>,
    ) -> Result<Published> {
        self.publish_inner(key, plan, checkpoint, &|| Ok(()))
    }
    fn publish_inner(
        &self,
        key: &str,
        plan: &Plan,
        mut checkpoint: impl FnMut(Phase) -> Result<()>,
        guard: &dyn Fn() -> Result<()>,
    ) -> Result<Published> {
        let subject = self.authority.subject().to_owned();
        let request = hash(&(&subject, plan))?;
        {
            let mut guard_conn = self.store.conn();
            let tx = guard_conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let scope = self.scope(&tx, Right::Publish)?;
            if let Some(result) = self.check_request(&scope, key, plan, &request)? {
                return Ok(result);
            }
            guard()?;
            if let Some(id) = &plan.previous {
                let old = scope.release(id)?;
                if old.catalog == plan.catalog {
                    self.verify(&old)?;
                    let result = Published {
                        id: id.clone(),
                        changed: false,
                    };
                    scope.record_receipt(key, &request, &result)?;
                    tx.commit()?;
                    return Ok(result);
                }
            }
            tx.commit()?;
        }
        let mut m = Manifest {
            id: Uuid::new_v4().to_string(),
            project: self.project.into(),
            spec: self.spec.into(),
            previous: plan.previous.clone(),
            revision: plan.revision,
            rules: 1,
            catalog: plan.catalog.clone(),
            files: BTreeMap::new(),
        };
        checkpoint(Phase::BeforeWrite)?;
        let staged = self.stage(&mut m)?;
        checkpoint(Phase::Staged)?;
        let mut conn = self.store.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let scope = self.scope(&tx, Right::Publish)?;
        ensure!(subject == self.authority.subject(), "发布主体已变化");
        if let Some(result) = self.check_request(&scope, key, plan, &request)? {
            return Ok(result);
        }
        guard()?;
        self.install_files(&staged, &m)?;
        scope.install(&m, &subject)?;
        let result = Published {
            id: m.id,
            changed: true,
        };
        scope.record_receipt(key, &request, &result)?;
        checkpoint(Phase::BeforeCommit)?;
        tx.commit()?;
        drop(conn);
        checkpoint(Phase::Committed)?;
        Ok(result)
    }
}
