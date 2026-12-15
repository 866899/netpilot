//! 领域模型：纯数据结构，不依赖 Windows API、GUI 或具体存储实现。
//!
//! 平台层负责把系统数据映射为这些模型；服务层负责组合与采样；
//! UI 层只读取模型并渲染。

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// 页面标识（同时用于配置中记录启动页）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    Dashboard,
    Connections,
    Traffic,
    Interfaces,
    Ipv4Config,
    DnsRoutes,
    Diagnostics,
    Settings,
}

impl Default for Page {
    fn default() -> Self {
        Self::Dashboard
    }
}

// ---------------------------------------------------------------------------
// 连接与端口
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Protocol {
    Tcp,
    Udp,
}

impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IpFamily {
    V4,
    V6,
}

impl IpFamily {
    pub fn label(self) -> &'static str {
        match self {
            Self::V4 => "IPv4",
            Self::V6 => "IPv6",
        }
    }
}

/// TCP 连接状态（UDP 无连接状态，使用 `Udp` 变体）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnState {
    Established,
    Listen,
    SynSent,
    SynReceived,
    TimeWait,
    CloseWait,
    FinWait1,
    FinWait2,
    LastAck,
    Closing,
    Closed,
    DeleteTcb,
    Udp,
    Unknown(u32),
}

impl ConnState {
    /// `MIB_TCP_STATE` 数值映射（CLOSED=1, LISTEN=2, ... ESTAB=5, ...）。
    pub fn from_tcp_code(code: u32) -> Self {
        match code {
            1 => Self::Closed,
            2 => Self::Listen,
            3 => Self::SynSent,
            4 => Self::SynReceived,
            5 => Self::Established,
            6 => Self::FinWait1,
            7 => Self::FinWait2,
            8 => Self::CloseWait,
            9 => Self::Closing,
            10 => Self::LastAck,
            11 => Self::TimeWait,
            12 => Self::DeleteTcb,
            other => Self::Unknown(other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Established => "已建立",
            Self::Listen => "监听中",
            Self::SynSent => "SYN 已发送",
            Self::SynReceived => "SYN 已接收",
            Self::TimeWait => "TIME_WAIT",
            Self::CloseWait => "CLOSE_WAIT",
            Self::FinWait1 => "FIN_WAIT_1",
            Self::FinWait2 => "FIN_WAIT_2",
            Self::LastAck => "LAST_ACK",
            Self::Closing => "CLOSING",
            Self::Closed => "已关闭",
            Self::DeleteTcb => "DELETED",
            Self::Udp => "UDP",
            Self::Unknown(_) => "未知",
        }
    }

    pub fn is_listening(self) -> bool {
        matches!(self, Self::Listen)
    }

    pub fn is_established(self) -> bool {
        matches!(self, Self::Established)
    }

    /// 排序权重：活跃连接在前，其次监听端口，其余按字母序。
    pub fn rank(self) -> u8 {
        match self {
            Self::Established => 0,
            Self::Listen => 1,
            Self::SynSent | Self::SynReceived => 2,
            Self::Udp => 3,
            _ => 4,
        }
    }
}

/// 一条 TCP / UDP 连接（或监听端口）。
#[derive(Clone, Debug)]
pub struct ConnectionEntry {
    pub protocol: Protocol,
    pub family: IpFamily,
    pub local_addr: String,
    pub local_port: u16,
    /// UDP 无远端地址，使用 `None`。
    pub remote_addr: Option<String>,
    pub remote_port: Option<u16>,
    pub state: ConnState,
    pub pid: u32,
    pub process: String,
}

impl ConnectionEntry {
    pub fn is_listening(&self) -> bool {
        self.state == ConnState::Listen
    }

    /// 用于表格展示的远端地址；监听/UDP 显示占位符。
    pub fn remote_display(&self) -> String {
        match (&self.remote_addr, self.remote_port) {
            (Some(addr), Some(port)) => format!("{addr}:{port}"),
            (Some(addr), None) => addr.clone(),
            _ => "—".to_string(),
        }
    }

    /// 过滤与搜索使用的小写文本。
    pub fn matches_query(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        self.process.to_lowercase().contains(query_lower)
            || self.local_addr.contains(query_lower)
            || self
                .remote_addr
                .as_deref()
                .map(|a| a.contains(query_lower))
                .unwrap_or(false)
            || self.local_port.to_string().contains(query_lower)
            || self.remote_port.map(|p| p.to_string()).unwrap_or_default().contains(query_lower)
            || self.pid.to_string().contains(query_lower)
            || self.protocol.label().to_lowercase().contains(query_lower)
            || self.state.label().to_lowercase().contains(query_lower)
    }
}

// ---------------------------------------------------------------------------
// 网络接口
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IfaceKind {
    Ethernet,
    Wifi,
    Loopback,
    Tunnel,
    Other,
}

impl IfaceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ethernet => "以太网",
            Self::Wifi => "无线网络",
            Self::Loopback => "回环",
            Self::Tunnel => "隧道",
            Self::Other => "其他",
        }
    }

    /// 由 NDIS `IfType` 推导接口类别。
    pub fn from_if_type(if_type: u32) -> Self {
        match if_type {
            6 => Self::Ethernet,   // IF_TYPE_ETHERNET_CSMACD
            71 => Self::Wifi,      // IF_TYPE_IEEE80211
            24 => Self::Loopback,  // IF_TYPE_SOFTWARE_LOOPBACK
            131 => Self::Tunnel,   // IF_TYPE_TUNNEL
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfaceStatus {
    Up,
    Disconnected,
    Disabled,
}

impl IfaceStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Up => "已连接",
            Self::Disconnected => "未连接",
            Self::Disabled => "已禁用",
        }
    }

    pub fn is_up(self) -> bool {
        matches!(self, Self::Up)
    }
}

/// 网络适配器及其 IP 配置。
#[derive(Clone, Debug)]
pub struct InterfaceInfo {
    pub if_index: u32,
    pub name: String,
    pub description: String,
    pub kind: IfaceKind,
    pub mac: String,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub gateways: Vec<String>,
    pub dns_servers: Vec<String>,
    pub status: IfaceStatus,
    pub link_speed_bps: u64,
    pub mtu: u32,
    pub admin_enabled: bool,
}

impl InterfaceInfo {
    pub fn is_up(&self) -> bool {
        self.status.is_up()
    }

    pub fn primary_ipv4(&self) -> &str {
        self.ipv4.first().map(String::as_str).unwrap_or("—")
    }

    pub fn primary_gateway(&self) -> Option<&str> {
        self.gateways.first().map(String::as_str)
    }
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RouteEntry {
    pub family: IpFamily,
    /// CIDR 形式，例如 `0.0.0.0/0`、`192.168.1.0/24`。
    pub destination: String,
    pub prefix_len: u8,
    pub next_hop: String,
    pub interface: String,
    pub metric: u32,
    /// `NL_ROUTE_PROTOCOL` 数值。
    pub protocol: u32,
    pub on_link: bool,
}

impl RouteEntry {
    pub fn is_default(&self) -> bool {
        self.prefix_len == 0
    }

    pub fn next_hop_display(&self) -> &str {
        if self.on_link {
            "在链路上"
        } else {
            &self.next_hop
        }
    }

    pub fn protocol_label(&self) -> &'static str {
        match self.protocol {
            2 => "本地",
            3 => "NetMgmt",
            4 => "ICMP",
            10002 => "自动静态",
            10006 | 10007 => "静态",
            _ => "系统",
        }
    }

    pub fn matches_query(&self, query_lower: &str) -> bool {
        query_lower.is_empty()
            || self.destination.to_lowercase().contains(query_lower)
            || self.next_hop_display().to_lowercase().contains(query_lower)
            || self.interface.to_lowercase().contains(query_lower)
            || self.metric.to_string().contains(query_lower)
    }
}

// ---------------------------------------------------------------------------
// 流量
// ---------------------------------------------------------------------------

/// 一个采样周期内的收发速率（bit/s）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RatePoint {
    pub down_bps: f64,
    pub up_bps: f64,
}

/// 单个接口的实时流量快照。
#[derive(Clone, Debug)]
pub struct LiveInterface {
    pub if_index: u32,
    pub name: String,
    pub description: String,
    pub kind: IfaceKind,
    pub oper_up: bool,
    pub down_bps: f64,
    pub up_bps: f64,
    /// 接口累计接收字节数（自系统启动或计数器重置以来）。
    pub rx_total: u64,
    pub tx_total: u64,
    /// 链路标称速率（bit/s）。
    pub link_speed_bps: u64,
    /// 是否为物理硬件接口；聚合图表优先只统计物理接口，避免 VPN 隧道重复计数。
    pub is_hardware: bool,
    /// 最近若干个采样点的速率历史。
    pub samples: VecDeque<RatePoint>,
}

// ---------------------------------------------------------------------------
// 诊断
// ---------------------------------------------------------------------------

/// 一次 Ping 探测的结果。
#[derive(Clone, Debug)]
pub struct PingReply {
    pub seq: u32,
    pub success: bool,
    pub address: Option<String>,
    pub rtt_ms: Option<u32>,
    /// 面向用户的说明：成功 / 请求超时 / 目标不可达 / 其他错误。
    pub note: String,
}

#[derive(Clone, Debug, Default)]
pub struct PingSummary {
    pub target: String,
    pub address: Option<String>,
    pub sent: u32,
    pub received: u32,
    pub loss_pct: f64,
    pub min_ms: Option<u32>,
    pub avg_ms: Option<u32>,
    pub max_ms: Option<u32>,
    pub elapsed_ms: u128,
}

impl PingSummary {
    /// 根据已收到的逐条回复计算汇总统计。
    pub fn from_replies(
        target: &str,
        address: Option<String>,
        replies: &[PingReply],
        elapsed_ms: u128,
    ) -> Self {
        let sent = replies.len() as u32;
        let rtts: Vec<u32> = replies.iter().filter_map(|r| r.rtt_ms).collect();
        let received = rtts.len() as u32;
        let loss_pct = if sent == 0 {
            0.0
        } else {
            (sent.saturating_sub(received) as f64 / sent as f64) * 100.0
        };
        let (min_ms, max_ms) = match (rtts.iter().min(), rtts.iter().max()) {
            (Some(min), Some(max)) => (Some(*min), Some(*max)),
            _ => (None, None),
        };
        let avg_ms = if rtts.is_empty() {
            None
        } else {
            Some((rtts.iter().map(|v| *v as u64).sum::<u64>() / rtts.len() as u64) as u32)
        };
        Self {
            target: target.to_string(),
            address,
            sent,
            received,
            loss_pct,
            min_ms,
            avg_ms,
            max_ms,
            elapsed_ms,
        }
    }
}

/// 路由追踪中的一跳（最多三次探测）。
#[derive(Clone, Debug)]
pub struct TraceHop {
    pub ttl: u8,
    /// 该跳响应的路由器地址；全部超时则为 `None`。
    pub address: Option<String>,
    pub rtt_ms: [Option<u32>; 3],
    /// 是否已到达最终目标。
    pub reached: bool,
}

impl TraceHop {
    pub fn responded(&self) -> bool {
        self.address.is_some()
    }

    pub fn best_rtt(&self) -> Option<u32> {
        self.rtt_ms.iter().filter_map(|v| *v).min()
    }
}

#[derive(Clone, Debug, Default)]
pub struct TraceSummary {
    pub target: String,
    pub address: Option<String>,
    pub reached: bool,
    pub hops: u32,
    pub elapsed_ms: u128,
}

// ---------------------------------------------------------------------------
// DNS 解析
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct DnsAnswer {
    pub record_type: String,
    pub value: String,
    pub ttl: u32,
}

/// 一次域名解析的完整报告。
#[derive(Clone, Debug)]
pub struct DnsReport {
    pub domain: String,
    /// 使用的 DNS 服务器描述（系统配置或手动指定）。
    pub server: String,
    pub elapsed_ms: u128,
    pub records: Vec<DnsAnswer>,
    /// 解析失败或没有任何记录时的说明；成功为 `None`。
    pub error: Option<String>,
}

impl DnsReport {
    pub fn is_success(&self) -> bool {
        self.error.is_none() && !self.records.is_empty()
    }
}

// ---------------------------------------------------------------------------
// 单元测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tcp_state_codes_match_windows_enum() {
        assert_eq!(ConnState::from_tcp_code(2), ConnState::Listen);
        assert_eq!(ConnState::from_tcp_code(5), ConnState::Established);
        assert_eq!(ConnState::from_tcp_code(11), ConnState::TimeWait);
        assert_eq!(ConnState::from_tcp_code(99), ConnState::Unknown(99));
    }

    #[test]
    fn ping_summary_handles_timeouts() {
        let replies = vec![
            PingReply {
                seq: 1,
                success: true,
                address: Some("1.1.1.1".into()),
                rtt_ms: Some(12),
                note: "成功".into(),
            },
            PingReply {
                seq: 2,
                success: false,
                address: None,
                rtt_ms: None,
                note: "请求超时".into(),
            },
            PingReply {
                seq: 3,
                success: true,
                address: Some("1.1.1.1".into()),
                rtt_ms: Some(24),
                note: "成功".into(),
            },
        ];
        let s = PingSummary::from_replies("one.one.one.one", Some("1.1.1.1".into()), &replies, 900);
        assert_eq!(s.sent, 3);
        assert_eq!(s.received, 2);
        assert!((s.loss_pct - 33.333).abs() < 0.01);
        assert_eq!(s.min_ms, Some(12));
        assert_eq!(s.max_ms, Some(24));
        assert_eq!(s.avg_ms, Some(18));
    }

    #[test]
    fn route_default_detection() {
        let r = RouteEntry {
            family: IpFamily::V4,
            destination: "0.0.0.0/0".into(),
            prefix_len: 0,
            next_hop: "192.168.1.1".into(),
            interface: "以太网".into(),
            metric: 25,
            protocol: 3,
            on_link: false,
        };
        assert!(r.is_default());
        assert_eq!(r.next_hop_display(), "192.168.1.1");
    }
}
