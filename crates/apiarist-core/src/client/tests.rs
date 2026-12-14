//! client 模块测试。

use super::connection::reconnect_delay;

#[test]
fn reconnect_delay_grows_then_caps() {
    assert_eq!(reconnect_delay(0).as_millis(), 300);
    assert_eq!(reconnect_delay(1).as_millis(), 600);
    assert_eq!(reconnect_delay(4).as_millis(), 4_800);
    assert_eq!(reconnect_delay(5).as_millis(), 5_000);
    assert_eq!(reconnect_delay(99).as_millis(), 5_000);
}
