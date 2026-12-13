mod billing;
mod clipboard;
mod panel;
mod snip;
mod state;
mod token;
mod tray;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            state::settings_get,
            state::settings_set_menubar,
            clipboard::commands::clipboard_list,
            clipboard::commands::clipboard_get,
            clipboard::commands::clipboard_search,
            clipboard::commands::clipboard_delete,
            clipboard::commands::clipboard_clear,
            clipboard::commands::clipboard_set_pinned,
            clipboard::commands::clipboard_stack_list,
            clipboard::commands::clipboard_stack_push,
            clipboard::commands::clipboard_stack_clear,
            clipboard::commands::clipboard_paste,
            clipboard::commands::clipboard_capture_now,
            clipboard::commands::clipboard_set_paused,
            clipboard::commands::clipboard_status,
            clipboard::commands::clipboard_settings_get,
            clipboard::commands::clipboard_settings_set,
            clipboard::commands::clipboard_thumbnail,
            token::commands::token_status,
            token::commands::token_snapshot,
            token::commands::token_detail,
            token::commands::token_refresh,
            token::commands::token_rebuild,
            billing::commands::billing_snapshot,
            billing::commands::billing_refresh,
            billing::commands::billing_set_enabled,
            billing::commands::billing_save_credential,
            billing::commands::billing_clear_credential,
            billing::commands::billing_set_range,
            billing::commands::billing_add_instance,
            billing::commands::billing_remove_instance,
            billing::commands::billing_rename_instance,
            billing::commands::billing_alert_prefs,
            billing::commands::billing_set_alert_prefs,
            snip::commands::snip_begin,
            snip::commands::snip_capture_begin,
            snip::commands::snip_capture_region,
            snip::commands::snip_cancel,
            snip::commands::snip_permission_status,
            snip::commands::snip_permission_request,
            snip::commands::snip_permission_open_settings,
            snip::commands::snip_displays,
            snip::commands::snip_overlay_backdrop,
            snip::commands::snip_commit,
            snip::commands::snip_compose_preview,
            snip::pin_commands::snip_pin_create,
            snip::pin_commands::snip_pin_close,
            snip::pin_commands::snip_pin_list,
            snip::pin_commands::snip_pin_action,
            snip::pin_commands::snip_pin_hide_all,
            snip::pin_commands::snip_pin_restore,
            snip::pin_commands::snip_pin_key
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let settings = state::init_settings(app.handle());
            panel::create(app)?;
            tray::install(app)?;
            let clipboard_state = clipboard::init(app.handle(), settings.clone());
            snip::init(app.handle(), clipboard_state.port.clone());
            token::init(app.handle(), clipboard_state.store.clone());
            billing::BillingState::init(app.handle(), clipboard_state.store.clone());
            state::start_sampling(app.handle().clone(), settings);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == panel::PANEL_LABEL {
                if let tauri::WindowEvent::Focused(false) = event {
                    tray::note_focus_lost();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run yilan");
}
