//! Upgrading a database made before the day-of alert was implied.

mod common;

use common::{Harness, alert_statuses, pairs};
use countdown::store::Store;

/// Turns the database back into a version 1 one, as the old server left
/// it: alert lists without the implied "0", and no day-of alert rows.
fn downgrade(h: &Harness) {
    let conn = rusqlite::Connection::open(h.db_path()).unwrap();
    conn.execute_batch(
        "UPDATE entries SET offsets = '14d' WHERE offsets <> '';
         UPDATE templates SET offsets = '7d,1d' WHERE name = 'Event';
         DELETE FROM alerts WHERE offset_text = '0';
         ALTER TABLE entries ADD COLUMN repeats_yearly INTEGER;
         ALTER TABLE entries DROP COLUMN repeat;
         ALTER TABLE entries DROP COLUMN current_local;
         ALTER TABLE entries DROP COLUMN group_name;
         ALTER TABLE templates ADD COLUMN repeats_yearly INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE templates DROP COLUMN repeat;
         PRAGMA user_version = 1;",
    )
    .unwrap();
}

#[tokio::test]
async fn old_alert_lists_gain_the_day_of_alert_after_an_upgrade() {
    let mut h = Harness::new();
    let gym = h.add("Gym 7/30/2026 @14d").await;
    let none = h.add("Quiet 7/21/2026 @!0").await;
    downgrade(&h);

    h.restart();
    h.tick().await;

    let gym = h.get(&format!("/api/v1/entries/{}", gym["id"])).await;
    assert_eq!(
        alert_statuses(&gym),
        pairs(&[("14d", "pending"), ("0", "pending")])
    );
    // An empty list meant "no alerts" before too; it stays that way.
    let none = h.get(&format!("/api/v1/entries/{}", none["id"])).await;
    assert_eq!(alert_statuses(&none), pairs(&[]));

    let store = Store::open(&h.db_path()).unwrap();
    let event = store.template_by_name("Event").unwrap().unwrap();
    let offsets: Vec<String> = event.offsets.iter().map(ToString::to_string).collect();
    assert_eq!(offsets, ["7d", "1d", "0"]);
}

#[tokio::test]
async fn the_old_home_assistant_keys_are_removed() {
    // HA moved to a webhook; the old token must not linger in the file.
    let mut h = Harness::new();
    let conn = rusqlite::Connection::open(h.db_path()).unwrap();
    conn.execute_batch(
        "INSERT INTO settings (key, value) VALUES
             ('notify.ha_url', 'http://ha.test'),
             ('notify.ha_service', 'notify.mobile_app_phone'),
             ('notify.ha_token', 'old-ha-token'),
             ('notify.pushover_user', 'kept');
         PRAGMA user_version = 4;",
    )
    .unwrap();
    drop(conn);
    h.restart();
    let store = Store::open(&h.db_path()).unwrap();
    for key in ["notify.ha_url", "notify.ha_service", "notify.ha_token"] {
        assert_eq!(store.setting(key).unwrap(), None, "{key}");
    }
    assert_eq!(
        store.setting("notify.pushover_user").unwrap().as_deref(),
        Some("kept")
    );
}
