//! NetPilot —— Windows 原生网络管理控制台（Material Design 3）。
//!
//! 分层结构：
//! - [`domain`]：纯数据模型与格式化函数；
//! - [`platform`]：Windows API / 系统命令封装；
//! - [`services`]：后台采样、异步诊断与 DNS 解析；
//! - [`ui`]：主题、组件、图表与页面；
//! - [`app`]：应用状态机与页面编排；
//! - [`config`] / [`logging`] / [`error`]：横切基础设施。

pub mod app;
pub mod config;
pub mod domain;
pub mod error;
pub mod logging;
pub mod platform;
pub mod profile_store;
pub mod services;
pub mod ui;

/// 启动图形界面（由 `main.rs` 调用）。
pub fn run() -> eframe::Result<()> {
    let paths = config::AppPaths::discover();
    let _log_guard = logging::init(&paths.log_dir);

    let mut cfg = config::load_config(&paths.config_file);
    cfg.sanitize();
    let startup = app::parse_startup_options(std::env::args().skip(1));
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        config = %paths.config_file.display(),
        logs = %paths.log_dir.display(),
        "NetPilot 启动"
    );

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("NetPilot · Windows 网络控制台")
            .with_app_id("netpilot")
            .with_inner_size([1440.0, 920.0])
            .with_min_inner_size([1180.0, 760.0])
            .with_icon(std::sync::Arc::new(ui::theme::app_icon())),
        ..Default::default()
    };

    let result = eframe::run_native(
        "NetPilot",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::NetPilotApp::new(
                cc,
                cfg,
                paths,
                _log_guard,
                startup,
            )))
        }),
    );

    if let Err(err) = &result {
        tracing::error!(error = %err, "图形界面启动失败");
    }
    result
}
