//! ICMP 探测：基于 IP Helper `IcmpSendEcho`，同时服务于 Ping 与 Traceroute。
//!
//! - Ping：TTL 固定 64，解析域名后发送 Echo 请求并统计 RTT；
//! - Traceroute：从 TTL=1 逐步递增，解析每一跳返回的 ICMP 超时报文源地址，
//!   直到收到目标的 Echo Reply 或达到最大跳数。
//!
//! 该实现不依赖管理员权限（ICMP Echo 由系统服务代发），也不需要外部 `ping/tracert` 进程。

use crate::error::{AppError, Result};
use std::ffi::c_void;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};
use windows::Win32::Foundation::{GetLastError, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY, IP_OPTION_INFORMATION,
};

/// IP 状态码：成功。
const IP_SUCCESS: u32 = 0;
/// IP 状态码：请求超时。
pub const IP_REQ_TIMED_OUT: u32 = 11010;
/// IP 状态码：传输中 TTL 过期（Traceroute 的中间跳）。
pub const IP_TTL_EXPIRED_TRANSIT: u32 = 11011;

/// 一次 Echo 探测的分类结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EchoKind {
    /// 收到目标主机的 Echo Reply。
    Reply,
    /// 收到中间路由器的 ICMP Time Exceeded（TTL 过期）。
    TimeExceeded,
    /// 收到目标不可达（网络/主机/协议/端口不可达）。
    Unreachable,
    /// 等待超时，无任何响应。
    Timeout,
    /// 其他错误。
    Error,
}

/// 一次探测的完整结果。
#[derive(Clone, Debug)]
pub struct EchoOutcome {
    pub kind: EchoKind,
    pub rtt_ms: Option<u32>,
    /// 响应方 IPv4 地址（中间路由器或目标主机）。
    pub address: Option<String>,
    /// 底层状态码（Windows IP_STATUS 或 GetLastError）。
    pub code: u32,
}

fn ipv4_text(addr: u32) -> Option<String> {
    if addr == 0 {
        None
    } else {
        Some(Ipv4Addr::from(addr.to_ne_bytes()).to_string())
    }
}

fn is_unreachable(code: u32) -> bool {
    (11002..=11005).contains(&code)
}

fn classify(status: u32) -> EchoKind {
    if status == IP_SUCCESS {
        EchoKind::Reply
    } else if status == IP_TTL_EXPIRED_TRANSIT {
        EchoKind::TimeExceeded
    } else if is_unreachable(status) {
        EchoKind::Unreachable
    } else if status == IP_REQ_TIMED_OUT {
        EchoKind::Timeout
    } else {
        EchoKind::Error
    }
}

/// 发送一次 ICMP Echo 请求。
///
/// # Safety
/// `handle` 必须是 `IcmpCreateFile` 返回且尚未关闭的有效句柄。
pub unsafe fn icmp_echo(handle: HANDLE, dest: Ipv4Addr, ttl: u8, timeout_ms: u32) -> EchoOutcome {
    let payload = [0x4Du8; 32]; // 'M' 填充，便于识别
    let options = IP_OPTION_INFORMATION {
        Ttl: ttl,
        Tos: 0,
        Flags: 0,
        OptionsSize: 0,
        OptionsData: std::ptr::null_mut(),
    };
    // 1 KiB 回复缓冲区，按 8 字节对齐（64 个 u64）
    let mut buffer = [0u64; 128];
    let dest_u32 = u32::from_ne_bytes(dest.octets());

    let reply_count = IcmpSendEcho(
        handle,
        dest_u32,
        payload.as_ptr() as *const c_void,
        payload.len() as u16,
        Some(&options),
        buffer.as_mut_ptr() as *mut c_void,
        (buffer.len() * std::mem::size_of::<u64>()) as u32,
        timeout_ms,
    );

    let reply = std::ptr::read_unaligned(buffer.as_ptr() as *const ICMP_ECHO_REPLY);
    let last_error = if reply_count == 0 {
        GetLastError().0
    } else {
        IP_SUCCESS
    };

    // 成功收到报文时以 ICMP_ECHO_REPLY.Status 为准；
    // 返回 0 时以 GetLastError 为准，同时兼容回复缓冲区中已写入超时报文的情况。
    let mut status = if reply_count > 0 {
        reply.Status
    } else {
        last_error
    };

    // 部分 Windows 版本在 TTL 过期时会返回 0 且 GetLastError=11011，
    // 此时回复缓冲区中仍写入了 ICMP_TIME_EXCEEDED 的源地址与 RTT；
    // 若缓冲区中没有有效源地址，则按超时处理，避免误报“TTL 过期”。
    if reply_count == 0 && status == IP_TTL_EXPIRED_TRANSIT && reply.Address == 0 {
        status = IP_REQ_TIMED_OUT;
    }

    let kind = classify(status);
    let address = ipv4_text(reply.Address);
    let has_buffer_reply = reply_count > 0 || reply.Address != 0;
    let rtt_ms = match kind {
        EchoKind::Reply | EchoKind::TimeExceeded | EchoKind::Unreachable if has_buffer_reply => {
            Some(reply.RoundTripTime)
        }
        _ => None,
    };

    EchoOutcome {
        kind,
        rtt_ms,
        address,
        code: status,
    }
}

/// 创建 ICMP 句柄的 RAII 封装，确保提前返回/取消时也能关闭内核句柄。
pub struct IcmpHandle(HANDLE);

impl IcmpHandle {
    pub fn open() -> Result<Self> {
        let handle = unsafe { IcmpCreateFile() }
            .map_err(|e| AppError::Command(format!("无法创建 ICMP 句柄：{e}")))?;
        Ok(Self(handle))
    }

    pub fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for IcmpHandle {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::NetworkManagement::IpHelper::IcmpCloseHandle(self.0) };
    }
}

/// 把主机名或 IPv4 字面量解析为 IPv4 地址；返回 `(规范化目标文本, IPv4 地址)`。
pub fn resolve_ipv4(host: &str) -> Result<(String, Ipv4Addr)> {
    if host.is_empty() {
        return Err(AppError::InvalidInput("目标主机不能为空".to_string()));
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Ok((ip.to_string(), ip));
    }
    let addrs = (host, 0u16).to_socket_addrs().map_err(|e| AppError::Resolve {
        host: host.to_string(),
        reason: e.to_string(),
    })?;
    for addr in addrs {
        if let SocketAddr::V4(v4) = addr {
            return Ok((v4.ip().to_string(), *v4.ip()));
        }
    }
    Err(AppError::Resolve {
        host: host.to_string(),
        reason: "该主机没有可用的 IPv4 地址（ICMP Echo 仅支持 IPv4）".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_ipv4_literal_and_localhost() {
        assert_eq!(resolve_ipv4("127.0.0.1").unwrap().0, "127.0.0.1");
        let (_, ip) = resolve_ipv4("localhost").unwrap();
        assert!(ip.is_loopback() || ip.is_unspecified() || ip.is_private());
    }

    #[test]
    #[ignore = "需要外网连接，仅用于人工验证 TTL 过期时的状态码行为"]
    fn manual_probe_ttl_behavior() {
        let handle = IcmpHandle::open().unwrap();
        let target = Ipv4Addr::new(8, 8, 8, 8);
        for ttl in 1..=6u8 {
            let out = unsafe { icmp_echo(handle.raw(), target, ttl, 1000) };
            println!("ttl={ttl} kind={:?} code={} addr={:?} rtt={:?}", out.kind, out.code, out.address, out.rtt_ms);
        }
    }
}
