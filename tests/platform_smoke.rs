//! 平台层集成冒烟测试：直接调用 Windows API 验证数据采集是否可用。

use netpilot::domain::{ConnState, Protocol};
use netpilot::platform::{connections, diagnostics, dns, interfaces, routes, traffic};
use netpilot::services::dns_lookup;
use std::net::Ipv4Addr;

#[test]
fn connections_snapshot_contains_entries() {
    let list = connections::snapshot().expect("GetExtendedTcpTable/UdpTable 应可用");
    assert!(!list.is_empty(), "系统中至少应有监听端口或连接");
    assert!(list.iter().all(|c| !c.process.is_empty()), "每条连接都应解析出进程名占位");
    let tcp_listen = list
        .iter()
        .filter(|c| c.protocol == Protocol::Tcp && c.state == ConnState::Listen)
        .count();
    println!(
        "connections={} tcp_listen={} established={} udp={}",
        list.len(),
        tcp_listen,
        list.iter().filter(|c| c.state == ConnState::Established).count(),
        list.iter().filter(|c| c.protocol == Protocol::Udp).count()
    );
}

#[test]
fn interfaces_snapshot_has_adapters() {
    let list = interfaces::snapshot().expect("GetAdaptersAddresses 应可用");
    assert!(!list.is_empty());
    assert!(list.iter().any(|i| i.is_up()), "至少应有一个已连接接口");
    let up = list.iter().find(|i| i.is_up()).unwrap();
    println!(
        "interfaces={} first_up={} ipv4={:?} gw={:?} dns={:?}",
        list.len(),
        up.name,
        up.ipv4,
        up.gateways,
        up.dns_servers
    );
}

#[test]
fn routes_snapshot_contains_default_route() {
    let list = routes::snapshot().expect("GetIpForwardTable2 应可用");
    assert!(!list.is_empty());
    assert!(list.iter().any(|r| r.is_default()), "应至少有一条默认路由");
    println!("routes={} defaults={}", list.len(), list.iter().filter(|r| r.is_default()).count());
}

#[test]
fn traffic_snapshot_works() {
    let rows = traffic::snapshot().expect("GetIfTable2 应可用");
    assert!(!rows.is_empty());
    println!("traffic_rows={} first={}", rows.len(), rows[0].alias);
}

#[test]
fn ping_loopback_succeeds() {
    let (_, ip) = diagnostics::resolve_ipv4("127.0.0.1").unwrap();
    let handle = diagnostics::IcmpHandle::open().unwrap();
    let out = unsafe { diagnostics::icmp_echo(handle.raw(), Ipv4Addr::from(ip), 64, 1000) };
    assert_eq!(out.kind, diagnostics::EchoKind::Reply);
    assert!(out.rtt_ms.is_some());
    assert_eq!(out.address.as_deref(), Some("127.0.0.1"));
}

#[test]
fn flush_dns_cache_works() {
    let output = dns::flush_cache().expect("ipconfig /flushdns 应成功");
    assert!(!output.is_empty());
    println!("flush_output={}", output.replace('\n', " | "));
}

#[test]
fn dns_validation_reports_error_without_network() {
    let report = dns_lookup::lookup_blocking("   ", "");
    assert!(report.error.is_some());
    assert!(report.records.is_empty());
}

#[test]
#[ignore = "依赖外网 DNS，仅用于人工验证"]
fn dns_lookup_example_com() {
    let report = dns_lookup::lookup_blocking("https://www.example.com/path", "");
    println!("server={} elapsed={}ms records={:?}", report.server, report.elapsed_ms, report.records);
    assert!(report.is_success(), "查询失败: {:?}", report.error);
    assert!(report.records.iter().any(|r| r.record_type == "A" || r.record_type == "AAAA"));
}

#[test]
#[ignore = "依赖外网 DNS，仅用于人工验证"]
fn dns_lookup_custom_server() {
    let report = dns_lookup::lookup_blocking("one.one.one.one", "1.1.1.1");
    println!("server={} elapsed={}ms records={:?}", report.server, report.elapsed_ms, report.records);
    assert!(report.is_success(), "查询失败: {:?}", report.error);
}

#[test]
fn ipv4_config_snapshot_reads_current_adapter_settings() {
    let list = netpilot::platform::ipv4::snapshot().expect("IPv4 配置读取应可用");
    assert!(!list.is_empty(), "应至少返回一个网络接口");
    assert!(list.iter().any(|i| i.is_up()), "应至少有一个已连接接口");
    for iface in &list {
        for addr in &iface.addresses {
            assert!(addr.ip.parse::<std::net::Ipv4Addr>().is_ok());
            assert!(addr.mask.parse::<std::net::Ipv4Addr>().is_ok());
            assert!(addr.prefix_len <= 32);
            assert_eq!(addr.cidr(), format!("{}/{}", addr.ip, addr.prefix_len));
        }
    }
    let up = list.iter().find(|i| i.is_up()).unwrap();
    println!(
        "ipv4_interfaces={} first_up={} mode={:?} addrs={:?} gateways={:?} dns={:?}",
        list.len(),
        up.name,
        up.mode,
        up.addresses,
        up.gateways,
        up.dns_servers
    );
    for iface in &list {
        println!(
            "  - {} mode={:?} up={} ipv4={:?}",
            iface.name, iface.mode, iface.is_up(), iface.addresses
        );
    }
}

#[test]
fn ipv4_apply_requires_admin_in_standard_session() {
    // 当前测试环境为标准权限：写操作必须在调用 netsh 前被权限检查拦截，不会修改系统配置
    if netpilot::platform::admin::is_elevated() {
        return;
    }
    let cfg = netpilot::domain::validate_ipv4_fields(
        "192.168.8.50",
        "255.255.248.0",
        "192.168.8.1",
        "223.5.5.5",
        "",
    )
    .unwrap();
    let err = netpilot::platform::ipv4::apply_static("WLAN", &cfg).unwrap_err();
    assert!(matches!(err, netpilot::error::AppError::Permission(_)));
    let err = netpilot::platform::ipv4::reset_to_dhcp("WLAN").unwrap_err();
    assert!(matches!(err, netpilot::error::AppError::Permission(_)));
}
