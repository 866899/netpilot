//! 本机路由表：基于 IP Helper `GetIpForwardTable2`（同时包含 IPv4 与 IPv6 路由）。
//!
//! 路由条目本身只带接口索引，这里结合 `traffic::alias_map` 把索引解析为友好名称。

use crate::domain::{IpFamily, RouteEntry};
use crate::error::{win_error, Result};
use crate::platform::{traffic, util};
use std::ffi::c_void;
use std::ptr::null_mut;
use tracing::debug;
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIpForwardTable2, MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC};

/// 读取全部路由并解析接口名，按地址族、前缀长度、跃点数排序。
pub fn snapshot() -> Result<Vec<RouteEntry>> {
    let aliases = traffic::alias_map().unwrap_or_default();

    let mut ptr: *mut MIB_IPFORWARD_TABLE2 = null_mut();
    let err = unsafe { GetIpForwardTable2(AF_UNSPEC, &mut ptr) };
    if err.0 != 0 {
        return Err(win_error("GetIpForwardTable2", err.0));
    }
    if ptr.is_null() {
        return Ok(Vec::new());
    }

    let mut routes = Vec::new();
    unsafe {
        let table = &*ptr;
        let rows: &[MIB_IPFORWARD_ROW2] =
            std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);
        for row in rows {
            let family = if row.DestinationPrefix.Prefix.si_family == AF_INET {
                IpFamily::V4
            } else {
                IpFamily::V6
            };
            let Some(dest_ip) = util::sockaddr_inet_to_ip(&row.DestinationPrefix.Prefix) else {
                continue;
            };
            let Some(next_hop) = util::sockaddr_inet_to_ip(&row.NextHop) else {
                continue;
            };
            let prefix_len = row.DestinationPrefix.PrefixLength;
            let on_link = next_hop == "0.0.0.0" || next_hop == "::";
            let interface = aliases
                .get(&row.InterfaceIndex)
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("接口 {}", row.InterfaceIndex));

            routes.push(RouteEntry {
                family,
                destination: format!("{dest_ip}/{prefix_len}"),
                prefix_len,
                next_hop,
                interface,
                metric: row.Metric,
                protocol: row.Protocol.0 as u32,
                on_link,
            });
        }
        FreeMibTable(ptr as *const c_void);
    }

    routes.sort_by(|a, b| {
        let fam = |f: IpFamily| match f {
            IpFamily::V4 => 0u8,
            IpFamily::V6 => 1u8,
        };
        fam(a.family)
            .cmp(&fam(b.family))
            .then_with(|| a.prefix_len.cmp(&b.prefix_len))
            .then_with(|| a.metric.cmp(&b.metric))
            .then_with(|| a.destination.cmp(&b.destination))
    });

    debug!(count = routes.len(), "路由表快照已更新");
    Ok(routes)
}
