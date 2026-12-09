use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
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
    bounds: Vec<Vec<serde_json::Value>>,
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

fn parse_extent_bounds(raw: &[Vec<serde_json::Value>]) -> Vec<[[f64; 2]; 2]> {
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
        "ground-zero" => ("그라운드 제로 (Ground Zero)", 2, vec!["ground-zero", "groundzero", "sandbox"]),
        "woods" => ("삼림 (Woods)", 3, vec!["woods"]),
        "shoreline" => ("해안선 (Shoreline)", 4, vec!["shoreline"]),
        "interchange" => ("인터체인지 (Interchange)", 5, vec!["interchange", "shopping_mall"]),
        "factory" => ("공장 (Factory)", 6, vec!["factory"]),
        "reserve" => ("리저브 (Reserve)", 7, vec!["reserve", "rezervbase"]),
        "lighthouse" => ("등대 (Lighthouse)", 8, vec!["lighthouse"]),
        "streets-of-tarkov" | "streets" => ("타르코프 시내 (Streets)", 9, vec!["streets", "streets-of-tarkov", "tarkovstreets"]),
        "the-lab" | "labs" => ("연구소 (Labs)", 10, vec!["labs", "the-lab", "laboratory"]),
        "terminal" => ("터미널 (Terminal)", 11, vec!["terminal"]),
        "the-labyrinth" | "labyrinth" => ("미궁 (The Labyrinth)", 12, vec!["labyrinth", "the-labyrinth", "labrys"]),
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
        "labs" | "the-lab" | "laboratory" | "laboratory_day" | "laboratory_night" => Some("the-lab"),
        "lighthouse" => Some("lighthouse"),
        "streets" | "streets-of-tarkov" | "tarkovstreets" | "city" => Some("streets-of-tarkov"),
        "groundzero" | "ground-zero" | "ground_zero" | "sandbox" | "sandbox_high" => Some("ground-zero"),
        "factory" | "factory4" | "factory4_day" | "factory4_night" | "factory_day" | "factory_night" => Some("factory"),
        "terminal" | "terminal_ui" => Some("terminal"),
        "labyrinth" | "the-labyrinth" | "labrys" => Some("the-labyrinth"),
        "icebreaker" | "boreas" => Some("icebreaker"),
        _ => None,
    }
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP 클라이언트 초기화 실패: {e}"))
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
            let text = resp.text().await.map_err(|e| format!("maps.json 읽기 실패: {e}"))?;
            let _ = fs::write(&cache_path, &text);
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

    let _ = fs::write(&cache_path, &svg_text);
    Ok(svg_text)
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BtrStopDto {
    pub name: String,
    pub pos: [f64; 3],
}

fn extract_btr_stops_from_value(val: &serde_json::Value) -> HashMap<String, Vec<BtrStopDto>> {
    let mut out = HashMap::new();
    let maps_arr = val
        .get("data")
        .and_then(|d| d.get("maps"))
        .and_then(|m| m.as_array())
        .or_else(|| val.get("maps").and_then(|m| m.as_array()))
        .or_else(|| val.as_array());

    let Some(items) = maps_arr else {
        return out;
    };

    for item in items {
        let Some(norm) = item.get("normalizedName").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(stops) = item.get("btrStops").and_then(|v| v.as_array()) else {
            continue;
        };
        let mut parsed = Vec::new();
        for s in stops {
            let name = s
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let x = s.get("x").and_then(|v| v.as_f64());
            let y = s.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let z = s.get("z").and_then(|v| v.as_f64());
            if !name.is_empty()
                && let (Some(xv), Some(zv)) = (x, z)
            {
                parsed.push(BtrStopDto {
                    name,
                    pos: [xv, y, zv],
                });
            }
        }
        if !parsed.is_empty() {
            out.insert(norm.to_string(), parsed);
        }
    }
    out
}

#[tauri::command]
pub async fn get_btr_stops(app: tauri::AppHandle) -> HashMap<String, Vec<BtrStopDto>> {
    let Ok(cache_dir) = app.path().app_cache_dir() else {
        return HashMap::new();
    };
    let _ = fs::create_dir_all(&cache_dir);
    let cache_path = cache_dir.join("btr_stops.json");

    if let Ok(meta) = fs::metadata(&cache_path)
        && let Ok(modified) = meta.modified()
        && let Ok(age) = SystemTime::now().duration_since(modified)
        && age < Duration::from_secs(7 * 24 * 3600)
        && let Ok(text) = fs::read_to_string(&cache_path)
        && let Ok(cached) = serde_json::from_str::<HashMap<String, Vec<BtrStopDto>>>(&text)
        && !cached.is_empty()
    {
        return cached;
    }

    if let Ok(client) = Client::builder().timeout(Duration::from_secs(4)).build() {
        let body = r#"{"query":"{ maps(lang: en) { normalizedName btrStops { name x y z } } }"}"#;
        if let Ok(resp) = client
            .post("https://api.tarkov.dev/graphql")
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .await
            && resp.status().is_success()
            && let Ok(text) = resp.text().await
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
        {
            let parsed = extract_btr_stops_from_value(&val);
            if !parsed.is_empty() {
                if let Ok(json) = serde_json::to_string(&parsed) {
                    let _ = fs::write(&cache_path, json);
                }
                return parsed;
            }
        }
    }

    if let Ok(client) = Client::builder()
        .http1_only()
        .timeout(Duration::from_secs(5))
        .build()
        && let Ok(resp) = client.get("https://json.tarkov.dev/pve/maps").send().await
        && resp.status().is_success()
        && let Ok(text) = resp.text().await
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let parsed = extract_btr_stops_from_value(&val);
        if !parsed.is_empty() {
            if let Ok(json) = serde_json::to_string(&parsed) {
                let _ = fs::write(&cache_path, json);
            }
            return parsed;
        }
    }

    fs::read_to_string(&cache_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}