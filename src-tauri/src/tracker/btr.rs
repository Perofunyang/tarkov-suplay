use chrono::NaiveDateTime;

#[derive(Clone, Debug, PartialEq)]
pub struct BtrEstimate {
    pub summary: String,
    pub detail: String,
    pub phase: String,
    pub current_stop: Option<String>,
    pub next_stop: Option<String>,
    pub progress: f64,
    pub key: String,
}

pub struct BtrInput<'a> {
    pub map_id: &'a str,
    pub ended: bool,
    pub raid_started_at: Option<NaiveDateTime>,
    pub btr_spawned_at: Option<NaiveDateTime>,
    pub btr_ready_at: &'a [NaiveDateTime],
    pub btr_taxi_at: &'a [NaiveDateTime],
    pub now: NaiveDateTime,
}

#[derive(Clone, Copy)]
struct RouteLeg {
    from: &'static str,
    to: &'static str,
    drive_secs: i64,
}

#[derive(Clone, Copy)]
struct BtrRoute {
    tag: &'static str,
    legs: &'static [RouteLeg],
}

const STOP_DURATION_SECS: i64 = 120;
const READY_BEFORE_DEPART_SECS: i64 = 10;

// ===== 우드 (Woods) 5개 노선 =====
const R1_WEST_LEGS: &[RouteLeg] = &[
    RouteLeg { from: "checkpoint", to: "sawmill", drive_secs: 45 },
    RouteLeg { from: "sawmill", to: "scavBunker", drive_secs: 110 },
    RouteLeg { from: "scavBunker", to: "sunkenVillage", drive_secs: 65 },
    RouteLeg { from: "sunkenVillage", to: "oldSawmill", drive_secs: 100 },
    RouteLeg { from: "oldSawmill", to: "trainDepot", drive_secs: 50 },
    RouteLeg { from: "trainDepot", to: "checkpoint", drive_secs: 110 },
];

const R2_WEST_LEGS: &[RouteLeg] = &[
    RouteLeg { from: "checkpoint", to: "sawmill", drive_secs: 45 },
    RouteLeg { from: "sawmill", to: "junction", drive_secs: 57 },
    RouteLeg { from: "junction", to: "oldSawmill", drive_secs: 90 },
    RouteLeg { from: "oldSawmill", to: "trainDepot", drive_secs: 50 },
    RouteLeg { from: "trainDepot", to: "emercomBase", drive_secs: 100 },
    RouteLeg { from: "emercomBase", to: "checkpoint", drive_secs: 90 },
];

const R5_WEST_LEGS: &[RouteLeg] = &[
    RouteLeg { from: "checkpoint", to: "sawmill", drive_secs: 45 },
    RouteLeg { from: "sawmill", to: "scavBunker", drive_secs: 110 },
    RouteLeg { from: "scavBunker", to: "sunkenVillage", drive_secs: 65 },
    RouteLeg { from: "sunkenVillage", to: "trainDepot", drive_secs: 125 },
    RouteLeg { from: "trainDepot", to: "oldSawmill", drive_secs: 50 },
    RouteLeg { from: "oldSawmill", to: "junction", drive_secs: 90 },
    RouteLeg { from: "junction", to: "emercomBase", drive_secs: 100 },
    RouteLeg { from: "emercomBase", to: "checkpoint", drive_secs: 90 },
];

const R3_EAST_LEGS: &[RouteLeg] = &[
    RouteLeg { from: "oldSawmill", to: "trainDepot", drive_secs: 50 },
    RouteLeg { from: "trainDepot", to: "sunkenVillage", drive_secs: 125 },
    RouteLeg { from: "sunkenVillage", to: "scavBunker", drive_secs: 65 },
    RouteLeg { from: "scavBunker", to: "checkpoint", drive_secs: 105 },
    RouteLeg { from: "checkpoint", to: "sawmill", drive_secs: 45 },
    RouteLeg { from: "sawmill", to: "junction", drive_secs: 57 },
    RouteLeg { from: "junction", to: "oldSawmill", drive_secs: 90 },
];

const R4_EAST_LEGS: &[RouteLeg] = &[
    RouteLeg { from: "oldSawmill", to: "junction", drive_secs: 90 },
    RouteLeg { from: "junction", to: "sawmill", drive_secs: 57 },
    RouteLeg { from: "sawmill", to: "emercomBase", drive_secs: 75 },
    RouteLeg { from: "emercomBase", to: "trainDepot", drive_secs: 100 },
    RouteLeg { from: "trainDepot", to: "oldSawmill", drive_secs: 50 },
];

const WOODS_ROUTES: &[BtrRoute] = &[
    BtrRoute { tag: "w1", legs: R1_WEST_LEGS },
    BtrRoute { tag: "w2", legs: R2_WEST_LEGS },
    BtrRoute { tag: "w5", legs: R5_WEST_LEGS },
    BtrRoute { tag: "e3", legs: R3_EAST_LEGS },
    BtrRoute { tag: "e4", legs: R4_EAST_LEGS },
];

// ===== 등대 (Lighthouse) 3개 노선 =====
const LH_R1_NORTHERN: &[RouteLeg] = &[
    RouteLeg { from: "northernCheckpoint", to: "wtpBuilding1", drive_secs: 35 },
    RouteLeg { from: "wtpBuilding1", to: "construction", drive_secs: 55 },
    RouteLeg { from: "construction", to: "unCheckpoint", drive_secs: 45 },
    RouteLeg { from: "unCheckpoint", to: "roadToLighthouse", drive_secs: 55 },
    RouteLeg { from: "roadToLighthouse", to: "southernRoad", drive_secs: 45 },
    RouteLeg { from: "southernRoad", to: "villageCrossroads", drive_secs: 75 },
    RouteLeg { from: "villageCrossroads", to: "wtpBuilding2", drive_secs: 85 },
    RouteLeg { from: "wtpBuilding2", to: "northernCheckpoint", drive_secs: 40 },
];

const LH_R2_EASTERN: &[RouteLeg] = &[
    RouteLeg { from: "wtpBuilding2", to: "northernCheckpoint", drive_secs: 40 },
    RouteLeg { from: "northernCheckpoint", to: "wtpBuilding1", drive_secs: 35 },
    RouteLeg { from: "wtpBuilding1", to: "construction", drive_secs: 55 },
    RouteLeg { from: "construction", to: "unCheckpoint", drive_secs: 45 },
    RouteLeg { from: "unCheckpoint", to: "roadToLighthouse", drive_secs: 55 },
    RouteLeg { from: "roadToLighthouse", to: "southernRoad", drive_secs: 45 },
    RouteLeg { from: "southernRoad", to: "villageCrossroads", drive_secs: 75 },
    RouteLeg { from: "villageCrossroads", to: "wtpBuilding2", drive_secs: 85 },
];

const LH_R3_EASTERN: &[RouteLeg] = &[
    RouteLeg { from: "wtpBuilding2", to: "villageCrossroads", drive_secs: 85 },
    RouteLeg { from: "villageCrossroads", to: "construction", drive_secs: 40 },
    RouteLeg { from: "construction", to: "unCheckpoint", drive_secs: 45 },
    RouteLeg { from: "unCheckpoint", to: "roadToLighthouse", drive_secs: 55 },
    RouteLeg { from: "roadToLighthouse", to: "southernRoad", drive_secs: 45 },
    RouteLeg { from: "southernRoad", to: "wtpBuilding1", drive_secs: 125 },
    RouteLeg { from: "wtpBuilding1", to: "northernCheckpoint", drive_secs: 35 },
    RouteLeg { from: "northernCheckpoint", to: "wtpBuilding2", drive_secs: 40 },
];

const LIGHTHOUSE_ROUTES: &[BtrRoute] = &[
    BtrRoute { tag: "lh1", legs: LH_R1_NORTHERN },
    BtrRoute { tag: "lh2", legs: LH_R2_EASTERN },
    BtrRoute { tag: "lh3", legs: LH_R3_EASTERN },
];

fn stop_ko(id: &str) -> &'static str {
    match id {
        // Woods
        "checkpoint" => "검문소",
        "sawmill" => "제재소",
        "junction" => "교차로",
        "scavBunker" => "스캐브 벙커",
        "sunkenVillage" => "침수 마을",
        "oldSawmill" => "구 제재소",
        "trainDepot" => "기차 차량기지",
        "emercomBase" => "에머컴 기지",
        // Lighthouse
        "northernCheckpoint" => "북쪽 검문소",
        "wtpBuilding1" => "수처리장 1동",
        "wtpBuilding2" => "수처리장 2동",
        "construction" => "공사장",
        "unCheckpoint" => "UN 검문소",
        "roadToLighthouse" => "등대로 가는 길",
        "southernRoad" => "남부 도로",
        "villageCrossroads" => "마을 교차로",
        _ => "정류장",
    }
}

fn select_route<'a>(
    routes: &'a [BtrRoute],
    signals: &[NaiveDateTime],
    default_idx: usize,
) -> &'a BtrRoute {
    if signals.len() <= 1 {
        return &routes[default_idx];
    }

    let mut best = &routes[default_idx];
    let mut best_err = i64::MAX;

    for route in routes {
        let mut err = 0i64;
        for (idx, pair) in signals.windows(2).enumerate() {
            let observed = (pair[1] - pair[0]).num_seconds();
            let leg = route.legs[idx % route.legs.len()];
            let expected = READY_BEFORE_DEPART_SECS + leg.drive_secs + STOP_DURATION_SECS;
            err += (observed - expected).abs();
        }
        if err < best_err {
            best_err = err;
            best = route;
        }
    }

    best
}

pub fn estimate_btr(input: BtrInput<'_>) -> Option<BtrEstimate> {
    let BtrInput {
        map_id,
        ended,
        raid_started_at,
        btr_spawned_at,
        btr_ready_at,
        btr_taxi_at,
        now,
    } = input;

    if !matches!(map_id, "woods" | "streets-of-tarkov" | "lighthouse") {
        return None;
    }

    let has_btr_entity = btr_spawned_at.is_some();
    if !has_btr_entity && btr_ready_at.is_empty() {
        return None;
    }

    if ended {
        return Some(BtrEstimate {
            summary: "레이드 종료".to_string(),
            detail: String::new(),
            phase: "ended".to_string(),
            current_stop: None,
            next_stop: None,
            progress: 0.0,
            key: "ended".to_string(),
        });
    }

    let mut signals: Vec<NaiveDateTime> = btr_ready_at
        .iter()
        .copied()
        .filter(|t| btr_spawned_at.is_none_or(|a| *t >= a))
        .collect();
    signals.sort();

    if map_id == "streets-of-tarkov" {
        let summary = if signals.is_empty() {
            "진입 대기 중".to_string()
        } else {
            format!("순찰 중 · 이동 {}회", signals.len())
        };
        let key = format!("patrol|{}", signals.len());
        return Some(BtrEstimate {
            summary,
            detail: String::new(),
            phase: if signals.is_empty() {
                "waiting".to_string()
            } else {
                "patrol".to_string()
            },
            current_stop: None,
            next_stop: None,
            progress: 0.0,
            key,
        });
    }

    if signals.is_empty() {
        let ref_time = raid_started_at.or(btr_spawned_at);
        let secs = ref_time.map(|a| (now - a).num_seconds().max(0)).unwrap_or(0);
        let summary = if secs < 240 {
            "진입 대기 중".to_string()
        } else {
            "첫 정류장 접근·정차 중".to_string()
        };
        return Some(BtrEstimate {
            summary,
            detail: String::new(),
            phase: "waiting".to_string(),
            current_stop: None,
            next_stop: None,
            progress: 0.0,
            key: format!("wait|{}", if secs < 240 { 0 } else { 1 }),
        });
    }

    let first_sig = signals[0];
    let latest = *signals.last().unwrap();
    let taxi_after_start = btr_taxi_at
        .iter()
        .copied()
        .filter(|t| (*t - first_sig).num_seconds() >= -15)
        .max();

    if taxi_after_start.is_some() {
        return Some(BtrEstimate {
            summary: "택시 이용 중 · 경로 추정 보류".to_string(),
            detail: String::new(),
            phase: "taxi".to_string(),
            current_stop: None,
            next_stop: None,
            progress: 0.0,
            key: format!("taxi|{}", latest.format("%H:%M:%S")),
        });
    }

    let route = if map_id == "lighthouse" {
        select_route(LIGHTHOUSE_ROUTES, &signals, 0)
    } else {
        select_route(WOODS_ROUTES, &signals, 1)
    };
    let leg = route.legs[(signals.len() - 1) % route.legs.len()];
    let elapsed = (now - latest).num_seconds().max(0);

    let (summary, phase, progress, current_stop, next_stop) = if elapsed < READY_BEFORE_DEPART_SECS
    {
        (
            format!("{} 출발 준비", stop_ko(leg.from)),
            "ready",
            0.0,
            Some(leg.from.to_string()),
            Some(leg.to.to_string()),
        )
    } else if elapsed < READY_BEFORE_DEPART_SECS + leg.drive_secs {
        let p = ((elapsed - READY_BEFORE_DEPART_SECS) as f64 / leg.drive_secs as f64)
            .clamp(0.05, 0.95);
        (
            format!("{} → {} 이동 중", stop_ko(leg.from), stop_ko(leg.to)),
            "moving",
            p,
            Some(leg.from.to_string()),
            Some(leg.to.to_string()),
        )
    } else {
        (
            format!("{} 정차 중", stop_ko(leg.to)),
            "stopped",
            1.0,
            Some(leg.to.to_string()),
            Some(leg.to.to_string()),
        )
    };

    let progress_bucket = (progress * 10.0).round() as i32;
    let key = format!(
        "{}|{}|{}|{}|{progress_bucket}|{}",
        route.tag,
        phase,
        leg.from,
        leg.to,
        latest.format("%H:%M:%S")
    );

    Some(BtrEstimate {
        summary,
        detail: String::new(),
        phase: phase.to_string(),
        current_stop,
        next_stop,
        progress,
        key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, NaiveTime, TimeDelta};

    fn ts(h: u32, m: u32, s: u32) -> NaiveDateTime {
        NaiveDateTime::new(
            NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
            NaiveTime::from_hms_opt(h, m, s).unwrap(),
        )
    }

    #[test]
    fn hides_btr_on_non_btr_maps_and_waits_before_first_signal() {
        assert!(
            estimate_btr(BtrInput {
                map_id: "the-lab",
                ended: false,
                raid_started_at: Some(ts(10, 0, 0)),
                btr_spawned_at: Some(ts(10, 0, 4)),
                btr_ready_at: &[],
                btr_taxi_at: &[],
                now: ts(10, 1, 0),
            })
            .is_none()
        );

        let wait = estimate_btr(BtrInput {
            map_id: "woods",
            ended: false,
            raid_started_at: Some(ts(10, 0, 0)),
            btr_spawned_at: Some(ts(10, 0, 4)),
            btr_ready_at: &[],
            btr_taxi_at: &[],
            now: ts(10, 0, 30),
        })
        .unwrap();
        assert_eq!(wait.phase, "waiting");
        assert_eq!(wait.summary, "진입 대기 중");

        let wait_late = estimate_btr(BtrInput {
            map_id: "lighthouse",
            ended: false,
            raid_started_at: Some(ts(10, 0, 0)),
            btr_spawned_at: Some(ts(10, 0, 4)),
            btr_ready_at: &[],
            btr_taxi_at: &[],
            now: ts(10, 5, 0),
        })
        .unwrap();
        assert_eq!(wait_late.summary, "첫 정류장 접근·정차 중");
    }

    #[test]
    fn matches_observed_woods_r2_west_intervals() {
        let s1 = ts(10, 6, 13);
        let s2 = ts(10, 9, 1);
        let s3 = ts(10, 11, 58);

        let est = estimate_btr(BtrInput {
            map_id: "woods",
            ended: false,
            raid_started_at: Some(ts(9, 58, 46)),
            btr_spawned_at: Some(ts(9, 58, 50)),
            btr_ready_at: &[s1, s2, s3],
            btr_taxi_at: &[],
            now: s3 + TimeDelta::seconds(110),
        })
        .unwrap();
        assert_eq!(est.phase, "stopped");
        assert_eq!(est.summary, "구 제재소 정차 중");
        assert_eq!(est.current_stop.as_deref(), Some("oldSawmill"));
    }

    #[test]
    fn tracks_lighthouse_routes_and_stops() {
        let s1 = ts(10, 6, 0);
        let est1 = estimate_btr(BtrInput {
            map_id: "lighthouse",
            ended: false,
            raid_started_at: Some(ts(10, 0, 0)),
            btr_spawned_at: Some(ts(10, 0, 5)),
            btr_ready_at: &[s1],
            btr_taxi_at: &[],
            now: s1 + TimeDelta::seconds(20),
        })
        .unwrap();
        assert_eq!(est1.phase, "moving");
        assert_eq!(est1.summary, "북쪽 검문소 → 수처리장 1동 이동 중");
        assert_eq!(est1.current_stop.as_deref(), Some("northernCheckpoint"));

        // 215s interval fits R3 Eastern (85s + 120s + 10s = 215s) -> next leg is villageCrossroads -> construction
        let s2 = s1 + TimeDelta::seconds(215);
        let est2 = estimate_btr(BtrInput {
            map_id: "lighthouse",
            ended: false,
            raid_started_at: Some(ts(10, 0, 0)),
            btr_spawned_at: Some(ts(10, 0, 5)),
            btr_ready_at: &[s1, s2],
            btr_taxi_at: &[],
            now: s2 + TimeDelta::seconds(70),
        })
        .unwrap();
        assert_eq!(est2.phase, "stopped");
        assert_eq!(est2.summary, "공사장 정차 중");
        assert_eq!(est2.current_stop.as_deref(), Some("construction"));
    }

    #[test]
    fn stops_route_prediction_after_player_taxi() {
        let s1 = ts(10, 6, 13);
        let s4 = ts(10, 15, 30);
        let est = estimate_btr(BtrInput {
            map_id: "woods",
            ended: false,
            raid_started_at: None,
            btr_spawned_at: Some(ts(9, 58, 50)),
            btr_ready_at: &[s1, s4],
            btr_taxi_at: &[s4],
            now: s4 + TimeDelta::seconds(20),
        })
        .unwrap();
        assert_eq!(est.phase, "taxi");
        assert!(est.current_stop.is_none());
    }
}