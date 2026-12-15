//! 域名解析服务：使用 Hickory DNS 纯 Rust 解析器并发查询常见记录类型。
//!
//! 每次查询创建独立的 Tokio 运行时与解析器，确保结果不受进程内缓存影响；
//! 支持使用系统 DNS 配置，或指定自定义 DNS 服务器（写入配置后生效）。

use crate::domain::{
    format::{normalize_host, validate_host},
    DnsAnswer, DnsReport,
};
use hickory_resolver::config::{NameServerConfigGroup, ResolverConfig, ResolverOpts};
use hickory_resolver::error::ResolveErrorKind;
use hickory_resolver::proto::rr::RecordType;
use hickory_resolver::TokioAsyncResolver;
use std::net::IpAddr;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};
use tracing::{info, warn};

const RECORD_TYPES: [RecordType; 6] = [
    RecordType::A,
    RecordType::AAAA,
    RecordType::CNAME,
    RecordType::MX,
    RecordType::NS,
    RecordType::TXT,
];

/// 启动异步解析线程；结果通过 `tx` 回传并立即请求 UI 重绘。
pub fn spawn_lookup(
    ctx: egui::Context,
    raw_domain: String,
    custom_server: String,
    tx: Sender<DnsReport>,
) {
    let _ = thread::Builder::new()
        .name("netpilot-dns".to_string())
        .spawn(move || {
            let report = lookup_blocking(&raw_domain, &custom_server);
            if let Some(err) = &report.error {
                warn!(domain = %report.domain, error = %err, "DNS 查询未获得结果");
            } else {
                info!(
                    domain = %report.domain,
                    records = report.records.len(),
                    elapsed_ms = report.elapsed_ms,
                    "DNS 查询完成"
                );
            }
            let _ = tx.send(report);
            ctx.request_repaint();
        });
}

fn failure(domain: &str, server: &str, elapsed_ms: u128, message: String) -> DnsReport {
    DnsReport {
        domain: domain.to_string(),
        server: server.to_string(),
        elapsed_ms,
        records: Vec::new(),
        error: Some(message),
    }
}

/// 同步执行一次完整查询（内部创建 Tokio 运行时）；供后台线程与集成测试复用。
pub fn lookup_blocking(raw_domain: &str, custom_server: &str) -> DnsReport {
    let start = Instant::now();
    let server_input = custom_server.trim();

    let domain = normalize_host(raw_domain);
    if let Err(msg) = validate_host(&domain) {
        return failure(raw_domain.trim(), "未使用", 0, msg);
    }

    // 构建解析器配置
    let (config, server_label) = if server_input.is_empty() {
        (ResolverConfig::default(), "系统默认 DNS".to_string())
    } else {
        match server_input.parse::<IpAddr>() {
            Ok(ip) => {
                let group = NameServerConfigGroup::from_ips_clear(&[ip], 53, true);
                (
                    ResolverConfig::from_parts(None, Vec::new(), group),
                    format!("自定义 DNS {ip}:53"),
                )
            }
            Err(_) => {
                return failure(
                    &domain,
                    "未使用",
                    start.elapsed().as_millis(),
                    format!("自定义 DNS 服务器“{server_input}”不是合法的 IP 地址"),
                );
            }
        }
    };

    let mut opts = ResolverOpts::default();
    opts.timeout = Duration::from_secs(3);
    opts.attempts = 2;

    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            return failure(
                &domain,
                &server_label,
                start.elapsed().as_millis(),
                format!("无法初始化异步运行时：{err}"),
            );
        }
    };

    runtime.block_on(async move {
        let resolver = TokioAsyncResolver::tokio(config, opts);
        let mut records: Vec<DnsAnswer> = Vec::new();
        let mut errors: Vec<String> = Vec::new();

        for rtype in RECORD_TYPES {
            match resolver.lookup(domain.as_str(), rtype).await {
                Ok(lookup) => {
                    for record in lookup.record_iter() {
                        let Some(data) = record.data() else {
                            continue;
                        };
                        let record_type = record.record_type().to_string();
                        let value = data.to_string();
                        if records
                            .iter()
                            .any(|r| r.record_type == record_type && r.value == value)
                        {
                            continue;
                        }
                        records.push(DnsAnswer {
                            record_type,
                            value,
                            ttl: record.ttl(),
                        });
                    }
                }
                Err(err) => match err.kind() {
                    ResolveErrorKind::NoRecordsFound { .. } => {
                        // 该记录类型不存在属于正常情况（例如很多域名没有 MX/TXT）
                    }
                    _ => errors.push(format!("{rtype}: {err}")),
                },
            }
        }

        // 固定展示顺序：A, AAAA, CNAME, MX, NS, TXT
        let order = |t: &str| -> u8 {
            match t {
                "A" => 0,
                "AAAA" => 1,
                "CNAME" => 2,
                "MX" => 3,
                "NS" => 4,
                "TXT" => 5,
                _ => 9,
            }
        };
        records.sort_by(|a, b| {
            order(&a.record_type)
                .cmp(&order(&b.record_type))
                .then_with(|| a.value.cmp(&b.value))
        });

        let elapsed_ms = start.elapsed().as_millis();
        let error = if records.is_empty() {
            Some(if errors.is_empty() {
                "未找到解析记录：域名可能不存在，或没有 A / AAAA / CNAME / MX / NS / TXT 记录".to_string()
            } else {
                format!("解析失败：{}", errors.join("；"))
            })
        } else {
            None
        };

        DnsReport {
            domain,
            server: server_label,
            elapsed_ms,
            records,
            error,
        }
    })
}
