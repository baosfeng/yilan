mod clipboard;
mod panel;
mod state;
mod token;
mod tray;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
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
            token::commands::token_rebuild
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let settings = state::init_settings(app.handle());
            panel::create(app)?;
            tray::install(app)?;
            let clipboard_state = clipboard::init(app.handle(), settings.clone());
            token::init(app.handle(), clipboard_state.store.clone());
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
