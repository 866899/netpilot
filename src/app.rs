//! 应用状态机：持有配置、后台监控句柄、各页面数据与异步任务通道，
//! 并负责自动刷新调度、配置延迟保存、Toast 与确认对话框等全局交互。

use crate::config::{self, AppConfig, AppPaths, ThemeMode};
use crate::domain::format::{format_clock_now, normalize_host, validate_host};
use crate::domain::{
    summarize_errors, validate_ipv4_fields, validate_profile_name, ConnState, ConnectionEntry,
    DnsReport, FieldError, IfaceStatus, InterfaceInfo, IpFamily, Ipv4Draft, Ipv4Field,
    Ipv4InterfaceConfig, Ipv4Mode, Ipv4Profile, Page, PingReply, PingSummary, Protocol,
    RouteEntry, TraceHop, TraceSummary, ValidatedIpv4Config,
};
use crate::platform::{self, admin};
use crate::profile_store::ProfileStore;
use crate::services::diagnostics::{self, DiagEvent};
use crate::services::dns_lookup;
use crate::services::ipv4_apply::{self, Ipv4JobKind};
use crate::services::monitor::MonitorHandle;
use crate::services::Ipv4JobDone;
use crate::ui::components::Tone;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use tracing_appender::non_blocking::WorkerGuard;

// ---------------------------------------------------------------------------
// 页面内的小型状态枚举
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnFilter {
    All,
    Established,
    Listening,
    Udp,
}

impl ConnFilter {
    pub const ALL: [ConnFilter; 4] = [
        ConnFilter::All,
        ConnFilter::Established,
        ConnFilter::Listening,
        ConnFilter::Udp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Established => "已建立",
            Self::Listening => "监听中",
            Self::Udp => "UDP",
        }
    }

    pub fn matches(self, entry: &ConnectionEntry) -> bool {
        match self {
            Self::All => true,
            Self::Established => entry.state == ConnState::Established,
            Self::Listening => entry.state == ConnState::Listen,
            Self::Udp => entry.protocol == Protocol::Udp,
        }
    }

    pub fn count(self, entries: &[ConnectionEntry]) -> usize {
        entries.iter().filter(|e| self.matches(e)).count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteFilter {
    All,
    Ipv4,
    Ipv6,
    Default,
}

impl RouteFilter {
    pub const ALL: [RouteFilter; 4] = [
        RouteFilter::All,
        RouteFilter::Ipv4,
        RouteFilter::Ipv6,
        RouteFilter::Default,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Ipv4 => "IPv4",
            Self::Ipv6 => "IPv6",
            Self::Default => "默认路由",
        }
    }

    pub fn matches(self, route: &RouteEntry) -> bool {
        match self {
            Self::All => true,
            Self::Ipv4 => route.family == IpFamily::V4,
            Self::Ipv6 => route.family == IpFamily::V6,
            Self::Default => route.is_default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagTab {
    Ping,
    Trace,
}

/// 需要二次确认的操作（统一由确认对话框渲染与执行）。
#[derive(Clone, Debug)]
pub enum ConfirmAction {
    /// 启用 / 禁用网络接口。
    ToggleInterface { iface: InterfaceInfo, enable: bool },
    /// 把静态 IPv4 配置应用到指定接口（创建或修改系统配置）。
    ApplyIpv4 {
        interface: String,
        config: ValidatedIpv4Config,
    },
    /// 删除接口上的静态 IPv4 配置并恢复 DHCP。
    ResetIpv4 { interface: String, description: String },
    /// 删除本机保存的 IPv4 配置档案（不影响系统当前配置）。
    DeleteIpv4Profile { name: String, summary: String },
}

/// 底部临时提示条。
#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub tone: Tone,
    pub created: Instant,
}

/// Ping 页面状态。
pub struct PingState {
    pub host: String,
    pub count: u32,
    pub timeout_ms: u32,
    pub running: bool,
    pub stopping: bool,
    pub replies: Vec<PingReply>,
    pub summary: Option<PingSummary>,
    pub target_label: Option<String>,
    pub started_at: Option<Instant>,
    pub cancel: Option<Arc<AtomicBool>>,
}

/// Traceroute 页面状态。
pub struct TraceState {
    pub host: String,
    pub max_hops: u8,
    pub timeout_ms: u32,
    pub running: bool,
    pub stopping: bool,
    pub hops: Vec<TraceHop>,
    pub summary: Option<TraceSummary>,
    pub target_label: Option<String>,
    pub started_at: Option<Instant>,
    pub cancel: Option<Arc<AtomicBool>>,
}

/// IPv4 配置页状态：系统当前配置视图 + 草稿表单 + 持久化档案 + 进行中的写任务。
pub struct Ipv4State {
    /// 从 Windows 读取到的各接口当前 IPv4 配置。
    pub interfaces: Vec<Ipv4InterfaceConfig>,
    /// 当前选中的接口友好名称（用于 `netsh` 与档案绑定）。
    pub selected: Option<String>,
    pub error: Option<String>,
    pub updated_clock: Option<String>,
    /// 可编辑的静态配置草稿（保存用户原始输入，校验失败不丢失）。
    pub draft: Ipv4Draft,
    /// 最近一次校验 / 保存产生的字段级错误。
    pub errors: Vec<FieldError>,
    /// 草稿来源档案名称：`Some` 表示由某个已保存档案载入，用于区分更新 / 新建。
    pub editing_profile: Option<String>,
    /// 档案集合的持久化存储。
    pub profiles: ProfileStore,
    /// 正在执行的异步写任务类型（用于禁用按钮与显示进度）。
    pub job: Option<Ipv4JobKind>,
}

impl Ipv4State {
    pub fn selected_interface(&self) -> Option<&Ipv4InterfaceConfig> {
        let name = self.selected.as_deref()?;
        self.interfaces.iter().find(|i| i.name == name)
    }

    /// 查询某字段的校验错误信息。
    pub fn error_for(&self, field: Ipv4Field) -> Option<&str> {
        self.errors
            .iter()
            .find(|e| e.field == field)
            .map(|e| e.message.as_str())
    }

    pub fn clear_errors(&mut self) {
        self.errors.clear();
    }
}

/// 命令行启动选项（`--page` / `--theme` / `--ping` / `--trace` / `--lookup`）。
#[derive(Clone, Debug, Default)]
pub struct StartupOptions {
    pub page: Option<Page>,
    pub theme: Option<ThemeMode>,
    pub ping: Option<String>,
    pub trace: Option<String>,
    pub lookup: Option<String>,
}

/// 解析命令行参数；无法识别的参数会被忽略并记录日志。
pub fn parse_startup_options<I, S>(args: I) -> StartupOptions
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut opts = StartupOptions::default();
    let mut it = args.into_iter().map(|s| s.as_ref().to_string());
    while let Some(arg) = it.next() {
        let mut take_value = |name: &str| -> Option<String> {
            match it.next() {
                Some(v) if !v.starts_with("--") => Some(v),
                _ => {
                    warn!(option = name, "命令行参数缺少取值，已忽略");
                    None
                }
            }
        };
        match arg.as_str() {
            "--page" => {
                if let Some(v) = take_value("--page") {
                    match v.to_ascii_lowercase().as_str() {
                        "dashboard" | "overview" => opts.page = Some(Page::Dashboard),
                        "connections" | "ports" => opts.page = Some(Page::Connections),
                        "traffic" => opts.page = Some(Page::Traffic),
                        "interfaces" | "adapters" => opts.page = Some(Page::Interfaces),
                        "ipv4" | "ip" | "ipconfig" | "ip-config" => {
                            opts.page = Some(Page::Ipv4Config)
                        }
                        "dns" | "routes" | "dns-routes" => opts.page = Some(Page::DnsRoutes),
                        "diagnostics" | "diag" | "ping" | "traceroute" => {
                            opts.page = Some(Page::Diagnostics)
                        }
                        "settings" => opts.page = Some(Page::Settings),
                        other => warn!(page = other, "未知页面名称，已忽略 --page"),
                    }
                }
            }
            "--theme" => {
                if let Some(v) = take_value("--theme") {
                    match v.to_ascii_lowercase().as_str() {
                        "light" => opts.theme = Some(ThemeMode::Light),
                        "dark" => opts.theme = Some(ThemeMode::Dark),
                        other => warn!(theme = other, "未知主题名称，已忽略 --theme"),
                    }
                }
            }
            "--ping" => opts.ping = take_value("--ping"),
            "--trace" => opts.trace = take_value("--trace"),
            "--lookup" => opts.lookup = take_value("--lookup"),
            "--help" | "-h" => {
                info!("用法: netpilot [--page dashboard|connections|traffic|interfaces|ipv4|dns|diagnostics|settings] [--theme light|dark] [--ping 主机] [--trace 主机] [--lookup 域名]");
            }
            other => warn!(arg = other, "忽略未知命令行参数"),
        }
    }
    opts
}

// ---------------------------------------------------------------------------
// 应用主体
// ---------------------------------------------------------------------------

pub struct NetPilotApp {
    // 基础设施
    pub cfg: AppConfig,
    pub paths: AppPaths,
    pub theme: crate::ui::theme::Theme,
    pub admin: bool,
    pub monitor: MonitorHandle,
    _log_guard: Option<WorkerGuard>,

    // 当前页面
    pub page: Page,
    pub started_at: Instant,

    // 连接页
    pub connections: Vec<ConnectionEntry>,
    pub conn_loaded_at: Option<Instant>,
    pub conn_updated_clock: Option<String>,
    pub conn_error: Option<String>,
    pub conn_search: String,
    pub conn_filter: ConnFilter,
    conn_auto_next: Option<Instant>,

    // 接口页
    pub interfaces: Vec<InterfaceInfo>,
    pub if_loaded_at: Option<Instant>,
    pub if_updated_clock: Option<String>,
    pub if_error: Option<String>,
    if_auto_next: Option<Instant>,

    // 路由
    pub routes: Vec<RouteEntry>,
    pub route_loaded_at: Option<Instant>,
    pub route_updated_clock: Option<String>,
    pub route_error: Option<String>,
    route_auto_next: Option<Instant>,
    pub route_search: String,
    pub route_filter: RouteFilter,

    // DNS
    pub dns_input: String,
    pub dns_result: Option<DnsReport>,
    pub dns_running: bool,
    pub dns_busy_domain: String,
    pub dns_flush_clock: Option<String>,
    dns_rx: Option<Receiver<DnsReport>>,

    // 诊断
    pub diag_tab: DiagTab,
    pub ping: PingState,
    pub trace: TraceState,
    diag_rx: Option<Receiver<DiagEvent>>,

    // IPv4 配置页
    pub ipv4: Ipv4State,
    ipv4_job_rx: Option<Receiver<Ipv4JobDone>>,

    // 流量页选中的接口（None 表示聚合）
    pub traffic_selected: Option<u32>,

    // 全局 UI 临时状态
    pub toast: Option<Toast>,
    /// 等待确认的破坏性 / 网络变更操作。
    pub confirm: Option<ConfirmAction>,
    config_dirty_since: Option<Instant>,
    pub saved_clock: Option<String>,
}

impl NetPilotApp {
    /// 构造应用：安装字体/主题、启动流量监控线程并完成首轮数据加载。
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut cfg: AppConfig,
        paths: AppPaths,
        log_guard: Option<WorkerGuard>,
        startup: StartupOptions,
    ) -> Self {
        if let Some(theme) = startup.theme {
            cfg.theme = theme;
        }
        let theme = crate::ui::theme::Theme::new(cfg.theme);
        crate::ui::theme::install_fonts(&cc.egui_ctx);
        crate::ui::theme::apply_style(&cc.egui_ctx, &theme);

        let monitor = MonitorHandle::spawn(
            cc.egui_ctx.clone(),
            cfg.traffic_interval_ms,
            cfg.chart_points,
        );
        let admin = admin::is_elevated();
        info!(admin, "权限检测完成");

        let page = startup.page.unwrap_or(cfg.last_page);
        let ping = PingState {
            host: cfg.last_ping_host.clone(),
            count: cfg.ping_count,
            timeout_ms: cfg.ping_timeout_ms,
            running: false,
            stopping: false,
            replies: Vec::new(),
            summary: None,
            target_label: None,
            started_at: None,
            cancel: None,
        };
        let trace = TraceState {
            host: cfg.last_trace_host.clone(),
            max_hops: cfg.trace_max_hops,
            timeout_ms: cfg.ping_timeout_ms,
            running: false,
            stopping: false,
            hops: Vec::new(),
            summary: None,
            target_label: None,
            started_at: None,
            cancel: None,
        };
        let dns_input = cfg.last_domain.clone();

        // 加载本机 IPv4 配置档案（损坏 / 非法条目不阻塞启动，转为页面告警）
        let profiles = ProfileStore::load(paths.profiles_file.clone());
        for warning in &profiles.load_warnings {
            warn!(warning = %warning, "IPv4 配置档案加载告警");
        }
        let ipv4 = Ipv4State {
            interfaces: Vec::new(),
            selected: None,
            error: None,
            updated_clock: None,
            draft: Ipv4Draft::default(),
            errors: Vec::new(),
            editing_profile: None,
            profiles,
            job: None,
        };

        let mut app = Self {
            cfg,
            paths,
            theme,
            admin,
            monitor,
            _log_guard: log_guard,
            page,
            started_at: Instant::now(),
            connections: Vec::new(),
            conn_loaded_at: None,
            conn_updated_clock: None,
            conn_error: None,
            conn_search: String::new(),
            conn_filter: ConnFilter::All,
            conn_auto_next: None,
            interfaces: Vec::new(),
            if_loaded_at: None,
            if_updated_clock: None,
            if_error: None,
            if_auto_next: None,
            routes: Vec::new(),
            route_loaded_at: None,
            route_updated_clock: None,
            route_error: None,
            route_auto_next: None,
            route_search: String::new(),
            route_filter: RouteFilter::All,
            dns_input,
            dns_result: None,
            dns_running: false,
            dns_busy_domain: String::new(),
            dns_flush_clock: None,
            dns_rx: None,
            diag_tab: DiagTab::Ping,
            ping,
            trace,
            diag_rx: None,
            ipv4,
            ipv4_job_rx: None,
            traffic_selected: None,
            toast: None,
            confirm: None,
            config_dirty_since: None,
            saved_clock: None,
        };

        // 首轮同步加载（耗时很短，避免首帧空白）
        app.refresh_connections(false);
        app.refresh_interfaces(false);
        app.refresh_routes(false);

        // 命令行直达：打开页面后立即开始一次查询 / 诊断
        if let Some(domain) = startup.lookup {
            app.page = Page::DnsRoutes;
            app.dns_input = domain;
            app.start_dns_lookup(&cc.egui_ctx);
        }
        if let Some(host) = startup.trace {
            app.page = Page::Diagnostics;
            app.diag_tab = DiagTab::Trace;
            app.trace.host = host;
            app.start_trace(&cc.egui_ctx);
        }
        if let Some(host) = startup.ping {
            app.page = Page::Diagnostics;
            app.diag_tab = DiagTab::Ping;
            app.ping.host = host;
            app.start_ping(&cc.egui_ctx);
        }
        app
    }

    // -----------------------------------------------------------------------
    // 导航、主题与配置
    // -----------------------------------------------------------------------

    pub fn set_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.mark_dirty();
        }
    }

    pub fn toggle_theme(&mut self) {
        self.cfg.theme = self.cfg.theme.toggled();
        self.mark_dirty();
    }

    pub fn mark_dirty(&mut self) {
        if self.config_dirty_since.is_none() {
            self.config_dirty_since = Some(Instant::now());
        }
    }

    /// 是否存在尚未落盘的配置修改，返回距首次修改经过的秒数。
    pub fn pending_save_age(&self) -> Option<f32> {
        self.config_dirty_since.map(|t| t.elapsed().as_secs_f32())
    }

    /// 立即把配置写入 TOML 文件（用于延迟保存到期、退出时）。
    pub fn save_config_now(&mut self) {
        self.cfg.last_page = self.page;
        let mut to_save = self.cfg.clone();
        // 自定义 DNS 若仍是非法草稿，不回写磁盘，避免下次启动加载无效值
        let server = to_save.dns_server.trim().to_string();
        if !server.is_empty() && server.parse::<IpAddr>().is_err() {
            to_save.dns_server.clear();
        } else {
            to_save.dns_server = server;
        }
        match config::save_config(&self.paths.config_file, &to_save) {
            Ok(()) => {
                self.saved_clock = Some(format_clock_now());
                info!(path = %self.paths.config_file.display(), "配置已保存");
            }
            Err(err) => {
                warn!(error = %err, "保存配置失败");
                self.toast_now(format!("保存配置失败：{}", err.user_message()), Tone::Error);
            }
        }
        self.config_dirty_since = None;
    }

    /// 由设置页/顶部栏在主题变化后调用。
    pub fn apply_theme_mode(&mut self, mode: ThemeMode) {
        self.cfg.theme = mode;
        self.mark_dirty();
    }

    /// 监控参数发生变化后，把采样间隔与窗口热更新到后台线程。
    pub fn sync_monitor_config(&mut self) {
        self.monitor.set_interval(self.cfg.traffic_interval_ms);
        self.monitor.set_window(self.cfg.chart_points);
        self.mark_dirty();
    }

    /// 自动刷新周期或开关变化后，重新计算三个页面的下次刷新时间。
    pub fn sync_auto_refresh(&mut self) {
        let next = Instant::now() + Duration::from_secs(self.cfg.refresh_interval_secs);
        self.conn_auto_next = Some(next);
        self.if_auto_next = Some(next);
        self.route_auto_next = Some(next);
        self.mark_dirty();
    }

    /// 恢复默认设置（保持当前页面与管理员状态）。
    pub fn reset_config(&mut self) {
        let page = self.page;
        self.cfg = AppConfig {
            last_page: page,
            ..AppConfig::default()
        };
        self.dns_input = self.cfg.last_domain.clone();
        self.ping.host = self.cfg.last_ping_host.clone();
        self.ping.count = self.cfg.ping_count;
        self.ping.timeout_ms = self.cfg.ping_timeout_ms;
        self.trace.host = self.cfg.last_trace_host.clone();
        self.trace.max_hops = self.cfg.trace_max_hops;
        self.trace.timeout_ms = self.cfg.ping_timeout_ms;
        self.traffic_selected = None;
        self.sync_monitor_config();
        self.sync_auto_refresh();
        self.toast_now("已恢复默认设置", Tone::Info);
    }

    // -----------------------------------------------------------------------
    // Toast 与提权
    // -----------------------------------------------------------------------

    /// 更新 Toast（会触发下一帧重绘）。
    pub fn toast_now(&mut self, message: impl Into<String>, tone: Tone) {
        self.toast = Some(Toast {
            message: message.into(),
            tone,
            created: Instant::now(),
        });
    }

    pub fn promote_admin(&mut self) {
        match admin::relaunch_elevated() {
            Ok(()) => self.toast_now(
                "已发起管理员启动请求，请在弹出的 UAC 窗口中确认",
                Tone::Info,
            ),
            Err(err) => self.toast_now(err.user_message(), Tone::Error),
        }
    }

    // -----------------------------------------------------------------------
    // 同步数据刷新（连接 / 接口 / 路由）
    // -----------------------------------------------------------------------

    fn schedule_next(&self) -> Instant {
        Instant::now() + Duration::from_secs(self.cfg.refresh_interval_secs.max(2))
    }

    pub fn refresh_connections(&mut self, manual: bool) {
        match platform::connections::snapshot() {
            Ok(list) => {
                self.connections = list;
                self.conn_error = None;
            }
            Err(err) => {
                warn!(error = %err, "采集连接列表失败");
                if self.conn_error.is_none() {
                    error!(error = %err, "连接列表首次采集失败");
                }
                self.conn_error = Some(err.user_message());
                if manual {
                    self.toast_now(format!("刷新连接失败：{}", err.user_message()), Tone::Error);
                }
            }
        }
        self.conn_loaded_at = Some(Instant::now());
        self.conn_updated_clock = Some(format_clock_now());
        self.conn_auto_next = Some(self.schedule_next());
        if manual {
            info!(count = self.connections.len(), "手动刷新连接列表");
        }
    }

    pub fn refresh_interfaces(&mut self, manual: bool) {
        match platform::interfaces::snapshot() {
            Ok(list) => {
                self.interfaces = list;
                self.if_error = None;
            }
            Err(err) => {
                warn!(error = %err, "采集网络接口失败");
                self.if_error = Some(err.user_message());
                if manual {
                    self.toast_now(format!("刷新接口失败：{}", err.user_message()), Tone::Error);
                }
            }
        }
        self.if_loaded_at = Some(Instant::now());
        self.if_updated_clock = Some(format_clock_now());
        self.if_auto_next = Some(self.schedule_next());
        // 接口列表变化时同步刷新 IPv4 配置视图（IP / 掩码 / 网关 / DNS / 获取方式）
        self.refresh_ipv4(false);
    }

    /// 读取各接口当前 IPv4 配置（只读）。手动刷新失败时额外弹 Toast。
    pub fn refresh_ipv4(&mut self, manual: bool) {
        match platform::ipv4::snapshot() {
            Ok(list) => {
                // 保持当前选择；若接口已不存在，则回退到首个已连接接口（再退到首个接口）
                let still_exists = self
                    .ipv4
                    .selected
                    .as_ref()
                    .map(|name| list.iter().any(|i| &i.name == name))
                    .unwrap_or(false);
                if !still_exists {
                    self.ipv4.selected = list
                        .iter()
                        .find(|i| i.is_up())
                        .or_else(|| list.first())
                        .map(|i| i.name.clone());
                }
                self.ipv4.interfaces = list;
                self.ipv4.error = None;
            }
            Err(err) => {
                warn!(error = %err, "读取 IPv4 配置失败");
                self.ipv4.error = Some(err.user_message());
                if manual {
                    self.toast_now(format!("读取 IPv4 配置失败：{}", err.user_message()), Tone::Error);
                }
            }
        }
        self.ipv4.updated_clock = Some(format_clock_now());
        if manual {
            info!(count = self.ipv4.interfaces.len(), "手动刷新 IPv4 配置");
        }
    }

    pub fn refresh_routes(&mut self, manual: bool) {
        match platform::routes::snapshot() {
            Ok(list) => {
                self.routes = list;
                self.route_error = None;
            }
            Err(err) => {
                warn!(error = %err, "采集路由表失败");
                self.route_error = Some(err.user_message());
                if manual {
                    self.toast_now(format!("刷新路由表失败：{}", err.user_message()), Tone::Error);
                }
            }
        }
        self.route_loaded_at = Some(Instant::now());
        self.route_updated_clock = Some(format_clock_now());
        self.route_auto_next = Some(self.schedule_next());
    }

    fn maybe_auto_refresh(&mut self) {
        if !self.cfg.auto_refresh {
            return;
        }
        let now = Instant::now();
        if self.conn_auto_next.map_or(true, |t| now >= t) {
            self.refresh_connections(false);
        }
        if self.if_auto_next.map_or(true, |t| now >= t) {
            self.refresh_interfaces(false);
        }
        if self.route_auto_next.map_or(true, |t| now >= t) {
            self.refresh_routes(false);
        }
    }

    // -----------------------------------------------------------------------
    // 接口启用 / 禁用 与 统一确认动作
    // -----------------------------------------------------------------------

    /// 点击接口卡片按钮：先弹出确认对话框（禁用会短暂中断网络，必须二次确认）。
    pub fn request_toggle_interface(&mut self, iface: InterfaceInfo, enable: bool) {
        if !self.admin {
            self.toast_now(
                "启用或禁用网络接口需要管理员权限，请先以管理员身份重启",
                Tone::Warning,
            );
            return;
        }
        self.confirm = Some(ConfirmAction::ToggleInterface { iface, enable });
    }

    /// 在确认对话框中点击“确认”：统一分发到接口启停、IPv4 应用 / 还原或档案删除。
    pub fn confirm_action(&mut self, ctx: &egui::Context) {
        let Some(action) = self.confirm.take() else {
            return;
        };
        match action {
            ConfirmAction::ToggleInterface { iface, enable } => {
                let verb = if enable { "启用" } else { "禁用" };
                match platform::system::set_interface_admin(&iface.name, enable) {
                    Ok(()) => {
                        self.toast_now(
                            format!("已{verb}接口“{}”，正在刷新网络配置…", iface.name),
                            Tone::Success,
                        );
                        self.refresh_interfaces(false);
                        self.refresh_routes(false);
                        // 接口状态切换后 DHCP 地址可能稍晚生效，稍后再刷新一次
                        ctx.request_repaint_after(Duration::from_millis(1200));
                    }
                    Err(err) => {
                        warn!(interface = %iface.name, verb, error = %err, "接口状态修改失败");
                        self.toast_now(err.user_message(), Tone::Error);
                    }
                }
            }
            ConfirmAction::ApplyIpv4 { interface, config } => {
                if !self.admin {
                    self.toast_now(
                        "应用静态 IPv4 配置需要管理员权限，请先以管理员身份重启",
                        Tone::Warning,
                    );
                    return;
                }
                if self.ipv4.job.is_some() {
                    self.toast_now("已有 IPv4 配置任务正在执行，请稍候", Tone::Warning);
                    return;
                }
                let (tx, rx) = mpsc::channel();
                self.ipv4_job_rx = Some(rx);
                self.ipv4.job = Some(Ipv4JobKind::ApplyStatic);
                // 应用前把草稿规范化为标准点分十进制
                self.ipv4.draft.canonicalize_with(&config);
                self.ipv4.errors.clear();
                info!(interface = %interface, config = %config.summary(), "用户确认应用静态 IPv4 配置");
                ipv4_apply::spawn_apply(ctx.clone(), interface, config, tx);
            }
            ConfirmAction::ResetIpv4 { interface, .. } => {
                if !self.admin {
                    self.toast_now(
                        "恢复 DHCP 自动获取需要管理员权限，请先以管理员身份重启",
                        Tone::Warning,
                    );
                    return;
                }
                if self.ipv4.job.is_some() {
                    self.toast_now("已有 IPv4 配置任务正在执行，请稍候", Tone::Warning);
                    return;
                }
                let (tx, rx) = mpsc::channel();
                self.ipv4_job_rx = Some(rx);
                self.ipv4.job = Some(Ipv4JobKind::ResetDhcp);
                info!(interface = %interface, "用户确认恢复 DHCP 自动获取");
                ipv4_apply::spawn_reset(ctx.clone(), interface, tx);
            }
            ConfirmAction::DeleteIpv4Profile { name, .. } => {
                self.delete_ipv4_profile_now(&name);
            }
        }
    }

    pub fn dismiss_dialog(&mut self) {
        self.confirm = None;
    }

    // -----------------------------------------------------------------------
    // IPv4 配置管理（读取 / 创建 / 修改 / 删除 + 校验 + 档案持久化）
    // -----------------------------------------------------------------------

    /// 切换当前操作的接口；清空字段错误但保留草稿内容。
    pub fn select_ipv4_interface(&mut self, name: String) {
        if self.ipv4.selected.as_deref() != Some(name.as_str()) {
            self.ipv4.selected = Some(name);
            self.ipv4.errors.clear();
        }
    }

    /// 草稿任一字段被编辑时调用：清空上一次的字段错误，等待下次校验重新计算。
    pub fn ipv4_draft_edited(&mut self) {
        self.ipv4.errors.clear();
    }

    /// 生成“接口名-静态”形式的唯一档案名（清洗非法字符并截断到 32 字符）。
    fn suggested_profile_name(&self, iface_name: &str) -> String {
        let raw = format!("{}-静态", iface_name.trim());
        let cleaned: String = raw
            .chars()
            .map(|c| {
                if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        let mut base: String = cleaned.trim().chars().take(32).collect();
        if base.is_empty() {
            base = "静态配置".to_string();
        }
        if !self.ipv4.profiles.contains(&base) {
            return base;
        }
        for i in 2..100 {
            let suffix = format!("-{i}");
            let keep = 32usize.saturating_sub(suffix.chars().count());
            let mut stem: String = base.chars().take(keep).collect();
            stem.push_str(&suffix);
            if !self.ipv4.profiles.contains(&stem) {
                return stem;
            }
        }
        base
    }

    /// 读取当前接口配置并填充草稿（作为“新建配置”的起点）。
    pub fn fill_ipv4_draft_from_current(&mut self) {
        let Some(iface) = self.ipv4.selected_interface().cloned() else {
            self.toast_now("请先选择一个网络接口", Tone::Warning);
            return;
        };
        let addr = iface.primary_address();
        let name = self.suggested_profile_name(&iface.name);
        self.ipv4.draft = Ipv4Draft {
            profile_name: name,
            ip: addr.map(|a| a.ip.clone()).unwrap_or_default(),
            mask: addr.map(|a| a.mask.clone()).unwrap_or_default(),
            gateway: iface.gateways.first().cloned().unwrap_or_default(),
            dns_primary: iface.dns_servers.first().cloned().unwrap_or_default(),
            dns_secondary: iface.dns_servers.get(1).cloned().unwrap_or_default(),
        };
        self.ipv4.editing_profile = None;
        self.ipv4.errors.clear();
        let hint = if iface.mode == Ipv4Mode::Dhcp {
            "（当前为 DHCP 获取的地址，应用前请按需调整）"
        } else if addr.is_none() {
            "（当前没有可用 IPv4 地址，请手动填写）"
        } else {
            ""
        };
        info!(interface = %iface.name, "已根据当前接口配置生成 IPv4 草稿");
        self.toast_now(
            format!("已根据接口“{}”的当前配置生成草稿{hint}", iface.name),
            Tone::Info,
        );
    }

    /// “校验配置”按钮：仅校验网络参数（不要求档案名称），通过后规范化输入并提示摘要。
    pub fn check_ipv4_form(&mut self) {
        let d = &self.ipv4.draft;
        match validate_ipv4_fields(&d.ip, &d.mask, &d.gateway, &d.dns_primary, &d.dns_secondary) {
            Ok(cfg) => {
                self.ipv4.errors.clear();
                self.ipv4.draft.canonicalize_with(&cfg);
                self.toast_now(format!("校验通过：{}", cfg.summary()), Tone::Success);
            }
            Err(errors) => {
                let count = errors.len();
                warn!(errors = %summarize_errors(&errors), "IPv4 草稿校验未通过");
                self.ipv4.errors = errors;
                self.toast_now(
                    format!("发现 {count} 项输入错误，请查看表单内的红色提示"),
                    Tone::Warning,
                );
            }
        }
    }

    /// 应用按钮是否对应“更新已载入的档案”（用于切换按钮文案）。
    pub fn ipv4_save_is_update(&self) -> bool {
        let name = self.ipv4.draft.profile_name.trim();
        self.ipv4.editing_profile.as_deref() == Some(name) && self.ipv4.profiles.contains(name)
    }

    pub fn ipv4_save_label(&self) -> &'static str {
        if self.ipv4_save_is_update() {
            "保存修改"
        } else if self.ipv4.editing_profile.is_some() {
            "另存为新档案"
        } else {
            "保存为档案"
        }
    }

    /// 创建 / 更新配置档案并持久化到 `ipv4_profiles.toml`。
    pub fn save_ipv4_profile(&mut self) {
        let mut errors: Vec<FieldError> = Vec::new();
        let name_result = validate_profile_name(&self.ipv4.draft.profile_name);
        let cfg_result = {
            let d = &self.ipv4.draft;
            validate_ipv4_fields(&d.ip, &d.mask, &d.gateway, &d.dns_primary, &d.dns_secondary)
        };
        let name = match name_result {
            Ok(n) => Some(n),
            Err(e) => {
                errors.push(e);
                None
            }
        };
        let cfg = match cfg_result {
            Ok(c) => Some(c),
            Err(mut list) => {
                errors.append(&mut list);
                None
            }
        };
        let (Some(name), Some(cfg)) = (name, cfg) else {
            let count = errors.len();
            warn!(errors = %summarize_errors(&errors), "保存 IPv4 档案前校验未通过");
            self.ipv4.errors = errors;
            self.toast_now(
                format!("无法保存档案：发现 {count} 项输入错误，请查看表单提示"),
                Tone::Warning,
            );
            return;
        };

        let orig = self.ipv4.editing_profile.clone();
        let is_update = orig.as_deref() == Some(name.as_str()) && self.ipv4.profiles.contains(&name);
        if !is_update && self.ipv4.profiles.contains(&name) {
            self.ipv4.errors = vec![FieldError::new(
                Ipv4Field::ProfileName,
                format!("已存在同名档案“{name}”，请更换名称，或从下方列表载入后更新"),
            )];
            self.toast_now(format!("已存在同名档案“{name}”"), Tone::Warning);
            return;
        }

        let interface = self.ipv4.selected.clone().unwrap_or_default();
        let profile = Ipv4Profile::from_validated(&name, &interface, &cfg);
        match self.ipv4.profiles.upsert(profile) {
            Ok(created) => {
                self.ipv4.draft.profile_name = name.clone();
                self.ipv4.draft.canonicalize_with(&cfg);
                self.ipv4.editing_profile = Some(name.clone());
                self.ipv4.errors.clear();
                info!(
                    profile = %name,
                    created,
                    interface = %interface,
                    config = %cfg.summary(),
                    "IPv4 配置档案已保存"
                );
                let clock_note = self
                    .ipv4
                    .profiles
                    .last_saved_clock
                    .as_deref()
                    .map(|c| format!("（{c} 已写入磁盘）"))
                    .unwrap_or_default();
                self.toast_now(
                    format!("已{}档案“{name}”{clock_note}", if created { "创建" } else { "更新" }),
                    Tone::Success,
                );
            }
            Err(err) => {
                warn!(profile = %name, error = %err, "保存 IPv4 配置档案失败");
                self.toast_now(err.user_message(), Tone::Error);
            }
        }
    }

    /// 从档案列表载入一条档案到草稿（读取已有配置，可继续修改后保存或应用）。
    pub fn load_ipv4_profile(&mut self, name: &str) {
        let Some(profile) = self.ipv4.profiles.get(name).cloned() else {
            self.toast_now(format!("档案“{name}”不存在，可能已被删除"), Tone::Warning);
            return;
        };
        self.ipv4.draft = Ipv4Draft::from_profile(&profile);
        self.ipv4.editing_profile = Some(profile.name.clone());
        self.ipv4.errors.clear();
        // 档案记录了建议接口且该接口存在时，自动切换过去
        if !profile.interface.is_empty()
            && self.ipv4.interfaces.iter().any(|i| i.name == profile.interface)
        {
            self.ipv4.selected = Some(profile.interface.clone());
        }
        info!(profile = %profile.name, interface = %profile.interface, "已载入 IPv4 配置档案");
        self.toast_now(
            format!("已载入档案“{}”，可修改后保存或直接应用", profile.name),
            Tone::Info,
        );
    }

    /// 请求删除档案：先经确认对话框，再执行删除（不影响当前系统配置）。
    pub fn request_delete_ipv4_profile(&mut self, name: &str) {
        let Some(profile) = self.ipv4.profiles.get(name) else {
            self.toast_now(format!("档案“{name}”不存在，可能已被删除"), Tone::Warning);
            return;
        };
        self.confirm = Some(ConfirmAction::DeleteIpv4Profile {
            name: profile.name.clone(),
            summary: profile.summary(),
        });
    }

    fn delete_ipv4_profile_now(&mut self, name: &str) {
        match self.ipv4.profiles.delete(name) {
            Ok(true) => {
                if self.ipv4.editing_profile.as_deref() == Some(name) {
                    self.ipv4.editing_profile = None;
                }
                info!(profile = %name, "IPv4 配置档案已删除");
                self.toast_now(format!("已删除档案“{name}”"), Tone::Success);
            }
            Ok(false) => {
                self.toast_now(format!("档案“{name}”不存在，可能已被删除"), Tone::Warning);
            }
            Err(err) => {
                warn!(profile = %name, error = %err, "删除 IPv4 配置档案失败");
                self.toast_now(err.user_message(), Tone::Error);
            }
        }
    }

    /// “应用静态配置”按钮：校验草稿并打开确认对话框。
    pub fn request_apply_ipv4(&mut self) {
        if self.ipv4.job.is_some() {
            self.toast_now("已有 IPv4 配置任务正在执行，请稍候", Tone::Warning);
            return;
        }
        let Some(iface) = self.ipv4.selected_interface().cloned() else {
            self.toast_now("请先选择一个目标网络接口", Tone::Warning);
            return;
        };
        if iface.status == IfaceStatus::Disabled {
            self.toast_now(
                format!("接口“{}”已禁用，请先在“网络接口”页启用后再应用配置", iface.name),
                Tone::Warning,
            );
            return;
        }
        if !self.admin {
            self.toast_now(
                "应用静态 IPv4 配置需要管理员权限，请先以管理员身份重启",
                Tone::Warning,
            );
            return;
        }
        let cfg_result = {
            let d = &self.ipv4.draft;
            validate_ipv4_fields(&d.ip, &d.mask, &d.gateway, &d.dns_primary, &d.dns_secondary)
        };
        match cfg_result {
            Ok(config) => {
                self.ipv4.errors.clear();
                self.confirm = Some(ConfirmAction::ApplyIpv4 {
                    interface: iface.name,
                    config,
                });
            }
            Err(errors) => {
                let count = errors.len();
                warn!(errors = %summarize_errors(&errors), "应用 IPv4 配置前校验未通过");
                self.ipv4.errors = errors;
                self.toast_now(
                    format!("无法应用配置：发现 {count} 项输入错误，请查看表单提示"),
                    Tone::Warning,
                );
            }
        }
    }

    /// “恢复 DHCP（清除静态配置）”按钮：仅当接口当前为静态配置时可用。
    pub fn request_reset_ipv4_dhcp(&mut self) {
        if self.ipv4.job.is_some() {
            self.toast_now("已有 IPv4 配置任务正在执行，请稍候", Tone::Warning);
            return;
        }
        let Some(iface) = self.ipv4.selected_interface().cloned() else {
            self.toast_now("请先选择一个目标网络接口", Tone::Warning);
            return;
        };
        if iface.mode != Ipv4Mode::Static {
            self.toast_now(
                format!("接口“{}”当前不是静态 IPv4 配置，无需恢复 DHCP", iface.name),
                Tone::Info,
            );
            return;
        }
        if !self.admin {
            self.toast_now(
                "恢复 DHCP 自动获取需要管理员权限，请先以管理员身份重启",
                Tone::Warning,
            );
            return;
        }
        self.confirm = Some(ConfirmAction::ResetIpv4 {
            interface: iface.name,
            description: iface.description,
        });
    }

    // -----------------------------------------------------------------------
    // DNS 解析与缓存刷新
    // -----------------------------------------------------------------------

    pub fn start_dns_lookup(&mut self, ctx: &egui::Context) {
        if self.dns_running {
            return;
        }
        let raw = self.dns_input.trim().to_string();
        let domain = normalize_host(&raw);
        if let Err(msg) = validate_host(&domain) {
            self.toast_now(msg, Tone::Warning);
            return;
        }
        let server = self.cfg.dns_server.trim().to_string();
        if !server.is_empty() && server.parse::<IpAddr>().is_err() {
            self.toast_now(
                format!("自定义 DNS 服务器“{server}”不是合法 IP 地址"),
                Tone::Warning,
            );
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.dns_rx = Some(rx);
        self.dns_running = true;
        self.dns_busy_domain = domain.clone();
        self.dns_result = None;
        self.cfg.last_domain = domain.clone();
        self.mark_dirty();
        info!(
            domain = %domain,
            server = %if server.is_empty() { "系统默认" } else { &server },
            "发起域名解析"
        );
        dns_lookup::spawn_lookup(ctx.clone(), raw, server, tx);
    }

    pub fn flush_dns_cache(&mut self) {
        match platform::dns::flush_cache() {
            Ok(_) => {
                self.dns_flush_clock = Some(format_clock_now());
                self.toast_now("DNS 解析缓存已刷新", Tone::Success);
            }
            Err(err) => {
                warn!(error = %err, "刷新 DNS 缓存失败");
                self.toast_now(err.user_message(), Tone::Error);
            }
        }
    }

    // -----------------------------------------------------------------------
    // 诊断（Ping / Traceroute）
    // -----------------------------------------------------------------------

    pub fn start_ping(&mut self, ctx: &egui::Context) {
        if self.ping.running || self.trace.running {
            self.toast_now("已有诊断任务在运行，请先停止后再开始新的测试", Tone::Warning);
            return;
        }
        let host = normalize_host(&self.ping.host);
        if let Err(msg) = validate_host(&host) {
            self.toast_now(msg, Tone::Warning);
            return;
        }
        self.ping.host = host.clone();
        self.ping.count = self.ping.count.clamp(1, 50);
        self.ping.timeout_ms = self.ping.timeout_ms.clamp(200, 10_000);

        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.diag_rx = Some(rx);
        self.ping.running = true;
        self.ping.stopping = false;
        self.ping.replies.clear();
        self.ping.summary = None;
        self.ping.target_label = None;
        self.ping.started_at = Some(Instant::now());
        self.ping.cancel = Some(Arc::clone(&cancel));

        self.cfg.last_ping_host = host.clone();
        self.cfg.ping_count = self.ping.count;
        self.cfg.ping_timeout_ms = self.ping.timeout_ms;
        self.mark_dirty();

        diagnostics::spawn_ping(
            ctx.clone(),
            host,
            self.ping.count,
            self.ping.timeout_ms,
            cancel,
            tx,
        );
    }

    pub fn stop_ping(&mut self) {
        if self.ping.running {
            if let Some(flag) = &self.ping.cancel {
                flag.store(true, Ordering::Relaxed);
            }
            self.ping.stopping = true;
            diagnostics::log_cancel("ping");
        }
    }

    pub fn start_trace(&mut self, ctx: &egui::Context) {
        if self.ping.running || self.trace.running {
            self.toast_now("已有诊断任务在运行，请先停止后再开始新的测试", Tone::Warning);
            return;
        }
        let host = normalize_host(&self.trace.host);
        if let Err(msg) = validate_host(&host) {
            self.toast_now(msg, Tone::Warning);
            return;
        }
        self.trace.host = host.clone();
        self.trace.max_hops = self.trace.max_hops.clamp(3, 30);
        self.trace.timeout_ms = self.trace.timeout_ms.clamp(200, 10_000);

        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.diag_rx = Some(rx);
        self.trace.running = true;
        self.trace.stopping = false;
        self.trace.hops.clear();
        self.trace.summary = None;
        self.trace.target_label = None;
        self.trace.started_at = Some(Instant::now());
        self.trace.cancel = Some(Arc::clone(&cancel));

        self.cfg.last_trace_host = host.clone();
        self.cfg.trace_max_hops = self.trace.max_hops;
        self.cfg.ping_timeout_ms = self.trace.timeout_ms;
        self.mark_dirty();

        diagnostics::spawn_trace(
            ctx.clone(),
            host,
            self.trace.max_hops,
            self.trace.timeout_ms,
            cancel,
            tx,
        );
    }

    pub fn stop_trace(&mut self) {
        if self.trace.running {
            if let Some(flag) = &self.trace.cancel {
                flag.store(true, Ordering::Relaxed);
            }
            self.trace.stopping = true;
            diagnostics::log_cancel("traceroute");
        }
    }

    fn handle_diag_event(&mut self, event: DiagEvent) {
        match event {
            DiagEvent::PingReply(reply) => {
                if reply.success && self.ping.target_label.is_none() {
                    self.ping.target_label = reply.address.clone();
                }
                self.ping.replies.push(reply);
            }
            DiagEvent::PingDone(summary) => {
                self.diag_rx = None;
                self.ping.running = false;
                self.ping.stopping = false;
                self.ping.target_label = summary.address.clone();
                let sent = summary.sent;
                let received = summary.received;
                let stopped = sent < self.ping.count;
                self.ping.summary = Some(summary);
                if stopped {
                    self.toast_now(
                        format!("Ping 已停止：发送 {sent} 次，收到 {received} 次回复"),
                        Tone::Info,
                    );
                } else {
                    self.toast_now(
                        format!("Ping 完成：{received}/{sent} 收到回复"),
                        if received == sent { Tone::Success } else { Tone::Warning },
                    );
                }
            }
            DiagEvent::PingFailed(message) => {
                self.diag_rx = None;
                self.ping.running = false;
                self.ping.stopping = false;
                self.ping.summary = None;
                warn!(error = %message, "Ping 启动失败");
                self.toast_now(message, Tone::Error);
            }
            DiagEvent::TraceHop(hop) => {
                self.trace.hops.push(hop);
            }
            DiagEvent::TraceDone(summary) => {
                self.diag_rx = None;
                self.trace.running = false;
                self.trace.stopping = false;
                self.trace.target_label = summary.address.clone();
                let hops = summary.hops;
                let reached = summary.reached;
                let stopped = !reached && hops < self.trace.max_hops as u32;
                self.trace.summary = Some(summary);
                if reached {
                    self.toast_now(
                        format!("Traceroute 完成：经过 {hops} 跳到达目标"),
                        Tone::Success,
                    );
                } else if stopped {
                    self.toast_now(format!("Traceroute 已停止：已探测 {hops} 跳"), Tone::Info);
                } else {
                    self.toast_now(
                        format!("Traceroute 完成：{hops} 跳内未到达目标"),
                        Tone::Warning,
                    );
                }
            }
            DiagEvent::TraceFailed(message) => {
                self.diag_rx = None;
                self.trace.running = false;
                self.trace.stopping = false;
                self.trace.summary = None;
                warn!(error = %message, "Traceroute 启动失败");
                self.toast_now(message, Tone::Error);
            }
        }
    }

    // -----------------------------------------------------------------------
    // 后台事件轮询与定时任务
    // -----------------------------------------------------------------------

    fn poll_dns(&mut self) {
        let mut received: Option<DnsReport> = None;
        let mut closed = false;
        if let Some(rx) = &self.dns_rx {
            loop {
                match rx.try_recv() {
                    Ok(report) => received = Some(report),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        closed = true;
                        break;
                    }
                }
            }
        }
        if let Some(report) = received {
            self.dns_running = false;
            self.dns_rx = None;
            if report.is_success() {
                let count = report.records.len();
                let domain = report.domain.clone();
                self.dns_result = Some(report);
                self.toast_now(format!("已解析 {domain}，共 {count} 条记录"), Tone::Success);
            } else {
                self.dns_result = Some(report);
            }
        } else if closed {
            let was_running = self.dns_running;
            self.dns_running = false;
            self.dns_rx = None;
            if was_running {
                warn!("DNS 解析线程异常结束");
                self.toast_now("DNS 解析线程异常结束，请重试", crate::ui::components::Tone::Error);
            }
        }
    }

    fn poll_diagnostics(&mut self) {
        let mut events = Vec::new();
        let mut closed = false;
        if let Some(rx) = &self.diag_rx {
            loop {
                match rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        closed = true;
                        break;
                    }
                }
            }
        }
        for event in events {
            self.handle_diag_event(event);
        }
        // 线程未发送结束事件就退出（例如 panic）：复位状态，避免按钮永久卡在“运行中”
        if closed && self.diag_rx.is_some() {
            self.diag_rx = None;
            let was_running = self.ping.running || self.trace.running;
            self.ping.running = false;
            self.trace.running = false;
            self.ping.stopping = false;
            self.trace.stopping = false;
            if was_running {
                warn!("诊断工作线程意外结束");
                self.toast_now("诊断线程意外结束，请重试", Tone::Error);
            }
        }
    }

    /// 轮询 IPv4 写任务（应用静态配置 / 恢复 DHCP）的完成事件。
    fn poll_ipv4_job(&mut self) {
        let mut done: Option<Ipv4JobDone> = None;
        let mut closed = false;
        if let Some(rx) = &self.ipv4_job_rx {
            match rx.try_recv() {
                Ok(result) => done = Some(result),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => closed = true,
            }
        }
        if let Some(done) = done {
            self.ipv4_job_rx = None;
            self.ipv4.job = None;
            // 无论成功或部分失败都重新读取系统状态：界面始终展示接口的真实配置
            self.refresh_interfaces(false);
            self.refresh_routes(false);
            match done.result {
                Ok(()) => {
                    let message = match done.kind {
                        Ipv4JobKind::ApplyStatic => format!(
                            "已为接口“{}”应用静态 IPv4 配置（已持久化）",
                            done.interface
                        ),
                        Ipv4JobKind::ResetDhcp => {
                            format!("接口“{}”已恢复 DHCP 自动获取", done.interface)
                        }
                    };
                    info!(interface = %done.interface, job = ?done.kind, "IPv4 配置任务完成");
                    self.toast_now(message, Tone::Success);
                }
                Err(err) => {
                    warn!(interface = %done.interface, job = ?done.kind, error = %err, "IPv4 配置任务失败");
                    self.toast_now(err.user_message(), Tone::Error);
                }
            }
        } else if closed {
            let was_running = self.ipv4.job.take().is_some();
            self.ipv4_job_rx = None;
            if was_running {
                warn!("IPv4 配置任务线程异常结束");
                self.toast_now("IPv4 配置任务线程异常结束，请重试", Tone::Error);
                self.refresh_ipv4(false);
            }
        }
    }

    /// 每帧开头调用：处理异步结果、延迟保存和 Toast 过期。
    fn poll_background(&mut self, ctx: &egui::Context) {
        self.poll_ipv4_job();
        self.poll_dns();
        self.poll_diagnostics();

        if let Some(since) = self.config_dirty_since {
            if since.elapsed() >= Duration::from_millis(650) {
                self.save_config_now();
            }
        }

        if let Some(toast) = &self.toast {
            if toast.created.elapsed() >= Duration::from_secs(5) {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
        }

        if self.ping.running || self.trace.running || self.dns_running || self.ipv4.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.cfg.auto_refresh {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn render(&mut self, ctx: &egui::Context) {
        if self.theme.mode != self.cfg.theme {
            self.theme = crate::ui::theme::Theme::new(self.cfg.theme);
            crate::ui::theme::apply_style(ctx, &self.theme);
        }
        let p = self.theme.p.clone();

        egui::SidePanel::left("netpilot_nav")
            .resizable(false)
            .exact_width(96.0)
            .frame(
                egui::Frame::new()
                    .fill(p.surface_container_low)
                    .inner_margin(egui::Margin::same(0)),
            )
            .show(ctx, |ui| {
                crate::ui::shell::nav_rail(self, ui, &p);
            });

        egui::TopBottomPanel::top("netpilot_top")
            .exact_height(80.0)
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .inner_margin(egui::Margin {
                        left: 28,
                        right: 28,
                        top: 0,
                        bottom: 0,
                    }),
            )
            .show(ctx, |ui| {
                crate::ui::shell::top_bar(self, ui, &p);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .inner_margin(egui::Margin {
                        left: 28,
                        right: 28,
                        top: 4,
                        bottom: 16,
                    }),
            )
            .show(ctx, |ui| {
                use crate::ui::pages;
                match self.page {
                    Page::Dashboard => pages::dashboard::show(self, ui, &p),
                    Page::Connections => pages::connections::show(self, ui, &p),
                    Page::Traffic => pages::traffic::show(self, ui, &p),
                    Page::Interfaces => pages::interfaces::show(self, ui, &p),
                    Page::Ipv4Config => pages::ipv4_config::show(self, ui, &p),
                    Page::DnsRoutes => pages::dns_routes::show(self, ui, &p),
                    Page::Diagnostics => pages::diagnostics::show(self, ui, &p),
                    Page::Settings => pages::settings::show(self, ui, &p),
                }
            });

        crate::ui::shell::overlays(ctx, self, &p);
    }
}

impl eframe::App for NetPilotApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background(ctx);
        self.maybe_auto_refresh();
        self.render(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.config_dirty_since.is_some() {
            self.save_config_now();
        }
        info!("NetPilot 正常退出");
    }
}

impl Drop for NetPilotApp {
    fn drop(&mut self) {
        // 兜底保存（正常路径下 on_exit 已保存）；监控线程由 MonitorHandle::drop 优雅停止
        if self.config_dirty_since.is_some() {
            self.save_config_now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_options_parse_shortcuts() {
        let opts = parse_startup_options(["--page", "traffic", "--theme", "dark"]);
        assert_eq!(opts.page, Some(Page::Traffic));
        assert_eq!(opts.theme, Some(ThemeMode::Dark));
        assert!(opts.ping.is_none());

        let opts = parse_startup_options([
            "--lookup",
            "example.com",
            "--ping",
            "1.1.1.1",
            "--trace",
            "8.8.8.8",
        ]);
        assert_eq!(opts.lookup.as_deref(), Some("example.com"));
        assert_eq!(opts.ping.as_deref(), Some("1.1.1.1"));
        assert_eq!(opts.trace.as_deref(), Some("8.8.8.8"));

        assert_eq!(
            parse_startup_options(["--page", "ipv4"]).page,
            Some(Page::Ipv4Config)
        );
        assert_eq!(
            parse_startup_options(["--page", "ipconfig"]).page,
            Some(Page::Ipv4Config)
        );
    }

    #[test]
    fn startup_options_ignore_unknown_and_missing_values() {
        let opts = parse_startup_options([
            "--unknown",
            "x",
            "--page",
            "--theme",
            "neon",
            "--theme",
            "light",
            "--page",
            "dns",
        ]);
        // 第一个 --theme 把 "--page" 当作值消耗，因此 --theme 得到 neon 被忽略；
        // 后续 --theme light 与 --page dns 正常生效。
        assert_eq!(opts.theme, Some(ThemeMode::Light));
        assert_eq!(opts.page, Some(Page::DnsRoutes));
        assert!(parse_startup_options(["--page"]).page.is_none());
    }
}
