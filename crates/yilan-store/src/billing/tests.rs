//! schema v4 与额度 CRUD 的单测。

use rusqlite::Connection;

use super::*;
use crate::{has_column, migrate, Store, LATEST_SCHEMA_VERSION};

fn cipher() -> SecretCipher {
    SecretCipher::derive(b"test-machine", &[3u8; 32])
}

fn instance(id: &str, kind: &str, title: &str, order: i64) -> InstanceRecord {
    InstanceRecord {
        instance_id: id.to_string(),
        kind_id: kind.to_string(),
        title: title.to_string(),
        enabled: false,
        sort_order: order,
        created_at: 1_000,
    }
}

fn seeded() -> Store {
    let store = Store::open_in_memory().expect("打开内存库");
    store
        .upsert_instance(&instance("claude", "claude", "Claude", 0))
        .expect("写实例");
    store
        .upsert_instance(&instance("deepseek", "deepseek", "DeepSeek", 1))
        .expect("写实例");
    store
}

fn table_exists(store: &Store, table: &str) -> bool {
    let conn = store.lock().expect("锁");
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |row| row.get::<_, i64>(0),
    )
    .map(|count| count > 0)
    .unwrap_or(false)
}

#[test]
fn fresh_database_lands_on_v4_with_all_billing_tables() {
    let store = Store::open_in_memory().expect("打开");
    assert_eq!(store.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
    // 里程碑每加一层迁移就跟着改这里：pin 住当前版本，防止悄悄多升一版。
    assert_eq!(LATEST_SCHEMA_VERSION, 10);
    for table in [
        "billing_instance",
        "billing_credential",
        "billing_alert_state",
        "billing_cache",
        "setting",
    ] {
        assert!(table_exists(&store, table), "缺表 {table}");
    }
}

/// v3 库（剪贴板 + Token）升级到 v4：只增不删，原有数据一条不少。
#[test]
fn v3_database_upgrades_to_v4_keeping_data() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(crate::V1).unwrap();
    conn.execute_batch(
        "ALTER TABLE clipboard_items ADD COLUMN truncated INTEGER NOT NULL DEFAULT 0;",
    )
    .unwrap();
    conn.execute_batch(crate::token::V3).unwrap();
    conn.pragma_update(None, "user_version", 3).unwrap();
    conn.execute(
        "INSERT INTO clipboard_items
           (id, kind, text, preview, content_hash, created_at, truncated)
         VALUES ('legacy', 'text', '旧库剪贴板', '旧库剪贴板', 'legacy-hash', 1.0, 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO token_event
           (content_key, session_id, cwd, provider, model, ts_ms,
            uncached_in, output, cache_read, cache_write)
         VALUES ('k1', 's1', '/tmp', 'claude', 'opus', 1000, 10, 20, 30, 40)",
        [],
    )
    .unwrap();
    let mut conn = conn;
    migrate(&mut conn).expect("升级");

    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, LATEST_SCHEMA_VERSION);
    // 剪贴板与 token 表必须完好
    let text: String = conn
        .query_row(
            "SELECT text FROM clipboard_items WHERE id = 'legacy'",
            [],
            |row| row.get(0),
        )
        .expect("剪贴板数据还在");
    assert_eq!(text, "旧库剪贴板");
    let token_rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM token_event", [], |row| row.get(0))
        .unwrap();
    assert_eq!(token_rows, 1);
    assert!(has_column(&conn, "clipboard_items", "truncated").unwrap());

    // v4 新表可用且为空
    let instances: i64 = conn
        .query_row("SELECT COUNT(*) FROM billing_instance", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(instances, 0);
    // 幂等：再跑一次不报错
    migrate(&mut conn).expect("重复迁移");
}

#[test]
fn instances_list_in_sort_order_and_update_in_place() {
    let store = seeded();
    let ids: Vec<String> = store
        .list_instances()
        .unwrap()
        .into_iter()
        .map(|record| record.instance_id)
        .collect();
    assert_eq!(ids, ["claude", "deepseek"]);

    // 同 id 覆盖：标题 / 启用位 / 顺序更新，created_at 保留
    let mut updated = instance("claude", "claude", "Claude 工作", 5);
    updated.enabled = true;
    updated.created_at = 999;
    store.upsert_instance(&updated).unwrap();
    let records = store.list_instances().unwrap();
    // 顺序改成 5 后 claude 排到 deepseek 之后
    assert_eq!(records[0].instance_id, "deepseek");
    assert_eq!(records[1].instance_id, "claude");
    assert_eq!(records[1].title, "Claude 工作");
    assert!(records[1].enabled);
    assert_eq!(records[1].created_at, 1_000);

    assert!(store.set_instance_enabled("deepseek", true).unwrap());
    assert!(store.get_instance("deepseek").unwrap().unwrap().enabled);
    assert!(store.rename_instance("deepseek", "DeepSeek 备用").unwrap());
    assert_eq!(
        store.get_instance("deepseek").unwrap().unwrap().title,
        "DeepSeek 备用"
    );
    assert!(!store.set_instance_enabled("missing", true).unwrap());
    assert!(!store.rename_instance("missing", "x").unwrap());
}

#[test]
fn ensure_instance_only_inserts_missing_rows() {
    let store = Store::open_in_memory().unwrap();
    let mut record = instance("claude", "claude", "Claude", 0);
    record.enabled = true;
    assert!(store.ensure_instance(&record).unwrap());
    // 用户改过标题后，再播种不得覆盖
    store.rename_instance("claude", "我的 Claude").unwrap();
    record.title = "Claude".to_string();
    record.enabled = false;
    assert!(!store.ensure_instance(&record).unwrap());
    let saved = store.get_instance("claude").unwrap().unwrap();
    assert_eq!(saved.title, "我的 Claude");
    assert!(saved.enabled);
    assert_eq!(store.next_sort_order().unwrap(), 1);
}

#[test]
fn credential_round_trip_stores_ciphertext_only() {
    let store = seeded();
    let cipher = cipher();
    assert!(store
        .set_credential(&cipher, "claude", "sk-ant-REAL-TOKEN-123", 2_000)
        .unwrap());

    let raw = store
        .credential_ciphertext("claude")
        .unwrap()
        .expect("有密文");
    assert!(raw.starts_with(crate::secret::PREFIX));
    assert!(!raw.contains("REAL-TOKEN"));
    assert_eq!(
        store.credential(&cipher, "claude").unwrap(),
        CredentialRead::Present("sk-ant-REAL-TOKEN-123".to_string())
    );
    let record = store.credential_record("claude").unwrap().unwrap();
    assert_eq!(record.updated_at, 2_000);
    // 另一实例没有凭据
    assert_eq!(
        store.credential(&cipher, "deepseek").unwrap(),
        CredentialRead::Missing
    );
}

/// 写入顺序规则 1：凭据写入不以「实例已启用」为前提。
#[test]
fn credential_is_saved_while_instance_stays_disabled() {
    let store = seeded();
    let cipher = cipher();
    assert!(!store.get_instance("claude").unwrap().unwrap().enabled);
    assert!(store
        .set_credential(&cipher, "claude", "sk-first-open-switch-later", 10)
        .unwrap());
    // 先填 Key，再开开关：凭据仍在
    assert!(store.set_instance_enabled("claude", true).unwrap());
    assert_eq!(
        store.credential(&cipher, "claude").unwrap(),
        CredentialRead::Present("sk-first-open-switch-later".to_string())
    );
    // 实例行不存在才拒绝写入（不产生孤儿密文）
    assert!(!store
        .set_credential(&cipher, "ghost", "sk-orphan", 11)
        .unwrap());
    assert!(store.credential_ciphertext("ghost").unwrap().is_none());
}

/// 写入顺序规则 2：先清明文残留，再写密文；任一时刻不同时存在。
#[test]
fn legacy_plaintext_setting_is_deleted_before_ciphertext_write() {
    let store = seeded();
    let cipher = cipher();
    let key = legacy_credential_key("claude");
    store.setting_set(&key, "sk-OLD-PLAINTEXT").unwrap();

    store
        .set_credential(&cipher, "claude", "sk-NEW", 100)
        .unwrap();
    assert!(
        store.setting_get(&key).unwrap().is_none(),
        "明文键必须已删除"
    );
    let raw = store.credential_ciphertext("claude").unwrap().unwrap();
    assert!(raw.starts_with(crate::secret::PREFIX));
    assert!(!raw.contains("sk-NEW"));
    // 库里搜不到任何明文形态
    let all_settings = store.settings_with_prefix("billing.credential.").unwrap();
    assert!(all_settings.is_empty());
}

#[test]
fn clear_credential_removes_ciphertext_and_legacy_key() {
    let store = seeded();
    let cipher = cipher();
    let key = legacy_credential_key("claude");
    store.setting_set(&key, "legacy").unwrap();
    store
        .set_credential(&cipher, "claude", "sk-to-clear", 100)
        .unwrap();

    assert!(store.clear_credential("claude").unwrap());
    assert!(store.credential_ciphertext("claude").unwrap().is_none());
    assert!(store.setting_get(&key).unwrap().is_none());
    assert_eq!(
        store.credential(&cipher, "claude").unwrap(),
        CredentialRead::Missing
    );
    // 再清一次：无凭据可清
    assert!(!store.clear_credential("claude").unwrap());
}

#[test]
fn legacy_plaintext_credential_is_rewritten_in_place() {
    let store = seeded();
    let cipher = cipher();
    // 直接塞一条无前缀的历史明文
    store
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO billing_credential (instance_id, ciphertext, updated_at)
             VALUES ('claude', 'sk-legacy-plain', 1)",
            [],
        )
        .unwrap();
    assert_eq!(
        store.credential(&cipher, "claude").unwrap(),
        CredentialRead::Present("sk-legacy-plain".to_string())
    );
    let raw = store.credential_ciphertext("claude").unwrap().unwrap();
    assert!(raw.starts_with(crate::secret::PREFIX), "应已就地加密回写");
}

#[test]
fn unreadable_ciphertext_is_reported_not_panicking() {
    let store = seeded();
    store
        .set_credential(&cipher(), "claude", "sk-lost-key", 1)
        .unwrap();
    // 换机：machine_seed 变了 → 解不开
    let other = SecretCipher::derive(b"other-machine", &[3u8; 32]);
    assert_eq!(
        store.credential(&other, "claude").unwrap(),
        CredentialRead::Unreadable
    );
    // 值没被破坏
    assert!(store.credential_ciphertext("claude").unwrap().is_some());
}

#[test]
fn deleting_instance_drops_credential_cache_and_alert_state() {
    let store = seeded();
    let cipher = cipher();
    store.set_credential(&cipher, "claude", "sk-x", 1).unwrap();
    store
        .save_cache(&CacheRecord {
            instance_id: "claude".to_string(),
            balance_json: Some("{}".to_string()),
            ..CacheRecord::default()
        })
        .unwrap();
    store
        .save_alert_state("claude", "session", "{}", 1)
        .unwrap();

    assert!(store.delete_instance("claude").unwrap());
    assert!(store.get_instance("claude").unwrap().is_none());
    // 外键级联 + 显式清理
    assert!(store.credential_ciphertext("claude").unwrap().is_none());
    assert!(store.cache("claude").unwrap().is_none());
    assert!(store.alert_states("claude").unwrap().is_empty());
    assert!(!store.delete_instance("claude").unwrap());
}

#[test]
fn alert_state_persists_within_and_across_connections() {
    let dir = std::env::temp_dir().join(format!("yilan-billing-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("clipboard.db");
    {
        let store = Store::open(&path).unwrap();
        store
            .upsert_instance(&instance("claude", "claude", "Claude", 0))
            .unwrap();
        store
            .save_alert_state(
                "claude",
                "five_hour",
                "{\"exhausted_cycle_id\":\"session@1\",\"notified_threshold\":4}",
                500,
            )
            .unwrap();
        store
            .save_alert_state("claude", "seven_day", "{\"notified_threshold\":3}", 501)
            .unwrap();
    }
    // 重启应用：另开一次连接，提醒状态必须还在（否则会补发通知）
    {
        let store = Store::open(&path).unwrap();
        let states = store.alert_states("claude").unwrap();
        assert_eq!(states.len(), 2);
        assert_eq!(states[0].resource_id, "five_hour");
        assert!(states[0].state_json.contains("session@1"));
        assert_eq!(states[1].resource_id, "seven_day");
        // 覆盖写
        store
            .save_alert_state("claude", "five_hour", "{\"notified_threshold\":2}", 600)
            .unwrap();
        let states = store.alert_states("claude").unwrap();
        assert!(states[0].state_json.contains("\"notified_threshold\":2"));
        assert_eq!(states[0].updated_at, 600);
        assert_eq!(store.clear_alert_states("claude").unwrap(), 2);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn cache_keeps_last_success_when_error_is_recorded() {
    let store = seeded();
    store
        .save_cache(&CacheRecord {
            instance_id: "deepseek".to_string(),
            balance_json: Some("{\"currency\":\"USD\"}".to_string()),
            usage_json: None,
            last_success_ms: Some(7_000),
            error_kind: None,
            error_text: None,
        })
        .unwrap();
    store
        .set_cache_error(
            "deepseek",
            Some("unauthorized"),
            Some("API Key 无效或已过期"),
        )
        .unwrap();
    let record = store.cache("deepseek").unwrap().unwrap();
    // 余额不清，只更新错误
    assert_eq!(
        record.balance_json.as_deref(),
        Some("{\"currency\":\"USD\"}")
    );
    assert_eq!(record.last_success_ms, Some(7_000));
    assert_eq!(record.error_kind.as_deref(), Some("unauthorized"));
    assert_eq!(record.error_text.as_deref(), Some("API Key 无效或已过期"));
    assert_eq!(store.all_caches().unwrap().len(), 1);
}

#[test]
fn settings_kv_round_trip_and_prefix_scan() {
    let store = Store::open_in_memory().unwrap();
    store.setting_set("billing.alerts.enabled", "true").unwrap();
    store
        .setting_set("billing.alerts.enabled", "false")
        .unwrap();
    store
        .setting_set("billing.alerts.recovered.claude.session", "true")
        .unwrap();
    store
        .setting_set("billing.alerts.recovered.codex.weekly", "false")
        .unwrap();
    assert_eq!(
        store
            .setting_get("billing.alerts.enabled")
            .unwrap()
            .as_deref(),
        Some("false")
    );
    assert!(store.setting_get("missing").unwrap().is_none());
    let recovered = store
        .settings_with_prefix("billing.alerts.recovered.")
        .unwrap();
    assert_eq!(recovered.len(), 2);
    assert_eq!(recovered[0].0, "billing.alerts.recovered.claude.session");
    assert!(store.setting_delete("billing.alerts.enabled").unwrap());
    assert!(!store.setting_delete("billing.alerts.enabled").unwrap());
}
