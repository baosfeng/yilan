mod panel;
mod state;
mod tray;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            state::settings_get,
            state::settings_set_menubar
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let settings = state::init_settings(app.handle());
            panel::create(app)?;
            tray::install(app)?;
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
