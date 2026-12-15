//! 异步诊断服务：把阻塞的 ICMP Ping 与 Traceroute 放到独立线程执行，
//! 通过通道向 UI 逐条回报进度，并支持协作式取消。

use crate::domain::{
    format::{normalize_host, validate_host},
    PingReply, PingSummary, TraceHop, TraceSummary,
};
use crate::platform::diagnostics::{icmp_echo, resolve_ipv4, EchoKind, IcmpHandle};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tracing::{info, warn};

/// 诊断线程推送给 UI 的事件。
#[derive(Debug)]
pub enum DiagEvent {
    PingReply(PingReply),
    PingDone(PingSummary),
    PingFailed(String),
    TraceHop(TraceHop),
    TraceDone(TraceSummary),
    TraceFailed(String),
}

/// 在分片休眠中检查取消信号，保证“停止”按钮能快速生效。
fn sleep_interruptible(total: Duration, cancel: &AtomicBool) {
    let start = Instant::now();
    while start.elapsed() < total {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let remain = total.saturating_sub(start.elapsed());
        thread::sleep(remain.min(Duration::from_millis(20)));
    }
}

fn normalized_target(raw: &str) -> Result<String, String> {
    let host = normalize_host(raw);
    validate_host(&host)?;
    Ok(host)
}

/// 启动 Ping 工作线程。
pub fn spawn_ping(
    ctx: egui::Context,
    raw_host: String,
    count: u32,
    timeout_ms: u32,
    cancel: Arc<AtomicBool>,
    tx: Sender<DiagEvent>,
) {
    let _ = thread::Builder::new()
        .name("netpilot-ping".to_string())
        .spawn(move || {
            run_ping(ctx, raw_host, count, timeout_ms, cancel, tx);
        });
}

fn run_ping(
    ctx: egui::Context,
    raw_host: String,
    count: u32,
    timeout_ms: u32,
    cancel: Arc<AtomicBool>,
    tx: Sender<DiagEvent>,
) {
    let start = Instant::now();
    let host = match normalized_target(&raw_host) {
        Ok(h) => h,
        Err(msg) => {
            let _ = tx.send(DiagEvent::PingFailed(msg));
            ctx.request_repaint();
            return;
        }
    };

    let (resolved_text, ip) = match resolve_ipv4(&host) {
        Ok(v) => v,
        Err(err) => {
            let _ = tx.send(DiagEvent::PingFailed(err.user_message()));
            ctx.request_repaint();
            return;
        }
    };

    let handle = match IcmpHandle::open() {
        Ok(h) => h,
        Err(err) => {
            let _ = tx.send(DiagEvent::PingFailed(err.user_message()));
            ctx.request_repaint();
            return;
        }
    };

    info!(host = %host, address = %resolved_text, count, timeout_ms, "开始 Ping");
    let count = count.clamp(1, 50);
    let mut replies: Vec<PingReply> = Vec::with_capacity(count as usize);

    for seq in 1..=count {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let outcome = unsafe { icmp_echo(handle.raw(), ip, 64, timeout_ms) };
        let success = outcome.kind == EchoKind::Reply;
        let reply = PingReply {
            seq,
            success,
            address: outcome.address.clone(),
            rtt_ms: if success { outcome.rtt_ms } else { None },
            note: match outcome.kind {
                EchoKind::Reply => "成功".to_string(),
                EchoKind::TimeExceeded => "TTL 过期".to_string(),
                EchoKind::Unreachable => match &outcome.address {
                    Some(addr) => format!("目标不可达（{addr}）"),
                    None => "目标不可达".to_string(),
                },
                EchoKind::Timeout => "请求超时".to_string(),
                EchoKind::Error => format!("ICMP 错误（状态 {}）", outcome.code),
            },
        };
        replies.push(reply.clone());
        let _ = tx.send(DiagEvent::PingReply(reply));
        ctx.request_repaint();

        if seq < count {
            sleep_interruptible(Duration::from_millis(250), &cancel);
        }
    }

    let summary = PingSummary::from_replies(
        &host,
        Some(resolved_text),
        &replies,
        start.elapsed().as_millis(),
    );
    info!(
        target = %host,
        sent = summary.sent,
        received = summary.received,
        loss = summary.loss_pct,
        avg_ms = ?summary.avg_ms,
        "Ping 完成"
    );
    let _ = tx.send(DiagEvent::PingDone(summary));
    ctx.request_repaint();
}

/// 启动 Traceroute 工作线程。
pub fn spawn_trace(
    ctx: egui::Context,
    raw_host: String,
    max_hops: u8,
    timeout_ms: u32,
    cancel: Arc<AtomicBool>,
    tx: Sender<DiagEvent>,
) {
    let _ = thread::Builder::new()
        .name("netpilot-traceroute".to_string())
        .spawn(move || {
            run_trace(ctx, raw_host, max_hops, timeout_ms, cancel, tx);
        });
}

fn run_trace(
    ctx: egui::Context,
    raw_host: String,
    max_hops: u8,
    timeout_ms: u32,
    cancel: Arc<AtomicBool>,
    tx: Sender<DiagEvent>,
) {
    let start = Instant::now();
    let host = match normalized_target(&raw_host) {
        Ok(h) => h,
        Err(msg) => {
            let _ = tx.send(DiagEvent::TraceFailed(msg));
            ctx.request_repaint();
            return;
        }
    };
    let (resolved_text, ip) = match resolve_ipv4(&host) {
        Ok(v) => v,
        Err(err) => {
            let _ = tx.send(DiagEvent::TraceFailed(err.user_message()));
            ctx.request_repaint();
            return;
        }
    };
    let handle = match IcmpHandle::open() {
        Ok(h) => h,
        Err(err) => {
            let _ = tx.send(DiagEvent::TraceFailed(err.user_message()));
            ctx.request_repaint();
            return;
        }
    };

    info!(host = %host, address = %resolved_text, max_hops, timeout_ms, "开始 Traceroute");
    let max_hops = max_hops.clamp(1, 30);
    let mut hops: Vec<TraceHop> = Vec::new();
    let mut reached = false;

    for ttl in 1..=max_hops {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut rtt_ms: [Option<u32>; 3] = [None; 3];
        let mut address: Option<String> = None;
        let mut hop_reached = false;

        for (probe, slot) in rtt_ms.iter_mut().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let outcome = unsafe { icmp_echo(handle.raw(), ip, ttl, timeout_ms) };
            match outcome.kind {
                EchoKind::Reply => {
                    *slot = outcome.rtt_ms;
                    address = outcome.address.clone().or(address);
                    hop_reached = true;
                }
                EchoKind::TimeExceeded | EchoKind::Unreachable => {
                    *slot = outcome.rtt_ms;
                    if address.is_none() {
                        address = outcome.address.clone();
                    }
                }
                EchoKind::Timeout | EchoKind::Error => {}
            }
            if probe < 2 {
                sleep_interruptible(Duration::from_millis(60), &cancel);
            }
        }

        // 若在探测途中被取消，且这一跳没有任何响应，则不再输出空跳
        if cancel.load(Ordering::Relaxed)
            && !hop_reached
            && address.is_none()
            && rtt_ms.iter().all(|v| v.is_none())
        {
            break;
        }

        let hop = TraceHop {
            ttl,
            address,
            rtt_ms,
            reached: hop_reached,
        };
        hops.push(hop.clone());
        let _ = tx.send(DiagEvent::TraceHop(hop));
        ctx.request_repaint();

        if hop_reached {
            reached = true;
            break;
        }
    }

    let summary = TraceSummary {
        target: host.clone(),
        address: Some(resolved_text),
        reached,
        hops: hops.len() as u32,
        elapsed_ms: start.elapsed().as_millis(),
    };
    info!(
        target = %host,
        reached,
        hops = summary.hops,
        elapsed_ms = summary.elapsed_ms,
        "Traceroute 完成"
    );
    let _ = tx.send(DiagEvent::TraceDone(summary));
    ctx.request_repaint();
}

/// 供 UI 在按钮点击时记录（避免未使用告警的占位日志函数）。
pub fn log_cancel(kind: &str) {
    warn!(kind, "用户取消了诊断任务");
}
