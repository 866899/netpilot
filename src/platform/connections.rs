//! 活动连接与端口枚举：基于 IP Helper `GetExtendedTcpTable` / `GetExtendedUdpTable`。
//!
//! 同时采集 IPv4 与 IPv6 的 TCP、UDP 表，并通过 `QueryFullProcessImageNameW`
//! 将 PID 映射为进程名（每个 PID 在一次快照内只查询一次）。

use crate::domain::{ConnState, ConnectionEntry, IpFamily, Protocol};
use crate::error::{win_error, AppError, Result};
use std::collections::HashMap;
use std::ffi::c_void;
use std::net::{Ipv4Addr, Ipv6Addr};
use tracing::{debug, warn};
use windows::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
    MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDP6TABLE_OWNER_PID,
    MIB_UDPROW_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::PWSTR;

const AF_INET_U32: u32 = 2;
const AF_INET6_U32: u32 = 23;

/// 使用对齐的 `u64` 缓冲区执行 IP Helper 表的“两次调用”查询。
fn query_table(af: u32, tcp: bool) -> Result<Vec<u64>> {
    let mut size: u32 = 0;
    let mut buf: Vec<u64> = Vec::new();

    loop {
        let ptr = if buf.is_empty() {
            None
        } else {
            Some(buf.as_mut_ptr() as *mut c_void)
        };
        let ret = unsafe {
            if tcp {
                GetExtendedTcpTable(ptr, &mut size, false, af, TCP_TABLE_OWNER_PID_ALL, 0)
            } else {
                GetExtendedUdpTable(ptr, &mut size, false, af, UDP_TABLE_OWNER_PID, 0)
            }
        };
        if ret == 0 {
            break;
        }
        if ret == ERROR_INSUFFICIENT_BUFFER.0 {
            let words = (size as usize).div_ceil(8).max(1);
            buf.clear();
            buf.resize(words, 0);
            size = (buf.len() * 8) as u32;
            continue;
        }
        let api = if tcp {
            "GetExtendedTcpTable"
        } else {
            "GetExtendedUdpTable"
        };
        return Err(win_error(api, ret));
    }

    Ok(buf)
}

fn port_from_u32(raw: u32) -> u16 {
    u16::from_be(raw as u16)
}

fn ipv6_text(addr: [u8; 16], scope: u32) -> String {
    let ip = Ipv6Addr::from(addr);
    if scope > 0 {
        format!("{ip}%{scope}")
    } else {
        ip.to_string()
    }
}

/// 查询 PID 对应的进程可执行文件名；无权限或进程已退出时返回可读的占位符。
fn process_name(pid: u32) -> String {
    if pid == 0 {
        return "System Idle Process".to_string();
    }
    if pid == 4 {
        return "System".to_string();
    }
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => {
                let mut buf = [0u16; 512];
                let mut len = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok();
                let _ = CloseHandle(handle);
                if ok && len > 0 {
                    let full = String::from_utf16_lossy(&buf[..len as usize]);
                    full.rsplit(['\\', '/'])
                        .next()
                        .unwrap_or(full.as_str())
                        .to_string()
                } else {
                    "未知进程".to_string()
                }
            }
            Err(_) => "系统进程".to_string(),
        }
    }
}

fn query_tcp(af: u32) -> Result<Vec<ConnectionEntry>> {
    let buf = query_table(af, true)?;
    if buf.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    unsafe {
        if af == AF_INET_U32 {
            let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
            let rows: &[MIB_TCPROW_OWNER_PID] =
                std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            for row in rows {
                let state = ConnState::from_tcp_code(row.dwState);
                let remote_ip = Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes());
                let remote_port = port_from_u32(row.dwRemotePort);
                let has_remote = !remote_ip.is_unspecified() && remote_port != 0;
                out.push(ConnectionEntry {
                    protocol: Protocol::Tcp,
                    family: IpFamily::V4,
                    local_addr: Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes()).to_string(),
                    local_port: port_from_u32(row.dwLocalPort),
                    remote_addr: has_remote.then(|| remote_ip.to_string()),
                    remote_port: has_remote.then_some(remote_port),
                    state,
                    pid: row.dwOwningPid,
                    process: String::new(),
                });
            }
        } else {
            let table = &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
            let rows: &[MIB_TCP6ROW_OWNER_PID] =
                std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            for row in rows {
                let state = ConnState::from_tcp_code(row.dwState);
                let remote_ip = Ipv6Addr::from(row.ucRemoteAddr);
                let remote_port = port_from_u32(row.dwRemotePort);
                let has_remote = !remote_ip.is_unspecified() && remote_port != 0;
                out.push(ConnectionEntry {
                    protocol: Protocol::Tcp,
                    family: IpFamily::V6,
                    local_addr: ipv6_text(row.ucLocalAddr, row.dwLocalScopeId),
                    local_port: port_from_u32(row.dwLocalPort),
                    remote_addr: has_remote
                        .then(|| ipv6_text(row.ucRemoteAddr, row.dwRemoteScopeId)),
                    remote_port: has_remote.then_some(remote_port),
                    state,
                    pid: row.dwOwningPid,
                    process: String::new(),
                });
            }
        }
    }
    Ok(out)
}

fn query_udp(af: u32) -> Result<Vec<ConnectionEntry>> {
    let buf = query_table(af, false)?;
    if buf.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    unsafe {
        if af == AF_INET_U32 {
            let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
            let rows: &[MIB_UDPROW_OWNER_PID] =
                std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            for row in rows {
                out.push(ConnectionEntry {
                    protocol: Protocol::Udp,
                    family: IpFamily::V4,
                    local_addr: Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes()).to_string(),
                    local_port: port_from_u32(row.dwLocalPort),
                    remote_addr: None,
                    remote_port: None,
                    state: ConnState::Udp,
                    pid: row.dwOwningPid,
                    process: String::new(),
                });
            }
        } else {
            let table = &*(buf.as_ptr() as *const MIB_UDP6TABLE_OWNER_PID);
            let rows: &[MIB_UDP6ROW_OWNER_PID] =
                std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            for row in rows {
                out.push(ConnectionEntry {
                    protocol: Protocol::Udp,
                    family: IpFamily::V6,
                    local_addr: ipv6_text(row.ucLocalAddr, row.dwLocalScopeId),
                    local_port: port_from_u32(row.dwLocalPort),
                    remote_addr: None,
                    remote_port: None,
                    state: ConnState::Udp,
                    pid: row.dwOwningPid,
                    process: String::new(),
                });
            }
        }
    }
    Ok(out)
}

/// 采集当前全部 TCP / UDP 连接与监听端口，按状态、端口排序并填充进程名。
pub fn snapshot() -> Result<Vec<ConnectionEntry>> {
    let mut entries = Vec::new();
    let mut errors: Vec<AppError> = Vec::new();

    for (af, label) in [(AF_INET_U32, "IPv4"), (AF_INET6_U32, "IPv6")] {
        match query_tcp(af) {
            Ok(mut rows) => entries.append(&mut rows),
            Err(e) => {
                warn!(family = label, error = %e, "读取 TCP 连接表失败");
                errors.push(e);
            }
        }
        match query_udp(af) {
            Ok(mut rows) => entries.append(&mut rows),
            Err(e) => {
                warn!(family = label, error = %e, "读取 UDP 端口表失败");
                errors.push(e);
            }
        }
    }

    if entries.is_empty() && !errors.is_empty() {
        return Err(errors.remove(0));
    }

    // 进程名缓存，避免对同一 PID 重复 OpenProcess
    let mut cache: HashMap<u32, String> = HashMap::new();
    for entry in &mut entries {
        let name = cache
            .entry(entry.pid)
            .or_insert_with_key(|pid| process_name(*pid))
            .clone();
        entry.process = name;
    }

    entries.sort_by(|a, b| {
        a.state
            .rank()
            .cmp(&b.state.rank())
            .then_with(|| a.protocol.label().cmp(b.protocol.label()))
            .then_with(|| a.local_port.cmp(&b.local_port))
            .then_with(|| a.local_addr.cmp(&b.local_addr))
    });

    debug!(
        total = entries.len(),
        tcp = entries.iter().filter(|e| e.protocol == Protocol::Tcp).count(),
        udp = entries.iter().filter(|e| e.protocol == Protocol::Udp).count(),
        "连接快照已更新"
    );
    // 显式引用常量，确保特性组合与 Winsock 值保持同步
    let _ = (AF_INET, AF_INET6);
    Ok(entries)
}
