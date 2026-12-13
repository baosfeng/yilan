//! Tauri 命令：11 条，签名逐字照 `docs/12-M5契约.md`「Tauri 命令」节。
//!
//! 除 `billing_alert_prefs` / `billing_set_alert_prefs` 返回 `AlertPrefs` 外，
//! 其余 9 条一律返回**当前快照**（命令返回前先重算，前端不需要再取一次）。

use std::sync::Arc;

use tauri::State;

use super::view::{AlertPrefs, BillingSnapshot};
use super::BillingState;

#[tauri::command]
pub fn billing_snapshot(state: State<'_, Arc<BillingState>>) -> BillingSnapshot {
    state.snapshot()
}

#[tauri::command]
pub fn billing_refresh(
    force: Option<bool>,
    state: State<'_, Arc<BillingState>>,
) -> BillingSnapshot {
    state.request_refresh(force.unwrap_or(false));
    state.snapshot()
}

#[tauri::command]
pub fn billing_set_enabled(
    instance_id: String,
    enabled: bool,
    state: State<'_, Arc<BillingState>>,
) -> BillingSnapshot {
    state.set_enabled(&instance_id, enabled);
    state.snapshot()
}

#[tauri::command]
pub fn billing_save_credential(
    instance_id: String,
    credential: String,
    state: State<'_, Arc<BillingState>>,
) -> BillingSnapshot {
    state.save_credential(&instance_id, &credential);
    state.snapshot()
}

#[tauri::command]
pub fn billing_clear_credential(
    instance_id: String,
    state: State<'_, Arc<BillingState>>,
) -> BillingSnapshot {
    state.clear_credential(&instance_id);
    state.snapshot()
}

#[tauri::command]
pub fn billing_set_range(
    instance_id: String,
    range: String,
    state: State<'_, Arc<BillingState>>,
) -> BillingSnapshot {
    state.set_range(&instance_id, &range);
    state.snapshot()
}

#[tauri::command]
pub fn billing_add_instance(
    kind_id: String,
    slug: String,
    title: Option<String>,
    state: State<'_, Arc<BillingState>>,
) -> BillingSnapshot {
    state.add_instance(&kind_id, &slug, title.as_deref());
    state.snapshot()
}

#[tauri::command]
pub fn billing_remove_instance(
    instance_id: String,
    state: State<'_, Arc<BillingState>>,
) -> BillingSnapshot {
    state.remove_instance(&instance_id);
    state.snapshot()
}

#[tauri::command]
pub fn billing_rename_instance(
    instance_id: String,
    title: String,
    state: State<'_, Arc<BillingState>>,
) -> BillingSnapshot {
    state.rename_instance(&instance_id, &title);
    state.snapshot()
}

#[tauri::command]
pub fn billing_alert_prefs(state: State<'_, Arc<BillingState>>) -> AlertPrefs {
    state.alert_prefs()
}

#[tauri::command]
pub fn billing_set_alert_prefs(
    patch: AlertPrefs,
    state: State<'_, Arc<BillingState>>,
) -> AlertPrefs {
    state.set_alert_prefs(&patch)
}
