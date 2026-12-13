//! Wi-Fi 链路：SSID / RSSI / 信道 / 协商速率。
//!
//! 探测方式各平台不同，且都可能拿不到（未关联、无无线网卡、命令不存在），
//! 对外只有 `probe() -> Option<WifiLink>`；解析逻辑与命令执行分开，纯函数可单测。
//!
//! 探测命令普遍慢（macOS `system_profiler` 约 1s），调用方必须节流，不要放进 1s 采样节拍。

use yilan_core::WifiLink;

#[cfg(target_os = "macos")]
pub fn probe() -> Option<WifiLink> {
    let text = command_output("system_profiler", &["SPAirPortDataType", "-json"])?;
    parse_spairport_json(&text)
}

#[cfg(target_os = "linux")]
pub fn probe() -> Option<WifiLink> {
    let (iface, level) = read_proc_net_wireless()?;
    let text = command_output("iw", &["dev", &iface, "link"])?;
    let mut link = parse_iw_link(&text)?;
    if link.rssi == 0 {
        link.rssi = level;
    }
    Some(link)
}

#[cfg(target_os = "windows")]
pub fn probe() -> Option<WifiLink> {
    let text = command_output("netsh", &["wlan", "show", "interfaces"])?;
    parse_netsh_interfaces(&text)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub fn probe() -> Option<WifiLink> {
    None
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn json_f64(value: &serde_json::Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
}

/// macOS：`system_profiler SPAirPortDataType -json` 的当前网络段。
pub fn parse_spairport_json(text: &str) -> Option<WifiLink> {
    let root: serde_json::Value = serde_json::from_str(text).ok()?;
    let sections = root.get("SPAirPortDataType")?.as_array()?;
    for section in sections {
        let Some(interfaces) = section
            .get("spairport_airport_interfaces")
            .and_then(|v| v.as_array())
        else {
            continue;
        };
        for iface in interfaces {
            let Some(current) = iface.get("spairport_current_network_information") else {
                continue;
            };
            let Some(ssid) = current.get("_name").and_then(|v| v.as_str()) else {
                continue;
            };
            if ssid.is_empty() {
                continue;
            }
            return Some(WifiLink {
                ssid: ssid.to_string(),
                rssi: current
                    .get("spairport_signal_noise")
                    .and_then(|v| v.as_str())
                    .and_then(parse_rssi_dbm)
                    .unwrap_or(0),
                channel: current
                    .get("spairport_network_channel")
                    .and_then(|v| v.as_str())
                    .and_then(parse_channel)
                    .unwrap_or(0),
                tx_rate_mbps: current
                    .get("spairport_network_rate")
                    .and_then(json_f64)
                    .unwrap_or(0.0),
            });
        }
    }
    None
}

/// `"-52 dBm / -90 dBm"` → `-52`
fn parse_rssi_dbm(text: &str) -> Option<i32> {
    let head = text.split(" dBm").next()?.trim();
    head.parse().ok()
}

/// `"36 (5GHz, 80MHz)"` → `36`
fn parse_channel(text: &str) -> Option<u32> {
    let head: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
    head.parse().ok()
}

/// Linux：`/proc/net/wireless` 第一条接口的 (接口名, level dBm)。
pub fn parse_proc_net_wireless(text: &str) -> Option<(String, i32)> {
    for line in text.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let mut fields = rest.split_whitespace();
        let _status = fields.next()?;
        let _link = fields.next()?;
        let level: f64 = fields.next()?.trim_end_matches('.').parse().ok()?;
        return Some((name.to_string(), level.round() as i32));
    }
    None
}

/// Linux：`iw dev <if> link` 的输出。
pub fn parse_iw_link(text: &str) -> Option<WifiLink> {
    if !text.contains("Connected to") {
        return None;
    }
    let mut ssid = String::new();
    let mut rssi = 0;
    let mut channel = 0;
    let mut tx_rate_mbps = 0.0;
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "SSID" => ssid = value.to_string(),
            "signal" => rssi = parse_rssi_dbm_value(value).unwrap_or(0),
            "freq" => {
                if let Ok(freq) = value.parse::<f64>() {
                    channel = channel_from_freq_mhz(freq);
                }
            }
            "tx bitrate" => tx_rate_mbps = value.split_whitespace().next()?.parse().ok()?,
            _ => {}
        }
    }
    if ssid.is_empty() {
        return None;
    }
    Some(WifiLink {
        ssid,
        rssi,
        channel,
        tx_rate_mbps,
    })
}

/// `"-52 dBm"` → `-52`
fn parse_rssi_dbm_value(text: &str) -> Option<i32> {
    text.split_whitespace().next()?.parse().ok()
}

/// 频率 → 信道号；不在已知频段返回 0。
pub fn channel_from_freq_mhz(freq: f64) -> u32 {
    if (2412.0..=2484.0).contains(&freq) {
        (((freq - 2407.0) / 5.0).round() as u32).max(1)
    } else if (5000.0..=5900.0).contains(&freq) {
        ((freq - 5000.0) / 5.0).round() as u32
    } else {
        0
    }
}

/// Windows：`netsh wlan show interfaces` 的文本输出（英文 Windows/中文均可用的键为 SSID/Channel 等）。
pub fn parse_netsh_interfaces(text: &str) -> Option<WifiLink> {
    let ssid = netsh_field(text, "SSID")?;
    if ssid.is_empty() {
        return None;
    }
    let quality = netsh_field(text, "Signal")
        .and_then(|v| v.trim_end_matches('%').trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    Some(WifiLink {
        ssid: ssid.to_string(),
        // netsh 只给 0–100 的信号质量，按百分比反推 dBm（-100 dBm 起、每 2% 一格）。
        rssi: (quality / 2.0).round() as i32 - 100,
        channel: netsh_field(text, "Channel")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        tx_rate_mbps: netsh_field(text, "Receive rate (Mbps)")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0),
    })
}

fn netsh_field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.trim() == key {
            Some(v.trim())
        } else {
            None
        }
    })
}

#[cfg(target_os = "linux")]
fn read_proc_net_wireless() -> Option<(String, i32)> {
    let text = std::fs::read_to_string("/proc/net/wireless").ok()?;
    parse_proc_net_wireless(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPAIRPORT: &str = r#"{
      "SPAirPortDataType" : [
        {
          "spairport_airport_interfaces" : [
            {
              "_name" : "en0",
              "spairport_current_network_information" : {
                "_name" : "HomeNet",
                "spairport_network_channel" : "36 (5GHz, 80MHz)",
                "spairport_network_phymode" : "802.11ax",
                "spairport_network_rate" : 866,
                "spairport_signal_noise" : "-52 dBm / -90 dBm"
              }
            }
          ]
        }
      ]
    }"#;

    #[test]
    fn parses_macos_current_network() {
        let link = parse_spairport_json(SPAIRPORT).expect("should parse");
        assert_eq!(link.ssid, "HomeNet");
        assert_eq!(link.rssi, -52);
        assert_eq!(link.channel, 36);
        assert!((link.tx_rate_mbps - 866.0).abs() < 0.01);
    }

    #[test]
    fn macos_without_association_is_none() {
        let text = r#"{"SPAirPortDataType":[{"spairport_airport_interfaces":[{"_name":"en0"}]}]}"#;
        assert!(parse_spairport_json(text).is_none());
        assert!(parse_spairport_json("not json").is_none());
    }

    #[test]
    fn parses_linux_proc_net_wireless() {
        let text = "Inter-| sta-|   Quality        |   Discarded packets               | Missed | WE\n face | tus | link level noise |  nwid  crypt   frag  retry   misc | beacon | 22\n wlp2s0: 0000   54.  -56.  -256        0      0      0      0      0        0\n";
        assert_eq!(
            parse_proc_net_wireless(text),
            Some(("wlp2s0".to_string(), -56))
        );
        assert!(parse_proc_net_wireless("").is_none());
    }

    #[test]
    fn parses_linux_iw_link() {
        let text = "Connected to 5c:aa:bb:cc:dd:ee (on wlp2s0)\n\tSSID: HomeNet\n\tfreq: 5180.0\n\tsignal: -52 dBm\n\ttx bitrate: 866.7 MBit/s\n";
        let link = parse_iw_link(text).expect("should parse");
        assert_eq!(link.ssid, "HomeNet");
        assert_eq!(link.rssi, -52);
        assert_eq!(link.channel, 36);
        assert!((link.tx_rate_mbps - 866.7).abs() < 0.01);
        assert!(parse_iw_link("Not connected.").is_none());
    }

    #[test]
    fn channel_from_frequency() {
        assert_eq!(channel_from_freq_mhz(2412.0), 1);
        assert_eq!(channel_from_freq_mhz(2437.0), 6);
        assert_eq!(channel_from_freq_mhz(5180.0), 36);
        assert_eq!(channel_from_freq_mhz(100.0), 0);
    }

    #[test]
    fn parses_windows_netsh() {
        let text = "    Name                   : Wi-Fi\n    SSID                   : HomeNet\n    BSSID                  : 11:22:33:44:55:66\n    Signal                 : 82%\n    Receive rate (Mbps)    : 866.7\n    Channel                : 36\n";
        let link = parse_netsh_interfaces(text).expect("should parse");
        assert_eq!(link.ssid, "HomeNet");
        assert_eq!(link.rssi, -59);
        assert_eq!(link.channel, 36);
        assert!((link.tx_rate_mbps - 866.7).abs() < 0.01);
        // 未连接时 netsh 只给占位行
        assert!(parse_netsh_interfaces("    Name : Wi-Fi\n").is_none());
    }
}
