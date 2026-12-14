//! 编排 DAG 纯函数层（台账 D3）：mode → 依赖边生成与检环。零 DB、零 IO；由创建面（orch_create / RPC）在建图入库前调用，调度门控（D4）不复用本模块。

use anyhow::Result;
use std::collections::BTreeSet;

/// 有向边：(上游任务下标, 下游任务下标)。
pub type Edge = (usize, usize);

pub fn build_edges(mode: &str, count: usize, deps: &[Vec<usize>]) -> Result<Vec<Edge>> {
    match mode {
        // pipeline：线性链 0→1→2。
        "pipeline" => Ok((0..count.saturating_sub(1)).map(|i| (i, i + 1)).collect()),
        // fanout：无边全并行；copilot 暂等同 fanout，留位（台账 D3）。
        "fanout" | "copilot" => Ok(Vec::new()),
        // custom：使用 tasks[].deps 显式下标。
        "custom" => {
            anyhow::ensure!(
                deps.len() == count,
                "参数不合契约：custom 模式 deps 数量必须与任务数一致。"
            );
            let mut edges = Vec::new();
            for (i, upstreams) in deps.iter().enumerate() {
                for &u in upstreams {
                    anyhow::ensure!(
                        u < count,
                        "参数不合契约：custom 模式 deps 下标 {u} 越界（共 {count} 项）。"
                    );
                    edges.push((u, i));
                }
            }
            Ok(edges)
        }
        other => anyhow::bail!("mode 仅支持 fanout / pipeline / copilot / custom，收到 {other}。"),
    }
}

pub fn find_cycle(count: usize, edges: &[Edge]) -> Option<Vec<usize>> {
    let mut adj = vec![Vec::new(); count];
    for &(u, v) in edges {
        if u < count && v < count {
            adj[u].push(v);
        }
    }

    let mut color = vec![0u8; count];
    let mut stack = Vec::new();
    let mut cycle = BTreeSet::new();

    for node in 0..count {
        if color[node] == 0 && dfs(node, &adj, &mut color, &mut stack, &mut cycle) {
            return Some(cycle.into_iter().collect());
        }
    }

    None
}

fn dfs(
    node: usize,
    adj: &[Vec<usize>],
    color: &mut [u8],
    stack: &mut Vec<usize>,
    cycle: &mut BTreeSet<usize>,
) -> bool {
    if color[node] == 1 {
        if let Some(pos) = stack.iter().position(|&x| x == node) {
            for &x in &stack[pos..] {
                cycle.insert(x);
            }
        }
        return true;
    }

    if color[node] == 2 {
        return false;
    }

    color[node] = 1;
    stack.push(node);

    for &next in &adj[node] {
        if dfs(next, adj, color, stack, cycle) {
            return true;
        }
    }

    color[node] = 2;
    stack.pop();
    false
}

/// 入图前检环：成环即拒，报错文案列出环上任务标题（台账 D3 验收）。
pub fn ensure_acyclic(names: &[String], count: usize, edges: &[Edge]) -> Result<()> {
    anyhow::ensure!(names.len() == count, "检环失败：标题数与任务数不一致。");

    match find_cycle(count, edges) {
        None => Ok(()),
        Some(cycle) => {
            let titles: Vec<String> = cycle.iter().map(|&i| names[i].clone()).collect();
            anyhow::bail!(
                "检测到循环依赖：{}。请调整任务 deps 或 mode。",
                titles.join(" → ")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_builds_linear_chain() {
        assert_eq!(
            build_edges("pipeline", 3, &[]).unwrap(),
            vec![(0, 1), (1, 2)]
        );
        assert_eq!(build_edges("pipeline", 1, &[]).unwrap(), Vec::<Edge>::new());
        assert_eq!(build_edges("pipeline", 0, &[]).unwrap(), Vec::<Edge>::new());
    }

    #[test]
    fn fanout_and_copilot_have_no_edges() {
        assert_eq!(build_edges("fanout", 3, &[]).unwrap(), Vec::<Edge>::new());
        assert_eq!(build_edges("copilot", 3, &[]).unwrap(), Vec::<Edge>::new());
    }

    #[test]
    fn custom_uses_explicit_deps() {
        let deps = vec![vec![], vec![0], vec![1, 0]];
        let edges = build_edges("custom", 3, &deps).unwrap();
        assert!(edges.contains(&(0, 1)));
        assert!(edges.contains(&(1, 2)));
        assert!(edges.contains(&(0, 2)));
        assert_eq!(edges.len(), 3);
    }

    #[test]
    fn bad_mode_and_bad_deps_rejected() {
        let err = build_edges("weird", 3, &[]).unwrap_err();
        assert!(err.to_string().contains("mode"));
        // 断到具体规则文案：custom 拒绝有「数量不一致」与「下标越界」两条，
        // 裸 is_err() 无法区分被哪条先拒。
        let err = build_edges("custom", 3, &[vec![]]).unwrap_err();
        assert!(
            err.to_string().contains("deps 数量必须与任务数一致"),
            "数量不符应命中文案：{err}"
        );
        let err = build_edges("custom", 3, &[vec![], vec![0], vec![3]]).unwrap_err();
        assert!(
            err.to_string().contains("越界"),
            "下标越界应命中文案：{err}"
        );
    }

    #[test]
    fn acyclic_passes_and_cycle_lists_titles() {
        let names = vec!["调研".to_string(), "开发".to_string(), "审查".to_string()];
        assert!(ensure_acyclic(&names, 3, &[(0, 1), (1, 2)]).is_ok());
        let err = ensure_acyclic(&names, 3, &[(0, 1), (1, 2), (2, 0)]).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("调研"));
        assert!(msg.contains("开发"));
        assert!(msg.contains("审查"));
    }

    #[test]
    fn cycle_excludes_downstream() {
        let cycle = find_cycle(4, &[(0, 1), (1, 2), (2, 0), (2, 3)]).unwrap();
        assert!(cycle.contains(&0));
        assert!(cycle.contains(&1));
        assert!(cycle.contains(&2));
        assert!(!cycle.contains(&3));
    }
}
