//! 编排层可离线断言的片段（不碰网络与 AppHandle）。

use super::alerts::{flag, number, window_kind};
use super::*;
use yilan_billing::error::{BillingError, ErrorKind};
use yilan_core::billing::WindowKind;
use yilan_store::secret::SecretCipher;

const NOW: i64 = 1_763_236_800_000;

fn seeded() -> Store {
    let store = Store::open_in_memory().expect("内存库");
    seed_instances(&store);
    store
}

fn cipher() -> SecretCipher {
    SecretCipher::derive(b"test-machine", &[9u8; 32])
}

fn snapshot_of_seeded(store: &Store) -> BillingSnapshot {
    snapshot_of(
        Some(store),
        |record| credential_source(Some(store), record).is_some(),
        false,
        None,
        NOW,
    )
}

#[test]
fn window_kind_maps_contract_tokens() {
    assert_eq!(window_kind("session"), Some(WindowKind::Session));
    assert_eq!(window_kind("daily"), Some(WindowKind::Daily));
    assert_eq!(window_kind("weekly"), Some(WindowKind::Weekly));
    assert_eq!(window_kind("monthly"), Some(WindowKind::Monthly));
    assert_eq!(window_kind("custom"), Some(WindowKind::Custom));
    assert_eq!(window_kind("unknown"), None);
}

#[test]
fn settings_flags_default_true_and_parse_loose_values() {
    let store = Store::open_in_memory().expect("内存库");
    // 缺键 → 默认值（三把开关默认开）
    assert!(flag(&store, KEY_ALERTS, true));
    assert!(!flag(&store, KEY_ALERTS, false));
    store.setting_set(KEY_ALERTS, "false").expect("写");
    assert!(!flag(&store, KEY_ALERTS, true));
    store.setting_set(KEY_ALERTS, "1").expect("写");
    assert!(flag(&store, KEY_ALERTS, false));

    // 数值：非法值回落默认，正常值原样返回
    assert_eq!(number(&store, KEY_RECOVERY_MIN, 10.0), 10.0);
    store.setting_set(KEY_RECOVERY_MIN, "35.5").expect("写");
    assert_eq!(number(&store, KEY_RECOVERY_MIN, 10.0), 35.5);
    store.setting_set(KEY_RECOVERY_MIN, "abc").expect("写");
    assert_eq!(number(&store, KEY_RECOVERY_MIN, 10.0), 10.0);
}

/// 验收「无凭据」链路：9 家provider 全部 unconfigured / configured=false，且不报错。
#[test]
fn no_credentials_marks_all_nine_instances_unconfigured() {
    let store = seeded();
    let snapshot = snapshot_of_seeded(&store);
    assert_eq!(snapshot.instances.len(), 9, "9 家都要出现在实例列表里");
    for view in &snapshot.instances {
        assert_eq!(view.state, "unconfigured", "{} 状态错", view.id);
        assert!(!view.configured, "{} 不该是已配置", view.id);
        assert!(!view.visible, "{} 未配置不可见", view.id);
        assert!(view.balance.is_none(), "{} 未配置不得有余额", view.id);
        assert!(view.error_kind.is_none(), "{} 未配置不得报错", view.id);
        assert!(
            view.error_text.is_none(),
            "{} 未配置不得有错误文案",
            view.id
        );
    }
    assert_eq!(snapshot.aggregate.instance_count, 9);
    assert_eq!(snapshot.aggregate.visible_count, 0);
    assert_eq!(snapshot.aggregate.window_count, 0);
    assert!(!snapshot.paused);
    assert_eq!(snapshot.retry_after_ms, None);
    // 验收证据：`YILAN_DUMP_SNAPSHOT=1 cargo t -p yilan-desktop --lib -- --nocapture`
    if std::env::var("YILAN_DUMP_SNAPSHOT").is_ok() {
        println!(
            "{}",
            serde_json::to_string_pretty(&snapshot).unwrap_or_default()
        );
    }
}

/// 有凭据但无效（401）：state=error + error_kind=unauthorized，不是 unconfigured。
#[test]
fn invalid_credential_lands_in_error_state() {
    let store = seeded();
    let cipher = cipher();
    store.set_instance_enabled("deepseek", true).expect("启用");
    store
        .set_credential(&cipher, "deepseek", "sk-DUMMY-NOT-A-REAL-KEY", NOW)
        .expect("写凭据");
    // finish_fetch 的错误分支写的就是这两列
    let error = BillingError::new(ErrorKind::Unauthorized, "401 Unauthorized".to_string());
    store
        .set_cache_error(
            "deepseek",
            Some(error.kind_str()),
            Some(error.user_message()),
        )
        .expect("写错误");

    let snapshot = snapshot_of_seeded(&store);
    let view = snapshot
        .instances
        .iter()
        .find(|view| view.id == "deepseek")
        .expect("有 deepseek");
    assert_eq!(view.state, "error");
    assert_eq!(view.error_kind.as_deref(), Some("unauthorized"));
    assert!(view.configured);
    assert!(view.visible, "已配置且已启用 → 可见");
    assert!(view.balance.is_none(), "没有可用余额，不塞假 0");
    assert_eq!(view.last_success_ms, None);
    // 其余 8 家仍是未配置
    assert_eq!(
        snapshot
            .instances
            .iter()
            .filter(|view| view.state == "unconfigured")
            .count(),
        8
    );
}

/// 失败保留上次成功数据：有旧余额时状态是 stale 而不是 error。
#[test]
fn failure_with_previous_balance_is_stale_not_error() {
    let store = seeded();
    let cipher = cipher();
    store.set_instance_enabled("claude", true).expect("启用");
    store
        .set_credential(&cipher, "claude", "sk-ant-dummy", NOW)
        .expect("写凭据");
    let balance = Balance::usd();
    store
        .save_cache(&CacheRecord {
            instance_id: "claude".to_string(),
            balance_json: serde_json::to_string(&balance).ok(),
            usage_json: None,
            last_success_ms: Some(NOW - 1_000),
            error_kind: None,
            error_text: None,
        })
        .expect("写缓存");
    store
        .set_cache_error(
            "claude",
            Some("transport"),
            Some("网络不可达（检查网络或代理）"),
        )
        .expect("写错误");

    let snapshot = snapshot_of_seeded(&store);
    let view = snapshot
        .instances
        .iter()
        .find(|view| view.id == "claude")
        .expect("有 claude");
    assert_eq!(view.state, "stale");
    assert!(view.balance.is_some(), "旧余额必须保留");
    assert_eq!(view.last_success_ms, Some(NOW - 1_000));
    assert_eq!(view.error_kind.as_deref(), Some("transport"));
}

/// 凭据零泄漏：错误文案与缓存里都不出现凭据串。
#[test]
fn credential_never_appears_in_error_text() {
    let store = seeded();
    let cipher = cipher();
    let token = "sk-live-SHOULD-NEVER-APPEAR-123456";
    store
        .set_instance_enabled("openrouter", true)
        .expect("启用");
    store
        .set_credential(&cipher, "openrouter", token, NOW)
        .expect("写凭据");

    let error = BillingError::new(ErrorKind::Unauthorized, "401 Unauthorized".to_string());
    assert!(!error.user_message().contains(token));
    assert!(!error.message.contains(token));
    store
        .set_cache_error(
            "openrouter",
            Some(error.kind_str()),
            Some(error.user_message()),
        )
        .expect("写错误");

    let cache = store.cache("openrouter").expect("读缓存").expect("有行");
    let texts = [cache.error_kind, cache.error_text, cache.balance_json];
    for text in texts.into_iter().flatten() {
        assert!(!text.contains(token), "缓存里出现了凭据明文");
        assert!(!text.contains("sk-live"), "缓存里出现了凭据前缀");
    }
    // 存储侧只有密文
    let stored = store.credential_ciphertext("openrouter").unwrap().unwrap();
    assert!(stored.starts_with("enc:v1:"));
    assert!(!stored.contains(token));
}

/// 退避与暂停要出现在快照里（UI 靠它显示「重试中 / 已暂停」）。
#[test]
fn snapshot_carries_pause_and_backoff() {
    let store = seeded();
    let snapshot = snapshot_of(Some(&store), |_| false, true, Some(NOW + 60_000), NOW);
    assert!(snapshot.paused);
    assert_eq!(snapshot.retry_after_ms, Some(NOW + 60_000));
    assert_eq!(snapshot.generated_ms, NOW);
}

/// 真机 401 降级实测（默认 ignore：需要联网，用 `cargo t -p yilan-desktop -- --ignored` 跑）。
#[test]
#[ignore = "需要联网：用假 key 打 DeepSeek 官方端点，验证 401 → unauthorized"]
fn deepseek_invalid_key_maps_to_unauthorized() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("运行时");
    let fetcher = Fetcher::new().expect("网络客户端");
    let result = runtime.block_on(fetcher.fetch(&FetchRequest {
        kind: "deepseek",
        base_url: "",
        credential: "sk-0000000000000000000000000000000000000000",
        range: "24h",
    }));
    match result {
        Ok(decoded) => panic!("假 Key 不该拿到数据：{:?}", decoded.balance),
        Err(err) => {
            println!("kind={} message={}", err.kind_str(), err.user_message());
            assert_eq!(err.kind_str(), "unauthorized");
            assert!(!err.user_message().contains("sk-"));
        }
    }
}
