//! IPv4 配置应用服务：把耗时的 `netsh` 写操作放到独立线程，避免阻塞 UI。
//!
//! 每次应用 / 恢复操作启动一个工作线程，完成后通过通道回传 [`Ipv4JobDone`]；
//! 工作线程在发送事件前调用 `ctx.request_repaint()`，UI 空闲时也能立即收到结果。

use crate::domain::ValidatedIpv4Config;
use crate::error::AppError;
use crate::platform::ipv4;
use std::sync::mpsc::Sender;
use std::thread;
use tracing::{info, warn};

/// IPv4 写操作类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ipv4JobKind {
    /// 应用静态配置（创建 / 修改系统配置）。
    ApplyStatic,
    /// 删除静态配置并恢复 DHCP。
    ResetDhcp,
}

impl Ipv4JobKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::ApplyStatic => "应用静态 IPv4 配置",
            Self::ResetDhcp => "恢复 DHCP 自动获取",
        }
    }
}

/// 工作线程回传的结果。
#[derive(Debug)]
pub struct Ipv4JobDone {
    pub kind: Ipv4JobKind,
    pub interface: String,
    pub result: Result<(), AppError>,
}

/// 启动“应用静态 IPv4 配置”工作线程。
pub fn spawn_apply(
    ctx: egui::Context,
    interface: String,
    config: ValidatedIpv4Config,
    tx: Sender<Ipv4JobDone>,
) {
    let _ = thread::Builder::new()
        .name("netpilot-ipv4-apply".to_string())
        .spawn(move || {
            info!(interface = %interface, config = %config.summary(), "开始应用静态 IPv4 配置");
            let result = ipv4::apply_static(&interface, &config);
            if let Err(err) = &result {
                warn!(interface = %interface, error = %err, "应用静态 IPv4 配置失败");
            }
            let _ = tx.send(Ipv4JobDone {
                kind: Ipv4JobKind::ApplyStatic,
                interface,
                result,
            });
            ctx.request_repaint();
        });
}

/// 启动“恢复 DHCP 自动获取”工作线程。
pub fn spawn_reset(ctx: egui::Context, interface: String, tx: Sender<Ipv4JobDone>) {
    let _ = thread::Builder::new()
        .name("netpilot-ipv4-reset".to_string())
        .spawn(move || {
            info!(interface = %interface, "开始恢复 DHCP 自动获取");
            let result = ipv4::reset_to_dhcp(&interface);
            if let Err(err) = &result {
                warn!(interface = %interface, error = %err, "恢复 DHCP 自动获取失败");
            }
            let _ = tx.send(Ipv4JobDone {
                kind: Ipv4JobKind::ResetDhcp,
                interface,
                result,
            });
            ctx.request_repaint();
        });
}
