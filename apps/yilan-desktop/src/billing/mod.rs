//! 额度后台编排：1s tick 拉取、429 全局退避、锁屏暂停、提醒投递、快照推送。
//!
//! 职责边界：本模块只做「什么时候请求、结果怎么落到 store、事件什么时候发」；
//! 模型与口径在 `yilan-core`，9 家 provider 在 `yilan-billing`，SQLite 在 `yilan-store`。

pub mod alerts;
pub mod commands;
pub mod credentials;
pub mod instances;
pub mod notify;
pub mod view;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use yilan_billing::error::{BillingError, ErrorKind};
use yilan_billing::providers::deepseek::{self as deepseek_provider, AuthMode};
use yilan_billing::{kinds, Decoded, FetchRequest, Fetcher};
use yilan_core::billing::refresh::{GlobalBackoff, ScreenActivity as PauseState};
use yilan_core::billing::{is_due, Balance};
use yilan_store::billing::{CacheRecord, InstanceRecord};
use yilan_store::secret::SecretCipher;
use yilan_store::Store;

use credentials::credential_source;
use view::{BillingSnapshot, InstanceView, UsageView};

pub const BILLING_EVENT: &str = "yilan://billing-updated";

/// 1s 节拍：与菜单栏采样同频，`is_due` 决定是否真发请求。
const TICK: Duration = Duration::from_secs(1);
/// 同时在飞的最大请求数（契约「并发上限 3」）。
const MAX_CONCURRENT: usize = 3;
/// 提醒开关的存储键（沿用老键名）。
const KEY_ALERTS: &str = "billing.alerts.enabled";
const KEY_RESET: &str = "billing.alerts.reset.enabled";
const KEY_RECOVERY: &str = "billing.alerts.recovery.enabled";
const KEY_RECOVERY_MIN: &str = "billing.alerts.recovery.minPercent";
const KEY_RECOVERED_PREFIX: &str = "billing.alerts.recovered.";
/// 用量范围（只有 Ollama 有意义）。
const KEY_RANGE_PREFIX: &str = "billing.usage.range.";
const DEFAULT_RANGE: &str = "24h";
const RANGES: [&str; 3] = ["24h", "7d", "30d"];

struct Inner {
    running: HashSet<String>,
    last_attempt_ms: HashMap<String, i64>,
    ranges: HashMap<String, String>,
}

pub struct BillingState {
    app: AppHandle,
    store: Option<Arc<Store>>,
    cipher: Option<Arc<SecretCipher>>,
    fetcher: Option<Arc<Fetcher>>,
    runtime: tokio::runtime::Runtime,
    pause: Mutex<PauseState>,
    backoff: Mutex<GlobalBackoff>,
    inner: Mutex<Inner>,
}

impl BillingState {
    // ---- 生命周期 ----

    /// 注册状态、播种 9 家实例并启动 1s 检查线程。
    pub fn init(app: &AppHandle, store: Option<Arc<Store>>) -> Arc<Self> {
        let cipher = key_path().and_then(|path| {
            let seed = yilan_platform::machine::machine_seed();
            match SecretCipher::open(&path, &seed) {
                Ok(cipher) => Some(Arc::new(cipher)),
                Err(err) => {
                    // 不打印路径以外的任何内容；密钥文件建不出来按「未配置」处理。
                    eprintln!("yilan: 凭据密钥不可用（按未配置处理）：{err}");
                    None
                }
            }
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build();
        let runtime = match runtime {
            Ok(runtime) => Some(runtime),
            Err(err) => {
                eprintln!("yilan: 网络运行时不���用 {err}");
                None
            }
        };
        let fetcher = Fetcher::new().ok().map(Arc::new);
        let Some(runtime) = runtime else {
            // 没有运行时就退化成「永远不请求」的空编排，命令仍可用。
            let state = Arc::new(Self {
                app: app.clone(),
                store,
                cipher,
                fetcher: None,
                runtime: tokio::runtime::Builder::new_current_thread()
                    .build()
                    .expect("单线程运行时"),
                pause: Mutex::new(PauseState::new()),
                backoff: Mutex::new(GlobalBackoff::default()),
                inner: Mutex::new(Inner::empty()),
            });
            app.manage(Arc::clone(&state));
            return state;
        };
        let state = Arc::new(Self {
            app: app.clone(),
            store,
            cipher,
            fetcher,
            runtime,
            pause: Mutex::new(PauseState::new()),
            backoff: Mutex::new(GlobalBackoff::default()),
            inner: Mutex::new(Inner::empty()),
        });
        state.seed_instances();
        // 开发/截图逃生口：YILAN_SEED_CREDENTIAL="deepseek=token=…; cookie=…" 启动即写入凭据并解锁实例，
        // 免去在 UI 上点凭据弹层（凭据只进加密库，不进日志）。
        if let Ok(seed) = std::env::var("YILAN_SEED_CREDENTIAL") {
            if let Some((instance, credential)) = seed.split_once('=') {
                let instance = instance.trim();
                if !instance.is_empty() && !credential.trim().is_empty() && state.cipher.is_some() {
                    state.save_credential(instance, credential.trim());
                    state.set_enabled(instance, true);
                }
            }
        }
        app.manage(Arc::clone(&state));
        spawn_ticker(Arc::clone(&state));
        state
    }

    /// 播种 9 家 provider（缺行才插入：不覆盖用户改过的标题与启用位）。
    fn seed_instances(&self) {
        if let Some(store) = self.store.as_deref() {
            seed_instances(store);
        }
    }
    // ---- 快照 ----

    pub fn snapshot(&self) -> BillingSnapshot {
        let now = now_ms();
        let paused = self.is_paused();
        let retry_after_ms = self
            .backoff
            .lock()
            .ok()
            .and_then(|backoff| backoff.blocked_until(now));
        let store = self.store.as_deref();
        snapshot_of(
            store,
            |record| self.auth_mode(record),
            paused,
            retry_after_ms,
            now,
        )
    }

    /// 凭据形态 → 认证类型（`None` = 未配置）。密文解不开仍按已配置、API Key 处理。
    fn auth_mode(&self, record: &InstanceRecord) -> Option<AuthMode> {
        match credential_source(self.store.as_deref(), record)? {
            CredentialSource::Env(value) => Some(deepseek_provider::detect_mode(&value)),
            CredentialSource::Stored => Some(
                self.credential_value(record)
                    .map(|value| deepseek_provider::detect_mode(&value))
                    .unwrap_or(AuthMode::ApiKey),
            ),
        }
    }
}

/// 纯映射：实例行 + 缓存 + 凭据可见性 → 视图（无 IO、无 AppHandle，可单测）。
pub fn view_of(
    record: &InstanceRecord,
    cache: Option<&CacheRecord>,
    auth: Option<AuthMode>,
    range: &str,
) -> InstanceView {
    {
        let spec = kinds::spec(&record.kind_id);
        let configured = auth.is_some();
        let balance = cache
            .and_then(|cache| cache.balance_json.as_deref())
            .and_then(|json| serde_json::from_str::<Balance>(json).ok());
        let usage = cache
            .and_then(|cache| cache.usage_json.as_deref())
            .and_then(|json| serde_json::from_str::<UsageView>(json).ok());
        let error_kind = cache.and_then(|cache| cache.error_kind.clone());
        let error_text = cache.and_then(|cache| cache.error_text.clone());
        let last_success_ms = cache.and_then(|cache| cache.last_success_ms);

        // 未配置：不展示任何余额，也不报错（契约「无凭据时」）。
        let (state, balance) = if !configured {
            (view::STATE_UNCONFIGURED, None)
        } else if error_kind.is_some() {
            if balance.is_some() {
                (view::STATE_STALE, balance)
            } else {
                (view::STATE_ERROR, None)
            }
        } else if balance.is_some() {
            (view::STATE_OK, balance)
        } else {
            (view::STATE_LOADING, None)
        };

        let supports_usage = kinds::supports_usage(&record.kind_id, auth);
        let supports_series = spec.is_some_and(|spec| spec.supports_series);
        InstanceView {
            id: record.instance_id.clone(),
            kind: record.kind_id.clone(),
            title: record.title.clone(),
            symbol: spec.map(|spec| spec.symbol.to_string()).unwrap_or_default(),
            enabled: record.enabled,
            configured,
            visible: configured && record.enabled,
            state: state.to_string(),
            error_kind,
            error_text,
            last_success_ms,
            supports_usage,
            supports_series,
            range: range.to_string(),
            supported_ranges: if supports_series {
                RANGES.iter().map(|range| range.to_string()).collect()
            } else {
                Vec::new()
            },
            balance: balance.as_ref().map(view::BalanceView::from),
            usage: if supports_usage { usage } else { None },
        }
    }
}

/// 无 AppHandle 的快照构建：命令层与单测共用同一条路径。
pub fn snapshot_of(
    store: Option<&Store>,
    auth: impl Fn(&InstanceRecord) -> Option<AuthMode>,
    paused: bool,
    retry_after_ms: Option<i64>,
    now: i64,
) -> BillingSnapshot {
    let Some(store) = store else {
        return BillingSnapshot {
            generated_ms: now,
            paused,
            retry_after_ms,
            instances: Vec::new(),
            aggregate: view::aggregate(&[], now),
        };
    };
    let records = store.list_instances().unwrap_or_default();
    let caches: HashMap<String, CacheRecord> = store
        .all_caches()
        .unwrap_or_default()
        .into_iter()
        .map(|record| (record.instance_id.clone(), record))
        .collect();
    let instances: Vec<InstanceView> = records
        .iter()
        .map(|record| {
            view_of(
                record,
                caches.get(&record.instance_id),
                auth(record),
                &range_of(store, &record.instance_id),
            )
        })
        .collect();
    let aggregate = view::aggregate(&instances, now);
    BillingSnapshot {
        generated_ms: now,
        paused,
        retry_after_ms,
        instances,
        aggregate,
    }
}

fn range_of(store: &Store, instance_id: &str) -> String {
    store
        .setting_get(&format!("{KEY_RANGE_PREFIX}{instance_id}"))
        .ok()
        .flatten()
        .filter(|range| RANGES.contains(&range.as_str()))
        .unwrap_or_else(|| DEFAULT_RANGE.to_string())
}

impl BillingState {
    fn is_paused(&self) -> bool {
        self.pause
            .lock()
            .map(|pause| pause.is_paused())
            .unwrap_or(false)
    }

    pub fn emit(&self) {
        let _ = self.app.emit(BILLING_EVENT, self.snapshot());
    }

    // ---- 屏幕状态与节拍 ----

    /// 应用一次屏幕观测；返回状态是否变化（据此推快照）。
    fn observe_screen(&self, now: i64, locked: bool, display_asleep: bool) -> bool {
        let Ok(mut pause) = self.pause.lock() else {
            return false;
        };
        pause.apply(now, locked, display_asleep)
    }

    /// 一轮调度：退避期内不请求；锁屏不请求；每家用各自 `is_due` 判定。
    fn tick(self: &Arc<Self>, now: i64) {
        if self.is_paused() {
            return;
        }
        if self
            .backoff
            .lock()
            .map(|backoff| backoff.is_blocked(now))
            .unwrap_or(false)
        {
            return;
        }
        let Some(store) = self.store.as_deref() else {
            return;
        };
        let (running, last_attempt) = match self.inner.lock() {
            Ok(inner) => (inner.running.clone(), inner.last_attempt_ms.clone()),
            Err(_) => return,
        };
        if running.len() >= MAX_CONCURRENT {
            return;
        }
        let mut slots = MAX_CONCURRENT - running.len();
        let records = store.list_instances().unwrap_or_default();
        for record in records {
            if slots == 0 {
                break;
            }
            if !record.enabled || running.contains(&record.instance_id) {
                continue;
            }
            // 无凭据不发请求（不报错、不发通知）。
            let Some(credential) = self.credential_value(&record) else {
                continue;
            };
            // 间隔按认证类型算：DeepSeek 平台模式 ≥300s（WAF 敏感）。
            let mode = deepseek_provider::detect_mode(&credential);
            let interval = kinds::refresh_interval_secs(&record.kind_id, Some(mode));
            let last = last_attempt.get(&record.instance_id).copied();
            if !is_due(now, last, interval) {
                continue;
            }
            slots -= 1;
            self.spawn_fetch(record, credential);
        }
    }

    fn spawn_fetch(self: &Arc<Self>, record: InstanceRecord, credential: String) {
        let now = now_ms();
        if let Ok(mut inner) = self.inner.lock() {
            inner.running.insert(record.instance_id.clone());
            inner
                .last_attempt_ms
                .insert(record.instance_id.clone(), now);
        }
        self.emit();
        let range = self.range_of(&record.instance_id);
        let fetcher = self.fetcher.clone();
        let state = Arc::clone(self);
        // 请求在独立 tokio 任务里跑，1s 节拍不被网络阻塞。
        self.runtime.spawn(async move {
            let request = FetchRequest {
                kind: &record.kind_id,
                base_url: "",
                credential: &credential,
                range: &range,
            };
            let result = match fetcher.as_deref() {
                Some(fetcher) => fetcher.fetch(&request).await,
                None => Err(BillingError::new(
                    ErrorKind::Transport,
                    "网络客户端不可用".to_string(),
                )),
            };
            state.finish_fetch(&record.instance_id, result);
        });
    }

    /// 收下一次请求结果：成功写缓存 + 评估提醒；失败保留上次成功数据。
    fn finish_fetch(&self, instance_id: &str, result: Result<Decoded, BillingError>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.running.remove(instance_id);
        }
        let Some(store) = self.store.as_deref() else {
            return;
        };
        let now = now_ms();
        match result {
            Ok(decoded) => {
                let cache = CacheRecord {
                    instance_id: instance_id.to_string(),
                    balance_json: serde_json::to_string(&decoded.balance).ok(),
                    // 用量明细只有 Ollama 有；其余 provider 的 `decoded.usage` 恒为 None。
                    usage_json: decoded.usage.as_ref().and_then(|usage| {
                        serde_json::to_string(&view::UsageView::from(usage)).ok()
                    }),
                    last_success_ms: Some(now),
                    error_kind: None,
                    error_text: None,
                };
                if let Err(err) = store.save_cache(&cache) {
                    eprintln!("yilan: 写入额度缓存失败 {err}");
                }
                if let Ok(Some(record)) = store.get_instance(instance_id) {
                    self.evaluate_alerts(&record, &decoded.balance, now);
                }
            }
            Err(err) => {
                // 429 全局退避：取所有失败里最大的 Retry-After。
                if err.kind_str() == "rate_limited" {
                    let retry_after = err
                        .retry_after_secs
                        .unwrap_or(yilan_core::billing::DEFAULT_RETRY_AFTER_SECS);
                    if let Ok(mut backoff) = self.backoff.lock() {
                        backoff.absorb(now, retry_after);
                    }
                }
                // 错误文案直接用人话；凭据一律不进日志。
                if let Err(write) = store.set_cache_error(
                    instance_id,
                    Some(err.kind_str()),
                    Some(err.user_message()),
                ) {
                    eprintln!("yilan: 写入额度错误失败 {write}");
                }
            }
        }
        self.emit();
    }
}

/// 凭据来源：存储优先，其次环境变量，最后无。
pub(crate) enum CredentialSource {
    Stored,
    Env(String),
}

impl Inner {
    fn empty() -> Self {
        Self {
            running: HashSet::new(),
            last_attempt_ms: HashMap::new(),
            ranges: HashMap::new(),
        }
    }
}

fn seed_instances(store: &Store) {
    let now = now_ms();
    for (index, spec) in kinds::KINDS.iter().enumerate() {
        let record = InstanceRecord {
            instance_id: spec.kind_id.to_string(),
            kind_id: spec.kind_id.to_string(),
            title: spec.title.to_string(),
            enabled: false,
            sort_order: index as i64,
            created_at: now,
        };
        if let Err(err) = store.ensure_instance(&record) {
            eprintln!("yilan: 播种额度实例失败 {err}");
        }
    }
}

fn key_path() -> Option<std::path::PathBuf> {
    yilan_platform::paths::credentials_key_path()
}

fn spawn_ticker(state: Arc<BillingState>) {
    std::thread::spawn(move || loop {
        let now = now_ms();
        let activity = yilan_platform::screen::screen_activity();
        if state.observe_screen(now, activity.locked, activity.display_asleep) {
            // 暂停 / 恢复都要立刻推一次快照（否则整页会空白）。
            state.emit();
        }
        state.tick(now);
        std::thread::sleep(TICK);
    });
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
