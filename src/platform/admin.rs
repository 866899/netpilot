//! 权限检测与提权重启。

use crate::error::{Result, AppError};
use crate::platform::util::to_wide;
use tracing::{info, warn};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// 当前进程是否以管理员（高完整性级别）身份运行。
pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// 通过 UAC 以管理员身份重新启动当前可执行文件；成功后调用方应退出当前实例。
pub fn relaunch_elevated() -> Result<()> {
    let exe = std::env::current_exe()
        .map_err(|e| AppError::Command(format!("无法获取当前程序路径：{e}")))?;
    let exe_w = to_wide(&exe.to_string_lossy());
    let verb_w = to_wide("runas");
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(exe_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW 返回值大于 32 表示成功
    if (result.0 as isize) > 32 {
        info!("已请求以管理员身份重新启动");
        Ok(())
    } else {
        let code = result.0 as usize as u32;
        warn!(code, "UAC 提权被取消或失败");
        Err(AppError::Command(
            "未能以管理员身份启动：UAC 请求被取消，或系统拒绝提权".to_string(),
        ))
    }
}
