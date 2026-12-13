use std::time::Duration;

use tauri::{AppHandle, Emitter};
use yilan_core::MetricsSnapshot;
use yilan_metrics::Sampler;

pub const METRICS_EVENT: &str = "metrics:tick";

pub fn start_sampling(app: AppHandle) {
    std::thread::spawn(move || {
        let mut sampler = Sampler::new();
        loop {
            let snap = sampler.snapshot();
            update_tray_title(&app, &snap);
            let _ = app.emit(METRICS_EVENT, &snap);
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

fn update_tray_title(app: &AppHandle, snap: &MetricsSnapshot) {
    if let Some(tray) = app.tray_by_id(crate::tray::TRAY_ID) {
        let pct = (snap.cpu * 100.0).round() as i32;
        let _ = tray.set_title(Some(format!("{pct}%")));
    }
}
