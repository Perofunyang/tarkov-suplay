use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct AppConfig {
    pub game_root: Option<String>,
    pub logs_dir: Option<String>,
}

pub struct GamePathState {
    pub config: Arc<Mutex<AppConfig>>,
}

fn config_file_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
}

pub fn is_valid_game_root(dir: &Path) -> bool {
    dir.join("EscapeFromTarkov.exe").is_file() && dir.join("Logging.config").is_file()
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
        if cfg.game_root.is_none()
            && let Some(logs) = &cfg.logs_dir
        {
            let lp = PathBuf::from(logs);
            if let Some(parent) = lp.parent()
                && is_valid_game_root(parent)
            {
                cfg.game_root = Some(parent.to_string_lossy().to_string());
                save_app_config(app, &cfg);
            }
        }
        if cfg.game_root.as_ref().is_some_and(|r| Path::new(r).is_dir())
            || cfg.logs_dir.as_ref().is_some_and(|l| Path::new(l).is_dir())
        {
            return cfg;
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