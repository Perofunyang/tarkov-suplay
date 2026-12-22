use reqwest::Client;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;
use tauri::AppHandle;

const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/Perofunyang/tarkov-suplay/releases/latest";
const FALLBACK_RELEASE_URL: &str =
    "https://github.com/Perofunyang/tarkov-suplay/releases/latest";

const ALLOWED_HOSTS: &[&str] = &[
    "escapefromtarkov.fandom.com",
    "github.com",
    "tarkov.dev",
    "players.tarkov.dev",
];

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfoDto {
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub release_name: String,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let core = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

fn is_allowed_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if rest.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    ALLOWED_HOSTS.contains(&host.as_str())
}

#[cfg(target_os = "windows")]
fn open_url_os(url: &str) -> Result<(), String> {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let op: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = OsStr::new(url).encode_wide().chain(Some(0)).collect();
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if code <= 32 {
        return Err(format!("브라우저 열기 실패 (code {code})"));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn open_url_os(_url: &str) -> Result<(), String> {
    Err("현재 OS에서는 외부 링크 열기를 지원하지 않습니다.".to_string())
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !is_allowed_https_url(trimmed) {
        return Err("허용되지 않은 URL입니다.".to_string());
    }
    open_url_os(trimmed)
}

#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> Option<UpdateInfoDto> {
    let current = app.package_info().version.to_string();
    let client = Client::builder()
        .user_agent(format!("tarkov-suplay/{current}"))
        .timeout(Duration::from_secs(6))
        .build()
        .ok()?;

    let resp = client.get(LATEST_RELEASE_API).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    let val: Value = serde_json::from_str(&text).ok()?;
    let tag = val.get("tag_name").and_then(|v| v.as_str())?.trim();
    if !is_newer_version(&current, tag) {
        return None;
    }

    let release_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|u| u.starts_with("https://github.com/Perofunyang/tarkov-suplay/"))
        .unwrap_or(FALLBACK_RELEASE_URL)
        .to_string();
    let release_name = val
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(tag)
        .to_string();

    Some(UpdateInfoDto {
        current_version: current,
        latest_version: tag.trim_start_matches(['v', 'V']).to_string(),
        release_url,
        release_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_tags() {
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(is_newer_version("0.9.0", "1.0.0"));
        assert!(is_newer_version("1.0.0", "1.2"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("1.0.0", "v0.9.9"));
        assert!(!is_newer_version("1.0.0", "v1.0.0-beta.1"));
    }

    #[test]
    fn validates_allowed_https_hosts() {
        assert!(is_allowed_https_url(
            "https://escapefromtarkov.fandom.com/wiki/Bad_Rep_Evidence"
        ));
        assert!(is_allowed_https_url(
            "https://github.com/Perofunyang/tarkov-suplay/releases/latest"
        ));
        assert!(!is_allowed_https_url("http://github.com/a/b"));
        assert!(!is_allowed_https_url("https://evil.example/wiki"));
    }
}