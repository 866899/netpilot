//! 平台层：封装 Windows 原生 API 与系统工具，向上只暴露领域模型和统一错误。
//!
//! 每个子模块只负责一类系统能力，便于替换、测试与定位问题。

pub mod admin;
pub mod connections;
pub mod diagnostics;
pub mod dns;
pub mod interfaces;
pub mod ipv4;
pub mod routes;
pub mod system;
pub mod traffic;
pub mod util;
