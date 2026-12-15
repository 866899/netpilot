//! 配置持久化层：TOML 文件位于 `%APPDATA%\NetPilot\config.toml`。
//!
//! - 读取失败时不阻塞启动：记录警告并回退到默认配置；
//! - 写入前统一调用 [`AppConfig::sanitize`] 做范围约束，防止手改配置导致异常；
//! - 配置中的路径发现与 UI 解耦，便于测试与迁移。

use crate::domain::Page;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

pub const APP_NAME: &str = "NetPilot";
pub const CONFIG_FILE_NAME: &str = "config.toml";
/// IPv4 静态配置档案文件（与主配置分离，便于独立备份 / 迁移）。
pub const PROFILES_FILE_NAME: &str = "ipv4_profiles.toml";

/// 外观模式（Material Design 3 明/暗色方案）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "浅色",
            Self::Dark => "深色",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Light
    }
}

/// 应用的全部持久化设置。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// 明/暗主题。
    pub theme: ThemeMode,
    /// 上次停留的页面，启动时恢复。
    pub last_page: Page,

    /// 流量采样间隔（毫秒）。
    pub traffic_interval_ms: u64,
    /// 流量图表保留的采样点数量（窗口）。
    pub chart_points: usize,

    /// 是否自动刷新连接 / 接口 / 路由。
    pub auto_refresh: bool,
    /// 自动刷新周期（秒）。
    pub refresh_interval_secs: u64,

    /// Ping 默认次数。
    pub ping_count: u32,
    /// Ping / Traceroute 单次探测超时（毫秒）。
    pub ping_timeout_ms: u32,
    /// Traceroute 最大跳数。
    pub trace_max_hops: u8,

    /// 自定义 DNS 服务器（空字符串表示使用系统配置）。
    pub dns_server: String,
    /// 最近一次查询的域名。
    pub last_domain: String,
    /// 最近一次 Ping 的目标。
    pub last_ping_host: String,
    /// 最近一次 Traceroute 的目标。
    pub last_trace_host: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Light,
            last_page: Page::Dashboard,
            traffic_interval_ms: 1000,
            chart_points: 60,
            auto_refresh: true,
            refresh_interval_secs: 3,
            ping_count: 4,
            ping_timeout_ms: 1000,
            trace_max_hops: 30,
            dns_server: String::new(),
            last_domain: "www.example.com".to_string(),
            last_ping_host: "1.1.1.1".to_string(),
            last_trace_host: "1.1.1.1".to_string(),
        }
    }
}

impl AppConfig {
    /// 约束所有字段到合法范围；在读取与保存前调用。
    pub fn sanitize(&mut self) {
        self.traffic_interval_ms = self.traffic_interval_ms.clamp(500, 5000);
        self.chart_points = self.chart_points.clamp(20, 360);
        self.refresh_interval_secs = self.refresh_interval_secs.clamp(2, 60);
        self.ping_count = self.ping_count.clamp(1, 50);
        self.ping_timeout_ms = self.ping_timeout_ms.clamp(200, 10_000);
        self.trace_max_hops = self.trace_max_hops.clamp(3, 30);

        self.dns_server = self.dns_server.trim().to_string();
        if !self.dns_server.is_empty() && self.dns_server.parse::<IpAddr>().is_err() {
            warn!(server = %self.dns_server, "配置中的自定义 DNS 服务器不是合法 IP，已忽略");
            self.dns_server.clear();
        }

        for field in [
            &mut self.last_domain,
            &mut self.last_ping_host,
            &mut self.last_trace_host,
        ] {
            *field = field.trim().chars().take(160).collect();
        }
    }
}

/// 应用运行期使用的目录布局。
#[derive(Clone, Debug)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub profiles_file: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    /// 基于系统已知目录推导：
    /// - 配置：`%APPDATA%\NetPilot\config.toml`
    /// - 日志：`%LOCALAPPDATA%\NetPilot\logs\netpilot.log.*`
    pub fn discover() -> Self {
        let base = directories::BaseDirs::new();
        let config_dir = base
            .as_ref()
            .map(|b| b.config_dir().join(APP_NAME))
            .unwrap_or_else(|| PathBuf::from(".netpilot"));
        let log_dir = base
            .as_ref()
            .map(|b| b.data_local_dir().join(APP_NAME).join("logs"))
            .unwrap_or_else(|| PathBuf::from(".netpilot").join("logs"));
        let config_file = config_dir.join(CONFIG_FILE_NAME);
        let profiles_file = config_dir.join(PROFILES_FILE_NAME);
        Self {
            config_dir,
            config_file,
            profiles_file,
            log_dir,
        }
    }
}

/// 读取配置；任何失败都回退到默认值，保证应用总能启动。
pub fn load_config(path: &Path) -> AppConfig {
    if !path.exists() {
        info!(path = %path.display(), "未找到配置文件，使用默认配置");
        return AppConfig::default();
    }
    match std::fs::read_to_string(path) {
        Ok(text) => match toml::from_str::<AppConfig>(&text) {
            Ok(mut cfg) => {
                cfg.sanitize();
                info!(path = %path.display(), "配置已加载");
                cfg
            }
            Err(err) => {
                warn!(path = %path.display(), error = %err, "配置文件解析失败，回退到默认配置");
                AppConfig::default()
            }
        },
        Err(err) => {
            warn!(path = %path.display(), error = %err, "读取配置文件失败，回退到默认配置");
            AppConfig::default()
        }
    }
}

/// 保存配置（自动创建父目录）。
pub fn save_config(path: &Path, cfg: &AppConfig) -> crate::error::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = toml::to_string_pretty(cfg)?;
    std::fs::write(path, text)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let mut cfg = AppConfig {
            traffic_interval_ms: 10,
            chart_points: 10_000,
            refresh_interval_secs: 0,
            ping_count: 0,
            ping_timeout_ms: 99_999,
            trace_max_hops: 250,
            dns_server: "not-an-ip".into(),
            ..Default::default()
        };
        cfg.sanitize();
        assert_eq!(cfg.traffic_interval_ms, 500);
        assert_eq!(cfg.chart_points, 360);
        assert_eq!(cfg.refresh_interval_secs, 2);
        assert_eq!(cfg.ping_count, 1);
        assert_eq!(cfg.ping_timeout_ms, 10_000);
        assert_eq!(cfg.trace_max_hops, 30);
        assert!(cfg.dns_server.is_empty());
    }

    #[test]
    fn config_roundtrip_and_partial_file() {
        let dir = std::env::temp_dir().join("netpilot-config-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.toml");

        let mut cfg = AppConfig::default();
        cfg.theme = ThemeMode::Dark;
        cfg.ping_count = 7;
        cfg.last_page = Page::Traffic;
        save_config(&path, &cfg).unwrap();
        let loaded = load_config(&path);
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert_eq!(loaded.ping_count, 7);
        assert_eq!(loaded.last_page, Page::Traffic);

        // 缺失字段应使用默认值
        std::fs::write(&path, "theme = \"light\"\ndns_server = \"1.1.1.1\"\n").unwrap();
        let partial = load_config(&path);
        assert_eq!(partial.theme, ThemeMode::Light);
        assert_eq!(partial.dns_server, "1.1.1.1");
        assert_eq!(partial.traffic_interval_ms, 1000);

        // 非法 TOML 不应 panic
        std::fs::write(&path, "theme = [").unwrap();
        let fallback = load_config(&path);
        assert_eq!(fallback.theme, ThemeMode::Light);

        let _ = std::fs::remove_file(&path);
    }
}
