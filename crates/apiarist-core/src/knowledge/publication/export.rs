//! 单份只增不覆盖的 Markdown 快照。确认时重算目标和内容，不接受客户端路径。
use super::*;
use crate::logging::LogErr;
use serde_json::{json, Value};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ExportPlan {
    stamp: Stamp,
    destination: PathBuf,
    recovery: PathBuf,
    digest: String,
    state: String,
    content: String,
}

fn status(path: &Path, digest: &str) -> Result<&'static str> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok("create"),
        Err(e) => Err(e.into()),
        Ok(m) => {
            ensure!(
                m.file_type().is_file() && path.canonicalize()? == path,
                "文件目标已改向"
            );
            Ok(if crate::assets::hash_file(path)? == digest {
                "same"
            } else {
                "conflict"
            })
        }
    }
}

// 同目录临时文件写完再原子挂接，不使用会覆盖并发新文件的 rename。
fn install(path: &Path, plan: &ExportPlan) -> Result<()> {
    match status(path, &plan.digest)? {
        "same" => return Ok(()),
        "create" => {}
        _ => anyhow::bail!("文件已有手改，停止覆盖"),
    }
    let temp = path.with_file_name(format!(".apiarist-{}.tmp", Uuid::new_v4()));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| -> Result<()> {
        file.write_all(plan.content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        ensure!(status(&temp, &plan.digest)? == "same", "暂存内容已变化");
        fs::hard_link(&temp, path)
            .context("无法无覆盖安装，请核对目录权限、硬链接支持和同名文件")?;
        Ok(())
    })();
    fs::remove_file(&temp).ignore_with_log("清理导出暂存文件");
    result
}

impl Publications<'_> {
    fn export_on(&self, scope: &Scope<'_>) -> Result<ExportPlan> {
        self.check(Right::Read)?;
        let current = self.current_on(scope, None)?.context("请先发布当前需求")?;
        let root: String = scope
            .conn
            .query_row(
                "SELECT root_dir FROM projects WHERE id=?1",
                [self.project],
                |r| r.get(0),
            )
            .context("需要绑定项目工作目录")?;
        let root = Path::new(&root);
        ensure!(
            root.is_absolute() && root.is_dir() && root.canonicalize()? == root,
            "项目工作目录已变化"
        );
        let data = self.store.data_dir().canonicalize()?;
        ensure!(!root.starts_with(&data), "不能导出到内核数据目录");
        let mut content = format!(
            "# 知识快照 {}\n\n有效摘要 {}\n",
            current.stamp.version, current.stamp.effective_hash
        );
        for (id, node) in &current.catalog.nodes {
            content.push_str(&format!(
                "\n## {} · {id}\n\n环境 {}\n",
                node.title, node.environment
            ));
            for (key, s) in current
                .catalog
                .sentences
                .iter()
                .filter(|(_, s)| s.node == *id)
            {
                let label = if matches!(s.kind, Kind::Goal) {
                    "目标"
                } else {
                    "观察"
                };
                content.push_str(&format!(
                    "\n### {label} · {}\n\n{}\n\n限制 {}\n\n依据 {key}\n",
                    s.aspect, s.text, s.limits
                ));
            }
            if current.catalog.gaps.contains(id) {
                content.push_str("\n待核验\n");
            }
        }
        let digest = sha256_hex(content.as_bytes());
        let name = format!("apiarist-{digest}.md");
        let destination = root.join(&name);
        let recovery = data.join(name);
        let state = status(&destination, &digest)?.into();
        Ok(ExportPlan {
            stamp: current.stamp,
            destination,
            recovery,
            digest,
            state,
            content,
        })
    }
    pub(crate) fn export_preview(&self) -> Result<ExportPlan> {
        let mut guard = self.store.conn();
        let tx = guard.transaction()?;
        let scope = self.scope(&tx, Right::Publish)?;
        let plan = self.export_on(&scope)?;
        tx.commit()?;
        Ok(plan)
    }
    pub(crate) fn export(&self, plan: &ExportPlan) -> Result<Value> {
        let mut guard = self.store.conn();
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let scope = self.scope(&tx, Right::Publish)?;
        let mut checked = self.export_on(&scope)?;
        let same = checked.state == "same";
        ensure!(
            checked.state != "conflict" && plan.state != "conflict",
            "目标存在手改，停止覆盖"
        );
        if same && plan.state == "create" {
            checked.state.clone_from(&plan.state);
        }
        ensure!(&checked == plan, "导出计划变化，请重新预览");
        install(&checked.recovery, &checked).context("无法保存恢复副本，已停止导出")?;
        install(&checked.destination, &checked).context("导出未完成，保留恢复副本，请重新预览")?;
        tx.commit()?;
        Ok(
            json!({"state":"exported","destination":checked.destination,"recovery":checked.recovery,"digest":checked.digest}),
        )
    }
}
