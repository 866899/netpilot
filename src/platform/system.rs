//! 需要调用 Windows 系统工具的操作：接口启用/禁用、打开目录、隐藏窗口执行命令。

use crate::error::{AppError, Result};
use crate::platform::admin;
use crate::platform::util::decode_console;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output};
use tracing::{info, warn};

/// 创建进程时不弹出控制台窗口（`CREATE_NO_WINDOW`）。
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 以隐藏窗口方式执行命令并收集输出。
pub fn run_hidden(program: &str, args: &[&str]) -> Result<Output> {
    Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| AppError::Command(format!("无法启动系统命令 {program}：{e}")))
}

/// 同时包含标准输出与标准错误的可读错误摘要。
pub fn output_detail(output: &Output) -> String {
    let stdout = decode_console(&output.stdout);
    let stderr = decode_console(&output.stderr);
    let detail = match (stdout.is_empty(), stderr.is_empty()) {
        (false, false) => format!("{stdout} / {stderr}"),
        (false, true) => stdout,
        (true, false) => stderr,
        (true, true) => "系统命令未返回错误信息".to_string(),
    };
    detail.replace(['\r', '\n'], " ")
}

/// 启用或禁用指定名称的网络接口（需要管理员权限）。
///
/// 通过 `netsh interface set interface "<名称>" admin=enable|disable` 完成；
/// 参数按数组传递而不经过 shell，接口名中的空格与中文均可安全处理。
pub fn set_interface_admin(interface_name: &str, enable: bool) -> Result<()> {
    if !admin::is_elevated() {
        return Err(AppError::Permission(
            "启用或禁用网络接口需要管理员权限，请先点击“以管理员身份重启”".to_string(),
        ));
    }
    if interface_name.trim().is_empty() {
        return Err(AppError::InvalidInput("接口名称不能为空".to_string()));
    }
    let mode = if enable { "admin=enable" } else { "admin=disable" };
    let output = run_hidden(
        "netsh",
        &["interface", "set", "interface", interface_name, mode],
    )?;
    if !output.status.success() {
        let detail = output_detail(&output);
        warn!(interface = interface_name, enable, detail = %detail, "修改接口状态失败");
        return Err(AppError::Command(format!(
            "{}接口“{interface_name}”失败：{}",
            if enable { "启用" } else { "禁用" },
            detail
        )));
    }
    info!(interface = interface_name, enable, "网络接口状态已修改");
    Ok(())
}

/// 在文件资源管理器中打开指定目录。
pub fn open_folder(path: &Path) -> Result<()> {
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map_err(|e| AppError::Command(format!("无法打开目录 {}：{e}", path.display())))?;
    Ok(())
}
