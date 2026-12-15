//! 网络接口发现与 IP 配置：基于 IP Helper `GetAdaptersAddresses`。

use crate::domain::{IfaceKind, IfaceStatus, InterfaceInfo};
use crate::error::{win_error, Result};
use crate::platform::util::{pwstr_to_string, sockaddr_to_ip};
use crate::platform::traffic;
use tracing::debug;
use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_INCLUDE_PREFIX,
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST, GET_ADAPTERS_ADDRESSES_FLAGS,
    IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

/// 枚举全部非回环网络接口，并合并管理状态以区分“未连接”与“已禁用”。
pub fn snapshot() -> Result<Vec<InterfaceInfo>> {
    let flags = GET_ADAPTERS_ADDRESSES_FLAGS(
        GAA_FLAG_INCLUDE_PREFIX.0
            | GAA_FLAG_INCLUDE_GATEWAYS.0
            | GAA_FLAG_SKIP_ANYCAST.0
            | GAA_FLAG_SKIP_MULTICAST.0,
    );

    let mut size: u32 = 0;
    let mut buf: Vec<u64> = Vec::new();

    // 两次调用模式：第一次获取所需缓冲区大小，第二次填充数据
    loop {
        let ptr = if buf.is_empty() {
            None
        } else {
            Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH)
        };
        let ret = unsafe { GetAdaptersAddresses(0, flags, None, ptr, &mut size) };
        if ret == 0 {
            break;
        }
        if ret == ERROR_BUFFER_OVERFLOW.0 {
            buf.clear();
            buf.resize((size as usize).div_ceil(8) + 1, 0);
            continue;
        }
        return Err(win_error("GetAdaptersAddresses", ret));
    }

    let admin = traffic::admin_states().unwrap_or_default();
    let mut list = Vec::new();

    unsafe {
        let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            let a = &*cur;
            cur = a.Next;

            if a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let name = pwstr_to_string(a.FriendlyName.0);
            if name.is_empty() {
                continue;
            }
            let description = pwstr_to_string(a.Description.0);

            let mac_len = (a.PhysicalAddressLength as usize).min(8);
            let mac = if mac_len == 0 {
                "—".to_string()
            } else {
                a.PhysicalAddress[..mac_len]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(":")
            };

            let mut ipv4 = Vec::new();
            let mut ipv6 = Vec::new();
            let mut unicast = a.FirstUnicastAddress;
            while !unicast.is_null() {
                let u = &*unicast;
                unicast = u.Next;
                if let Some(ip) = sockaddr_to_ip(u.Address.lpSockaddr, u.Address.iSockaddrLength) {
                    if !u.Address.lpSockaddr.is_null() {
                        let family = (*u.Address.lpSockaddr).sa_family;
                        if family == AF_INET {
                            ipv4.push(format!("{ip}/{}", u.OnLinkPrefixLength));
                        } else if family == AF_INET6 {
                            ipv6.push(format!("{ip}/{}", u.OnLinkPrefixLength));
                        }
                    }
                }
            }

            let mut gateways = Vec::new();
            let mut gw = a.FirstGatewayAddress;
            while !gw.is_null() {
                let g = &*gw;
                gw = g.Next;
                if let Some(ip) = sockaddr_to_ip(g.Address.lpSockaddr, g.Address.iSockaddrLength) {
                    gateways.push(ip);
                }
            }

            let mut dns_servers = Vec::new();
            let mut dns = a.FirstDnsServerAddress;
            while !dns.is_null() {
                let d = &*dns;
                dns = d.Next;
                if let Some(ip) = sockaddr_to_ip(d.Address.lpSockaddr, d.Address.iSockaddrLength) {
                    dns_servers.push(ip);
                }
            }

            let if_index = a.Anonymous1.Anonymous.IfIndex;
            let admin_up = admin.get(&if_index).copied().unwrap_or(true);
            let oper_up = a.OperStatus == IfOperStatusUp;
            let status = if !admin_up {
                IfaceStatus::Disabled
            } else if oper_up {
                IfaceStatus::Up
            } else {
                IfaceStatus::Disconnected
            };

            list.push(InterfaceInfo {
                if_index,
                name,
                description,
                kind: IfaceKind::from_if_type(a.IfType),
                mac,
                ipv4,
                ipv6,
                gateways,
                dns_servers,
                status,
                link_speed_bps: a.ReceiveLinkSpeed.max(a.TransmitLinkSpeed),
                mtu: a.Mtu,
                admin_enabled: admin_up,
            });
        }
    }

    // 已连接优先，其次无线/以太网/其他；同类别按名称排序，保证界面顺序稳定
    list.sort_by(|a, b| {
        let rank = |i: &InterfaceInfo| -> u8 {
            match i.status {
                IfaceStatus::Up => 0,
                IfaceStatus::Disconnected => 1,
                IfaceStatus::Disabled => 2,
            }
        };
        let kind_rank = |i: &InterfaceInfo| -> u8 {
            match i.kind {
                IfaceKind::Wifi => 0,
                IfaceKind::Ethernet => 1,
                IfaceKind::Other => 2,
                IfaceKind::Tunnel => 3,
                IfaceKind::Loopback => 4,
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| kind_rank(a).cmp(&kind_rank(b)))
            .then_with(|| a.name.cmp(&b.name))
    });

    debug!(count = list.len(), "网络接口快照已更新");
    Ok(list)
}
