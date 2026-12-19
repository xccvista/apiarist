//! 旧节点退出活树，原事件留给版本追溯。后继只能指向活节点。
use super::*;

impl Preview {
    pub(super) fn check_shape(&self, from: &[String], to: &[String]) -> Result<()> {
        ensure!(
            matches!((from.len(), to.len()), (1, 2..) | (2.., 1)),
            "仅支持一拆多或多合一"
        );
        let mut seen = BTreeSet::new();
        for id in from.iter().chain(to) {
            ensure!(seen.insert(id), "拆并节点不能重复");
            let n = self.nodes.get(id).context("拆并节点不在当前需求")?;
            ensure!(
                n.parent.is_some()
                    && !self
                        .nodes
                        .values()
                        .any(|child| child.parent.as_ref() == Some(id)),
                "仅可拆并非根叶节点"
            );
        }
        Ok(())
    }
    pub(super) fn check_reference(
        &self,
        scope: &db::Scope<'_>,
        owner: &str,
        node: &str,
        enabled: bool,
    ) -> Result<()> {
        if !enabled {
            ensure!(
                self.references.get(node).is_some_and(|s| s == owner),
                "引用不存在"
            );
            return Ok(());
        }
        ensure!(
            owner != scope.spec && !self.references.contains_key(node),
            "不允许本地或重复引用"
        );
        let source = db::Scope {
            conn: scope.conn,
            project: scope.project,
            spec: owner,
        };
        source.active()?;
        let head = source.head()?.context("来源未发布")?;
        ensure!(
            source.load()?.nodes.contains_key(node)
                && source.release(&head)?.catalog.nodes.contains_key(node),
            "来源问题不可用"
        );
        Ok(())
    }
}
