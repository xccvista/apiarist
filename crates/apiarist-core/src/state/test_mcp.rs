//! 状态库测试：mcp（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn v15_mcp_pin_roundtrip() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        assert!(store.mcp_pin_get("srv").unwrap().is_none());
        store.mcp_pin_set("srv", "hash-1").unwrap();
        assert_eq!(store.mcp_pin_get("srv").unwrap().as_deref(), Some("hash-1"));
        store.mcp_pin_set("srv", "hash-2").unwrap();
        assert_eq!(store.mcp_pin_get("srv").unwrap().as_deref(), Some("hash-2"));
        store.mcp_pin_remove("srv").unwrap();
        assert!(store.mcp_pin_get("srv").unwrap().is_none());
    }
}
