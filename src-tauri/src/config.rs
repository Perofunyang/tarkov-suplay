use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};

fn default_game_mode() -> String {
    "pve".to_string()
}

pub fn normalize_game_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pvp" | "regular" => "regular".to_string(),
        _ => "pve".to_string(),
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct AppConfig {
    pub game_root: Option<String>,
    pub logs_dir: Option<String>,
    pub screenshots_dir: Option<String>,
    pub auto_delete_screenshots: bool,
    #[serde(default = "default_game_mode")]
    pub game_mode: String, // "pve" | "regular"
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            game_root: None,
            logs_dir: None,
            screenshots_dir: None,
            auto_delete_screenshots: false,
            game_mode: default_game_mode(),
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AppConfigDto {
    pub game_root: Option<String>,
    pub logs_dir: Option<String>,
    pub screenshots_dir: Option<String>,
    pub auto_delete_screenshots: bool,
    pub game_mode: String,
}

impl From<&AppConfig> for AppConfigDto {
    fn from(c: &AppConfig) -> Self {
        Self {
            game_root: c.game_root.clone(),
            logs_dir: c.logs_dir.clone(),
            screenshots_dir: c.screenshots_dir.clone(),
            auto_delete_screenshots: c.auto_delete_screenshots,
            game_mode: normalize_game_mode(&c.game_mode),
        }
    }
}

pub struct GamePathState {
    pub config: Arc<Mutex<AppConfig>>,
}

pub fn current_game_mode(state: &GamePathState) -> String {
    state
        .config
        .lock()
        .map(|g| normalize_game_mode(&g.game_mode))
        .unwrap_or_else(|_| default_game_mode())
}

fn config_file_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
}

pub fn is_valid_game_root(dir: &Path) -> bool {
    dir.join("EscapeFromTarkov.exe").is_file() && dir.join("Logging.config").is_file()
}

#[cfg(target_os = "windows")]
fn windows_documents_dir() -> Option<PathBuf> {
    use std::ffi::c_void;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFolderPathW(
            hwnd: *mut c_void,
            csidl: i32,
            h_token: *mut c_void,
            dw_flags: u32,
            psz_path: *mut u16,
        ) -> i32;
    }

    const CSIDL_PERSONAL: i32 = 0x0005;
    let mut buf = [0u16; 260];
    let hr = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            CSIDL_PERSONAL,
            std::ptr::null_mut(),
            0,
            buf.as_mut_ptr(),
        )
    };
    if hr != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        return None;
    }
    let path = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
    if path.is_dir() { Some(path) } else { None }
}

#[cfg(not(target_os = "windows"))]
fn windows_documents_dir() -> Option<PathBuf> {
    None
}

pub fn discover_screenshots_dir() -> Option<String> {
    let mut doc_candidates: Vec<PathBuf> = Vec::new();
    if let Some(win_docs) = windows_documents_dir() {
        doc_candidates.push(win_docs);
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = PathBuf::from(profile);
        doc_candidates.push(p.join("Documents"));
        doc_candidates.push(p.join(r"OneDrive\Documents"));
    }
    for env_key in ["OneDrive", "OneDriveConsumer"] {
        if let Ok(od) = std::env::var(env_key) {
            doc_candidates.push(PathBuf::from(od).join("Documents"));
        }
    }

    for doc in doc_candidates {
        let eft_ss = doc.join(r"Escape from Tarkov\Screenshots");
        if eft_ss.is_dir() {
            let canon = fs::canonicalize(&eft_ss).unwrap_or(eft_ss);
            return Some(
                canon
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .to_string(),
            );
        }
    }

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let eft_root = PathBuf::from(profile).join(r"Documents\Escape from Tarkov");
        if eft_root.is_dir() {
            return Some(eft_root.join("Screenshots").to_string_lossy().to_string());
        }
    }
    None
}

fn collect_steam_roots(candidates: &mut Vec<PathBuf>) {
    let steam_defaults = [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
        r"D:\Steam",
        r"D:\SteamLibrary",
        r"E:\Steam",
        r"E:\SteamLibrary",
        r"F:\Steam",
        r"F:\SteamLibrary",
    ];

    let mut libraries: Vec<PathBuf> = steam_defaults.iter().map(PathBuf::from).collect();
    let re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();

    for base in &steam_defaults {
        let vdf_path = PathBuf::from(base).join(r"steamapps\libraryfolders.vdf");
        if let Ok(vdf) = fs::read_to_string(vdf_path) {
            for cap in re.captures_iter(&vdf) {
                let raw = cap[1].replace("\\\\", "\\");
                libraries.push(PathBuf::from(raw));
            }
        }
    }

    for lib in libraries {
        candidates.push(lib.join(r"steamapps\common\Escape from Tarkov\build"));
        candidates.push(lib.join(r"steamapps\common\Escape from Tarkov"));
    }
}

fn collect_bsg_launcher_paths(candidates: &mut Vec<PathBuf>) {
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

    for env_key in ["APPDATA", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            let launcher_dir = PathBuf::from(base).join(r"Battlestate Games\BsgLauncher");
            for fname in ["settings", "settings.json"] {
                let p = launcher_dir.join(fname);
                if let Ok(text) = fs::read_to_string(p)
                    && let Ok(val) = serde_json::from_str::<Value>(&text)
                {
                    walk(&val, candidates);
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
    if let Some(path) = config_file_path(app)
        && let Ok(text) = fs::read_to_string(&path)
        && let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&text)
    {
        let mut updated = false;
        let norm_mode = normalize_game_mode(&cfg.game_mode);
        if cfg.game_mode != norm_mode {
            cfg.game_mode = norm_mode;
            updated = true;
        }
        if cfg.game_root.is_none()
            && let Some(logs) = &cfg.logs_dir
        {
            let lp = PathBuf::from(logs);
            if let Some(parent) = lp.parent()
                && is_valid_game_root(parent)
            {
                cfg.game_root = Some(parent.to_string_lossy().to_string());
                updated = true;
            }
        }
        if cfg
            .screenshots_dir
            .as_ref()
            .is_none_or(|s| !Path::new(s).is_dir())
            && let Some(ss) = discover_screenshots_dir()
        {
            cfg.screenshots_dir = Some(ss);
            updated = true;
        }
        if updated {
            save_app_config(app, &cfg);
        }
        if cfg.game_root.as_ref().is_some_and(|r| Path::new(r).is_dir())
            || cfg.logs_dir.as_ref().is_some_and(|l| Path::new(l).is_dir())
            || cfg
                .screenshots_dir
                .as_ref()
                .is_some_and(|s| Path::new(s).is_dir())
        {
            return cfg;
        }
    }

    let root = discover_installations().into_iter().next();
    let logs = root
        .as_ref()
        .map(|r| PathBuf::from(r).join("Logs").to_string_lossy().to_string());
    let cfg = AppConfig {
        game_root: root,
        logs_dir: logs,
        screenshots_dir: discover_screenshots_dir(),
        auto_delete_screenshots: false,
        game_mode: default_game_mode(),
    };
    save_app_config(app, &cfg);
    cfg
}

#[tauri::command]
pub fn get_app_config(state: State<GamePathState>) -> AppConfigDto {
    state
        .config
        .lock()
        .map(|g| AppConfigDto::from(&*g))
        .unwrap_or_else(|_| AppConfigDto::from(&AppConfig::default()))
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
) -> Result<AppConfigDto, String> {
    let p = PathBuf::from(path.trim());
    if !p.is_dir() {
        return Err("존재하지 않는 폴더 경로입니다.".to_string());
    }

    let mut next_cfg = state.config.lock().map(|g| g.clone()).unwrap_or_default();
    if is_valid_game_root(&p) {
        next_cfg.game_root = Some(p.to_string_lossy().to_string());
        next_cfg.logs_dir = Some(p.join("Logs").to_string_lossy().to_string());
    } else if p.parent().is_some_and(is_valid_game_root) {
        let parent = p.parent().unwrap();
        next_cfg.game_root = Some(parent.to_string_lossy().to_string());
        next_cfg.logs_dir = Some(p.to_string_lossy().to_string());
    } else {
        next_cfg.game_root = None;
        next_cfg.logs_dir = Some(p.to_string_lossy().to_string());
    }

    if let Ok(mut g) = state.config.lock() {
        *g = next_cfg.clone();
    }
    save_app_config(&app, &next_cfg);
    Ok(AppConfigDto::from(&next_cfg))
}

#[tauri::command]
pub fn set_screenshots_dir(
    app: AppHandle,
    state: State<GamePathState>,
    path: String,
) -> Result<AppConfigDto, String> {
    let p = PathBuf::from(path.trim());
    if !p.is_dir() {
        return Err("존재하지 않는 스크린샷 폴더 경로입니다.".to_string());
    }

    let mut next_cfg = state.config.lock().map(|g| g.clone()).unwrap_or_default();
    next_cfg.screenshots_dir = Some(p.to_string_lossy().to_string());

    if let Ok(mut g) = state.config.lock() {
        *g = next_cfg.clone();
    }
    save_app_config(&app, &next_cfg);
    Ok(AppConfigDto::from(&next_cfg))
}

#[tauri::command]
pub fn set_auto_delete_screenshots(
    app: AppHandle,
    state: State<GamePathState>,
    enabled: bool,
) -> AppConfigDto {
    let mut next_cfg = state.config.lock().map(|g| g.clone()).unwrap_or_default();
    next_cfg.auto_delete_screenshots = enabled;

    if let Ok(mut g) = state.config.lock() {
        *g = next_cfg.clone();
    }
    save_app_config(&app, &next_cfg);
    AppConfigDto::from(&next_cfg)
}

#[tauri::command]
pub fn set_game_mode(
    app: AppHandle,
    state: State<GamePathState>,
    mode: String,
) -> AppConfigDto {
    let mut next_cfg = state.config.lock().map(|g| g.clone()).unwrap_or_default();
    next_cfg.game_mode = normalize_game_mode(&mode);

    if let Ok(mut g) = state.config.lock() {
        *g = next_cfg.clone();
    }
    save_app_config(&app, &next_cfg);
    AppConfigDto::from(&next_cfg)
}