//! IPv4 配置领域模型与校验规则（无 Windows API / 无 UI 依赖）。
//!
//! 支持的可配置项：
//! - IP 地址（必填）
//! - 子网掩码（必填；支持点分十进制、`/前缀长度` 或纯数字前缀）
//! - 默认网关（可选，填写时必须与 IP 同子网且为可用主机地址）
//! - DNS 服务器（可选，主 / 备两个；支持 IPv4 单播地址）
//!
//! 校验函数返回按字段归属的 [`FieldError`] 列表，UI 可逐字段原地提示；
//! 同时提供规范化后的 [`ValidatedIpv4Config`] 供 `netsh` 与档案持久化复用。

use super::models::{IfaceKind, IfaceStatus};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

/// 当前接口 IPv4 的获取方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ipv4Mode {
    /// DHCP 自动获取。
    Dhcp,
    /// 静态配置（手工指定）。
    Static,
    /// 未检测到 IPv4 配置或无法判定。
    Unknown,
}

impl Ipv4Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dhcp => "DHCP 自动获取",
            Self::Static => "静态配置",
            Self::Unknown => "未检测到 IPv4",
        }
    }
}

/// 当前生效的一条 IPv4 地址及其掩码。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ipv4AddressInfo {
    pub ip: String,
    pub mask: String,
    pub prefix_len: u8,
}

impl Ipv4AddressInfo {
    pub fn cidr(&self) -> String {
        format!("{}/{}", self.ip, self.prefix_len)
    }
}

/// 从系统读取到的单个接口 IPv4 配置（只读视图）。
#[derive(Clone, Debug)]
pub struct Ipv4InterfaceConfig {
    pub if_index: u32,
    pub name: String,
    pub description: String,
    pub kind: IfaceKind,
    pub status: IfaceStatus,
    pub mac: String,
    pub mode: Ipv4Mode,
    pub addresses: Vec<Ipv4AddressInfo>,
    pub gateways: Vec<String>,
    pub dns_servers: Vec<String>,
}

impl Ipv4InterfaceConfig {
    pub fn primary_address(&self) -> Option<&Ipv4AddressInfo> {
        self.addresses.first()
    }

    pub fn is_up(&self) -> bool {
        self.status.is_up()
    }

    pub fn is_static(&self) -> bool {
        self.mode == Ipv4Mode::Static
    }
}

// ---------------------------------------------------------------------------
// 表单校验
// ---------------------------------------------------------------------------

/// 表单字段标识，用于把错误精确归属到对应输入框。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ipv4Field {
    ProfileName,
    Ip,
    Mask,
    Gateway,
    DnsPrimary,
    DnsSecondary,
}

impl Ipv4Field {
    pub fn label(self) -> &'static str {
        match self {
            Self::ProfileName => "档案名称",
            Self::Ip => "IP 地址",
            Self::Mask => "子网掩码",
            Self::Gateway => "默认网关",
            Self::DnsPrimary => "主 DNS",
            Self::DnsSecondary => "备用 DNS",
        }
    }
}

/// 单字段校验错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldError {
    pub field: Ipv4Field,
    pub message: String,
}

impl FieldError {
    pub fn new(field: Ipv4Field, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for FieldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}：{}", self.field.label(), self.message)
    }
}

/// 通过校验并规范化后的静态 IPv4 配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedIpv4Config {
    pub ip: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub prefix_len: u8,
    pub gateway: Option<Ipv4Addr>,
    /// 最多两个，按主、备顺序。
    pub dns_servers: Vec<Ipv4Addr>,
}

impl ValidatedIpv4Config {
    pub fn mask_string(&self) -> String {
        self.mask.to_string()
    }

    pub fn gateway_string(&self) -> String {
        self.gateway.map(|g| g.to_string()).unwrap_or_default()
    }

    pub fn dns_strings(&self) -> Vec<String> {
        self.dns_servers.iter().map(|d| d.to_string()).collect()
    }

    pub fn cidr(&self) -> String {
        format!("{}/{}", self.ip, self.prefix_len)
    }

    /// 面向 Toast / 日志的一行摘要。
    pub fn summary(&self) -> String {
        let gateway = self
            .gateway
            .map(|g| g.to_string())
            .unwrap_or_else(|| "不配置".to_string());
        let dns = if self.dns_servers.is_empty() {
            "自动获取".to_string()
        } else {
            self.dns_servers
                .iter()
                .map(|d| d.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!("{} · 网关 {gateway} · DNS {dns}", self.cidr())
    }
}

/// 可在界面中编辑的草稿；全部使用字符串以原样保留用户输入，校验失败时不丢数据。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ipv4Draft {
    pub profile_name: String,
    pub ip: String,
    pub mask: String,
    pub gateway: String,
    pub dns_primary: String,
    pub dns_secondary: String,
}

impl Ipv4Draft {
    pub fn from_profile(p: &Ipv4Profile) -> Self {
        Self {
            profile_name: p.name.clone(),
            ip: p.ip.clone(),
            mask: p.subnet_mask.clone(),
            gateway: p.gateway.clone(),
            dns_primary: p.dns_servers.first().cloned().unwrap_or_default(),
            dns_secondary: p.dns_servers.get(1).cloned().unwrap_or_default(),
        }
    }

    /// 把已校验的配置回写到草稿（规范化为标准点分十进制与掩码）。
    pub fn canonicalize_with(&mut self, cfg: &ValidatedIpv4Config) {
        self.ip = cfg.ip.to_string();
        self.mask = cfg.mask.to_string();
        self.gateway = cfg.gateway_string();
        self.dns_primary = cfg.dns_servers.first().map(|d| d.to_string()).unwrap_or_default();
        self.dns_secondary = cfg.dns_servers.get(1).map(|d| d.to_string()).unwrap_or_default();
        self.profile_name = self.profile_name.trim().to_string();
    }

    pub fn is_blank(&self) -> bool {
        self.ip.trim().is_empty()
            && self.mask.trim().is_empty()
            && self.gateway.trim().is_empty()
            && self.dns_primary.trim().is_empty()
            && self.dns_secondary.trim().is_empty()
    }
}

// ---------------------------------------------------------------------------
// 档案模型（持久化格式）
// ---------------------------------------------------------------------------

/// 保存到 `ipv4_profiles.toml` 的静态 IPv4 配置档案。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Ipv4Profile {
    /// 档案名称（唯一，1–32 个字符）。
    pub name: String,
    /// 建议绑定的接口友好名称；为空表示不绑定。
    #[serde(default)]
    pub interface: String,
    pub ip: String,
    pub subnet_mask: String,
    /// 空字符串表示不配置默认网关。
    #[serde(default)]
    pub gateway: String,
    /// 主、备 DNS（最多两个，可为空）。
    #[serde(default)]
    pub dns_servers: Vec<String>,
}

impl Ipv4Profile {
    /// 由已校验的配置生成规范化的档案记录。
    pub fn from_validated(name: &str, interface: &str, cfg: &ValidatedIpv4Config) -> Self {
        Self {
            name: name.to_string(),
            interface: interface.trim().to_string(),
            ip: cfg.ip.to_string(),
            subnet_mask: cfg.mask.to_string(),
            gateway: cfg.gateway_string(),
            dns_servers: cfg.dns_strings(),
        }
    }

    /// 一行摘要，例如：`192.168.1.50/24 · 网关 192.168.1.1 · DNS 223.5.5.5, 119.29.29.29`。
    pub fn summary(&self) -> String {
        let prefix = parse_subnet_mask(&self.subnet_mask)
            .map(|(_, p)| format!("/{p}"))
            .unwrap_or_default();
        let gateway = if self.gateway.trim().is_empty() {
            "未配置".to_string()
        } else {
            self.gateway.trim().to_string()
        };
        let dns = if self.dns_servers.is_empty() {
            "自动获取".to_string()
        } else {
            self.dns_servers.join(", ")
        };
        format!(
            "{}{prefix} · 网关 {gateway} · DNS {dns}",
            self.ip.trim()
        )
    }

    pub fn dns_summary(&self) -> String {
        if self.dns_servers.is_empty() {
            "应用时将设为自动获取".to_string()
        } else {
            self.dns_servers.join(" / ")
        }
    }
}

// ---------------------------------------------------------------------------
// 纯函数解析工具
// ---------------------------------------------------------------------------

/// 把前缀长度转换为点分十进制掩码（允许 0–32，用于展示系统读取到的地址）。
pub fn prefix_to_mask(prefix: u8) -> Option<Ipv4Addr> {
    if prefix > 32 {
        return None;
    }
    let bits = if prefix == 0 {
        0u32
    } else {
        !0u32 << (32 - prefix as u32)
    };
    Some(Ipv4Addr::from(bits))
}

/// 把连续的合法掩码转换为前缀长度；非连续掩码返回 `None`。
pub fn mask_to_prefix(mask: Ipv4Addr) -> Option<u8> {
    let bits = u32::from(mask);
    let ones = bits.leading_ones();
    let expected = if ones == 0 { 0 } else { !0u32 << (32 - ones) };
    if bits == expected {
        Some(ones as u8)
    } else {
        None
    }
}

/// 子网掩码可用主机位的前缀范围：`/1`–`/30`（保证至少存在两个可用主机地址）。
pub const MIN_USER_PREFIX: u8 = 1;
pub const MAX_USER_PREFIX: u8 = 30;

/// 解析用户输入的子网掩码，支持三种等价写法：
/// - 点分十进制：`255.255.255.0`
/// - 斜杠前缀：`/24`
/// - 纯数字前缀：`24`
///
/// 返回 `(掩码, 前缀长度)`；仅接受连续且前缀在 `/1`–`/30` 的掩码。
pub fn parse_subnet_mask(input: &str) -> Result<(Ipv4Addr, u8), String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err("请输入子网掩码，例如 255.255.255.0 或 /24".to_string());
    }

    // 纯数字或 /N 形式
    let numeric = raw.strip_prefix('/').unwrap_or(raw);
    if !numeric.is_empty() && numeric.chars().all(|c| c.is_ascii_digit()) {
        let prefix: u32 = numeric
            .parse()
            .map_err(|_| "前缀长度过大，应为 1–30（例如 /24）".to_string())?;
        if !(MIN_USER_PREFIX as u32..=MAX_USER_PREFIX as u32).contains(&prefix) {
            return Err(format!(
                "前缀长度 /{prefix} 不可用：需在 /{MIN_USER_PREFIX}–/{MAX_USER_PREFIX} 之间（至少保留 2 个主机位）"
            ));
        }
        let mask = prefix_to_mask(prefix as u8).ok_or_else(|| "前缀长度非法".to_string())?;
        return Ok((mask, prefix as u8));
    }

    // 点分十进制形式
    let mask: Ipv4Addr = raw.parse().map_err(|_| {
        format!("子网掩码“{raw}”格式非法：请输入 255.255.255.0 或 /24 这样的连续掩码")
    })?;
    let prefix = mask_to_prefix(mask).ok_or_else(|| {
        format!("子网掩码“{raw}”不是连续掩码（1 必须位于高位连续出现，例如 255.255.252.0）")
    })?;
    if !(MIN_USER_PREFIX..=MAX_USER_PREFIX).contains(&prefix) {
        return Err(format!(
            "子网掩码 {mask} 对应前缀 /{prefix}，不可用于主机配置：需在 /{MIN_USER_PREFIX}–/{MAX_USER_PREFIX} 之间"
        ));
    }
    Ok((mask, prefix))
}

fn host_special_reason(ip: Ipv4Addr) -> Option<&'static str> {
    let o = ip.octets();
    if ip.is_unspecified() || o[0] == 0 {
        Some("不能使用 0.0.0.0 或 0.0.0.0/8 保留地址")
    } else if ip.is_loopback() {
        Some("不能使用回环地址（127.0.0.0/8）")
    } else if ip.is_multicast() {
        Some("不能使用组播地址（224.0.0.0/4）")
    } else if ip.is_broadcast() {
        Some("不能使用受限广播地址 255.255.255.255")
    } else if o[0] >= 240 {
        Some("不能使用保留地址（240.0.0.0/4）")
    } else if ip.is_link_local() {
        Some("不能使用链路本地地址（169.254.0.0/16）")
    } else {
        None
    }
}

fn dns_special_reason(ip: Ipv4Addr) -> Option<&'static str> {
    let o = ip.octets();
    if ip.is_unspecified() || o[0] == 0 {
        Some("不能使用 0.0.0.0 或 0.0.0.0/8 地址")
    } else if ip.is_multicast() {
        Some("不能使用组播地址（224.0.0.0/4）")
    } else if ip.is_broadcast() || o[0] >= 240 {
        Some("不能使用广播 / 保留地址（240.0.0.0/4）")
    } else {
        None
    }
}

fn parse_host_field(
    raw: &str,
    field: Ipv4Field,
    display_name: &str,
    errors: &mut Vec<FieldError>,
) -> Option<Ipv4Addr> {
    let text = raw.trim();
    let ip: Ipv4Addr = match text.parse() {
        Ok(ip) => ip,
        Err(_) => {
            errors.push(FieldError::new(
                field,
                format!("{display_name}“{text}”格式非法，应为点分十进制 IPv4 地址（例如 192.168.1.10）"),
            ));
            return None;
        }
    };
    if let Some(reason) = host_special_reason(ip) {
        errors.push(FieldError::new(field, format!("{display_name} {ip} {reason}")));
        return None;
    }
    Some(ip)
}

fn parse_dns_field(
    raw: &str,
    field: Ipv4Field,
    display_name: &str,
    errors: &mut Vec<FieldError>,
) -> Option<Ipv4Addr> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let ip: Ipv4Addr = match text.parse() {
        Ok(ip) => ip,
        Err(_) => {
            errors.push(FieldError::new(
                field,
                format!("{display_name}“{text}”格式非法，应为点分十进制 IPv4 地址（例如 223.5.5.5）"),
            ));
            return None;
        }
    };
    if let Some(reason) = dns_special_reason(ip) {
        errors.push(FieldError::new(field, format!("{display_name} {ip} {reason}")));
        return None;
    }
    Some(ip)
}

/// 校验表单中的网络参数（不含档案名称与接口）。
///
/// 规则：
/// 1. IP：合法 IPv4 单播主机地址，拒绝 0/8、127/8、169.254/16、224/4、240/4、255.255.255.255；
///    结合掩码后不能是网络地址或广播地址。
/// 2. 掩码：连续掩码，前缀 `/1`–`/30`。
/// 3. 网关（可选）：合法单播主机地址，必须与 IP 同子网，不能等于 IP、网络地址或广播地址。
/// 4. DNS（可选，主 / 备）：合法单播地址（允许 127.0.0.1 本地解析器），备用不能脱离主 DNS 单独填写，
///    主备不能相同。
///
/// 出错时一次返回全部字段错误，便于 UI 一次展示完整提示。
pub fn validate_ipv4_fields(
    ip_input: &str,
    mask_input: &str,
    gateway_input: &str,
    dns_primary_input: &str,
    dns_secondary_input: &str,
) -> Result<ValidatedIpv4Config, Vec<FieldError>> {
    let mut errors: Vec<FieldError> = Vec::new();

    // IP 地址
    let ip = parse_host_field(ip_input, Ipv4Field::Ip, "IP 地址", &mut errors);

    // 子网掩码
    let mask_parsed = match parse_subnet_mask(mask_input) {
        Ok((mask, prefix)) => Some((mask, prefix)),
        Err(msg) => {
            errors.push(FieldError::new(Ipv4Field::Mask, msg));
            None
        }
    };

    // 子网地址 / 广播地址检查（IP 与掩码均有效时）
    let mut subnet_network: Option<Ipv4Addr> = None;
    let mut subnet_broadcast: Option<Ipv4Addr> = None;
    let mut ip_is_subnet_usable = false;
    if let (Some(ip), Some((mask, prefix))) = (ip, mask_parsed) {
        let ip_u = u32::from(ip);
        let mask_u = u32::from(mask);
        let network = Ipv4Addr::from(ip_u & mask_u);
        let broadcast = Ipv4Addr::from((ip_u & mask_u) | !mask_u);
        subnet_network = Some(network);
        subnet_broadcast = Some(broadcast);
        if ip_u == u32::from(network) {
            errors.push(FieldError::new(
                Ipv4Field::Ip,
                format!(
                    "{ip} 是子网 {network}/{prefix} 的网络地址（主机位全为 0），请改用可用主机地址"
                ),
            ));
        } else if ip_u == u32::from(broadcast) {
            errors.push(FieldError::new(
                Ipv4Field::Ip,
                format!(
                    "{ip} 是子网 {network}/{prefix} 的广播地址（主机位全为 1），请改用可用主机地址"
                ),
            ));
        } else {
            ip_is_subnet_usable = true;
        }
    }

    // 默认网关（可选）
    let gateway_text = gateway_input.trim();
    let gateway = if gateway_text.is_empty() {
        None
    } else {
        let gw = parse_host_field(gateway_text, Ipv4Field::Gateway, "默认网关", &mut errors);
        if let (Some(gw), Some(ip), Some((mask, prefix)), true) =
            (gw, ip, mask_parsed, ip_is_subnet_usable)
        {
            let mask_u = u32::from(mask);
            let gw_u = u32::from(gw);
            let network = subnet_network.unwrap_or(ip);
            let broadcast = subnet_broadcast.unwrap_or(ip);
            if gw_u & mask_u != u32::from(ip) & mask_u {
                errors.push(FieldError::new(
                    Ipv4Field::Gateway,
                    format!("默认网关 {gw} 不在 {network}/{prefix} 子网内，请填写同子网网关或留空"),
                ));
            } else if gw == ip {
                errors.push(FieldError::new(
                    Ipv4Field::Gateway,
                    "默认网关不能与 IP 地址相同，请填写路由器 / 网关设备的地址",
                ));
            } else if gw == network || gw == broadcast {
                let which = if gw == network { "网络地址" } else { "广播地址" };
                errors.push(FieldError::new(
                    Ipv4Field::Gateway,
                    format!("默认网关不能使用子网的{which} {gw}，请改用可用主机地址"),
                ));
            }
        }
        gw
    };

    // DNS 服务器（可选，主 / 备）
    let primary_text = dns_primary_input.trim();
    let secondary_text = dns_secondary_input.trim();
    if primary_text.is_empty() && !secondary_text.is_empty() {
        errors.push(FieldError::new(
            Ipv4Field::DnsSecondary,
            "填写备用 DNS 前请先填写主 DNS 服务器，或将备用 DNS 留空",
        ));
    }
    let dns_primary = parse_dns_field(primary_text, Ipv4Field::DnsPrimary, "主 DNS", &mut errors);
    let dns_secondary =
        parse_dns_field(secondary_text, Ipv4Field::DnsSecondary, "备用 DNS", &mut errors);
    if let (Some(a), Some(b)) = (dns_primary, dns_secondary) {
        if a == b {
            errors.push(FieldError::new(
                Ipv4Field::DnsSecondary,
                format!("主 DNS 与备用 DNS 不能相同（均为 {a}）"),
            ));
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let (mask, prefix_len) = mask_parsed.expect("mask parsed when no errors");
    let ip = ip.expect("ip parsed when no errors");
    let mut dns_servers = Vec::new();
    if let Some(a) = dns_primary {
        dns_servers.push(a);
    }
    if let Some(b) = dns_secondary {
        dns_servers.push(b);
    }

    Ok(ValidatedIpv4Config {
        ip,
        mask,
        prefix_len,
        gateway,
        dns_servers,
    })
}

/// 校验档案名称：去除首尾空白后 1–32 个字符，不含控制字符与文件系统保留分隔符。
pub fn validate_profile_name(input: &str) -> Result<String, FieldError> {
    let name = input.trim();
    if name.is_empty() {
        return Err(FieldError::new(
            Ipv4Field::ProfileName,
            "请输入档案名称（1–32 个字符），用于在本机保存与区分多套配置",
        ));
    }
    let count = name.chars().count();
    if count > 32 {
        return Err(FieldError::new(
            Ipv4Field::ProfileName,
            format!("档案名称过长（当前 {count} 个字符，最多 32 个）"),
        ));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(FieldError::new(
            Ipv4Field::ProfileName,
            "档案名称不能包含换行、制表符等控制字符",
        ));
    }
    if name.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return Err(FieldError::new(
            Ipv4Field::ProfileName,
            "档案名称不能包含 / \\ : * ? \" < > | 等特殊字符",
        ));
    }
    Ok(name.to_string())
}

/// 校验并规范化一条档案（加载 / 保存时共用）。
///
/// 返回规范化后的档案与对应的校验配置；错误列表可能同时包含名称与网络字段问题。
pub fn validate_profile(
    profile: &Ipv4Profile,
) -> Result<(Ipv4Profile, ValidatedIpv4Config), Vec<FieldError>> {
    let mut errors = Vec::new();
    let name = match validate_profile_name(&profile.name) {
        Ok(n) => n,
        Err(e) => {
            errors.push(e);
            profile.name.trim().to_string()
        }
    };
    let dns_primary = profile.dns_servers.first().cloned().unwrap_or_default();
    let dns_secondary = profile.dns_servers.get(1).cloned().unwrap_or_default();
    if profile.dns_servers.len() > 2 {
        errors.push(FieldError::new(
            Ipv4Field::DnsSecondary,
            format!(
                "DNS 服务器最多支持 2 个（当前 {} 个）",
                profile.dns_servers.len()
            ),
        ));
    }
    match validate_ipv4_fields(
        &profile.ip,
        &profile.subnet_mask,
        &profile.gateway,
        &dns_primary,
        &dns_secondary,
    ) {
        Ok(cfg) => {
            if !errors.is_empty() {
                return Err(errors);
            }
            let normalized = Ipv4Profile::from_validated(&name, &profile.interface, &cfg);
            Ok((normalized, cfg))
        }
        Err(mut net_errors) => {
            errors.append(&mut net_errors);
            Err(errors)
        }
    }
}

/// 把字段错误列表拼成一行摘要（用于 Toast 或日志）。
pub fn summarize_errors(errors: &[FieldError]) -> String {
    errors
        .iter()
        .map(|e| format!("{}：{}", e.field.label(), e.message))
        .collect::<Vec<_>>()
        .join("；")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(ip: &str, mask: &str, gw: &str, dns1: &str, dns2: &str) -> ValidatedIpv4Config {
        validate_ipv4_fields(ip, mask, gw, dns1, dns2).expect("配置应通过校验")
    }

    fn err_fields(ip: &str, mask: &str, gw: &str, dns1: &str, dns2: &str) -> Vec<Ipv4Field> {
        validate_ipv4_fields(ip, mask, gw, dns1, dns2)
            .expect_err("配置应校验失败")
            .into_iter()
            .map(|e| e.field)
            .collect()
    }

    #[test]
    fn valid_static_config_is_canonicalized() {
        let cfg = ok(
            " 192.168.8.50 ",
            "/21",
            "192.168.8.1",
            "223.5.5.5",
            "119.29.29.29",
        );
        assert_eq!(cfg.ip.to_string(), "192.168.8.50");
        assert_eq!(cfg.mask.to_string(), "255.255.248.0");
        assert_eq!(cfg.prefix_len, 21);
        assert_eq!(cfg.gateway.unwrap().to_string(), "192.168.8.1");
        assert_eq!(cfg.dns_servers.len(), 2);
        assert_eq!(cfg.cidr(), "192.168.8.50/21");
        assert!(cfg.summary().contains("网关 192.168.8.1"));
    }

    #[test]
    fn mask_accepts_decimal_slash_and_plain_prefix() {
        let expected = Ipv4Addr::new(255, 255, 255, 0);
        assert_eq!(parse_subnet_mask("255.255.255.0").unwrap(), (expected, 24));
        assert_eq!(parse_subnet_mask("/24").unwrap(), (expected, 24));
        assert_eq!(parse_subnet_mask("24").unwrap(), (expected, 24));
        assert_eq!(
            parse_subnet_mask("255.255.252.0").unwrap(),
            (Ipv4Addr::new(255, 255, 252, 0), 22)
        );
    }

    #[test]
    fn mask_rejects_non_contiguous_and_extreme_prefixes() {
        for bad in ["255.0.255.0", "255.255.255.1", "0.0.0.0", "/0", "0", "/31", "31", "/32", "32", "abc", ""] {
            assert!(parse_subnet_mask(bad).is_err(), "应拒绝掩码 {bad:?}");
        }
        let err = parse_subnet_mask("/31").unwrap_err();
        assert!(err.contains("前缀长度"));
    }

    #[test]
    fn ip_field_rejects_malformed_and_special_addresses() {
        for bad in [
            "999.1.1.1",
            "192.168.1",
            "192.168.1.1.1",
            "192.168.01.10",
            "0.0.0.0",
            "127.0.0.1",
            "224.0.0.1",
            "239.1.2.3",
            "240.0.0.1",
            "255.255.255.255",
            "169.254.10.20",
            "",
        ] {
            let fields = err_fields(bad, "255.255.255.0", "", "", "");
            assert!(fields.contains(&Ipv4Field::Ip), "IP {bad:?} 应在 IP 字段报错: {fields:?}");
        }
    }

    #[test]
    fn ip_field_rejects_network_and_broadcast_addresses() {
        let fields = err_fields("192.168.1.0", "255.255.255.0", "", "", "");
        assert_eq!(fields, vec![Ipv4Field::Ip]);
        let message = validate_ipv4_fields("192.168.1.0", "/24", "", "", "")
            .unwrap_err()
            .remove(0)
            .message;
        assert!(message.contains("网络地址"));

        let message = validate_ipv4_fields("192.168.1.255", "/24", "", "", "")
            .unwrap_err()
            .remove(0)
            .message;
        assert!(message.contains("广播地址"));

        // /30 子网：.1 与 .2 可用，.3 为广播
        assert!(validate_ipv4_fields("10.0.0.1", "/30", "", "", "").is_ok());
        assert!(validate_ipv4_fields("10.0.0.3", "/30", "", "", "").is_err());
    }

    #[test]
    fn gateway_is_optional_but_must_be_on_same_subnet() {
        let cfg = ok("192.168.8.50", "255.255.248.0", "", "", "");
        assert!(cfg.gateway.is_none());
        assert!(cfg.dns_servers.is_empty());

        let fields = err_fields("192.168.8.50", "/21", "192.168.16.1", "", "");
        assert_eq!(fields, vec![Ipv4Field::Gateway]);
        let msg = validate_ipv4_fields("192.168.8.50", "/21", "192.168.16.1", "", "")
            .unwrap_err()
            .remove(0)
            .message;
        assert!(msg.contains("不在 192.168.8.0/21 子网内"));

        let fields = err_fields("192.168.8.50", "/21", "192.168.8.50", "", "");
        assert_eq!(fields, vec![Ipv4Field::Gateway]);

        // 网关为网络地址 / 广播地址
        let fields = err_fields("192.168.8.50", "/21", "192.168.8.0", "", "");
        assert_eq!(fields, vec![Ipv4Field::Gateway]);
        let fields = err_fields("192.168.8.50", "/21", "192.168.15.255", "", "");
        assert_eq!(fields, vec![Ipv4Field::Gateway]);

        // 网关本身格式非法
        let fields = err_fields("192.168.8.50", "/21", "192.168.8.999", "", "");
        assert_eq!(fields, vec![Ipv4Field::Gateway]);
    }

    #[test]
    fn dns_rules_primary_optional_secondary_requires_primary_unique() {
        let cfg = ok("10.0.0.10", "255.255.255.0", "10.0.0.1", "1.1.1.1", "");
        assert_eq!(cfg.dns_servers, vec![Ipv4Addr::new(1, 1, 1, 1)]);

        // 只有备用，没有主 DNS
        let fields = err_fields("10.0.0.10", "/24", "", "", "8.8.8.8");
        assert_eq!(fields, vec![Ipv4Field::DnsSecondary]);

        // 主备相同
        let fields = err_fields("10.0.0.10", "/24", "", "1.1.1.1", "1.1.1.1");
        assert_eq!(fields, vec![Ipv4Field::DnsSecondary]);

        // 非法 DNS
        let fields = err_fields("10.0.0.10", "/24", "", "dns.example.com", "8.8.8.8");
        assert_eq!(fields, vec![Ipv4Field::DnsPrimary]);

        // 0.0.0.0 / 组播 / 广播不允许作为 DNS
        for bad in ["0.0.0.0", "224.0.0.251", "255.255.255.255"] {
            let fields = err_fields("10.0.0.10", "/24", "", bad, "");
            assert_eq!(fields, vec![Ipv4Field::DnsPrimary], "DNS {bad} 应被拒绝");
        }
        // 本地解析器回环地址允许作为 DNS
        let cfg = ok("10.0.0.10", "/24", "", "127.0.0.1", "");
        assert_eq!(cfg.dns_servers, vec![Ipv4Addr::LOCALHOST]);
    }

    #[test]
    fn validation_reports_multiple_errors_at_once() {
        let errs = validate_ipv4_fields("300.1.1.1", "255.0.255.0", "bad", "x", "1.1.1.1")
            .unwrap_err();
        let fields: Vec<Ipv4Field> = errs.iter().map(|e| e.field).collect();
        assert!(fields.contains(&Ipv4Field::Ip));
        assert!(fields.contains(&Ipv4Field::Mask));
        assert!(fields.contains(&Ipv4Field::Gateway));
        assert!(fields.contains(&Ipv4Field::DnsPrimary));
        // 摘要文本可读
        let text = summarize_errors(&errs);
        assert!(text.contains("IP 地址"));
    }

    #[test]
    fn profile_name_rules() {
        assert_eq!(validate_profile_name(" 办公室静态 ").unwrap(), "办公室静态");
        assert!(validate_profile_name("").is_err());
        assert!(validate_profile_name("   ").is_err());
        assert!(validate_profile_name(&"长".repeat(33)).is_err());
        assert!(validate_profile_name("a/b").is_err());
        assert!(validate_profile_name("a\nb").is_err());
        assert!(validate_profile_name(&"配".repeat(16)).is_ok());
    }

    #[test]
    fn profile_roundtrip_and_normalization() {
        let raw = Ipv4Profile {
            name: " 办公室 ".into(),
            interface: " WLAN ".into(),
            ip: "192.168.8.50".into(),
            subnet_mask: "/21".into(),
            gateway: "192.168.8.1".into(),
            dns_servers: vec!["223.5.5.5".into(), "119.29.29.29".into()],
        };
        let (normalized, cfg) = validate_profile(&raw).unwrap();
        assert_eq!(normalized.name, "办公室");
        assert_eq!(normalized.interface, "WLAN");
        assert_eq!(normalized.subnet_mask, "255.255.248.0");
        assert_eq!(cfg.prefix_len, 21);
        assert_eq!(
            normalized.summary(),
            "192.168.8.50/21 · 网关 192.168.8.1 · DNS 223.5.5.5, 119.29.29.29"
        );

        // 超过两个 DNS 应被拒绝
        let too_many = Ipv4Profile {
            dns_servers: vec!["1.1.1.1".into(), "8.8.8.8".into(), "9.9.9.9".into()],
            ..raw
        };
        let errs = validate_profile(&too_many).unwrap_err();
        assert!(errs.iter().any(|e| e.field == Ipv4Field::DnsSecondary));
    }

    #[test]
    fn draft_conversion_preserves_fields() {
        let mut draft = Ipv4Draft {
            profile_name: " 家庭 ".into(),
            ip: " 192.168.1.20 ".into(),
            mask: "24".into(),
            gateway: "192.168.1.1".into(),
            dns_primary: "1.1.1.1".into(),
            dns_secondary: "".into(),
        };
        let cfg = validate_ipv4_fields(
            &draft.ip,
            &draft.mask,
            &draft.gateway,
            &draft.dns_primary,
            &draft.dns_secondary,
        )
        .unwrap();
        draft.canonicalize_with(&cfg);
        assert_eq!(draft.profile_name, "家庭");
        assert_eq!(draft.ip, "192.168.1.20");
        assert_eq!(draft.mask, "255.255.255.0");
        assert_eq!(draft.dns_primary, "1.1.1.1");
        assert_eq!(draft.dns_secondary, "");
    }
}
