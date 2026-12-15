//! DNS 缓存刷新：调用系统 `ipconfig /flushdns` 并返回解码后的提示信息。
//!
//! 注：`DnsFlushResolverCache` 未在 `windows` crate 中导出，使用系统自带命令可保持
//! 与 Windows DNS Client 服务完全一致的刷新行为。

use crate::error::{AppError, Result};
use crate::platform::system::run_hidden;
use crate::platform::util::decode_console;
use tracing::info;

/// 刷新 Windows DNS 解析缓存。
pub fn flush_cache() -> Result<String> {
    let output = run_hidden("ipconfig", &["/flushdns"])?;
    let stdout = decode_console(&output.stdout);
    let stderr = decode_console(&output.stderr);
    if !output.status.success() {
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(AppError::Command(format!(
            "刷新 DNS 缓存失败（ipconfig 退出码 {:?}）：{}",
            output.status.code(),
            detail
        )));
    }
    info!(output = %stdout.replace('\n', " | "), "DNS 解析缓存已刷新");
    Ok(stdout)
}
