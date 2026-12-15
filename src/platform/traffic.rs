//! 网络接口流量采样：基于 IP Helper `GetIfTable2` 读取 64 位收发字节计数器。
//!
//! 该模块只做“原始计数快照”，不计算速率；速率差值计算由服务层监控线程完成。

use crate::domain::IfaceKind;
use crate::error::{win_error, Result};
use crate::platform::util::wide_array_to_string;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::{
    IfOperStatusUp, NET_IF_ADMIN_STATUS_UP,
};
use windows::Win32::NetworkManagement::IpHelper::IF_TYPE_SOFTWARE_LOOPBACK;

/// 一次 `GetIfTable2` 快照中的单个接口行。
#[derive(Clone, Debug)]
pub struct RawTrafficRow {
    pub if_index: u32,
    pub alias: String,
    pub description: String,
    pub kind: IfaceKind,
    pub admin_up: bool,
    pub oper_up: bool,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    /// 链路标称速率（收/发取较大值，bit/s）。
    pub link_speed_bps: u64,
    pub mtu: u32,
    /// 是否为物理硬件接口（`HardwareInterface` 标志位）。
    pub is_hardware: bool,
}

/// `MIB_IF_ROW2.InterfaceAndOperStatusFlags` 的过滤接口标志位。
const FLAG_FILTER_INTERFACE: u8 = 0x02;
/// `HardwareInterface` 标志位。
const FLAG_HARDWARE_INTERFACE: u8 = 0x01;

/// 借出 `MIB_IF_TABLE2` 行切片并在结束时释放系统内存的安全封装。
fn with_if_table<T>(f: impl FnOnce(&[MIB_IF_ROW2]) -> T) -> Result<T> {
    unsafe {
        let mut ptr: *mut MIB_IF_TABLE2 = null_mut();
        let err = GetIfTable2(&mut ptr);
        if err.0 != 0 {
            return Err(win_error("GetIfTable2", err.0));
        }
        if ptr.is_null() {
            return Err(win_error("GetIfTable2", 0));
        }
        let table = &*ptr;
        let rows = std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);
        let result = f(rows);
        FreeMibTable(ptr as *const c_void);
        Ok(result)
    }
}

fn convert_row(row: &MIB_IF_ROW2) -> RawTrafficRow {
    let alias = wide_array_to_string(&row.Alias);
    let description = wide_array_to_string(&row.Description);
    let oper_up = row.OperStatus == IfOperStatusUp;
    let admin_up = row.AdminStatus == NET_IF_ADMIN_STATUS_UP;
    RawTrafficRow {
        if_index: row.InterfaceIndex,
        alias,
        description,
        kind: IfaceKind::from_if_type(row.Type),
        admin_up,
        oper_up,
        rx_bytes: row.InOctets,
        tx_bytes: row.OutOctets,
        link_speed_bps: row.ReceiveLinkSpeed.max(row.TransmitLinkSpeed),
        mtu: row.Mtu,
        is_hardware: row.InterfaceAndOperStatusFlags._bitfield & FLAG_HARDWARE_INTERFACE != 0,
    }
}

/// 采集全部非回环接口的原始流量计数行。
///
/// 只保留“当前启用”或“曾产生过流量”的接口，并剔除 NDIS 轻量级过滤驱动
/// （`FilterInterface`，如 WFP / QoS Scheduler），避免重复计数与列表噪声。
pub fn snapshot() -> Result<Vec<RawTrafficRow>> {
    with_if_table(|rows| {
        rows.iter()
            .filter(|r| r.Type != IF_TYPE_SOFTWARE_LOOPBACK)
            .filter(|r| r.InterfaceAndOperStatusFlags._bitfield & FLAG_FILTER_INTERFACE == 0)
            .map(convert_row)
            .filter(|r| !r.alias.is_empty())
            .filter(|r| r.oper_up || r.rx_bytes > 0 || r.tx_bytes > 0)
            // 剔除从未承载流量、且非物理硬件的伪接口（如 WAN Miniport、空闲虚拟网卡）
            .filter(|r| r.is_hardware || r.rx_bytes > 0 || r.tx_bytes > 0)
            .collect()
    })
}

/// 所有非回环接口的管理状态（`if_index -> admin_up`），供接口页区分“未连接/已禁用”。
pub fn admin_states() -> Result<HashMap<u32, bool>> {
    with_if_table(|rows| {
        rows.iter()
            .filter(|r| r.Type != IF_TYPE_SOFTWARE_LOOPBACK)
            .map(|r| {
                (
                    r.InterfaceIndex,
                    r.AdminStatus == NET_IF_ADMIN_STATUS_UP,
                )
            })
            .collect()
    })
}

/// `if_index -> 友好名称` 映射，供路由表关联接口名称。
pub fn alias_map() -> Result<HashMap<u32, String>> {
    with_if_table(|rows| {
        rows.iter()
            .map(|r| (r.InterfaceIndex, wide_array_to_string(&r.Alias)))
            .filter(|(_, alias)| !alias.is_empty())
            .collect()
    })
}

