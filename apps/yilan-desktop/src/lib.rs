use tauri::{Listener, Manager};

mod billing;
pub mod cli;
mod clipboard;
mod hotkey_check;
#[cfg(target_os = "macos")]
mod menu;
mod notify;
mod panel;
mod settings;
mod snip;
mod state;
mod system_info;
mod token;
mod tray;
mod update;
mod window_effects;

/// 进程入口：`--cli <cmd>` 走一次性命令行（不建窗口、不进事件循环），否则正常起 GUI。
pub fn main_entry() {
    match cli::parse_args(std::env::args().skip(1)) {
        Ok(None) => run(),
        Ok(Some(invocation)) => std::process::exit(cli::execute(invocation)),
        Err(err) => {
            eprintln!("{}", err.message());
            std::process::exit(err.exit_code());
        }
    }
}

pub fn run() {
    let builder = tauri::Builder::default()
        // 单实例必须最先注册：第二次启动直接唤起已有实例后退出，不再起托盘与采样。
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            use tauri::Manager;
            if let Some(win) = app.get_webview_window(crate::settings::window::SETTINGS_LABEL) {
                let _ = win.show();
                let _ = win.set_focus();
            } else {
                crate::panel::show(app, None, None);
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init());
    // macOS 应用菜单（D3）：一览 / 文件 / 编辑 / 视图 / 窗口 / 帮助。
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::build).on_menu_event(menu::on_event);
    builder
        .invoke_handler(tauri::generate_handler![
            panel::panel_start_drag,
            settings::commands::settings_open,
            settings::commands::settings_get,
            settings::commands::settings_patch,
            settings::commands::settings_reset_section,
            settings::commands::settings_set_menubar,
            settings::commands::settings_migration_status,
            settings::commands::settings_restore_backup,
            settings::commands::autostart_get,
            settings::commands::autostart_set,
            settings::commands::system_permission_status,
            settings::commands::system_permission_open,
            settings::commands::system_permission_open_settings,
            settings::commands::permissions_snapshot,
            settings::commands::permissions_open_settings,
            settings::commands::system_permission_request,
            settings::commands::token_settings_overview,
            settings::commands::about_info,
            update::update_check,
            settings::commands::notify_preview,
            settings::commands::settings_pick_directory,
            notify::sounds::notify_sound_list,
            notify::sounds::notify_sound_catalog,
            notify::sounds::notify_sound_upload,
            notify::sounds::notify_sound_delete,
            notify::sounds::notify_sound_preview,
            clipboard::commands::clipboard_list,
            clipboard::commands::clipboard_get,
            clipboard::commands::clipboard_search,
            clipboard::commands::clipboard_delete,
            clipboard::commands::clipboard_clear,
            clipboard::commands::clipboard_set_pinned,
            clipboard::commands::clipboard_set_secret,
            clipboard::commands::clipboard_reveal_secret,
            clipboard::commands::clipboard_lock_status,
            clipboard::commands::clipboard_lock_set_passcode,
            clipboard::commands::clipboard_lock_clear_passcode,
            clipboard::commands::clipboard_lock,
            clipboard::commands::clipboard_lock_unlock,
            clipboard::commands::clipboard_lock_touch,
            clipboard::commands::clipboard_stack_list,
            clipboard::commands::clipboard_stack_push,
            clipboard::commands::clipboard_stack_clear,
            clipboard::commands::clipboard_paste,
            clipboard::commands::clipboard_paste_text,
            clipboard::commands::clipboard_capture_now,
            clipboard::commands::clipboard_set_paused,
            clipboard::commands::clipboard_status,
            clipboard::commands::clipboard_settings_get,
            clipboard::commands::clipboard_settings_set,
            clipboard::commands::clipboard_thumbnail,
            clipboard::commands::clipboard_image_save,
            clipboard::commands::clipboard_search_mode,
            clipboard::commands::clipboard_export,
            clipboard::commands::clipboard_import_preview,
            clipboard::commands::clipboard_import,
            clipboard::commands::clipboard_reveal,
            clipboard::commands::clipboard_sources,
            clipboard::commands::clipboard_tags,
            clipboard::commands::clipboard_collections,
            clipboard::commands::clipboard_collection_save,
            clipboard::commands::clipboard_collection_delete,
            clipboard::commands::clipboard_set_tags,
            clipboard::commands::clipboard_set_collections,
            clipboard::commands::clipboard_edit_text,
            clipboard::commands::clipboard_reorder,
            clipboard::commands::clipboard_delete_many,
            clipboard::commands::clipboard_set_pinned_many,
            clipboard::commands::clipboard_trash,
            clipboard::commands::clipboard_restore,
            clipboard::commands::clipboard_purge_trash,
            clipboard::commands::clipboard_snippets,
            clipboard::commands::clipboard_snippet_save,
            clipboard::commands::clipboard_snippet_delete,
            clipboard::commands::clipboard_template_render,
            clipboard::commands::clipboard_snippet_paste,
            clipboard::commands::clipboard_snippet_paste_text,
            clipboard::names::clipboard_names,
            clipboard::names::clipboard_set_name,
            clipboard::popup::clipboard_popup_resize,
            clipboard::popup::clipboard_popup_hide,
            clipboard::popup::clipboard_popup_toggle,
            clipboard::popup::clipboard_popup_show,
            clipboard::popup::clipboard_popup_open_panel,
            token::commands::token_status,
            token::commands::token_snapshot,
            token::commands::token_detail,
            token::commands::token_refresh,
            token::commands::token_rebuild,
            token::commands::token_pricing_status,
            token::commands::token_pricing_refresh,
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
            snip::commands::snip_control_at,
            snip::commands::snip_capture_regions,
            snip::commands::snip_cancel,
            snip::commands::snip_permission_status,
            snip::commands::snip_permission_request,
            snip::commands::snip_permission_open_settings,
            snip::commands::snip_displays,
            snip::commands::snip_overlay_backdrop,
            snip::commands::snip_commit,
            snip::commands::snip_pick_save_directory,
            snip::commands::snip_overlay_copy_text,
            snip::commands::snip_compose_preview,
            snip::quick_actions::snip_open_file,
            snip::quick_actions::snip_reveal_path,
            snip::quick_actions::snip_copy_path,
            snip::quick_actions::snip_open_with,
            snip::pin_commands::snip_pin_create,
            snip::pin_commands::snip_pin_create_text,
            snip::pin_commands::snip_pin_create_file,
            snip::pin_commands::snip_pin_create_color,
            snip::pin_commands::snip_pin_close,
            snip::pin_commands::snip_pin_list,
            snip::pin_commands::snip_pin_action,
            snip::pin_commands::snip_pin_hide_all,
            snip::pin_commands::snip_pin_restore,
            snip::sheets::snip_sheet_open,
            snip::sheets::snip_sheet_close,
            snip::pin_commands::snip_pin_key,
            snip::hotkey::snip_hotkeys_status,
            snip::hotkey::snip_hotkeys_sync,
            hotkey_check::hotkey_precheck,
            snip::commands::snip_scroll_capture,
            snip::commands::snip_scroll_stop,
            snip::commands::snip_scroll_finish,
            snip::commands::snip_ocr,
            snip::commands::snip_pin_from_selection,
            snip::commands::snip_upload,
            snip::history_commands::snip_history_list,
            snip::history_commands::snip_history_reopen,
            snip::history_commands::snip_history_backdrop,
            snip::history_commands::snip_history_commit,
            snip::history_commands::snip_history_cancel,
            snip::history_commands::snip_history_remove,
            snip::history_commands::snip_history_copy,
            snip::history_commands::snip_history_reveal,
            snip::history_commands::snip_output_options,
            snip::history_output::snip_combine_history,
            snip::history_output::snip_transform_history,
            snip::pin_commands::snip_pin_edit,
            system_info::system_history,
            system_info::network_process_history,
            system_info::system_history_export,
            system_info::system_sensor_history,
            system_info::system_process_tree,
            system_info::system_process_detail,
            system_info::system_disk_smart,
            app_commands::app_quit,
            app_commands::frontend_log
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // 迁移必须先于设置状态创建：它会把 v1 文件原地升级成 v2。
            settings::migrate::run_at_startup();
            // 自启只保留一个登记源：macOS 13+ 用 SMAppService 登录项，并清掉历史 LaunchAgent；
            // 该调用幂等，dev 二进制 / 旧系统 / 其它平台为 no-op。
            yilan_platform::autostart::migrate();
            let settings = state::init_settings(app.handle());
            app.manage(std::sync::Arc::new(notify::Notifier::new()));
            panel::create(app)?;
            tray::install(app)?;
            // 设置变更（settings:changed 广播）后同步原生窗口外观：主题是应用级 NSAppearance。
            let theme_handle = app.handle().clone();
            app.listen(settings::commands::SETTINGS_CHANGED_EVENT, move |_| {
                window_effects::sync_theme(&theme_handle);
            });

            // 开发/截图：YILAN_OPEN_SETTINGS=1 启动即打开设置窗口，免去点托盘菜单。
            if std::env::var("YILAN_OPEN_SETTINGS").is_ok() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1200));
                    let _ = settings::window::open(&handle);
                });
            }
            let clipboard_state = clipboard::init(app.handle(), settings.clone());
            tray::sync_clipboard_hotkey(app.handle());
            // 开发/自检：YILAN_OPEN_CLIPBOARD=1 启动后打开剪贴板弹窗（与真实热键同一入口）。
            if std::env::var("YILAN_OPEN_CLIPBOARD").is_ok() {
                let handle = app.handle().clone();
                let state = clipboard_state.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    let h = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        eprintln!("yilan: YILAN_OPEN_CLIPBOARD 触发弹窗");
                        crate::clipboard::popup::show(&h, &state);
                    });
                });
            }
            snip::init(app.handle(), clipboard_state.port.clone(), settings.clone());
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

/// 应用级命令：独立子模块承载，避免 `#[tauri::command]` 宏在 crate 根重导出同名宏。
mod app_commands {
    /// 前端诊断日志：JS 未捕获异常 / console.error 经此写进进程 stderr，真机问题不再静默。
    #[tauri::command]
    pub fn frontend_log(message: String) {
        eprintln!("yilan: [frontend] {message}");
    }

    /// 退出应用（设置窗口「退出应用」入口）：走 Tauri 事件循环退出，托盘与采样随进程结束。
    #[tauri::command]
    pub fn app_quit(app: tauri::AppHandle) {
        app.exit(0);
    }
}
