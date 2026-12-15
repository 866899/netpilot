//! 服务层：编排平台能力，提供后台监控、异步诊断和域名解析。

pub mod diagnostics;
pub mod dns_lookup;
pub mod ipv4_apply;
pub mod monitor;

pub use diagnostics::DiagEvent;
pub use ipv4_apply::{Ipv4JobDone, Ipv4JobKind};
pub use monitor::{MonitorHandle, TrafficStore};
