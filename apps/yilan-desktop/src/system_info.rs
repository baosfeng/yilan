//! 系统页按需命令：进程树、单进程详情、磁盘 SMART。
//!
//! 这三个都不进 1s 快照：进程树几百个节点、SMART 要 spawn `diskutil`，
//! 只有用户打开对应页面 / 点开进程时才拉一次。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use yilan_core::metrics::{metrics_csv, HistoryRange, MetricHistory};
use yilan_core::sensor_history::{
    sensor_history_targets, SensorHistory, SensorHistoryRange, SensorHistorySeries,
};
use yilan_core::network_history::{
    clamp_network_history_minutes, network_series_bucket_ms, NetworkProcessHistory,
};
use yilan_core::{DiskSmart, ProcessDetail, ProcessTreeNode};

use crate::clipboard::ClipboardState;

/// 全机进程树（已排序、已按上限截断）。
#[tauri::command]
pub fn system_process_tree() -> Vec<ProcessTreeNode> {
    yilan_metrics::process_tree()
}

/// 单进程详情；进程不存在时返回 null。
#[tauri::command]
pub fn system_process_detail(pid: u32) -> Option<ProcessDetail> {
    yilan_metrics::process_detail(pid)
}

/// 系统指标历史（M13.9，契约 see docs/24）：按 range 降采样查询当前库的 system_metric_samples。
/// range 只接受 1h / 6h / 24h / 7d，未知值按 24h；store 不可用或查询失败降级为空 points（不 panic）。
#[tauri::command]
pub fn system_history(
    range: String,
    state: tauri::State<'_, Arc<ClipboardState>>,
) -> MetricHistory {
    let range = HistoryRange::parse(&range).unwrap_or(HistoryRange::Day);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let empty = || MetricHistory {
        range: range.as_str().to_string(),
        from_ms: now_ms.saturating_sub(range.span_ms()),
        to_ms: now_ms,
        bucket_ms: range.bucket_ms(),
        points: Vec::new(),
    };
    let Some(store) = state.store.as_ref() else {
        return empty();
    };
    match store.history_query(range, now_ms) {
        Ok(history) => history,
        Err(err) => {
            eprintln!("yilan: 系统历史查询失败（返回空曲线）：{err}");
            empty()
        }
    }
}

/// 进程级网络历史（M16.4，契约 docs/m16/m164-net-history.md §2.4）：窗口聚合 + 选中进程/应用的
/// 降采样时间序列（pid 优先，其次非空 name）；store 不可用或查询失败降级为空结构，不 panic。
#[tauri::command]
pub fn network_process_history(
    minutes: u32,
    pid: Option<u32>,
    name: Option<String>,
    state: tauri::State<'_, Arc<ClipboardState>>,
) -> NetworkProcessHistory {
    let minutes = clamp_network_history_minutes(i64::from(minutes));
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let empty = || NetworkProcessHistory {
        minutes,
        from_ms: now_ms.saturating_sub(u64::from(minutes) * 60_000),
        to_ms: now_ms,
        bucket_ms: network_series_bucket_ms(minutes),
        processes: Vec::new(),
        apps: Vec::new(),
        series: Vec::new(),
    };
    let Some(store) = state.store.as_ref() else {
        return empty();
    };
    match store.network_history_query(minutes, now_ms, pid, name.as_deref()) {
        Ok(history) => history,
        Err(err) => {
            eprintln!("yilan: 进程网络历史查询失败（返回空表）：{err}");
            empty()
        }
    }
}

/// 历史导出格式（M16.3）：只接受小写 `csv` / `json`。
/// 传感器历史查询的纯逻辑（M16.4 · S7）：白名单来自当前快照，store 只补降采样点。
/// store 缺失 / 查询失败降级为「保留白名单元数据 + 空 points」；快照缺失 → 空 series。
pub fn sensor_history_report(
    store: Option<&yilan_store::Store>,
    snapshot: Option<&yilan_core::SensorSnapshot>,
    range: SensorHistoryRange,
    now_ms: u64,
) -> SensorHistory {
    let targets: Vec<SensorHistorySeries> =
        snapshot.map(sensor_history_targets).unwrap_or_default();
    let empty = |targets: Vec<SensorHistorySeries>| SensorHistory {
        range: range.as_str().to_string(),
        from_ms: now_ms.saturating_sub(range.span_ms()),
        to_ms: now_ms,
        bucket_ms: range.bucket_ms(),
        series: targets,
    };
    let Some(store) = store else {
        return empty(targets);
    };
    match store.sensor_history_query(range, now_ms, &targets) {
        Ok(history) => history,
        Err(err) => {
            eprintln!("yilan: 传感器历史查询失败（返回空曲线）：{err}");
            empty(targets)
        }
    }
}

/// 逐路传感器 / 风扇历史（M16.4 · S7，契约 docs/m16/m164-sensors-history.md §3）。
/// range 只接受 1h / 6h / 24h，未知值按 24h；store 不可用或查询失败降级为空 points（不 panic）。
#[tauri::command]
pub fn system_sensor_history(
    range: String,
    state: tauri::State<'_, Arc<ClipboardState>>,
) -> SensorHistory {
    let range = SensorHistoryRange::parse(&range).unwrap_or(SensorHistoryRange::Day);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let snapshot = yilan_metrics::sensor_cache()
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    sensor_history_report(state.store.as_deref(), snapshot.as_ref(), range, now_ms)
}

/// 历史导出格式（M16.3）：只接受小写 `csv` / `json`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryExportFormat {
    Csv,
    Json,
}

impl HistoryExportFormat {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "csv" => Some(Self::Csv),
            "json" => Some(Self::Json),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

/// 默认导出文件名：`yilan-system-history-<range>-<unix_secs>.<csv|json>`。
pub fn history_export_file_name(
    range: HistoryRange,
    format: HistoryExportFormat,
    unix_secs: u64,
) -> String {
    format!(
        "yilan-system-history-{}-{unix_secs}.{}",
        range.as_str(),
        format.extension()
    )
}

/// 导出文件内容：与 CLI stdout 逐字节一致（末尾带一个换行）。
/// CSV 复用 `yilan-core::metrics::metrics_csv`；JSON 为同一 `MetricHistory` 的 pretty 序列化。
pub fn history_export_body(
    history: &MetricHistory,
    format: HistoryExportFormat,
) -> Result<String, String> {
    match format {
        HistoryExportFormat::Csv => Ok(format!("{}\n", metrics_csv(history))),
        HistoryExportFormat::Json => serde_json::to_string_pretty(history)
            .map(|text| format!("{text}\n"))
            .map_err(|err| format!("系统历史序列化失败：{err}")),
    }
}

/// 已存在同名文件时追加 `-2`、`-3`… 不覆盖。
pub fn unique_export_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(file_name);
    let extension = path.extension().and_then(|value| value.to_str());
    let mut serial = 2u32;
    loop {
        let name = match extension {
            Some(extension) => format!("{stem}-{serial}.{extension}"),
            None => format!("{stem}-{serial}"),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
        serial += 1;
    }
}

/// 把导出内容写到用户选定目录；目录不可用或写盘失败返回中文错误，失败时清理半成品。
pub fn write_history_export(
    dir: &Path,
    range: HistoryRange,
    format: HistoryExportFormat,
    body: &str,
    unix_secs: u64,
) -> Result<PathBuf, String> {
    if !dir.is_dir() {
        return Err(format!("导出目录不存在或不是目录：{}", dir.display()));
    }
    let file_name = history_export_file_name(range, format, unix_secs);
    let path = unique_export_path(dir, &file_name);
    if let Err(err) = std::fs::write(&path, body) {
        let _ = std::fs::remove_file(&path);
        return Err(format!("写入导出文件失败：{err}"));
    }
    Ok(path)
}

/// 导出系统历史到用户选定目录（M16.3，契约 docs/m16/sys-history.md §4）。
/// range 只接受 1h/6h/24h/7d；format 只接受 csv/json；dir 必须已存在且是目录。
/// 成功返回写入文件的绝对路径；任何非法入参 / 查询 / 写盘失败都返回中文错误（不降级为空文件）。
#[tauri::command]
pub fn system_history_export(
    range: String,
    format: String,
    dir: String,
    state: tauri::State<'_, Arc<ClipboardState>>,
) -> Result<String, String> {
    let parsed_range = HistoryRange::parse(&range)
        .ok_or_else(|| format!("非法 range `{range}`（只接受 1h / 6h / 24h / 7d）"))?;
    let parsed_format = HistoryExportFormat::parse(&format)
        .ok_or_else(|| format!("非法导出格式 `{format}`（只接受 csv / json）"))?;
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return Err("未选择导出目录".to_string());
    }
    let raw_dir = Path::new(trimmed);
    if !raw_dir.is_dir() {
        return Err(format!("导出目录不存在或不是目录：{}", raw_dir.display()));
    }
    let dir = std::fs::canonicalize(raw_dir).map_err(|err| format!("导出目录不可用：{err}"))?;
    let store = state
        .store
        .as_ref()
        .ok_or_else(|| "历史暂不可用".to_string())?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let history = store
        .history_query(parsed_range, now_ms)
        .map_err(|err| format!("查询系统历史失败：{err}"))?;
    let body = history_export_body(&history, parsed_format)?;
    let path = write_history_export(&dir, parsed_range, parsed_format, &body, now_ms / 1000)?;
    Ok(path.to_string_lossy().into_owned())
}

/// 整盘 SMART；`diskutil` 不可用 / 超时 / 解析不到时 status 为 unknown。
#[tauri::command]
pub fn system_disk_smart() -> DiskSmart {
    yilan_platform::disk::smart_status()
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::metrics::MetricHistoryPoint;

    fn history() -> MetricHistory {
        MetricHistory {
            range: "1h".to_string(),
            from_ms: 0,
            to_ms: 1_000,
            bucket_ms: 15_000,
            points: vec![MetricHistoryPoint {
                ts_ms: 0,
                cpu: 0.25,
                mem_ratio: 0.5,
                mem_used: 8_000.0,
                mem_total: 16_000.0,
                rx_bps: None,
                tx_bps: None,
                disk_read_bps: None,
                disk_write_bps: None,
                samples: 1,
                swap_used: Some(1_024.0),
                swap_total: Some(2_048.0),
                pressure_pct: Some(42.0),
                gpu_usage: Some(0.5),
                gpu_power_w: Some(3.5),
                battery_percent: Some(88.0),
                fan_rpm_avg: Some(1_200.0),
                mem_compressed: Some(4_096.0),
            }],
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("yilan-export-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn export_body_matches_cli_format_for_csv_and_json() {
        let history = history();
        let csv = history_export_body(&history, HistoryExportFormat::Csv).unwrap();
        assert!(csv.starts_with(metrics_csv(&history).as_str()));
        assert!(csv.ends_with('\n'));
        assert_eq!(csv.lines().count(), 2);
        let header: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
        assert_eq!(header[9], "samples");
        let cells: Vec<&str> = csv.lines().nth(1).unwrap().split(',').collect();
        assert_eq!(cells.len(), header.len());
        assert_eq!(cells[10], "1024");
        assert_eq!(cells[12], "42");
        assert_eq!(cells[15], "88");
        assert_eq!(cells[16], "1200");
        assert_eq!(cells[17], "4096");

        let json = history_export_body(&history, HistoryExportFormat::Json).unwrap();
        assert!(json.ends_with('\n'));
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["points"][0]["swap_used"], 1_024.0);
        assert_eq!(value["points"][0]["fan_rpm_avg"], 1_200.0);
        assert_eq!(value["points"][0]["pressure_pct"], 42.0);
    }

    #[test]
    fn write_export_creates_unique_files_and_rejects_bad_dir() {
        let dir = temp_dir("write");
        let history = history();
        let body = history_export_body(&history, HistoryExportFormat::Csv).unwrap();
        let first = write_history_export(
            &dir,
            HistoryRange::Hour,
            HistoryExportFormat::Csv,
            &body,
            1_800_000_000,
        )
        .unwrap();
        assert_eq!(
            first.file_name().unwrap().to_str().unwrap(),
            "yilan-system-history-1h-1800000000.csv"
        );
        assert_eq!(std::fs::read_to_string(&first).unwrap(), body);
        // 同名不覆盖：追加 -2。
        let second = write_history_export(
            &dir,
            HistoryRange::Hour,
            HistoryExportFormat::Csv,
            &body,
            1_800_000_000,
        )
        .unwrap();
        assert_eq!(
            second.file_name().unwrap().to_str().unwrap(),
            "yilan-system-history-1h-1800000000-2.csv"
        );
        assert_ne!(first, second);
        let missing = dir.join("absent");
        let err = write_history_export(
            &missing,
            HistoryRange::Hour,
            HistoryExportFormat::Json,
            "{}\n",
            1_800_000_000,
        )
        .unwrap_err();
        assert!(err.contains("导出目录不存在或不是目录"), "{err}");
        assert!(HistoryExportFormat::parse("CSV").is_none());
        assert!(HistoryExportFormat::parse("xml").is_none());
        assert_eq!(
            HistoryExportFormat::parse("json"),
            Some(HistoryExportFormat::Json)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn sensor(
        name: &str,
        category: yilan_core::SensorCategory,
        value: Option<f32>,
    ) -> yilan_core::SensorReading {
        yilan_core::SensorReading {
            key: name.to_string(),
            name: name.to_string(),
            category,
            kind: yilan_core::SensorKind::Temperature,
            value,
        }
    }

    fn sensor_snapshot() -> yilan_core::SensorSnapshot {
        yilan_core::SensorSnapshot {
            sampled_at_ms: 1_800_000_000_000,
            sensors: vec![
                sensor("PMU tdie0", yilan_core::SensorCategory::Cpu, Some(48.5)),
                sensor("PMU tdie1", yilan_core::SensorCategory::Cpu, Some(47.2)),
                sensor(
                    "NAND CH0 temp",
                    yilan_core::SensorCategory::Storage,
                    Some(40.0),
                ),
            ],
            fans: vec![yilan_core::FanReading {
                index: 0,
                rpm: Some(2_400),
                min_rpm: Some(1_200),
                max_rpm: Some(5_700),
            }],
        }
    }

    #[test]
    fn sensor_history_report_joins_whitelist_with_store_points() {
        let store = yilan_store::Store::open_in_memory().unwrap();
        let snap = sensor_snapshot();
        let now = 1_800_000_000_000u64;
        let readings = yilan_core::sensor_history_readings(&snap);
        assert_eq!(readings.len(), 4, "CPU×2 + SSD + 风扇 1");
        store.sensor_history_insert(now, &readings).unwrap();
        let report = sensor_history_report(Some(&store), Some(&snap), SensorHistoryRange::Day, now);
        assert_eq!(report.range, "24h");
        assert_eq!(report.bucket_ms, 300_000);
        assert_eq!(report.series.len(), 4);
        let keys: Vec<&str> = report.series.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["PMU tdie0", "PMU tdie1", "NAND CH0 temp", "fan.0.rpm"]
        );
        assert!(report
            .series
            .iter()
            .all(|s| s.points.len() == 1 && s.points[0].value.is_finite()));
        assert_eq!(report.series[0].points[0].value, 48.5);
        assert_eq!(report.series[3].fan_index, Some(0));
        assert_eq!(report.series[3].label, "风扇 1");
        // 1h / 6h 同源，桶宽不同；未知 range 由命令层降级成 24h。
        let hour = sensor_history_report(Some(&store), Some(&snap), SensorHistoryRange::Hour, now);
        assert_eq!(hour.range, "1h");
        assert_eq!(hour.bucket_ms, 15_000);
        assert_eq!(hour.from_ms, now - 3_600_000);
        assert_eq!(SensorHistoryRange::parse("7d"), None);
    }

    #[test]
    fn sensor_history_report_degrades_without_store_or_snapshot() {
        let snap = sensor_snapshot();
        let now = 1_800_000_000_000u64;
        // store 不可用：保留白名单元数据，points 为空（不 panic / 不伪造数据）。
        let no_store = sensor_history_report(None, Some(&snap), SensorHistoryRange::Day, now);
        assert_eq!(no_store.series.len(), 4);
        assert!(no_store.series.iter().all(|s| s.points.is_empty()));
        assert_eq!(no_store.from_ms, now - 86_400_000);
        // 快照不可用：空 series（即使库里有数据也不猜白名单）。
        let store = yilan_store::Store::open_in_memory().unwrap();
        let readings = yilan_core::sensor_history_readings(&snap);
        store.sensor_history_insert(now, &readings).unwrap();
        let no_snap = sensor_history_report(Some(&store), None, SensorHistoryRange::Day, now);
        assert!(no_snap.series.is_empty());
        // 白名单里的传感器本轮无值 → targets 仍占位；不写行。
        let mut missing = snap.clone();
        missing.sensors[0].value = None;
        let readings = yilan_core::sensor_history_readings(&missing);
        assert_eq!(readings.len(), 3);
        assert!(!readings.iter().any(|r| r.key == "PMU tdie0"));
    }
}
