//! Cấu hình ngữ cảnh phiên kết nối (`apiType`, `apiVersion`, User-Agent và định danh thiết bị).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const DEFAULT_API_TYPE: i32 = 30;
pub const DEFAULT_API_VERSION: i32 = 685;
pub const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:133.0) Gecko/20100101 Firefox/133.0";
pub const DEFAULT_LANGUAGE: &str = "vi";
pub const COMPUTER_NAME: &str = "Web";
/// Phiên bản giao thức desktop (`ver = 690`, `type = 23`).
pub const PC_API_TYPE: i32 = 23;
pub const PC_API_VERSION: i32 = 690;
/// Chuỗi User-Agent chuẩn cho phiên desktop (dùng đồng nhất khi sinh định danh `imei`).
pub const PC_USER_AGENT: &str = "ZaloPC-linux-23v690";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Context {
    pub api_type: i32,
    pub api_version: i32,
    pub imei: Option<String>,
    pub user_agent: Option<String>,
    pub language: String,
    pub cookie: Option<String>,
    pub secret_key: Option<String>,
    pub uid: Option<String>,
    /// `wss://` endpoint from getLoginInfo
    pub zpw_ws: Option<String>,
    pub zpw_service_map_v3: Option<HashMap<String, Vec<String>>>,
    /// `Date.now()` (ms) used as zcid firstLaunchTime — client PC dùng ms.
    pub first_launch_ms: Option<i64>,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            api_type: DEFAULT_API_TYPE,
            api_version: DEFAULT_API_VERSION,
            imei: None,
            user_agent: None,
            language: DEFAULT_LANGUAGE.to_string(),
            cookie: None,
            secret_key: None,
            uid: None,
            zpw_ws: None,
            zpw_service_map_v3: None,
            first_launch_ms: None,
        }
    }
}

pub fn create_context(api_type: Option<i32>, api_version: Option<i32>) -> Context {
    Context {
        api_type: api_type.unwrap_or(DEFAULT_API_TYPE),
        api_version: api_version.unwrap_or(DEFAULT_API_VERSION),
        ..Default::default()
    }
}

fn resolve_device_name<'a>(candidates: &[Option<&'a str>]) -> String {
    for candidate in candidates.iter().flatten() {
        let trimmed = candidate.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if cfg!(target_os = "windows") {
        "Zalo Windows".to_string()
    } else if cfg!(target_os = "macos") {
        "Zalo macOS".to_string()
    } else {
        "Zalo Desktop".to_string()
    }
}

/// Lấy tên máy tính đa nền tảng (`COMPUTERNAME` trên Windows, `/etc/hostname` trên Linux, `HOSTNAME` trên macOS).
pub fn device_name() -> String {
    let env_computer = std::env::var("COMPUTERNAME").ok();
    let etc_host = std::fs::read_to_string("/etc/hostname").ok();
    let env_host = std::env::var("HOSTNAME").ok();
    let env_username = std::env::var("USERNAME").ok();
    let env_user = std::env::var("USER").ok();
    resolve_device_name(&[
        env_computer.as_deref(),
        etc_host.as_deref(),
        env_host.as_deref(),
        env_username.as_deref(),
        env_user.as_deref(),
    ])
}

/// Ngữ cảnh kết nối desktop (`type = 23`, `ver = 690`); `computer_name` lấy theo hostname máy.
pub fn create_pc_context(computer_name: Option<&str>) -> Context {
    let _ = computer_name;
    Context {
        api_type: PC_API_TYPE,
        api_version: PC_API_VERSION,
        ..Default::default()
    }
}

impl Context {
    pub fn is_session(&self) -> bool {
        self.secret_key.as_ref().map(|k| !k.is_empty()).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_device_name_prefers_first_non_empty_trimmed_candidate() {
        let got = resolve_device_name(&[Some("   "), Some("  DESKTOP-WIN11 \n"), Some("fallback")]);
        assert_eq!(got, "DESKTOP-WIN11");
    }

    #[test]
    fn resolve_device_name_falls_back_by_os_when_all_missing() {
        let got = resolve_device_name(&[None, Some(""), Some(" \t\n ")]);
        let expected = if cfg!(target_os = "windows") {
            "Zalo Windows"
        } else if cfg!(target_os = "macos") {
            "Zalo macOS"
        } else {
            "Zalo Desktop"
        };
        assert_eq!(got, expected);
    }
}
