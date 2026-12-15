//! 平台层内部工具：宽字符转换、控制台输出解码、套接字地址转换。

use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6, SOCKADDR_INET,
};
use std::net::{Ipv4Addr, Ipv6Addr};

/// 把以 NUL 结尾的宽字符串指针转换为 Rust `String`。
///
/// # Safety
/// `ptr` 必须为空指针，或指向一段以 `0u16` 结尾的可读内存。
pub unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 && len < 32_768 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

/// 把固定长度的 NUL 填充 UTF-16 数组转换为 `String`。
pub fn wide_array_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// 把 Rust 字符串转换为以 NUL 结尾的 UTF-16 数组（用于 Win32 API）。
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 解码 Windows 命令行程序输出：优先 UTF-8，失败时按 GBK 解码。
///
/// 中文版 Windows 下 `ipconfig` / `netsh` 的控制台输出通常为 OEM 代码页（GBK）。
pub fn decode_console(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.trim().to_string();
    }
    let (decoded, _, _) = encoding_rs::GBK.decode(bytes);
    decoded.trim().to_string()
}

fn ipv4_from_u32(addr: u32) -> String {
    // 网络字节序在内存中的字节顺序即为 IPv4 点分顺序
    Ipv4Addr::from(addr.to_ne_bytes()).to_string()
}

/// 把 WinSock `SOCKADDR` 指针转换为 IP 字符串（不含端口）。
///
/// # Safety
/// `sa` 与 `len` 必须来自可信的 Win32 结构（如 `SOCKET_ADDRESS`），且内存可读。
pub unsafe fn sockaddr_to_ip(sa: *const SOCKADDR, len: i32) -> Option<String> {
    if sa.is_null() || len <= 0 {
        return None;
    }
    match (*sa).sa_family {
        f if f == AF_INET => {
            if (len as usize) < std::mem::size_of::<SOCKADDR_IN>() {
                return None;
            }
            let s = &*(sa as *const SOCKADDR_IN);
            Some(ipv4_from_u32(s.sin_addr.S_un.S_addr))
        }
        f if f == AF_INET6 => {
            if (len as usize) < std::mem::size_of::<SOCKADDR_IN6>() {
                return None;
            }
            let s = &*(sa as *const SOCKADDR_IN6);
            let ip = Ipv6Addr::from(s.sin6_addr.u.Byte);
            let scope = s.Anonymous.sin6_scope_id;
            if scope > 0 {
                Some(format!("{ip}%{scope}"))
            } else {
                Some(ip.to_string())
            }
        }
        _ => None,
    }
}

/// 把 `SOCKADDR_INET` 联合体转换为 IP 字符串。
///
/// # Safety
/// 调用方需保证该联合体已由 Win32 API 正确初始化。
pub unsafe fn sockaddr_inet_to_ip(s: &SOCKADDR_INET) -> Option<String> {
    if s.si_family == AF_INET {
        let v4 = s.Ipv4;
        Some(ipv4_from_u32(v4.sin_addr.S_un.S_addr))
    } else if s.si_family == AF_INET6 {
        let v6 = s.Ipv6;
        let ip = Ipv6Addr::from(v6.sin6_addr.u.Byte);
        let scope = v6.Anonymous.sin6_scope_id;
        if scope > 0 {
            Some(format!("{ip}%{scope}"))
        } else {
            Some(ip.to_string())
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_conversions() {
        let w = to_wide("网络 NetPilot");
        assert_eq!(wide_array_to_string(&w), "网络 NetPilot");
        let s = unsafe { pwstr_to_string(w.as_ptr()) };
        assert_eq!(s, "网络 NetPilot");
    }

    #[test]
    fn console_decoding_handles_utf8_and_gbk() {
        assert_eq!(decode_console(b"  ok \r\n"), "ok");
        // GBK 编码的“成功”
        assert_eq!(decode_console(&[0xB3, 0xC9, 0xB9, 0xA6]), "成功");
    }
}
