use crate::config::{is_valid_game_root, GamePathState};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Manager, State};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const LOG_LEVELS: [&str; 9] = [
    "Trace",
    "Debug",
    "Information",
    "Warning",
    "Error",
    "Critical",
    "Fatal",
    "Off",
    "None",
];

fn log_level_index(level: &str) -> Option<usize> {
    LOG_LEVELS
        .iter()
        .position(|&x| x.eq_ignore_ascii_case(level))
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ChangeRecord {
    pub root: String,
    pub backup_path: String,
    pub applied_hash: String,
    pub at_utc: String,
    pub previous: HashMap<String, String>,
    pub applied: HashMap<String, String>,
    pub restored: bool,
}

#[derive(Serialize, Deserialize, Default)]
pub struct LoggingState {
    pub changes: Vec<ChangeRecord>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LoggingStatusDto {
    pub game_root: Option<String>,
    pub logs_dir: Option<String>,
    pub has_logging_config: bool,
    pub trace_ready: bool,
    pub game_running: bool,
    pub has_backup_to_restore: bool,
    pub ai_data_level: Option<String>,
    pub log_size_gb: f64,
}

fn logging_state_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("logging_state.json"))
}

fn backups_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("backups"))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn is_game_running() -> bool {
    let mut cmd = Command::new("tasklist");
    cmd.args(["/FI", "IMAGENAME eq EscapeFromTarkov.exe", "/NH"]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    match cmd.output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            text.contains("escapefromtarkov.exe")
        }
        Err(_) => false,
    }
}

fn read_ai_data_level(game_root: &Path) -> Option<String> {
    let text = fs::read_to_string(game_root.join("Logging.config")).ok()?;
    let val: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let rules = val.get("rules")?.as_array()?;
    let matches: Vec<&Value> = rules
        .iter()
        .filter(|r| r.get("fileName").and_then(|v| v.as_str()) == Some("aiData"))
        .collect();
    if matches.len() != 1 {
        return None;
    }
    matches[0]
        .get("minLevel")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn check_logging_ready(game_root: &Path) -> bool {
    let Ok(text) = fs::read_to_string(game_root.join("Logging.config")) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return false;
    };
    let Some(rules) = val.get("rules").and_then(|r| r.as_array()) else {
        return false;
    };

    let desired = [("aiData", 0usize), ("application", 1usize), ("backend", 2usize)];

    for (name, max_idx) in desired {
        let matches: Vec<&Value> = rules
            .iter()
            .filter(|r| r.get("fileName").and_then(|v| v.as_str()) == Some(name))
            .collect();
        if matches.len() != 1 {
            return false;
        }
        let Some(lv) = matches[0].get("minLevel").and_then(|v| v.as_str()) else {
            return false;
        };
        let Some(idx) = log_level_index(lv) else {
            return false;
        };
        if idx > max_idx {
            return false;
        }
    }
    true
}

fn compute_logs_bytes(logs_dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(logs_dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir()
            && let Ok(sub) = fs::read_dir(&p)
        {
            for f in sub.flatten() {
                let fp = f.path();
                if fp.extension().and_then(|e| e.to_str()) == Some("log")
                    && let Ok(m) = fs::metadata(&fp)
                {
                    total += m.len();
                }
            }
        }
    }
    total
}

fn load_logging_state(app: &AppHandle) -> LoggingState {
    logging_state_path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_logging_state(app: &AppHandle, state: &LoggingState) -> Result<(), String> {
    let path = logging_state_path(app).ok_or("설정 경로를 찾을 수 없습니다.")?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

fn replace_file_atomic(target: &Path, new_bytes: &[u8]) -> Result<(), String> {
    let parent = target.parent().ok_or("올바르지 않은 파일 경로입니다.")?;
    let temp = parent.join(format!(
        "Logging.config.suplay-{}.tmp",
        chrono::Utc::now().timestamp_millis()
    ));

    #[cfg(target_os = "windows")]
    #[allow(clippy::permissions_set_readonly_false)]
    if let Ok(meta) = fs::metadata(target) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(target, perms);
        }
    }

    if let Err(e) = fs::write(&temp, new_bytes) {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            return Err("관리자 권한이 필요한 경로입니다(예: Program Files). 앱을 관리자 권한으로 실행한 뒤 다시 적용해 주세요.".to_string());
        }
        return Err(format!("임시 파일 쓰기 실패: {e}"));
    }
    if let Err(e) = fs::rename(&temp, target) {
        let _ = fs::remove_file(&temp);
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            return Err("관리자 권한이 필요한 경로입니다(예: Program Files). 앱을 관리자 권한으로 실행한 뒤 다시 적용해 주세요.".to_string());
        }
        return Err(format!("Logging.config 교체 실패: {e}"));
    }
    Ok(())
}

fn replace_rule_min_level_in_place(
    text: &str,
    file_name: &str,
    expected_prev: &str,
    target_level: &str,
) -> Result<String, String> {
    let obj_re = Regex::new(r"\{[^{}]*\}").unwrap();
    let min_level_re = Regex::new(r#"("minLevel"\s*:\s*")([^"]+)(")"#).unwrap();

    let rules_offset = text.find("\"rules\"").unwrap_or(0);
    let search_area = &text[rules_offset..];

    let mut matched_span: Option<(usize, usize)> = None;
    for m in obj_re.find_iter(search_area) {
        if let Ok(val) = serde_json::from_str::<Value>(m.as_str())
            && val.get("fileName").and_then(|v| v.as_str()) == Some(file_name)
            && let Some(cap) = min_level_re.captures(m.as_str())
            && let Some(lv_match) = cap.get(2)
            && lv_match.as_str() == expected_prev
        {
            let start = rules_offset + m.start() + lv_match.start();
            let end = rules_offset + m.start() + lv_match.end();
            if matched_span.is_some() {
                return Err(format!(
                    "{file_name} 규칙이 중복되어 인플레이스 변경을 중단했습니다."
                ));
            }
            matched_span = Some((start, end));
        }
    }

    let Some((start, end)) = matched_span else {
        return Err(format!("{file_name}의 minLevel 위치를 찾지 못했습니다."));
    };

    let mut out = String::with_capacity(text.len() + target_level.len());
    out.push_str(&text[..start]);
    out.push_str(target_level);
    out.push_str(&text[end..]);
    Ok(out)
}

#[tauri::command]
pub fn get_logging_status(app: AppHandle, state: State<GamePathState>) -> LoggingStatusDto {
    let cfg = state.config.lock().map(|g| g.clone()).unwrap_or_default();
    let root_path = cfg.game_root.as_ref().map(PathBuf::from);
    let logs_path = cfg.logs_dir.as_ref().map(PathBuf::from);

    let has_logging_config = root_path
        .as_ref()
        .is_some_and(|r| r.join("Logging.config").is_file());
    let trace_ready = root_path.as_ref().is_some_and(|r| check_logging_ready(r));
    let ai_data_level = root_path.as_ref().and_then(|r| read_ai_data_level(r));

    let log_bytes = logs_path
        .as_ref()
        .map(|l| compute_logs_bytes(l))
        .unwrap_or(0);

    let logging_state = load_logging_state(&app);
    let has_backup_to_restore = logging_state.changes.iter().any(|c| !c.restored);

    LoggingStatusDto {
        game_root: cfg.game_root,
        logs_dir: cfg.logs_dir,
        has_logging_config,
        trace_ready,
        game_running: is_game_running(),
        has_backup_to_restore,
        ai_data_level,
        log_size_gb: (log_bytes as f64) / 1_073_741_824.0,
    }
}

#[tauri::command]
pub fn apply_trace_logging(app: AppHandle, state: State<GamePathState>) -> Result<String, String> {
    if is_game_running() {
        return Err("타르코프가 실행 중입니다. 게임을 완전히 종료한 뒤 적용해 주세요.".to_string());
    }

    let cfg = state.config.lock().map(|g| g.clone()).unwrap_or_default();
    let root_str = cfg
        .game_root
        .ok_or("먼저 EscapeFromTarkov.exe가 있는 게임 설치 폴더를 지정해 주세요.")?;
    let root = PathBuf::from(&root_str);
    if !is_valid_game_root(&root) {
        return Err("선택한 폴더에 EscapeFromTarkov.exe 또는 Logging.config가 없습니다.".to_string());
    }

    let config_path = root.join("Logging.config");
    let original_bytes =
        fs::read(&config_path).map_err(|e| format!("Logging.config 읽기 실패: {e}"))?;
    let original_text = String::from_utf8(original_bytes.clone())
        .map_err(|_| "Logging.config가 UTF-8 형식이 아닙니다.".to_string())?;
    let doc: Value = serde_json::from_str(original_text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Logging.config JSON 파싱 실패: {e}"))?;

    let rules = doc
        .get("rules")
        .and_then(|r| r.as_array())
        .ok_or("Logging.config에 rules 배열이 없습니다.")?;

    let desired = [
        ("aiData", "Trace"),
        ("application", "Debug"),
        ("backend", "Information"),
    ];

    let mut previous_map = HashMap::new();
    let mut applied_map = HashMap::new();
    let mut updated_text = original_text;

    for (key, target_level) in desired {
        let mut match_indices = Vec::new();
        for (idx, rule) in rules.iter().enumerate() {
            if rule.get("fileName").and_then(|v| v.as_str()) == Some(key) {
                match_indices.push(idx);
            }
        }
        if match_indices.len() != 1 {
            return Err(format!(
                "{key} 로그 규칙이 없거나 중복되어 있습니다. 게임 파일 무결성 복구를 확인해 주세요."
            ));
        }
        let rule = &rules[match_indices[0]];
        let prev = rule
            .get("minLevel")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{key}의 minLevel이 없습니다."))?
            .to_string();

        let prev_idx = log_level_index(&prev).ok_or_else(|| {
            format!("알 수 없는 로그 수준({prev})이라 자동 변경을 중단했습니다.")
        })?;
        let target_idx = log_level_index(target_level).unwrap();

        if prev_idx > target_idx {
            updated_text =
                replace_rule_min_level_in_place(&updated_text, key, &prev, target_level)?;
            previous_map.insert(key.to_string(), prev);
            applied_map.insert(key.to_string(), target_level.to_string());
        }
    }

    if previous_map.is_empty() {
        return Ok("이미 상세 AI 로그(Trace)가 설정되어 있습니다!".to_string());
    }

    if serde_json::from_str::<Value>(updated_text.trim_start_matches('\u{feff}')).is_err() {
        return Err("치환 후 JSON 유효성 검증에 실패해 적용을 중단했습니다.".to_string());
    }

    let bdir = backups_dir(&app).ok_or("백업 폴더 경로 오류")?;
    fs::create_dir_all(&bdir).map_err(|e| e.to_string())?;
    let backup_path = bdir.join(format!(
        "Logging-{}.bak",
        chrono::Utc::now().timestamp_millis()
    ));
    fs::write(&backup_path, &original_bytes).map_err(|e| format!("백업 저장 실패: {e}"))?;

    let applied_hash = sha256_hex(updated_text.as_bytes());

    let mut logging_state = load_logging_state(&app);
    logging_state.changes.push(ChangeRecord {
        root: root_str,
        backup_path: backup_path.to_string_lossy().to_string(),
        applied_hash: applied_hash.clone(),
        at_utc: chrono::Utc::now().to_rfc3339(),
        previous: previous_map,
        applied: applied_map,
        restored: false,
    });
    save_logging_state(&app, &logging_state)?;

    if is_game_running() {
        return Err("적용 도중 타르코프가 실행되어 중단했습니다.".to_string());
    }
    replace_file_atomic(&config_path, updated_text.as_bytes())?;

    let verify_bytes = fs::read(&config_path).map_err(|e| e.to_string())?;
    if sha256_hex(&verify_bytes) != applied_hash {
        return Err("적용 후 파일 해시 검증이 일치하지 않습니다.".to_string());
    }

    Ok("상세 로그(aiData Trace) 적용 및 원본 백업 완료! 이제 타르코프를 실행해 주세요.".to_string())
}

#[tauri::command]
pub fn restore_logging_config(app: AppHandle) -> Result<String, String> {
    if is_game_running() {
        return Err("타르코프가 실행 중입니다. 게임을 종료한 뒤 원본 복구를 눌러주세요.".to_string());
    }

    let mut logging_state = load_logging_state(&app);
    let mut restored_count = 0usize;
    let mut skipped_count = 0usize;

    for record in logging_state.changes.iter_mut().rev() {
        if record.restored {
            continue;
        }
        let config_path = PathBuf::from(&record.root).join("Logging.config");
        let backup_path = PathBuf::from(&record.backup_path);

        let Ok(current_bytes) = fs::read(&config_path) else {
            record.restored = true;
            skipped_count += 1;
            continue;
        };
        if sha256_hex(&current_bytes) != record.applied_hash {
            record.restored = true;
            skipped_count += 1;
            continue;
        }
        let Ok(backup_bytes) = fs::read(&backup_path) else {
            record.restored = true;
            skipped_count += 1;
            continue;
        };

        replace_file_atomic(&config_path, &backup_bytes)?;
        record.restored = true;
        restored_count += 1;
    }

    save_logging_state(&app, &logging_state)?;

    if restored_count > 0 {
        Ok("원본 Logging.config 복구 완료! (BSG 런처 무결성 경고 없이 실행 가능합니다)".to_string())
    } else if skipped_count > 0 {
        Err("게임 패치 등으로 Logging.config가 이미 달라져 덮어쓰기를 건너뛰고 이전 백업 이력을 정리했습니다.".to_string())
    } else {
        Ok("복구할 변경 이력이 없습니다.".to_string())
    }
}

#[tauri::command]
pub fn cleanup_old_logs(state: State<GamePathState>) -> Result<String, String> {
    if is_game_running() {
        return Err("게임 실행 중에는 로그를 정리할 수 없습니다.".to_string());
    }

    let cfg = state.config.lock().map(|g| g.clone()).unwrap_or_default();
    let logs_str = cfg.logs_dir.ok_or("Logs 폴더 경로가 설정되어 있지 않습니다.")?;
    let logs_dir = PathBuf::from(logs_str);
    if !logs_dir.is_dir() {
        return Err("Logs 폴더를 찾을 수 없습니다.".to_string());
    }

    let mut sessions: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&logs_dir).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let mtime = fs::metadata(&p)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            sessions.push((mtime, p));
        }
    }
    sessions.sort_by_key(|a| std::cmp::Reverse(a.0));

    let cutoff = SystemTime::now() - Duration::from_secs(7 * 24 * 3600);
    let mut deleted_files = 0usize;
    let mut freed_bytes = 0u64;

    for (_, session_dir) in sessions.into_iter().skip(1) {
        if is_game_running() {
            break;
        }
        if let Ok(files) = fs::read_dir(&session_dir) {
            for f in files.flatten() {
                let fp = f.path();
                if fp.extension().and_then(|e| e.to_str()) == Some("log")
                    && let Ok(meta) = fs::metadata(&fp)
                    && let Ok(mtime) = meta.modified()
                    && mtime < cutoff
                {
                    let size = meta.len();
                    if fs::remove_file(&fp).is_ok() {
                        deleted_files += 1;
                        freed_bytes += size;
                    }
                }
            }
        }
        if fs::read_dir(&session_dir)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false)
        {
            let _ = fs::remove_dir(&session_dir);
        }
    }

    let mb = freed_bytes as f64 / (1024.0 * 1024.0);
    Ok(format!("7일 초과 로그 {deleted_files}개 삭제 완료 ({mb:.1} MB 확보)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_place_replacement_preserves_crlf_and_byte_length() {
        let orig = concat!(
            "{\r\n",
            "  \"rules\": [\r\n",
            "    {\r\n",
            "      \"fileName\": \"aiData\",\r\n",
            "      \"minLevel\": \"Error\"\r\n",
            "    },\r\n",
            "    {\r\n",
            "      \"fileName\": \"application\",\r\n",
            "      \"minLevel\": \"Debug\"\r\n",
            "    }\r\n",
            "  ]\r\n",
            "}\r\n"
        );
        let patched = replace_rule_min_level_in_place(orig, "aiData", "Error", "Trace").unwrap();
        assert_eq!(patched.len(), orig.len());
        assert!(patched.contains("\"fileName\": \"aiData\",\r\n      \"minLevel\": \"Trace\""));
        assert!(patched.contains("\"fileName\": \"application\",\r\n      \"minLevel\": \"Debug\""));
    }
}