//! 凭据读写：① 存储密文 ② 环境变量 ③ 无。存储有值就以存储为准（不与环境变量合并）。
//!
//! 写入顺序（契约「写入顺序」两条硬要求）：
//! 1. 先落存储、再更新视图 —— 所以凭据写入不看 `enabled`；
//! 2. 先清明文残留、再写密文 —— 这一步在 `yilan_store::Store::set_credential` 里完成。

use super::{now_ms, BillingState, CredentialSource, DEFAULT_RANGE, KEY_RANGE_PREFIX, RANGES};
use std::sync::Arc;

use yilan_core::billing::{resolve_env_credential, split_instance_id};
use yilan_store::billing::{CacheRecord, CredentialRead, InstanceRecord};
use yilan_store::Store;

impl BillingState {
    // ---- 凭据 ----

    pub(crate) fn range_of(&self, instance_id: &str) -> String {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.ranges.get(instance_id).cloned())
            .or_else(|| {
                self.store.as_deref().and_then(|store| {
                    store
                        .setting_get(&format!("{KEY_RANGE_PREFIX}{instance_id}"))
                        .ok()
                        .flatten()
                })
            })
            .filter(|range| RANGES.contains(&range.as_str()))
            .unwrap_or_else(|| DEFAULT_RANGE.to_string())
    }

    fn credential_source(&self, record: &InstanceRecord) -> Option<CredentialSource> {
        credential_source(self.store.as_deref(), record)
    }
    pub(crate) fn credential_value(&self, record: &InstanceRecord) -> Option<String> {
        match self.credential_source(record)? {
            CredentialSource::Stored => {
                let store = self.store.as_deref()?;
                let cipher = self.cipher.as_deref()?;
                match store.credential(cipher, &record.instance_id).ok()? {
                    CredentialRead::Present(value) => Some(value),
                    CredentialRead::Missing | CredentialRead::Unreadable => None,
                }
            }
            CredentialSource::Env(value) => Some(value),
        }
    }

    pub fn save_credential(self: &Arc<Self>, instance_id: &str, credential: &str) {
        let Some(store) = self.store.as_deref() else {
            return;
        };
        let Some(cipher) = self.cipher.as_deref() else {
            eprintln!("yilan: 凭据密钥不可用，无法保存凭据");
            return;
        };
        let value = credential.trim();
        if value.is_empty() {
            return;
        }
        // 规则 1：先落存储（不以「已启用」为前提），再更新视图状态。
        match store.set_credential(cipher, instance_id, value, now_ms()) {
            Ok(true) => {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.last_attempt_ms.remove(instance_id);
                }
                self.tick(now_ms());
            }
            Ok(false) => eprintln!("yilan: 实例不存在，凭据未保存"),
            Err(err) => eprintln!("yilan: 保存凭据失败 {err}"),
        }
        self.emit();
    }

    pub fn clear_credential(&self, instance_id: &str) {
        let Some(store) = self.store.as_deref() else {
            return;
        };
        if let Err(err) = store.clear_credential(instance_id) {
            eprintln!("yilan: 清除凭据失败 {err}");
        }
        // 凭据没了，旧余额必须一起消失（否则会以「有数据」的样子留在页面上）。
        let _ = store.save_cache(&CacheRecord {
            instance_id: instance_id.to_string(),
            ..CacheRecord::default()
        });
        if let Ok(mut inner) = self.inner.lock() {
            inner.last_attempt_ms.remove(instance_id);
        }
        self.emit();
    }

    pub fn set_range(&self, instance_id: &str, range: &str) {
        let Some(store) = self.store.as_deref() else {
            return;
        };
        if !RANGES.contains(&range) {
            return;
        }
        if let Err(err) = store.setting_set(&format!("{KEY_RANGE_PREFIX}{instance_id}"), range) {
            eprintln!("yilan: 保存范围失败 {err}");
        }
        if let Ok(mut inner) = self.inner.lock() {
            inner
                .ranges
                .insert(instance_id.to_string(), range.to_string());
            inner.last_attempt_ms.remove(instance_id);
        }
        self.emit();
    }
}

pub(crate) fn credential_source(
    store: Option<&Store>,
    record: &InstanceRecord,
) -> Option<CredentialSource> {
    let (kind, slug) = split_instance_id(&record.instance_id)?;
    if store
        .and_then(|store| {
            store
                .credential_ciphertext(&record.instance_id)
                .ok()
                .flatten()
        })
        .is_some()
    {
        return Some(CredentialSource::Stored);
    }
    resolve_env_credential(kind, slug, |key| std::env::var(key).ok())
        .map(|(_, value)| CredentialSource::Env(value))
}
