use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};
use tauri::Manager;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMapGroup {
    normalized_name: String,
    maps: Vec<RawVariantMap>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawVariantMap {
    projection: Option<String>,
    tile_size: Option<u32>,
    min_zoom: Option<f64>,
    max_zoom: Option<f64>,
    transform: Option<[f64; 4]>,
    coordinate_rotation: Option<f64>,
    bounds: Option<[[f64; 2]; 2]>,
    svg_bounds: Option<[[f64; 2]; 2]>,
    svg_path: Option<String>,
    svg_layer: Option<String>,
    tile_path: Option<String>,
    height_range: Option<[f64; 2]>,
    #[serde(default)]
    layers: Vec<RawLayer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLayer {
    name: String,
    svg_layer: Option<String>,
    tile_path: Option<String>,
    show: Option<bool>,
    #[serde(default)]
    extents: Vec<RawExtent>,
}

#[derive(Deserialize)]
struct RawExtent {
    height: Option<[f64; 2]>,
    #[serde(default)]
    bounds: Vec<Vec<Value>>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MapExtentDto {
    pub height: [f64; 2],
    pub bounds: Vec<[[f64; 2]; 2]>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MapLayerDto {
    pub name: String,
    pub svg_layer: Option<String>,
    pub tile_path: Option<String>,
    pub show: bool,
    pub min_height: Option<f64>,
    pub extents: Vec<MapExtentDto>,
}

fn parse_extent_bounds(raw: &[Vec<Value>]) -> Vec<[[f64; 2]; 2]> {
    let mut out = Vec::new();
    for item in raw {
        if item.len() >= 2 {
            let p1 = item[0]
                .as_array()
                .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]));
            let p2 = item[1]
                .as_array()
                .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]));
            if let (Some(a), Some(b)) = (p1, p2) {
                out.push([a, b]);
            }
        }
    }
    out
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MapConfigDto {
    pub id: String,
    pub name_ko: String,
    pub aliases: Vec<String>,
    pub tile_size: u32,
    pub min_zoom: f64,
    pub max_zoom: f64,
    pub transform: [f64; 4],
    pub coordinate_rotation: f64,
    pub bounds: [[f64; 2]; 2],
    pub svg_bounds: Option<[[f64; 2]; 2]>,
    pub svg_path: Option<String>,
    pub svg_layer: Option<String>,
    pub tile_path: Option<String>,
    pub height_range: Option<[f64; 2]>,
    pub layers: Vec<MapLayerDto>,
}

fn korean_map_meta(normalized: &str) -> (&'static str, usize, Vec<&'static str>) {
    match normalized {
        "customs" => ("세관 (Customs)", 1, vec!["customs", "bigmap"]),
        "ground-zero" => (
            "그라운드 제로 (Ground Zero)",
            2,
            vec!["ground-zero", "groundzero", "sandbox"],
        ),
        "woods" => ("삼림 (Woods)", 3, vec!["woods"]),
        "shoreline" => ("해안선 (Shoreline)", 4, vec!["shoreline"]),
        "interchange" => (
            "인터체인지 (Interchange)",
            5,
            vec!["interchange", "shopping_mall"],
        ),
        "factory" => ("공장 (Factory)", 6, vec!["factory"]),
        "reserve" => ("리저브 (Reserve)", 7, vec!["reserve", "rezervbase"]),
        "lighthouse" => ("등대 (Lighthouse)", 8, vec!["lighthouse"]),
        "streets-of-tarkov" | "streets" => (
            "타르코프 시내 (Streets)",
            9,
            vec!["streets", "streets-of-tarkov", "tarkovstreets"],
        ),
        "the-lab" | "labs" => ("연구소 (Labs)", 10, vec!["labs", "the-lab", "laboratory"]),
        "terminal" => ("터미널 (Terminal)", 11, vec!["terminal"]),
        "the-labyrinth" | "labyrinth" => (
            "미궁 (The Labyrinth)",
            12,
            vec!["labyrinth", "the-labyrinth", "labrys"],
        ),
        "icebreaker" => ("쇄빙선 (Icebreaker)", 13, vec!["icebreaker", "boreas"]),
        _ => ("", 99, vec![]),
    }
}

/// 타르코프 로그의 맵 코드를 정규화된 map_id로 변환
pub fn normalize_map_code(raw: &str) -> Option<&'static str> {
    let key = raw.trim().to_ascii_lowercase();
    match key.as_str() {
        "customs" | "bigmap" => Some("customs"),
        "woods" => Some("woods"),
        "shoreline" => Some("shoreline"),
        "interchange" | "shopping_mall" => Some("interchange"),
        "reserve" | "rezervbase" | "rezerv_base" | "militarybase" => Some("reserve"),
        "labs" | "the-lab" | "laboratory" | "laboratory_day" | "laboratory_night" => {
            Some("the-lab")
        }
        "lighthouse" => Some("lighthouse"),
        "streets" | "streets-of-tarkov" | "tarkovstreets" | "city" => Some("streets-of-tarkov"),
        "groundzero" | "ground-zero" | "ground_zero" | "sandbox" | "sandbox_high" => {
            Some("ground-zero")
        }
        "factory" | "factory4" | "factory4_day" | "factory4_night" | "factory_day"
        | "factory_night" => Some("factory"),
        "terminal" | "terminal_ui" => Some("terminal"),
        "labyrinth" | "the-labyrinth" | "labrys" => Some("the-labyrinth"),
        "icebreaker" | "boreas" => Some("icebreaker"),
        _ => None,
    }
}

/// tarkov.dev API normalizedName(변형 맵 포함)을 앱 표준 map_id로 변환
pub fn normalize_api_map_id(raw: &str) -> Option<&'static str> {
    let key = raw.trim().to_ascii_lowercase();
    match key.as_str() {
        "night-factory" => Some("factory"),
        "ground-zero-21" | "ground-zero-tutorial" => Some("ground-zero"),
        "the-lab-dark" => Some("the-lab"),
        _ => normalize_map_code(&key),
    }
}

fn variant_priority(raw_norm: &str) -> u8 {
    match raw_norm.trim().to_ascii_lowercase().as_str() {
        "night-factory" | "ground-zero-21" | "ground-zero-tutorial" | "the-lab-dark" => 1,
        _ => 0,
    }
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP 클라이언트 초기화 실패: {e}"))
}

/// json.tarkov.dev 대용량 JSON 전용 클라이언트 (http1_only, 커스텀 User-Agent 미설정)
pub fn json_api_client() -> Result<Client, String> {
    Client::builder()
        .http1_only()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("JSON API 클라이언트 초기화 실패: {e}"))
}

pub async fn fetch_json_text(client: &Client, url: &str) -> Result<String, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("요청 실패 ({url}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("서버 응답 오류 ({url}): {}", resp.status()));
    }
    resp.text()
        .await
        .map_err(|e| format!("응답 본문 읽기 실패 ({url}): {e}"))
}

pub fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = target.with_extension(format!("tmp-{}", chrono::Utc::now().timestamp_millis()));
    fs::write(&tmp, bytes).map_err(|e| format!("임시 캐시 쓰기 실패: {e}"))?;
    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("캐시 파일 교체 실패: {e}"));
    }
    Ok(())
}

pub fn parse_translation_dict(val: &Value) -> HashMap<String, String> {
    let root = val.get("data").unwrap_or(val);
    let Some(obj) = root.as_object() else {
        return HashMap::new();
    };
    obj.iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
        .collect()
}

pub fn parse_pos_xyz(val: &Value) -> Option<[f64; 3]> {
    let src = val.get("position").unwrap_or(val);
    if let Some(obj) = src.as_object() {
        let x = obj.get("x").and_then(|v| v.as_f64())?;
        let y = obj.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let z = obj.get("z").and_then(|v| v.as_f64())?;
        if x.is_finite() && y.is_finite() && z.is_finite() {
            return Some([x, y, z]);
        }
    } else if let Some(arr) = src.as_array()
        && arr.len() >= 3
    {
        let x = arr[0].as_f64()?;
        let y = arr[1].as_f64()?;
        let z = arr[2].as_f64()?;
        if x.is_finite() && y.is_finite() && z.is_finite() {
            return Some([x, y, z]);
        }
    }
    None
}

async fn load_raw_maps_json(app: &tauri::AppHandle) -> Result<String, String> {
    let cache_dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
    let cache_path = cache_dir.join("maps_config.json");

    if let Ok(meta) = fs::metadata(&cache_path)
        && let Ok(modified) = meta.modified()
        && let Ok(age) = SystemTime::now().duration_since(modified)
        && age < Duration::from_secs(12 * 3600)
        && let Ok(text) = fs::read_to_string(&cache_path)
        && !text.is_empty()
    {
        return Ok(text);
    }

    let url = "https://raw.githubusercontent.com/the-hideout/tarkov-dev/main/src/data/maps.json";
    let client = http_client()?;
    match client.get(url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let text = resp
                .text()
                .await
                .map_err(|e| format!("maps.json 읽기 실패: {e}"))?;
            let _ = write_file_atomic(&cache_path, text.as_bytes());
            Ok(text)
        }
        Ok(resp) => {
            if let Ok(text) = fs::read_to_string(&cache_path) {
                return Ok(text);
            }
            Err(format!("maps.json 서버 응답 오류: {}", resp.status()))
        }
        Err(err) => {
            if let Ok(text) = fs::read_to_string(&cache_path) {
                return Ok(text);
            }
            Err(format!("maps.json 다운로드 실패: {err}"))
        }
    }
}

#[tauri::command]
pub async fn get_map_configs(app: tauri::AppHandle) -> Result<Vec<MapConfigDto>, String> {
    let raw_json = load_raw_maps_json(&app).await?;
    let groups: Vec<RawMapGroup> =
        serde_json::from_str(&raw_json).map_err(|e| format!("maps.json 파싱 실패: {e}"))?;

    let mut items_with_order: Vec<(usize, MapConfigDto)> = Vec::new();
    let mut seen_ids = HashMap::<String, bool>::new();

    for group in groups {
        let Some(interactive) = group
            .maps
            .into_iter()
            .find(|m| m.projection.as_deref() == Some("interactive"))
        else {
            continue;
        };

        let Some(bounds) = interactive.bounds else {
            continue;
        };

        if seen_ids.contains_key(&group.normalized_name) {
            continue;
        }
        seen_ids.insert(group.normalized_name.clone(), true);

        let (ko_name, order, aliases) = korean_map_meta(&group.normalized_name);
        let display_name = if ko_name.is_empty() {
            group.normalized_name.clone()
        } else {
            ko_name.to_string()
        };

        let layers = interactive
            .layers
            .into_iter()
            .map(|l| {
                let min_h = l
                    .extents
                    .iter()
                    .filter_map(|e| e.height.map(|h| h[0]))
                    .reduce(f64::min);
                let extents = l
                    .extents
                    .into_iter()
                    .filter_map(|e| {
                        e.height.map(|h| MapExtentDto {
                            height: h,
                            bounds: parse_extent_bounds(&e.bounds),
                        })
                    })
                    .collect();

                MapLayerDto {
                    name: l.name,
                    svg_layer: l.svg_layer,
                    tile_path: l.tile_path,
                    show: l.show.unwrap_or(false),
                    min_height: min_h,
                    extents,
                }
            })
            .collect();

        items_with_order.push((
            order,
            MapConfigDto {
                id: group.normalized_name,
                name_ko: display_name,
                aliases: aliases.into_iter().map(String::from).collect(),
                tile_size: interactive.tile_size.unwrap_or(256),
                min_zoom: interactive.min_zoom.unwrap_or(1.0),
                max_zoom: interactive.max_zoom.unwrap_or(6.0),
                transform: interactive.transform.unwrap_or([1.0, 0.0, 1.0, 0.0]),
                coordinate_rotation: interactive.coordinate_rotation.unwrap_or(0.0),
                bounds,
                svg_bounds: interactive.svg_bounds,
                svg_path: interactive.svg_path,
                svg_layer: interactive.svg_layer,
                tile_path: interactive.tile_path,
                height_range: interactive.height_range,
                layers,
            },
        ));
    }

    items_with_order.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
    Ok(items_with_order.into_iter().map(|(_, dto)| dto).collect())
}

#[tauri::command]
pub async fn get_map_svg(
    app: tauri::AppHandle,
    map_id: String,
    svg_url: String,
) -> Result<String, String> {
    let safe_id: String = map_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();

    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("maps");
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;

    let cache_path = cache_dir.join(format!("{safe_id}.svg"));

    if cache_path.exists()
        && let Ok(svg) = fs::read_to_string(&cache_path)
        && svg.contains("<svg")
    {
        return Ok(svg);
    }

    let client = http_client()?;
    let response = client
        .get(&svg_url)
        .send()
        .await
        .map_err(|e| format!("SVG 다운로드 실패: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("SVG 서버 응답 오류: {}", response.status()));
    }

    let svg_text = response
        .text()
        .await
        .map_err(|e| format!("SVG 읽기 실패: {e}"))?;

    if !svg_text.contains("<svg") {
        return Err("유효한 SVG 파일이 아닙니다.".to_string());
    }

    let _ = write_file_atomic(&cache_path, svg_text.as_bytes());
    Ok(svg_text)
}

const MAPS_API_CACHE_VERSION: u32 = 2;
const MAPS_API_CACHE_TTL_SECS: u64 = 24 * 3600;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BtrStopDto {
    pub name: String,
    pub pos: [f64; 3],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExtractPointDto {
    pub id: String,
    pub raw_name: String,
    pub name_ko: String,
    pub name_en: String,
    pub faction: String,
    pub pos: [f64; 3],
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PveMapsSummary {
    pub schema_version: u32,
    pub id_to_norm: HashMap<String, String>,
    pub btr_stops: HashMap<String, Vec<BtrStopDto>>,
    pub extracts: HashMap<String, Vec<ExtractPointDto>>,
}

fn is_near_3d(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz <= tol * tol
}

fn resolve_map_text(
    dict: &HashMap<String, String>,
    raw_name: Option<&str>,
    id: &str,
    suffix: &str,
) -> Option<String> {
    if let Some(rn) = raw_name {
        if let Some(found) = dict.get(rn)
            && !found.trim().is_empty()
        {
            return Some(found.trim().to_string());
        }
    }
    if !id.is_empty() {
        let k1 = format!("{id} {suffix}");
        if let Some(found) = dict.get(&k1)
            && !found.trim().is_empty()
        {
            return Some(found.trim().to_string());
        }
        let k2 = format!("{id} {}", suffix.to_ascii_lowercase());
        if let Some(found) = dict.get(&k2)
            && !found.trim().is_empty()
        {
            return Some(found.trim().to_string());
        }
    }
    None
}

fn looks_like_translation_key(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return true;
    }
    if let Some((prefix, _)) = trimmed.split_once(' ')
        && prefix.len() >= 20
        && prefix.chars().all(|c| c.is_ascii_hexdigit())
    {
        return true;
    }
    false
}

fn lighthouse_fallback_btr_stops() -> Vec<BtrStopDto> {
    vec![
        BtrStopDto { name: "Northern Checkpoint".into(), pos: [106.0, 10.0, -955.0] },
        BtrStopDto { name: "WTP Building 1".into(), pos: [56.0, 10.0, -730.0] },
        BtrStopDto { name: "WTP Building 2".into(), pos: [-172.0, 10.0, -860.0] },
        BtrStopDto { name: "Village Crossroads".into(), pos: [-145.0, 10.0, -420.0] },
        BtrStopDto { name: "Construction".into(), pos: [42.0, 10.0, -325.0] },
        BtrStopDto { name: "UN Checkpoint".into(), pos: [38.0, 10.0, -120.0] },
        BtrStopDto { name: "Southern Road".into(), pos: [-288.0, 11.5, 420.0] },
        BtrStopDto { name: "Road to Lighthouse".into(), pos: [5.0, 10.0, 455.0] },
    ]
}

pub fn extract_maps_summary_from_values(
    maps_val: &Value,
    maps_ko: &HashMap<String, String>,
    maps_en: &HashMap<String, String>,
) -> PveMapsSummary {
    let mut summary = PveMapsSummary {
        schema_version: MAPS_API_CACHE_VERSION,
        ..Default::default()
    };

    let container = maps_val
        .get("data")
        .and_then(|d| d.get("maps"))
        .or_else(|| maps_val.get("maps"))
        .unwrap_or(maps_val);

    let mut raw_entries: Vec<(String, &Value)> = Vec::new();
    if let Some(obj) = container.as_object() {
        for (k, v) in obj {
            raw_entries.push((k.clone(), v));
        }
    } else if let Some(arr) = container.as_array() {
        for v in arr {
            let k = v
                .get("id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            raw_entries.push((k, v));
        }
    }

    // 변형 맵(night-factory, ground-zero-21 등)보다 원본 맵을 먼저 처리
    raw_entries.sort_by_key(|(k, v)| {
        let raw_norm = v
            .get("normalizedName")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        (variant_priority(raw_norm), raw_norm.to_string(), k.clone())
    });

    for (entry_key, item) in raw_entries {
        let item_id = item
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or(entry_key.as_str())
            .trim();
        let raw_norm = item
            .get("normalizedName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();

        let Some(norm_map_id) = normalize_api_map_id(raw_norm)
            .or_else(|| normalize_api_map_id(entry_key.as_str()))
        else {
            continue;
        };

        if !entry_key.is_empty() {
            summary
                .id_to_norm
                .insert(entry_key.clone(), norm_map_id.to_string());
        }
        if !item_id.is_empty() {
            summary
                .id_to_norm
                .insert(item_id.to_string(), norm_map_id.to_string());
        }
        if !raw_norm.is_empty() {
            summary
                .id_to_norm
                .insert(raw_norm.to_string(), norm_map_id.to_string());
        }

        // BTR 정류장 (MapViewer.tsx normalizeBtrStopKey가 영문명 기준 매칭이므로 EN 우선)
        if let Some(stops) = item.get("btrStops").and_then(|v| v.as_array()) {
            let bucket = summary
                .btr_stops
                .entry(norm_map_id.to_string())
                .or_default();
            for s in stops {
                let Some(pos) = parse_pos_xyz(s) else {
                    continue;
                };
                let sid = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let raw_name = s.get("name").and_then(|v| v.as_str()).map(str::trim);
                let name = resolve_map_text(maps_en, raw_name, sid, "Name")
                    .or_else(|| raw_name.filter(|r| !r.is_empty()).map(String::from))
                    .unwrap_or_default();
                if name.is_empty() {
                    continue;
                }
                let lower = name.to_ascii_lowercase();
                let dup = bucket
                    .iter()
                    .any(|e| e.name.to_ascii_lowercase() == lower && is_near_3d(e.pos, pos, 2.0));
                if !dup {
                    bucket.push(BtrStopDto { name, pos });
                }
            }
        }

        // 탈출구 좌표 (extract 퀘스트 핀 매칭용)
        if let Some(extracts) = item.get("extracts").and_then(|v| v.as_array()) {
            let bucket = summary
                .extracts
                .entry(norm_map_id.to_string())
                .or_default();
            for ex in extracts {
                let Some(pos) = parse_pos_xyz(ex) else {
                    continue;
                };
                let ex_id = ex
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let raw_name = ex
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let faction = ex
                    .get("faction")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();

                let raw_opt = if raw_name.is_empty() {
                    None
                } else {
                    Some(raw_name.as_str())
                };
                let fallback = if !looks_like_translation_key(&raw_name) {
                    raw_name.clone()
                } else {
                    ex_id.clone()
                };

                let name_en =
                    resolve_map_text(maps_en, raw_opt, &ex_id, "Name").unwrap_or_else(|| fallback.clone());
                let name_ko =
                    resolve_map_text(maps_ko, raw_opt, &ex_id, "Name").unwrap_or_else(|| name_en.clone());

                let dedup_key = name_en.to_ascii_lowercase();
                let dup = bucket.iter().any(|e| {
                    e.name_en.to_ascii_lowercase() == dedup_key && is_near_3d(e.pos, pos, 2.0)
                });
                if !dup {
                    bucket.push(ExtractPointDto {
                        id: ex_id,
                        raw_name,
                        name_ko,
                        name_en,
                        faction,
                        pos,
                    });
                }
            }
        }
    }

    summary.btr_stops.retain(|_, v| !v.is_empty());
    summary
        .btr_stops
        .entry("lighthouse".to_string())
        .or_insert_with(lighthouse_fallback_btr_stops);
    summary.extracts.retain(|_, v| !v.is_empty());
    summary
}

pub async fn load_pve_maps_summary(
    app: &tauri::AppHandle,
    force_refresh: bool,
) -> Result<PveMapsSummary, String> {
    let cache_dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
    let cache_path = cache_dir.join("maps_api_cache.json");

    let stale_cached = fs::read_to_string(&cache_path)
        .ok()
        .and_then(|t| serde_json::from_str::<PveMapsSummary>(&t).ok())
        .filter(|s| s.schema_version == MAPS_API_CACHE_VERSION && !s.id_to_norm.is_empty());

    if !force_refresh
        && let Some(ref cached) = stale_cached
        && let Ok(meta) = fs::metadata(&cache_path)
        && let Ok(modified) = meta.modified()
        && let Ok(age) = SystemTime::now().duration_since(modified)
        && age < Duration::from_secs(MAPS_API_CACHE_TTL_SECS)
    {
        return Ok(cached.clone());
    }

    let client = match json_api_client() {
        Ok(c) => c,
        Err(e) => return stale_cached.ok_or(e),
    };

    let c1 = client.clone();
    let c2 = client.clone();
    let c3 = client.clone();

    let t_maps = tauri::async_runtime::spawn(async move {
        fetch_json_text(&c1, "https://json.tarkov.dev/pve/maps").await
    });
    let t_ko = tauri::async_runtime::spawn(async move {
        fetch_json_text(&c2, "https://json.tarkov.dev/pve/maps_ko").await
    });
    let t_en = tauri::async_runtime::spawn(async move {
        fetch_json_text(&c3, "https://json.tarkov.dev/pve/maps_en").await
    });

    let fetched = async {
        let maps_text = t_maps
            .await
            .map_err(|e| format!("maps 요청 태스크 오류: {e}"))??;
        let ko_text = t_ko
            .await
            .map_err(|e| format!("maps_ko 요청 태스크 오류: {e}"))??;
        let en_text = t_en
            .await
            .map_err(|e| format!("maps_en 요청 태스크 오류: {e}"))??;

        let maps_val: Value =
            serde_json::from_str(&maps_text).map_err(|e| format!("pve/maps 파싱 실패: {e}"))?;
        let ko_val: Value =
            serde_json::from_str(&ko_text).map_err(|e| format!("pve/maps_ko 파싱 실패: {e}"))?;
        let en_val: Value =
            serde_json::from_str(&en_text).map_err(|e| format!("pve/maps_en 파싱 실패: {e}"))?;

        let summary = extract_maps_summary_from_values(
            &maps_val,
            &parse_translation_dict(&ko_val),
            &parse_translation_dict(&en_val),
        );
        if summary.id_to_norm.is_empty() {
            return Err("pve/maps 응답에서 유효한 맵 데이터를 찾지 못했습니다.".to_string());
        }
        Ok::<PveMapsSummary, String>(summary)
    }
    .await;

    match fetched {
        Ok(summary) => {
            if let Ok(json) = serde_json::to_string(&summary) {
                let _ = write_file_atomic(&cache_path, json.as_bytes());
            }
            Ok(summary)
        }
        Err(err) => {
            if let Some(cached) = stale_cached {
                Ok(cached)
            } else {
                Err(err)
            }
        }
    }
}

#[tauri::command]
pub async fn get_btr_stops(app: tauri::AppHandle) -> HashMap<String, Vec<BtrStopDto>> {
    load_pve_maps_summary(&app, false)
        .await
        .map(|s| s.btr_stops)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_api_variant_map_ids() {
        assert_eq!(normalize_api_map_id("night-factory"), Some("factory"));
        assert_eq!(normalize_api_map_id("ground-zero-21"), Some("ground-zero"));
        assert_eq!(
            normalize_api_map_id("ground-zero-tutorial"),
            Some("ground-zero")
        );
        assert_eq!(normalize_api_map_id("the-lab-dark"), Some("the-lab"));
        assert_eq!(
            normalize_api_map_id("streets-of-tarkov"),
            Some("streets-of-tarkov")
        );
    }

    #[test]
    fn parses_object_maps_dedupes_variants_and_keeps_en_btr_names() {
        let maps_val = serde_json::json!({
            "data": {
                "maps": {
                    "map_fac_day": {
                        "id": "map_fac_day",
                        "normalizedName": "factory",
                        "extracts": [
                            { "id": "ex1", "name": "ex1 Name", "faction": "shared", "position": { "x": 10.0, "y": 1.0, "z": 20.0 } }
                        ]
                    },
                    "map_fac_night": {
                        "id": "map_fac_night",
                        "normalizedName": "night-factory",
                        "extracts": [
                            { "id": "ex1_n", "name": "ex1 Name", "faction": "shared", "position": { "x": 10.2, "y": 1.0, "z": 20.1 } }
                        ]
                    },
                    "map_woods": {
                        "id": "map_woods",
                        "normalizedName": "woods",
                        "btrStops": [
                            { "id": "bs1", "name": "bs1 Name", "x": 5.0, "y": 0.0, "z": 6.0 }
                        ]
                    }
                }
            }
        });
        let maps_ko = HashMap::from([
            ("ex1 Name".to_string(), "게이트 3".to_string()),
            ("bs1 Name".to_string(), "구 제재소".to_string()),
        ]);
        let maps_en = HashMap::from([
            ("ex1 Name".to_string(), "Gate 3".to_string()),
            ("bs1 Name".to_string(), "Old Sawmill".to_string()),
        ]);

        let summary = extract_maps_summary_from_values(&maps_val, &maps_ko, &maps_en);
        assert_eq!(
            summary.id_to_norm.get("map_fac_night").map(String::as_str),
            Some("factory")
        );
        assert_eq!(summary.extracts["factory"].len(), 1);
        assert_eq!(summary.extracts["factory"][0].name_ko, "게이트 3");
        assert_eq!(summary.extracts["factory"][0].name_en, "Gate 3");
        assert_eq!(summary.btr_stops["woods"][0].name, "Old Sawmill");
    }
}