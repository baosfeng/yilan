//! 实例管理与刷新入口：启用位、范围、新增 / 删除 / 重命名。
//!
//! 默认实例不可删除（契约「同 provider 多实例」）；删除时凭据 / 缓存 / 提醒状态一并清掉。

use std::sync::Arc;

use yilan_billing::kinds;
use yilan_core::billing::{instance_id as make_instance_id, is_default_instance, validate_slug};
use yilan_store::billing::InstanceRecord;

use super::{now_ms, BillingState};

impl BillingState {
    // ---- 命令层入口 ----

    pub fn request_refresh(self: &Arc<Self>, force: bool) {
        let now = now_ms();
        if force {
            if let Ok(mut inner) = self.inner.lock() {
                inner.last_attempt_ms.clear();
            }
        }
        self.tick(now);
        self.emit();
    }

    pub fn set_enabled(&self, instance_id: &str, enabled: bool) {
        let Some(store) = self.store.as_deref() else {
            return;
        };
        if store
            .set_instance_enabled(instance_id, enabled)
            .unwrap_or(false)
            && enabled
        {
            // 打开开关后允许立刻拉一次。
            if let Ok(mut inner) = self.inner.lock() {
                inner.last_attempt_ms.remove(instance_id);
            }
        }
        self.emit();
    }

    pub fn add_instance(&self, kind_id: &str, slug: &str, title: Option<&str>) {
        let Some(store) = self.store.as_deref() else {
            return;
        };
        let Some(spec) = kinds::spec(kind_id) else {
            return;
        };
        if validate_slug(slug).is_err() {
            return;
        }
        let instance_id = make_instance_id(kind_id, Some(slug));
        if store.get_instance(&instance_id).ok().flatten().is_some() {
            return;
        }
        let sort_order = store.next_sort_order().unwrap_or(0);
        let record = InstanceRecord {
            instance_id,
            kind_id: kind_id.to_string(),
            title: title
                .map(|title| title.trim().to_string())
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| format!("{} {}", spec.title, slug)),
            enabled: true,
            sort_order,
            created_at: now_ms(),
        };
        if let Err(err) = store.upsert_instance(&record) {
            eprintln!("yilan: 新增实例失败 {err}");
        }
        self.emit();
    }

    pub fn remove_instance(&self, instance_id: &str) {
        let Some(store) = self.store.as_deref() else {
            return;
        };
        // 默认实例不可删除（契约「同 provider 多实例」）。
        if is_default_instance(instance_id) {
            return;
        }
        if let Err(err) = store.delete_instance(instance_id) {
            eprintln!("yilan: 删除实例失败 {err}");
        }
        self.emit();
    }

    pub fn rename_instance(&self, instance_id: &str, title: &str) {
        let Some(store) = self.store.as_deref() else {
            return;
        };
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        if let Err(err) = store.rename_instance(instance_id, title) {
            eprintln!("yilan: 重命名实例失败 {err}");
        }
        self.emit();
    }
}
