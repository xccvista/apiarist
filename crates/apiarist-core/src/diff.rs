//! 纯函数 diff：行级 LCS，counts / unified。

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Equal(String),
    Delete(String),
    Insert(String),
}

fn split_lines(s: Option<&str>) -> Vec<String> {
    match s {
        None => Vec::new(),
        Some(t) => t.lines().map(|l| l.to_string()).collect(),
    }
}

fn lcs_ops(before: &[String], after: &[String]) -> Vec<Op> {
    let n = before.len();
    let m = after.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            if before[i - 1] == after[j - 1] {
                dp[i][j] = dp[i - 1][j - 1] + 1;
            } else {
                dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);
            }
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && before[i - 1] == after[j - 1] {
            ops.push(Op::Equal(before[i - 1].clone()));
            i -= 1;
            j -= 1;
        } else if j > 0 && (i == 0 || dp[i][j - 1] >= dp[i - 1][j]) {
            ops.push(Op::Insert(after[j - 1].clone()));
            j -= 1;
        } else {
            ops.push(Op::Delete(before[i - 1].clone()));
            i -= 1;
        }
    }
    ops.reverse();
    ops
}

pub fn counts(before: Option<&str>, after: Option<&str>) -> (usize, usize) {
    let b = split_lines(before);
    let a = split_lines(after);
    if b.len() > 1200 || a.len() > 1200 {
        return (a.len(), b.len());
    }
    let ops = lcs_ops(&b, &a);
    let mut added = 0usize;
    let mut removed = 0usize;
    for op in ops {
        match op {
            Op::Insert(_) => added += 1,
            Op::Delete(_) => removed += 1,
            Op::Equal(_) => {}
        }
    }
    (added, removed)
}

pub fn unified(before: Option<&str>, after: Option<&str>, path: &str) -> String {
    let b = split_lines(before);
    let a = split_lines(after);
    if b.len() > 1200 || a.len() > 1200 {
        return "文件超过 1200 行，未生成逐行 diff".to_string();
    }
    let ops = lcs_ops(&b, &a);
    let mut out = String::new();
    out.push_str(&format!("--- a/{}\n", path));
    out.push_str(&format!("+++ b/{}\n", path));
    out.push_str(&format!("@@ -1,{} +1,{} @@\n", b.len(), a.len()));
    for op in ops {
        match op {
            Op::Equal(l) => {
                out.push(' ');
                out.push_str(&l);
                out.push('\n');
            }
            Op::Delete(l) => {
                out.push('-');
                out.push_str(&l);
                out.push('\n');
            }
            Op::Insert(l) => {
                out.push('+');
                out.push_str(&l);
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_create_modify_delete() {
        assert_eq!(counts(None, Some("a\nb")), (2, 0));
        assert_eq!(counts(Some("a\nb"), None), (0, 2));
        assert_eq!(counts(Some("a\nb\nc"), Some("a\nx\nc")), (1, 1));
    }

    #[test]
    fn unified_contains_old_and_new() {
        let out = unified(Some("old\n"), Some("new\n"), "f.txt");
        assert!(out.contains("-old"));
        assert!(out.contains("+new"));
    }

    #[test]
    fn over_limit_returns_message() {
        let big = "x\n".repeat(1201);
        let out = unified(Some(&big), Some("y"), "f");
        assert!(out.contains("1200"));
    }
}
