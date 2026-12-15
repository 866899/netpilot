//! IPv4 配置管理平台层。
//!
//! - **读取**：`GetAdaptersAddresses`（接口名称、DNS、状态）+ `GetAdaptersInfo`（IPv4 地址、掩码、
//!   默认网关、`DhcpEnabled`）组合出每个接口当前的 IPv4 配置视图；
//! - **创建 / 修改**：`apply_static` 通过 `netsh interface ipv4` 写入静态 IP、掩码、默认网关与 DNS，
//!   全部带 `store=persistent`，由 Windows 持久化到注册表，重启后仍生效；
//! - **删除（还原）**：`reset_to_dhcp` 删除接口上的静态 IPv4 地址、网关与静态 DNS，恢复 DHCP 自动获取。
//!
//! 所有写入操作都要求管理员权限；命令以参数数组传给 `Command`，不经过 shell。

use crate::domain::{
    mask_to_prefix, prefix_to_mask, Ipv4AddressInfo, Ipv4InterfaceConfig, Ipv4Mode,
    ValidatedIpv4Config,
};
use crate::error::{win_error, AppError, Result};
use crate::platform::{admin, interfaces, system};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use tracing::{info, warn};
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA};
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersInfo, IP_ADAPTER_INFO, IP_ADDR_STRING,
};

// ---------------------------------------------------------------------------
// 读取
// ---------------------------------------------------------------------------

fn cstr_i8(buf: &[i8]) -> String {
    let bytes: Vec<u8> = buf
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

struct LegacyAdapter {
    dhcp_enabled: bool,
    addresses: Vec<(String, String)>,
    gateways: Vec<String>,
}

/// 调用 `GetAdaptersInfo` 读取经典 IPv4 配置（地址 / 掩码 / 网关 / 是否 DHCP）。
fn legacy_adapters() -> Result<HashMap<u32, LegacyAdapter>> {
    let mut size: u32 = 0;
    let mut buf: Vec<u64> = Vec::new();

    loop {
        let ptr = if buf.is_empty() {
            None
        } else {
            Some(buf.as_mut_ptr() as *mut IP_ADAPTER_INFO)
        };
        let ret = unsafe { GetAdaptersInfo(ptr, &mut size) };
        if ret == 0 {
            break;
        }
        if ret == ERROR_NO_DATA.0 {
            return Ok(HashMap::new());
        }
        if ret == ERROR_BUFFER_OVERFLOW.0 {
            let words = (size as usize).div_ceil(8).max(1);
            buf.clear();
            buf.resize(words + 1, 0);
            size = (buf.len() * 8) as u32;
            continue;
        }
        return Err(win_error("GetAdaptersInfo", ret));
    }

    if buf.is_empty() {
        return Ok(HashMap::new());
    }

    let mut map = HashMap::new();
    unsafe {
        let mut cur = buf.as_ptr() as *const IP_ADAPTER_INFO;
        let mut guard = 0usize;
        while !cur.is_null() && guard < 512 {
            guard += 1;
            let adapter = &*cur;
            cur = adapter.Next;

            let mut addresses = Vec::new();
            let mut node: *const IP_ADDR_STRING = &adapter.IpAddressList;
            let mut node_guard = 0usize;
            while !node.is_null() && node_guard < 64 {
                node_guard += 1;
                let n = &*node;
                node = n.Next;
                let ip = cstr_i8(&n.IpAddress.String);
                let mask = cstr_i8(&n.IpMask.String);
                if !ip.is_empty() && ip != "0.0.0.0" {
                    addresses.push((ip, mask));
                }
            }

            let mut gateways = Vec::new();
            let mut gw_node: *const IP_ADDR_STRING = &adapter.GatewayList;
            let mut gw_guard = 0usize;
            while !gw_node.is_null() && gw_guard < 64 {
                gw_guard += 1;
                let n = &*gw_node;
                gw_node = n.Next;
                let ip = cstr_i8(&n.IpAddress.String);
                if !ip.is_empty() && ip != "0.0.0.0" {
                    gateways.push(ip);
                }
            }

            map.insert(
                adapter.Index,
                LegacyAdapter {
                    dhcp_enabled: adapter.DhcpEnabled != 0,
                    addresses,
                    gateways,
                },
            );
        }
    }
    Ok(map)
}

/// 读取全部非回环接口当前的 IPv4 配置。
pub fn snapshot() -> Result<Vec<Ipv4InterfaceConfig>> {
    let infos = interfaces::snapshot()?;
    let legacy = match legacy_adapters() {
        Ok(map) => map,
        Err(err) => {
            // 经典 API 失败时仍返回接口列表（模式标记为“未检测到 IPv4”），不让整页空白
            warn!(error = %err, "GetAdaptersInfo 调用失败，IPv4 获取方式将显示为未知");
            HashMap::new()
        }
    };

    let mut out = Vec::with_capacity(infos.len());
    for info in infos {
        let legacy_row = legacy.get(&info.if_index);
        let mode = match legacy_row {
            Some(row) if row.dhcp_enabled => Ipv4Mode::Dhcp,
            Some(_) => Ipv4Mode::Static,
            None => Ipv4Mode::Unknown,
        };

        // 优先采用 GetAdaptersInfo 的地址与掩码（含静态配置的准确掩码）
        let mut addresses: Vec<Ipv4AddressInfo> = Vec::new();
        if let Some(row) = legacy_row {
            for (ip_text, mask_text) in &row.addresses {
                if let (Ok(ip), Ok(mask)) =
                    (ip_text.parse::<Ipv4Addr>(), mask_text.parse::<Ipv4Addr>())
                {
                    if let Some(prefix_len) = mask_to_prefix(mask) {
                        addresses.push(Ipv4AddressInfo {
                            ip: ip.to_string(),
                            mask: mask.to_string(),
                            prefix_len,
                        });
                    }
                }
            }
        }
        // 兜底：使用 GetAdaptersAddresses 的 IPv4 CIDR 列表
        if addresses.is_empty() {
            for cidr in &info.ipv4 {
                if let Some((ip_text, prefix_text)) = cidr.split_once('/') {
                    if let (Ok(ip), Ok(prefix_len)) =
                        (ip_text.parse::<Ipv4Addr>(), prefix_text.parse::<u8>())
                    {
                        if let Some(mask) = prefix_to_mask(prefix_len) {
                            addresses.push(Ipv4AddressInfo {
                                ip: ip.to_string(),
                                mask: mask.to_string(),
                                prefix_len,
                            });
                        }
                    }
                }
            }
        }

        let gateways: Vec<String> = legacy_row
            .map(|row| row.gateways.clone())
            .filter(|g| !g.is_empty())
            .unwrap_or_else(|| {
                info.gateways
                    .iter()
                    .filter(|g| g.parse::<Ipv4Addr>().is_ok())
                    .cloned()
                    .collect()
            });

        // DNS 视图只保留 IPv4 服务器，供 IPv4 配置草稿回填使用
        let dns_servers: Vec<String> = info
            .dns_servers
            .iter()
            .filter(|d| d.parse::<Ipv4Addr>().is_ok())
            .cloned()
            .collect();

        out.push(Ipv4InterfaceConfig {
            if_index: info.if_index,
            name: info.name,
            description: info.description,
            kind: info.kind,
            status: info.status,
            mac: info.mac,
            mode,
            addresses,
            gateways,
            dns_servers,
        });
    }

    Ok(out)
}

// ---------------------------------------------------------------------------
// 创建 / 修改 / 删除（应用与还原）
// ---------------------------------------------------------------------------

fn ensure_admin() -> Result<()> {
    if admin::is_elevated() {
        Ok(())
    } else {
        Err(AppError::Permission(
            "应用或恢复 IPv4 配置需要管理员权限，请先点击“以管理员身份重启”".to_string(),
        ))
    }
}

fn run_netsh(args: &[&str], action: &str) -> Result<()> {
    let output = system::run_hidden("netsh", args)?;
    if !output.status.success() {
        let detail = system::output_detail(&output);
        warn!(action, detail = %detail, "netsh 执行失败");
        return Err(AppError::Command(format!("{action}失败：{detail}")));
    }
    info!(action, "netsh 执行成功");
    Ok(())
}

/// 应用静态 IPv4 配置（创建或修改接口的系统配置）。
///
/// 执行顺序：
/// 1. `set address ... source=static`：写入 IP、掩码、可选默认网关；
/// 2. DNS：有 DNS 时 `set dnsservers ... source=static` 写主 DNS，再用 `add dnsservers` 追加备用；
///    DNS 留空时执行 `set dnsservers ... source=dhcp`（避免残留旧静态 DNS）。
///
/// 所有命令都带 `store=persistent`，由 Windows 持久化保存。
/// 若第 1 步成功而 DNS 步骤失败，错误信息会明确说明“IP 已生效、DNS 失败”，便于用户判断现场状态。
pub fn apply_static(interface_name: &str, cfg: &ValidatedIpv4Config) -> Result<()> {
    ensure_admin()?;
    let name = interface_name.trim();
    if name.is_empty() {
        return Err(AppError::InvalidInput("目标网络接口名称不能为空".to_string()));
    }

    let ip = cfg.ip.to_string();
    let mask = cfg.mask.to_string();
    let address_tok = format!("address={ip}");
    let mask_tok = format!("mask={mask}");
    let gateway_tok = cfg.gateway.map(|g| format!("gateway={g}"));

    let mut args: Vec<&str> = vec![
        "interface",
        "ipv4",
        "set",
        "address",
        name,
        "source=static",
        &address_tok,
        &mask_tok,
    ];
    if let Some(gw) = &gateway_tok {
        args.push(gw);
        args.push("gwmetric=1");
    }
    args.push("store=persistent");

    run_netsh(&args, &format!("为接口“{name}”设置静态 IP 地址"))?;

    let dns_tokens: Vec<String> = cfg
        .dns_servers
        .iter()
        .map(|d| format!("address={d}"))
        .collect();
    let dns_stage = |err: AppError| {
        AppError::Command(format!(
            "IP 地址 / 默认网关已生效，但 DNS 配置失败：{err}"
        ))
    };

    if dns_tokens.is_empty() {
        run_netsh(
            &[
                "interface",
                "ipv4",
                "set",
                "dnsservers",
                name,
                "source=dhcp",
                "store=persistent",
            ],
            &format!("将接口“{name}”的 DNS 设为自动获取"),
        )
        .map_err(dns_stage)?;
    } else {
        run_netsh(
            &[
                "interface",
                "ipv4",
                "set",
                "dnsservers",
                name,
                "source=static",
                &dns_tokens[0],
                "register=primary",
                "validate=no",
                "store=persistent",
            ],
            &format!("为接口“{name}”设置主 DNS"),
        )
        .map_err(dns_stage)?;

        if let Some(second) = dns_tokens.get(1) {
            run_netsh(
                &[
                    "interface",
                    "ipv4",
                    "add",
                    "dnsservers",
                    name,
                    second,
                    "index=2",
                    "validate=no",
                    "store=persistent",
                ],
                &format!("为接口“{name}”添加备用 DNS"),
            )
            .map_err(dns_stage)?;
        }
    }

    info!(
        interface = name,
        ip = %cfg.cidr(),
        gateway = ?cfg.gateway.map(|g| g.to_string()),
        dns = ?cfg.dns_strings(),
        "静态 IPv4 配置已应用并持久化"
    );
    Ok(())
}

/// 删除接口上的静态 IPv4 地址、默认网关与静态 DNS，恢复为 DHCP 自动获取。
pub fn reset_to_dhcp(interface_name: &str) -> Result<()> {
    ensure_admin()?;
    let name = interface_name.trim();
    if name.is_empty() {
        return Err(AppError::InvalidInput("目标网络接口名称不能为空".to_string()));
    }

    run_netsh(
        &[
            "interface",
            "ipv4",
            "set",
            "address",
            name,
            "source=dhcp",
            "store=persistent",
        ],
        &format!("将接口“{name}”的 IP 地址恢复为 DHCP"),
    )?;

    run_netsh(
        &[
            "interface",
            "ipv4",
            "set",
            "dnsservers",
            name,
            "source=dhcp",
            "store=persistent",
        ],
        &format!("将接口“{name}”的 DNS 恢复为自动获取"),
    )
    .map_err(|err| {
        AppError::Command(format!(
            "IP 地址 / 默认网关已恢复为 DHCP，但 DNS 恢复失败：{err}"
        ))
    })?;

    info!(interface = name, "接口已恢复为 DHCP 自动获取并持久化");
    Ok(())
}

