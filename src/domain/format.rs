//! 通用格式化与输入规范化工具（无副作用，便于单元测试）。

const RATE_UNITS: [&str; 5] = ["B/s", "KB/s", "MB/s", "GB/s", "TB/s"];
const SIZE_UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

/// 把 bit/s 拆成“数值 + 单位”两部分，便于在界面中做字号层级。
///
/// 例：`12_400_000.0` → `("1.48", "MB/s")`。
pub fn format_rate_parts(bps: f64) -> (String, &'static str) {
    let mut value = (bps.max(0.0) / 8.0) as f64;
    let mut idx = 0usize;
    while value >= 1023.5 && idx < RATE_UNITS.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    let text = if idx == 0 {
        format!("{value:.0}")
    } else if value >= 100.0 {
        format!("{value:.0}")
    } else if value >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    (text, RATE_UNITS[idx])
}

/// 速率完整文本，例：`1.48 MB/s`。
pub fn format_rate(bps: f64) -> String {
    let (v, u) = format_rate_parts(bps);
    format!("{v} {u}")
}

/// 坐标轴使用的紧凑速率文本（无小数或一位小数）。
pub fn format_rate_axis(bps: f64) -> String {
    let mut value = (bps.max(0.0) / 8.0) as f64;
    let mut idx = 0usize;
    while value >= 1024.0 && idx < RATE_UNITS.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    let text = if idx == 0 || value >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    format!("{text} {}", RATE_UNITS[idx])
}

/// 字节数格式化（累计流量、内存等）。
pub fn format_bytes(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut idx = 0usize;
    while value >= 1024.0 && idx < SIZE_UNITS.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{value:.0} {}", SIZE_UNITS[idx])
    } else if value >= 100.0 {
        format!("{value:.0} {}", SIZE_UNITS[idx])
    } else {
        format!("{value:.1} {}", SIZE_UNITS[idx])
    }
}

/// 链路标称速率，例：`1 Gbps`、`866.7 Mbps`。
pub fn format_link_speed(bps: u64) -> String {
    if bps == 0 {
        return "—".to_string();
    }
    let b = bps as f64;
    if b >= 1_000_000_000.0 {
        let v = b / 1_000_000_000.0;
        let s = format!("{v:.1}");
        format!("{} Gbps", s.trim_end_matches(".0"))
    } else if b >= 1_000_000.0 {
        format!("{:.0} Mbps", b / 1_000_000.0)
    } else if b >= 1_000.0 {
        format!("{:.0} Kbps", b / 1_000.0)
    } else {
        format!("{bps} bps")
    }
}

/// 毫秒耗时，例：`820 ms`、`1.24 s`。
pub fn format_elapsed_ms(ms: u128) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        format!("{:.2} s", ms as f64 / 1000.0)
    }
}

/// 保留数字格式：把 `60` 显示为 `1 分钟`、`90` 显示为 `1 分 30 秒`（用于诊断耗时）。
pub fn format_duration_short(ms: u128) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else {
        let total_s = (ms / 1000) as u64;
        format!("{} 分 {} 秒", total_s / 60, total_s % 60)
    }
}

/// 规范化用户输入的主机名或 URL：
/// 去掉协议、路径、查询串、认证信息、端口与 IPv6 方括号，并去除末尾的点。
pub fn normalize_host(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(pos) = s.find("://") {
        s = &s[pos + 3..];
    }
    s = s
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(s)
        .trim();
    if let Some(pos) = s.rfind('@') {
        s = &s[pos + 1..];
    }
    if let Some(stripped) = s.strip_prefix('[') {
        if let Some(end) = stripped.find(']') {
            return stripped[..end].trim().to_string();
        }
    }
    // 只有一个冒号时才按“主机:端口”处理，避免破坏 IPv6 字面量。
    if s.matches(':').count() == 1 {
        if let Some((host, port)) = s.rsplit_once(':') {
            if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
                s = host;
            }
        }
    }
    s.trim().trim_end_matches('.').to_string()
}

/// 校验规范化后的主机名是否适合作为网络目标。
pub fn validate_host(host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Err("请输入目标主机名或 IP 地址".to_string());
    }
    if host.len() > 253 {
        return Err("主机名长度不能超过 253 个字符".to_string());
    }
    if host.chars().any(|c| c.is_whitespace()) {
        return Err("主机名不能包含空白字符".to_string());
    }
    if host.chars().any(|c| matches!(c, '<' | '>' | '"' | '\'' | '\\' | '/')) {
        return Err("主机名包含非法字符".to_string());
    }
    Ok(())
}

/// 简易中文友好日期时间（本地时区），用于“最后刷新”时间戳。
pub fn format_clock_now() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_formatting_is_stable() {
        assert_eq!(format_rate(0.0), "0 B/s");
        assert_eq!(format_rate(80_000.0), "9.77 KB/s");
        assert_eq!(format_rate(8.0 * 1024.0 * 1024.0 * 1.5), "1.50 MB/s");
        assert_eq!(format_rate(8.0 * 1024.0 * 1024.0 * 12.4), "12.4 MB/s");
        let (v, u) = format_rate_parts(8.0 * 1024.0 * 1024.0 * 250.0);
        assert_eq!((v.as_str(), u), ("250", "MB/s"));
    }

    #[test]
    fn link_speed_formatting() {
        assert_eq!(format_link_speed(1_000_000_000), "1 Gbps");
        assert_eq!(format_link_speed(866_700_000), "867 Mbps");
        assert_eq!(format_link_speed(0), "—");
    }

    #[test]
    fn host_normalization() {
        assert_eq!(normalize_host("https://www.Example.com:8443/a/b?x=1"), "www.Example.com");
        assert_eq!(normalize_host("user@host.example:22"), "host.example");
        assert_eq!(normalize_host("[2606:4700:4700::1111]:443"), "2606:4700:4700::1111");
        assert_eq!(normalize_host("one.one.one.one."), "one.one.one.one");
        assert_eq!(normalize_host("   "), "");
        assert!(validate_host("bad host").is_err());
        assert!(validate_host("example.com").is_ok());
    }

    #[test]
    fn elapsed_formatting() {
        assert_eq!(format_elapsed_ms(820), "820 ms");
        assert_eq!(format_elapsed_ms(1240), "1.24 s");
        assert_eq!(format_duration_short(90_000), "1 分 30 秒");
    }
}
