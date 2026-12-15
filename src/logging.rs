//! 日志初始化：按天滚动的文件日志（保留 14 天），支持 `RUST_LOG` 覆盖级别。
//!
//! 返回的 [`WorkerGuard`] 必须被应用持有到退出，否则非阻塞写入线程会提前结束，
//! 导致最后一批日志丢失。

use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::filter::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

/// 默认级别：应用自身输出 info 及以上（启动、操作、错误），依赖库仅告警。
/// 需要排查采集细节时可设置环境变量 `RUST_LOG=netpilot=debug`。
const DEFAULT_FILTER: &str = "info,netpilot=info,eframe=warn,egui=warn,winit=warn,hickory=warn,rustls=warn";

/// 初始化全局日志订阅者。初始化失败时返回 `None`（应用仍可运行）。
pub fn init(log_dir: &Path) -> Option<WorkerGuard> {
    if let Err(err) = std::fs::create_dir_all(log_dir) {
        eprintln!("无法创建日志目录 {}: {err}", log_dir.display());
        return None;
    }

    let appender = match RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("netpilot")
        .filename_suffix("log")
        .max_log_files(14)
        .build(log_dir)
    {
        Ok(a) => a,
        Err(err) => {
            eprintln!("无法初始化日志文件: {err}");
            return None;
        }
    };

    let (writer, guard) = tracing_appender::non_blocking(appender);

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));

    let layer = fmt::layer()
        .with_writer(writer)
        .with_ansi(false)
        .with_target(true)
        .with_thread_names(false)
        .with_level(true);

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(layer)
        .try_init();

    Some(guard)
}
