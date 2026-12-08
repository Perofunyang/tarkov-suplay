use crate::maps::normalize_map_code;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager, State};

#[cfg(target_os = "windows")]
use std::os::windows::fs::OpenOptionsExt;

#[derive(Serialize, Deserialize, Default)]
struct AppSettings {
    logs_dir: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RaidMapDetectedPayload {
    pub map_id: String,
    pub source: String,
}

pub struct LogWatcherState {
    pub logs_dir: Arc<Mutex<Option<PathBuf>>>,
}

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("settings.json"))
}

fn load_saved_logs_dir(app: &AppHandle) -> Option<PathBuf> {
    let path = settings_path(app)?;
    let text = fs::read_to_string(path).ok()?;
    let settings: AppSettings = serde_json::from_str(&text).ok()?;
    settings.logs_dir.map(PathBuf::from).filter(|p| p.exists())
}

fn save_logs_dir(app: &AppHandle, dir: &Path) {
    if let Some(path) = settings_path(app) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let settings = AppSettings {
            logs_dir: Some(dir.to_string_lossy().to_string()),
        };
        if let Ok(json) = serde_json::to_string_pretty(&settings) {
            let _ = fs::write(path, json);
        }
    }
}

/// 흔한 BSG 런처 / Steam 설치 경로에서 Logs 폴더 자동 탐색
fn auto_detect_logs_dir() -> Option<PathBuf> {
    let candidates = [
        r"C:\Battlestate Games\Escape from Tarkov\Logs",
        r"C:\Battlestate Games\EFT\Logs",
        r"D:\Battlestate Games\Escape from Tarkov\Logs",
        r"D:\Battlestate Games\EFT\Logs",
        r"C:\Program Files (x86)\Steam\steamapps\common\Escape from Tarkov\build\logs",
        r"D:\SteamLibrary\steamapps\common\Escape from Tarkov\build\logs",
    ];

    for c in candidates {
        let p = PathBuf::from(c);
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

pub fn init_logs_dir(app: &AppHandle) -> Option<PathBuf> {
    load_saved_logs_dir(app).or_else(auto_detect_logs_dir)
}

/// Windows 파일 잠금 없이 읽기 전용 공유 모드로 파일 열기
fn open_shared_read(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    {
        // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4)
        opts.share_mode(0x0000_0001 | 0x0000_0002 | 0x0000_0004);
    }
    opts.open(path)
}

fn modified_time(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Logs 폴더 내 가장 최신 세션(log_*)의 application*.log 찾기
fn find_latest_application_log(base_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(base_dir).ok()?;

    let mut newest_session_dir: Option<(SystemTime, PathBuf)> = None;
    let mut direct_app_log: Option<(SystemTime, PathBuf)> = None;

    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let t = modified_time(&p);
            if newest_session_dir.as_ref().map_or(true, |(best_t, _)| t > *best_t) {
                newest_session_dir = Some((t, p));
            }
        } else if p.is_file() {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            if name.contains("application") && name.ends_with(".log") {
                let t = modified_time(&p);
                if direct_app_log.as_ref().map_or(true, |(best_t, _)| t > *best_t) {
                    direct_app_log = Some((t, p));
                }
            }
        }
    }

    if let Some((_, session_dir)) = newest_session_dir {
        if let Ok(sub_entries) = fs::read_dir(&session_dir) {
            let mut best_log: Option<(SystemTime, PathBuf)> = None;
            for entry in sub_entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
                    if name.contains("application") && name.ends_with(".log") {
                        let t = modified_time(&p);
                        if best_log.as_ref().map_or(true, |(best_t, _)| t > *best_t) {
                            best_log = Some((t, p));
                        }
                    }
                }
            }
            if let Some((_, log_path)) = best_log {
                return Some(log_path);
            }
        }
    }

    direct_app_log.map(|(_, p)| p)
}

struct LogMatchers {
    scene_re: Regex,
    rcid_re: Regex,
    location_re: Regex,
}

impl LogMatchers {
    fn new() -> Self {
        Self {
            scene_re: Regex::new(r"(?i)scene preset path:maps/([a-z0-9_]+?)(?:_preset)?\.bundle").unwrap(),
            rcid_re: Regex::new(r"(?i)rcid:([a-z0-9_]+)\.ScenesPreset\.asset").unwrap(),
            location_re: Regex::new(r"(?i)TRACE-NetworkGameCreate[^\r\n]*?\bLocation:\s*([a-z0-9_]+)").unwrap(),
        }
    }

    fn match_line(&self, line: &str) -> Option<(&'static str, &'static str)> {
        if let Some(cap) = self.scene_re.captures(line) {
            if let Some(map_id) = normalize_map_code(&cap[1]) {
                return Some((map_id, "scene-preset"));
            }
        }
        if let Some(cap) = self.rcid_re.captures(line) {
            if let Some(map_id) = normalize_map_code(&cap[1]) {
                return Some((map_id, "rcid"));
            }
        }
        if let Some(cap) = self.location_re.captures(line) {
            if let Some(map_id) = normalize_map_code(&cap[1]) {
                return Some((map_id, "network-location"));
            }
        }
        None
    }
}

pub fn spawn_log_watcher(app: AppHandle, logs_dir_state: Arc<Mutex<Option<PathBuf>>>) {
    std::thread::spawn(move || {
        let matchers = LogMatchers::new();
        let mut tracked_dir: Option<PathBuf> = None;
        let mut current_log: Option<PathBuf> = None;
        let mut offset: u64 = 0;

        loop {
            std::thread::sleep(Duration::from_millis(800));

            let configured_dir = logs_dir_state.lock().ok().and_then(|g| g.clone());
            let Some(base_dir) = configured_dir else {
                tracked_dir = None;
                current_log = None;
                offset = 0;
                continue;
            };

            if tracked_dir.as_ref() != Some(&base_dir) {
                tracked_dir = Some(base_dir.clone());
                current_log = None;
                offset = 0;
            }

            let Some(latest_log) = find_latest_application_log(&base_dir) else {
                continue;
            };

            // 새로운 세션 로그 파일로 바뀌었거나 처음 감시 시작 시
            if current_log.as_ref() != Some(&latest_log) {
                let is_first_attach = current_log.is_none();
                current_log = Some(latest_log.clone());

                if let Ok(meta) = fs::metadata(&latest_log) {
                    // 앱을 처음 켤 때는 기존 파일 끝부터 감시 (레이드 전엔 사용자가 맵을 자유롭게 선택)
                    // 단, 게임 중 새 세션 폴더가 방금 생겼다면 0부터 읽기
                    offset = if is_first_attach { meta.len() } else { 0 };
                } else {
                    offset = 0;
                }
                continue;
            }

            let Ok(mut file) = open_shared_read(&latest_log) else {
                continue;
            };

            let Ok(file_len) = file.metadata().map(|m| m.len()) else {
                continue;
            };

            if file_len < offset {
                offset = 0;
            }
            if file_len == offset {
                continue;
            }

            if file.seek(SeekFrom::Start(offset)).is_err() {
                continue;
            }

            let mut buf = Vec::new();
            if file.read_to_end(&mut buf).is_err() {
                continue;
            }

            // 아직 개행(\n)으로 끝나지 않은 반쪽 줄은 다음 주기에 처리
            let Some(last_nl) = buf.iter().rposition(|&b| b == b'\n') else {
                continue;
            };

            offset += (last_nl + 1) as u64;
            let text = String::from_utf8_lossy(&buf[..=last_nl]);

            let mut last_detected: Option<(&'static str, &'static str)> = None;
            for line in text.lines() {
                if let Some(hit) = matchers.match_line(line) {
                    last_detected = Some(hit);
                }
            }

            if let Some((map_id, source)) = last_detected {
                let _ = app.emit(
                    "raid-map-detected",
                    RaidMapDetectedPayload {
                        map_id: map_id.to_string(),
                        source: source.to_string(),
                    },
                );
            }
        }
    });
}

#[tauri::command]
pub fn get_logs_dir(state: State<LogWatcherState>) -> Option<String> {
    state
        .logs_dir
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn set_logs_dir(
    app: AppHandle,
    state: State<LogWatcherState>,
    path: String,
) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    if !dir.is_dir() {
        return Err("유효한 폴더 경로가 아닙니다.".to_string());
    }
    if let Ok(mut guard) = state.logs_dir.lock() {
        *guard = Some(dir.clone());
    }
    save_logs_dir(&app, &dir);
    Ok(dir.to_string_lossy().to_string())
}

/// 인게임 도중에 오버레이를 켰을 때, 최신 로그 끝부분에서 현재 맵을 즉시 찾아 반환
#[tauri::command]
pub fn scan_latest_log(state: State<LogWatcherState>) -> Result<Option<RaidMapDetectedPayload>, String> {
    let base_dir = state
        .logs_dir
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "먼저 타르코프 Logs 폴더를 지정해 주세요.".to_string())?;

    let Some(latest_log) = find_latest_application_log(&base_dir) else {
        return Ok(None);
    };

    let mut file = open_shared_read(&latest_log).map_err(|e| e.to_string())?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let read_start = len.saturating_sub(1024 * 1024); // 최대 마지막 1MB 스캔
    file.seek(SeekFrom::Start(read_start)).map_err(|e| e.to_string())?;

    let mut buf = Vec::new();
    file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);

    let matchers = LogMatchers::new();
    let mut last_detected = None;
    for line in text.lines() {
        if let Some((map_id, source)) = matchers.match_line(line) {
            last_detected = Some(RaidMapDetectedPayload {
                map_id: map_id.to_string(),
                source: source.to_string(),
            });
        }
    }

    Ok(last_detected)
}