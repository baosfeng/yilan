//! 编排层可离线断言的片段（不碰网络与 AppHandle）。

use super::alerts::{flag, number, window_kind};
use super::*;
use yilan_billing::error::{BillingError, ErrorKind};
use yilan_billing::providers::deepseek::AuthMode;
use yilan_core::billing::WindowKind;
use yilan_store::billing::CredentialRead;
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
        |record| {
            credential_source(Some(store), record)
                .is_some()
                .then_some(AuthMode::ApiKey)
        },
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

/// 验收「无凭据」链路：16 家 provider 全部 unconfigured / configured=false，且不报错。
#[test]
fn no_credentials_marks_all_nine_instances_unconfigured() {
    let store = seeded();
    let snapshot = snapshot_of_seeded(&store);
    assert_eq!(snapshot.instances.len(), 16, "16 家都要出现在实例列表里");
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
    assert_eq!(snapshot.aggregate.instance_count, 16);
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
    // 其余 15 家仍是未配置（16 家 - 已配置的 deepseek）
    assert_eq!(
        snapshot
            .instances
            .iter()
            .filter(|view| view.state == "unconfigured")
            .count(),
        15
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
    let snapshot = snapshot_of(Some(&store), |_| None, true, Some(NOW + 60_000), NOW);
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

/// 真机验收（平台用量）：`YILAN_DS_TOKEN` / `YILAN_DS_COOKIE` 存在时打一次真实请求，
/// 与 2026-12-13 的基线逐项比对；缺失环境变量则打印原因并跳过（不失败）。
///
/// 打印时只输出长度与解码结果，**绝不输出 token / cookie 原文**。
#[test]
#[ignore = "需要联网 + 真实凭据：YILAN_DS_TOKEN / YILAN_DS_COOKIE"]
fn deepseek_platform_matches_real_baseline() {
    let token = std::env::var("YILAN_DS_TOKEN")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let Some(token) = token else {
        println!("skip: 未设置 YILAN_DS_TOKEN（真实凭据不进代码 / 测试 / 文档）");
        return;
    };
    let cookie = std::env::var("YILAN_DS_COOKIE")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    println!(
        "凭据形态：token 长度 {} / cookie 长度 {}",
        token.len(),
        cookie.as_deref().map(str::len).unwrap_or(0)
    );

    // 走真实链路：先落存储（加密），再解回来用（与 UI 填凭据同一条路径）。
    let store = seeded();
    store.set_instance_enabled("deepseek", true).expect("启用");
    let cipher = cipher();
    let mut raw = format!("token={token}");
    if let Some(cookie) = cookie.as_deref() {
        raw.push_str("; cookie=");
        raw.push_str(cookie);
    }
    store
        .set_credential(&cipher, "deepseek", &raw, NOW)
        .expect("写凭据");
    let credential = match store.credential(&cipher, "deepseek").expect("读凭据") {
        CredentialRead::Present(value) => value,
        other => panic!("凭据回读失败：{other:?}"),
    };

    // 基线窗口会随日期滑动；滑走了就跳过数值断言（不伪造通过）。
    let (start, end) = yilan_billing::providers::deepseek_platform::window_bounds(now_ms());
    println!("窗口：{start} → {end}（CST 天边界）");
    if (start, end) != (1_796_572_800, 1_797_177_600) {
        println!("skip: 窗口已滑动（基线是 1796572800→1797177600），基线数值不再适用");
        return;
    }

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("运行时");
    let fetcher = Fetcher::new().expect("网络客户端");
    let decoded = runtime
        .block_on(fetcher.fetch(&FetchRequest {
            kind: "deepseek",
            base_url: "",
            credential: &credential,
            range: "7d",
        }))
        .expect("真实请求失败（检查 token / cookie 是否过期）");

    let usage = decoded.usage.as_ref().expect("平台模式必须带回 usage");
    let totals = &usage.totals;
    println!(
        "四桶：uncached={:?} cache_read={:?} output={:?} requests={} other={}",
        totals.input_tokens,
        totals.cached_input_tokens,
        totals.output_tokens,
        totals.request_count,
        totals.other
    );
    println!(
        "花费：{:?} {}",
        decoded.balance.purchased, decoded.balance.currency
    );
    println!("天桶 {} 个", usage.buckets.len());
    for group in &usage.groups {
        println!(
            "分组 {} requests={} uncached={:?} cache_read={:?} output={:?}",
            group.model,
            group.request_count,
            group.input_tokens,
            group.cached_input_tokens,
            group.output_tokens
        );
    }

    assert_eq!(totals.input_tokens, Some(48_161), "未缓存输入");
    assert_eq!(totals.cached_input_tokens, Some(534_912), "缓存读");
    assert_eq!(totals.output_tokens, Some(12_008), "输出");
    assert_eq!(totals.request_count, 30, "请求数");
    // 真机样本里 `other` 不是 0：平台在 `function_series` 里上报 `FUNCTION_CALL`（tool-fetch / tool-search），
    // 它是工具调用次数、不是模型请求数，按解码器的既定口径归 `other`，绝不混进 request_count。
    assert_eq!(totals.other, 417.0, "工具调用（FUNCTION_CALL）合计");
    let cost = decoded.balance.purchased.expect("花费金额");
    assert!((cost - 0.189_625_48).abs() < 1e-9, "花费 {cost}");
    let company = usage
        .groups
        .iter()
        .find(|group| group.model.contains("company"))
        .expect("company 分组");
    assert_eq!(company.request_count, 28);
    assert_eq!(company.cached_input_tokens, Some(534_912));
    let home = usage
        .groups
        .iter()
        .find(|group| group.model.contains("home"))
        .expect("home 分组");
    assert_eq!(home.request_count, 2);
    assert_eq!(home.output_tokens, Some(42));
}
