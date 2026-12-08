use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Manager, State};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct AppConfig {
    pub game_root: Option<String>,
    pub logs_dir: Option<String>,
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

pub struct GamePathState {
    pub config: Arc<Mutex<AppConfig>>,
}

fn config_file_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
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

pub fn is_game_running() -> bool {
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

fn is_valid_game_root(dir: &Path) -> bool {
    dir.join("EscapeFromTarkov.exe").is_file() && dir.join("Logging.config").is_file()
}

fn collect_steam_roots(candidates: &mut Vec<PathBuf>) {
    let steam_defaults = [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
        r"D:\Steam",
        r"D:\SteamLibrary",
        r"E:\SteamLibrary",
    ];

    let mut libraries: Vec<PathBuf> = steam_defaults.iter().map(PathBuf::from).collect();

    if let Ok(vdf) = fs::read_to_string(r"C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf") {
        let re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
        for cap in re.captures_iter(&vdf) {
            let raw = cap[1].replace("\\\\", "\\");
            libraries.push(PathBuf::from(raw));
        }
    }

    for lib in libraries {
        candidates.push(lib.join(r"steamapps\common\Escape from Tarkov\build"));
        candidates.push(lib.join(r"steamapps\common\Escape from Tarkov"));
    }
}

fn collect_bsg_launcher_paths(candidates: &mut Vec<PathBuf>) {
    for env_key in ["APPDATA", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            let launcher_dir = PathBuf::from(base).join(r"Battlestate Games\BsgLauncher");
            for fname in ["settings", "settings.json"] {
                let p = launcher_dir.join(fname);
                if let Ok(text) = fs::read_to_string(p) {
                    if let Ok(val) = serde_json::from_str::<Value>(&text) {
                        fn walk(v: &Value, out: &mut Vec<PathBuf>) {
                            match v {
                                Value::Object(map) => {
                                    for (k, child) in map {
                                        let kl = k.to_ascii_lowercase();
                                        if (kl.contains("path") || kl.contains("dir") || kl.contains("folder"))
                                            && child.is_string()
                                        {
                                            if let Some(s) = child.as_str() {
                                                let pb = PathBuf::from(s);
                                                out.push(pb.clone());
                                                out.push(pb.join("Escape from Tarkov"));
                                            }
                                        } else {
                                            walk(child, out);
                                        }
                                    }
                                }
                                Value::Array(arr) => {
                                    for child in arr {
                                        walk(child, out);
                                    }
                                }
                                _ => {}
                            }
                        }
                        walk(&val, candidates);
                    }
                }
            }
        }
    }
}

pub fn discover_installations() -> Vec<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    collect_bsg_launcher_paths(&mut candidates);
    collect_steam_roots(&mut candidates);

    for drive in ['C', 'D', 'E', 'F', 'G'] {
        for rel in [
            r"Battlestate Games\Escape from Tarkov",
            r"Battlestate Games\EFT",
            r"Games\Escape from Tarkov",
            r"Escape from Tarkov",
        ] {
            candidates.push(PathBuf::from(format!(r"{drive}:\{rel}")));
        }
    }

    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for c in candidates {
        if is_valid_game_root(&c) {
            let canon = fs::canonicalize(&c).unwrap_or(c);
            let s = canon.to_string_lossy().trim_start_matches(r"\\?\").to_string();
            let key = s.to_ascii_lowercase();
            if seen.insert(key) {
                found.push(s);
            }
        }
    }
    found
}

fn save_app_config(app: &AppHandle, cfg: &AppConfig) {
    if let Some(path) = config_file_path(app) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(cfg) {
            let _ = fs::write(path, json);
        }
    }
}

pub fn init_app_config(app: &AppHandle) -> AppConfig {
    if let Some(path) = config_file_path(app) {
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&text) {
                // 기존 버전 호환: logs_dir만 있고 상위 폴더가 게임 루트라면 자동 승격
                if cfg.game_root.is_none() {
                    if let Some(logs) = &cfg.logs_dir {
                        let lp = PathBuf::from(logs);
                        if let Some(parent) = lp.parent() {
                            if is_valid_game_root(parent) {
                                cfg.game_root = Some(parent.to_string_lossy().to_string());
                                save_app_config(app, &cfg);
                            }
                        }
                    }
                }
                if cfg.game_root.as_ref().is_some_and(|r| Path::new(r).is_dir())
                    || cfg.logs_dir.as_ref().is_some_and(|l| Path::new(l).is_dir())
                {
                    return cfg;
                }
            }
        }
    }

    if let Some(root) = discover_installations().into_iter().next() {
        let logs = PathBuf::from(&root).join("Logs");
        let cfg = AppConfig {
            game_root: Some(root),
            logs_dir: Some(logs.to_string_lossy().to_string()),
        };
        save_app_config(app, &cfg);
        return cfg;
    }

    AppConfig::default()
}

fn read_ai_data_level(game_root: &Path) -> Option<String> {
    let text = fs::read_to_string(game_root.join("Logging.config")).ok()?;
    let val: Value = serde_json::from_str(&text).ok()?;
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
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let Some(rules) = val.get("rules").and_then(|r| r.as_array()) else {
        return false;
    };

    let levels = ["Trace", "Debug", "Information", "Warning", "Error", "Critical"];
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
        let Some(idx) = levels.iter().position(|&x| x == lv) else {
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
        if p.is_dir() {
            if let Ok(sub) = fs::read_dir(&p) {
                for f in sub.flatten() {
                    let fp = f.path();
                    if fp.extension().and_then(|e| e.to_str()) == Some("log") {
                        if let Ok(m) = fs::metadata(&fp) {
                            total += m.len();
                        }
                    }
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
    let temp = parent.join(format!("Logging.config.suplay-{}.tmp", chrono::Utc::now().timestamp_millis()));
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

#[tauri::command]
pub fn discover_game_paths() -> Vec<String> {
    discover_installations()
}

#[tauri::command]
pub fn set_game_or_logs_dir(
    app: AppHandle,
    state: State<GamePathState>,
    path: String,
) -> Result<AppConfig, String> {
    let p = PathBuf::from(path.trim());
    if !p.is_dir() {
        return Err("존재하지 않는 폴더 경로입니다.".to_string());
    }

    let next_cfg = if is_valid_game_root(&p) {
        AppConfig {
            game_root: Some(p.to_string_lossy().to_string()),
            logs_dir: Some(p.join("Logs").to_string_lossy().to_string()),
        }
    } else if p.parent().is_some_and(is_valid_game_root) {
        let parent = p.parent().unwrap();
        AppConfig {
            game_root: Some(parent.to_string_lossy().to_string()),
            logs_dir: Some(p.to_string_lossy().to_string()),
        }
    } else {
        // 테스트용 로그 폴더만 직접 선택한 경우
        AppConfig {
            game_root: None,
            logs_dir: Some(p.to_string_lossy().to_string()),
        }
    };

    if let Ok(mut g) = state.config.lock() {
        *g = next_cfg.clone();
    }
    save_app_config(&app, &next_cfg);
    Ok(next_cfg)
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
        return Err("선택된 폴더에 EscapeFromTarkov.exe 또는 Logging.config가 없습니다.".to_string());
    }

    let config_path = root.join("Logging.config");
    let original_bytes = fs::read(&config_path).map_err(|e| format!("Logging.config 읽기 실패: {e}"))?;
    let mut doc: Value =
        serde_json::from_slice(&original_bytes).map_err(|e| format!("Logging.config JSON 파싱 실패: {e}"))?;

    let rules = doc
        .get_mut("rules")
        .and_then(|r| r.as_array_mut())
        .ok_or("Logging.config에 rules 배열이 없습니다.")?;

    let levels = ["Trace", "Debug", "Information", "Warning", "Error", "Critical"];
    let desired = [
        ("aiData", "Trace"),
        ("application", "Debug"),
        ("backend", "Information"),
    ];

    let mut previous_map = HashMap::new();
    let mut applied_map = HashMap::new();

    for (key, target_level) in desired {
        let mut match_indices = Vec::new();
        for (idx, rule) in rules.iter().enumerate() {
            if rule.get("fileName").and_then(|v| v.as_str()) == Some(key) {
                match_indices.push(idx);
            }
        }
        if match_indices.len() != 1 {
            return Err(format!("{key} 로그 규칙이 없거나 중복되어 있습니다. 게임 파일 무결성 복구를 확인해 주세요."));
        }
        let rule = &mut rules[match_indices[0]];
        let prev = rule
            .get("minLevel")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{key}의 minLevel이 없습니다."))?
            .to_string();

        let prev_idx = levels
            .iter()
            .position(|&x| x == prev)
            .ok_or_else(|| format!("알 수 없는 로그 수준({prev})이라 자동 변경을 중단했습니다."))?;
        let target_idx = levels.iter().position(|&x| x == target_level).unwrap();

        if prev_idx > target_idx {
            previous_map.insert(key.to_string(), prev);
            applied_map.insert(key.to_string(), target_level.to_string());
            if let Some(obj) = rule.as_object_mut() {
                obj.insert("minLevel".to_string(), Value::String(target_level.to_string()));
            }
        }
    }

    if previous_map.is_empty() {
        return Ok("이미 상세 AI 로그(Trace)가 설정되어 있습니다!".to_string());
    }

    let bdir = backups_dir(&app).ok_or("백업 폴더 경로 오류")?;
    fs::create_dir_all(&bdir).map_err(|e| e.to_string())?;
    let backup_path = bdir.join(format!("Logging-{}.bak", chrono::Utc::now().timestamp_millis()));
    fs::write(&backup_path, &original_bytes).map_err(|e| format!("백업 저장 실패: {e}"))?;

    let updated_text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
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
            skipped_count += 1;
            continue;
        };
        if sha256_hex(&current_bytes) != record.applied_hash {
            // 게임 패치나 사용자가 이미 수정한 경우 덮어쓰지 않고 보호
            skipped_count += 1;
            continue;
        }
        let Ok(backup_bytes) = fs::read(&backup_path) else {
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
        Err("게임 패치 등으로 Logging.config 내용이 달라져 안전상 자동 복원을 건너뛰었습니다.".to_string())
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
    sessions.sort_by(|a, b| b.0.cmp(&a.0));

    let cutoff = SystemTime::now() - Duration::from_secs(7 * 24 * 3600);
    let mut deleted_files = 0usize;
    let mut freed_bytes = 0u64;

    // 가장 최신 세션(.skip(1))은 항상 보호
    for (_, session_dir) in sessions.into_iter().skip(1) {
        if is_game_running() {
            break;
        }
        if let Ok(files) = fs::read_dir(&session_dir) {
            for f in files.flatten() {
                let fp = f.path();
                if fp.extension().and_then(|e| e.to_str()) == Some("log") {
                    if let Ok(meta) = fs::metadata(&fp) {
                        if let Ok(mtime) = meta.modified() {
                            if mtime < cutoff {
                                let size = meta.len();
                                if fs::remove_file(&fp).is_ok() {
                                    deleted_files += 1;
                                    freed_bytes += size;
                                }
                            }
                        }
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