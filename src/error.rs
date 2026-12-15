//! 统一错误类型。
//!
//! 平台层把 Windows 错误码、命令行退出状态等底层失败统一转换为 [`AppError`]，
//! 服务层与 UI 层只依赖这一套错误语义，避免错误信息散落在各处。

use std::fmt;

/// 应用统一错误。
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Windows API 调用返回非成功状态。
    #[error("Windows API {api} 调用失败（错误码 {code}）：{message}")]
    Windows {
        api: &'static str,
        code: u32,
        message: String,
    },

    /// 外部网络命令（如 ipconfig / netsh）失败。
    #[error("{0}")]
    Command(String),

    /// 用户输入不合法。
    #[error("输入无效：{0}")]
    InvalidInput(String),

    /// 当前进程权限不足。
    #[error("权限不足：{0}")]
    Permission(String),

    /// 主机名解析失败。
    #[error("无法解析主机“{host}”：{reason}")]
    Resolve { host: String, reason: String },

    /// IPv4 配置档案读写失败。
    #[error("IPv4 配置档案错误：{0}")]
    Profile(String),

    /// 文件系统错误。
    #[error("文件操作失败：{0}")]
    Io(#[from] std::io::Error),

    /// 配置文件反序列化失败。
    #[error("配置解析失败：{0}")]
    ConfigParse(#[from] toml::de::Error),

    /// 配置文件序列化失败。
    #[error("配置序列化失败：{0}")]
    ConfigSerialize(#[from] toml::ser::Error),
}

impl AppError {
    /// 面向用户的简短描述（用于状态条、Toast）。
    pub fn user_message(&self) -> String {
        self.to_string()
    }
}

/// 由 Windows 错误码构造 [`AppError::Windows`]，并附带系统错误描述。
pub fn win_error(api: &'static str, code: u32) -> AppError {
    let message = std::io::Error::from_raw_os_error(code as i32).to_string();
    AppError::Windows {
        api,
        code,
        message,
    }
}

/// 便携式 Result 别名。
pub type Result<T> = std::result::Result<T, AppError>;

/// 把任意 Display 错误包装为命令行错误。
pub fn command_error(context: impl fmt::Display, detail: impl fmt::Display) -> AppError {
    AppError::Command(format!("{context}：{detail}"))
}
