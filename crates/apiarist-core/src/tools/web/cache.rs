//! 检索结果进程内缓存：按 query 缓存，TTL 15 分钟（对齐 OpenClaw
//! `cacheTtlMinutes=15` 口径）。免 key 的 DuckDuckGo 源有风控（202/429），
//! 缓存是主要缓解手段；空结果同样入缓存，避免「无结果」被反复重打。
//!
//! 条目超限时先清过期、仍超限则整体清空——检索缓存命中窗口短，不值得 LRU。
//! TTL 做成字段注入，单测用小 TTL 验证过期语义，不对 Instant 做大跨度减法。
//! 锁毒化策略走 [`crate::sync_ext::MutexExt`]（本仓唯一入口）。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::sync_ext::MutexExt;

use super::SearchHit;

/// 缓存有效期（生产口径）。
pub(super) const TTL: Duration = Duration::from_secs(15 * 60);
/// 条目上限。
const MAX_ENTRIES: usize = 64;

struct Cache {
    ttl: Duration,
    map: HashMap<String, (Instant, Vec<SearchHit>)>,
}

impl Cache {
    fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            map: HashMap::new(),
        }
    }

    /// 命中且未过期时返回结果副本；过期视为未命中（不在此处清理，put 时统一收）。
    fn get(&self, key: &str, now: Instant) -> Option<Vec<SearchHit>> {
        let entry = self.map.get(key)?;
        let fresh = now
            .checked_duration_since(entry.0)
            .is_some_and(|age| age < self.ttl);
        fresh.then(|| entry.1.clone())
    }

    fn put(&mut self, key: String, hits: Vec<SearchHit>, now: Instant) {
        self.map.insert(key, (now, hits));
        if self.map.len() > MAX_ENTRIES {
            let ttl = self.ttl;
            self.map.retain(|_, (inserted, _)| {
                now.checked_duration_since(*inserted)
                    .is_some_and(|age| age < ttl)
            });
            if self.map.len() > MAX_ENTRIES {
                self.map.clear();
            }
        }
    }
}

fn cell() -> &'static Mutex<Cache> {
    static CELL: OnceLock<Mutex<Cache>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(Cache::new(TTL)))
}

/// 查缓存；None = 未命中或已过期。
pub(super) fn get(key: &str) -> Option<Vec<SearchHit>> {
    cell().lock_recover().get(key, Instant::now())
}

/// 写缓存（含空结果）。
pub(super) fn put(key: &str, hits: Vec<SearchHit>) {
    cell()
        .lock_recover()
        .put(key.to_string(), hits, Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_secs(60);

    fn hit(title: &str) -> Vec<SearchHit> {
        vec![SearchHit {
            title: title.to_string(),
            url: "https://example.com".to_string(),
            snippet: String::new(),
        }]
    }

    #[test]
    fn fresh_entry_hits_and_expired_misses() {
        let mut c = Cache::new(SHORT);
        let t0 = Instant::now();
        c.put("q".into(), hit("a"), t0);
        assert!(c.get("q", t0 + Duration::from_secs(30)).is_some());
        assert!(c.get("q", t0 + SHORT + Duration::from_secs(1)).is_none());
    }

    #[test]
    fn empty_results_are_cached_too() {
        let mut c = Cache::new(SHORT);
        let t0 = Instant::now();
        c.put("q".into(), Vec::new(), t0);
        assert_eq!(c.get("q", t0), Some(Vec::new()));
    }

    #[test]
    fn overflow_purges_expired_then_clears() {
        let mut c = Cache::new(SHORT);
        let t0 = Instant::now();
        // 塞满 + 1 条且全部新鲜：清过期无效 → 整体清空。
        for i in 0..=MAX_ENTRIES {
            c.put(format!("k{i}"), hit("a"), t0);
        }
        assert_eq!(c.map.len(), 0);
        // 40 条旧（t0 写入）+ 30 条新（now 推进到过期后）：
        // 第 65 条触发清理时旧条目已过期 → 先清过期即够，不必整体清空。
        let later = t0 + SHORT + Duration::from_secs(1);
        for i in 0..40 {
            c.put(format!("old{i}"), hit("a"), t0);
        }
        for i in 0..30 {
            c.put(format!("new{i}"), hit("a"), later);
        }
        assert_eq!(c.map.len(), 30);
        assert!(c.get("old0", later).is_none());
        assert!(c.get("new0", later).is_some());
    }
}
