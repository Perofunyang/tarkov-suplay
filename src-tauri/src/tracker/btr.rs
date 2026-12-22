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
const STREETS_STOP_DURATION_SECS: i64 = 100;
const READY_BEFORE_DEPART_SECS: i64 = 10;
const AMBIGUOUS_MARGIN_SECS: i64 = 4;
const LIGHTHOUSE_STOP_DURATION_SECS: i64 = 70;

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

// ===== 등대 (Lighthouse) 3개 노선 (2026-12-22 실로그 기반 보정) =====
const LH_R1_NORTHERN: &[RouteLeg] = &[
    RouteLeg { from: "northernCheckpoint", to: "wtpBuilding1", drive_secs: 36 },
    RouteLeg { from: "wtpBuilding1", to: "construction", drive_secs: 36 },
    RouteLeg { from: "construction", to: "unCheckpoint", drive_secs: 26 },
    RouteLeg { from: "unCheckpoint", to: "roadToLighthouse", drive_secs: 55 },
    RouteLeg { from: "roadToLighthouse", to: "southernRoad", drive_secs: 48 },
    RouteLeg { from: "southernRoad", to: "villageCrossroads", drive_secs: 63 },
    RouteLeg { from: "villageCrossroads", to: "wtpBuilding2", drive_secs: 82 },
    RouteLeg { from: "wtpBuilding2", to: "northernCheckpoint", drive_secs: 42 },
];

const LH_R2_EASTERN: &[RouteLeg] = &[
    RouteLeg { from: "wtpBuilding2", to: "northernCheckpoint", drive_secs: 42 },
    RouteLeg { from: "northernCheckpoint", to: "wtpBuilding1", drive_secs: 36 },
    RouteLeg { from: "wtpBuilding1", to: "construction", drive_secs: 36 },
    RouteLeg { from: "construction", to: "unCheckpoint", drive_secs: 26 },
    RouteLeg { from: "unCheckpoint", to: "roadToLighthouse", drive_secs: 55 },
    RouteLeg { from: "roadToLighthouse", to: "southernRoad", drive_secs: 48 },
    RouteLeg { from: "southernRoad", to: "villageCrossroads", drive_secs: 63 },
    RouteLeg { from: "villageCrossroads", to: "wtpBuilding2", drive_secs: 82 },
];

const LH_R3_EASTERN: &[RouteLeg] = &[
    RouteLeg { from: "wtpBuilding2", to: "villageCrossroads", drive_secs: 82 },
    RouteLeg { from: "villageCrossroads", to: "construction", drive_secs: 40 },
    RouteLeg { from: "construction", to: "unCheckpoint", drive_secs: 26 },
    RouteLeg { from: "unCheckpoint", to: "roadToLighthouse", drive_secs: 55 },
    RouteLeg { from: "roadToLighthouse", to: "southernRoad", drive_secs: 48 },
    RouteLeg { from: "southernRoad", to: "wtpBuilding1", drive_secs: 105 },
    RouteLeg { from: "wtpBuilding1", to: "northernCheckpoint", drive_secs: 36 },
    RouteLeg { from: "northernCheckpoint", to: "wtpBuilding2", drive_secs: 42 },
];

const LIGHTHOUSE_ROUTES: &[BtrRoute] = &[
    BtrRoute { tag: "lh1", legs: LH_R1_NORTHERN },
    BtrRoute { tag: "lh2", legs: LH_R2_EASTERN },
    BtrRoute { tag: "lh3", legs: LH_R3_EASTERN },
];

// ===== 타르코프 시내 (Streets of Tarkov) 3개 노선 =====
const ST_R1_EXPO: &[RouteLeg] = &[
    RouteLeg { from: "oldScavCheckpoint", to: "pinewoodHotel", drive_secs: 42 },
    RouteLeg { from: "pinewoodHotel", to: "tram", drive_secs: 30 },
    RouteLeg { from: "tram", to: "rodinaCinema", drive_secs: 28 },
    RouteLeg { from: "rodinaCinema", to: "collapsedCrane", drive_secs: 55 },
    RouteLeg { from: "collapsedCrane", to: "oldScavCheckpoint", drive_secs: 35 },
];

const ST_R2_CRANE: &[RouteLeg] = &[
    RouteLeg { from: "collapsedCrane", to: "cityCenter", drive_secs: 34 },
    RouteLeg { from: "cityCenter", to: "rodinaCinema", drive_secs: 40 },
    RouteLeg { from: "rodinaCinema", to: "tram", drive_secs: 28 },
    RouteLeg { from: "tram", to: "pinewoodHotel", drive_secs: 30 },
    RouteLeg { from: "pinewoodHotel", to: "oldScavCheckpoint", drive_secs: 42 },
    RouteLeg { from: "oldScavCheckpoint", to: "collapsedCrane", drive_secs: 35 },
];

const ST_R3_CINEMA: &[RouteLeg] = &[
    RouteLeg { from: "rodinaCinema", to: "tram", drive_secs: 28 },
    RouteLeg { from: "tram", to: "pinewoodHotel", drive_secs: 30 },
    RouteLeg { from: "pinewoodHotel", to: "oldScavCheckpoint", drive_secs: 42 },
    RouteLeg { from: "oldScavCheckpoint", to: "collapsedCrane", drive_secs: 35 },
    RouteLeg { from: "collapsedCrane", to: "cityCenter", drive_secs: 34 },
    RouteLeg { from: "cityCenter", to: "rodinaCinema", drive_secs: 40 },
];

const STREETS_ROUTES: &[BtrRoute] = &[
    BtrRoute { tag: "st1", legs: ST_R1_EXPO },
    BtrRoute { tag: "st2", legs: ST_R2_CRANE },
    BtrRoute { tag: "st3", legs: ST_R3_CINEMA },
];

fn stop_ko(id: &str) -> &'static str {
    match id {
        "checkpoint" => "검문소",
        "sawmill" => "제재소",
        "junction" => "교차로",
        "scavBunker" => "스캐브 벙커",
        "sunkenVillage" => "침수 마을",
        "oldSawmill" => "구 제재소",
        "trainDepot" => "기차 차량기지",
        "emercomBase" => "에머컴 기지",
        "northernCheckpoint" => "북쪽 검문소",
        "wtpBuilding1" => "수처리장 1동",
        "wtpBuilding2" => "수처리장 2동",
        "construction" => "공사장",
        "unCheckpoint" => "UN 검문소",
        "roadToLighthouse" => "등대로 가는 길",
        "southernRoad" => "남부 도로",
        "villageCrossroads" => "마을 교차로",
        "oldScavCheckpoint" => "구 스캐브 검문소",
        "pinewoodHotel" => "파인우드 호텔",
        "tram" => "트램",
        "rodinaCinema" => "로디나 영화관",
        "collapsedCrane" => "무너진 크레인",
        "cityCenter" => "도심지",
        _ => "정류장",
    }
}

fn fmt_mm_ss(secs: i64) -> String {
    let s = secs.max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

enum RouteMatch<'a> {
    Exact(&'a BtrRoute),
    Ambiguous {
        common_from: Option<&'static str>,
        possible_tos: Vec<&'static str>,
    },
}

fn select_route_checked<'a>(
    routes: &'a [BtrRoute],
    signals: &[NaiveDateTime],
    stop_duration_secs: i64,
) -> RouteMatch<'a> {
    if signals.len() <= 1 {
        return RouteMatch::Ambiguous {
            common_from: None,
            possible_tos: Vec::new(),
        };
    }

    let scored: Vec<(&'a BtrRoute, i64)> = routes
        .iter()
        .map(|route| {
            let mut err = 0i64;
            for (idx, pair) in signals.windows(2).enumerate() {
                let observed = (pair[1] - pair[0]).num_seconds();
                let leg = route.legs[idx % route.legs.len()];
                let expected = READY_BEFORE_DEPART_SECS + leg.drive_secs + stop_duration_secs;
                err += (observed - expected).abs();
            }
            (route, err)
        })
        .collect();

    let min_err = scored.iter().map(|(_, e)| *e).min().unwrap_or(i64::MAX);
    let close: Vec<&'a BtrRoute> = scored
        .iter()
        .filter(|(_, e)| *e <= min_err + AMBIGUOUS_MARGIN_SECS)
        .map(|(r, _)| *r)
        .collect();

    let leg_idx = signals.len() - 1;
    let first_leg = close[0].legs[leg_idx % close[0].legs.len()];
    let all_same_from = close
        .iter()
        .all(|r| r.legs[leg_idx % r.legs.len()].from == first_leg.from);
    let all_same_to = close
        .iter()
        .all(|r| r.legs[leg_idx % r.legs.len()].to == first_leg.to);

    if all_same_from && all_same_to {
        return RouteMatch::Exact(close[0]);
    }

    let mut tos: Vec<&'static str> = Vec::new();
    for r in &close {
        let to = r.legs[leg_idx % r.legs.len()].to;
        if !tos.contains(&to) {
            tos.push(to);
        }
    }
    RouteMatch::Ambiguous {
        common_from: all_same_from.then_some(first_leg.from),
        possible_tos: tos,
    }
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
    if btr_spawned_at.is_none() && btr_ready_at.is_empty() {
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

    let (routes, stop_secs) = match map_id {
        "lighthouse" => (LIGHTHOUSE_ROUTES, LIGHTHOUSE_STOP_DURATION_SECS),
        "streets-of-tarkov" => (STREETS_ROUTES, STREETS_STOP_DURATION_SECS),
        _ => (WOODS_ROUTES, STOP_DURATION_SECS),
    };

    let matched = select_route_checked(routes, &signals, stop_secs);
    let route = match matched {
        RouteMatch::Exact(r) => r,
        RouteMatch::Ambiguous {
            common_from,
            possible_tos,
        } => {
            let summary = match common_from {
                Some(from_id) if !possible_tos.is_empty() => {
                    let next_labels: Vec<&str> = possible_tos.iter().map(|t| stop_ko(t)).collect();
                    format!(
                        "{} 출발 · 다음: {} (확정 대기)",
                        stop_ko(from_id),
                        next_labels.join(" / ")
                    )
                }
                _ => format!("경로 확인 대기 (신호 {}회)", signals.len()),
            };
            return Some(BtrEstimate {
                summary,
                detail: String::new(),
                phase: "waiting".to_string(),
                current_stop: common_from.map(String::from),
                next_stop: None,
                progress: 0.0,
                key: format!(
                    "amb|{}|{}|{}",
                    signals.len(),
                    common_from.unwrap_or(""),
                    latest.format("%H:%M:%S")
                ),
            });
        }
    };

    let leg = route.legs[(signals.len() - 1) % route.legs.len()];
    let elapsed = (now - latest).num_seconds().max(0);
    let arrive_at = READY_BEFORE_DEPART_SECS + leg.drive_secs;
    let depart_next_at = arrive_at + stop_secs;

    let (summary, phase, progress, current_stop, next_stop, tick_key) =
        if elapsed < READY_BEFORE_DEPART_SECS {
            let rem = READY_BEFORE_DEPART_SECS - elapsed;
            (
                format!("{} 출발 준비 · {}초", stop_ko(leg.from), rem),
                "ready",
                0.0,
                Some(leg.from.to_string()),
                Some(leg.to.to_string()),
                rem,
            )
        } else if elapsed < arrive_at {
            let rem = arrive_at - elapsed;
            let p = ((elapsed - READY_BEFORE_DEPART_SECS) as f64 / leg.drive_secs as f64)
                .clamp(0.05, 0.95);
            (
                format!(
                    "{} → {} 이동 중 · 도착 약 {}",
                    stop_ko(leg.from),
                    stop_ko(leg.to),
                    fmt_mm_ss(rem)
                ),
                "moving",
                p,
                Some(leg.from.to_string()),
                Some(leg.to.to_string()),
                rem,
            )
        } else if elapsed < depart_next_at {
            let rem = depart_next_at - elapsed;
            (
                format!("{} 정차 중 · 출발까지 약 {}", stop_ko(leg.to), fmt_mm_ss(rem)),
                "stopped",
                1.0,
                Some(leg.to.to_string()),
                Some(leg.to.to_string()),
                rem,
            )
        } else {
            (
                format!("{} 정차 중 · 출발 임박", stop_ko(leg.to)),
                "stopped",
                1.0,
                Some(leg.to.to_string()),
                Some(leg.to.to_string()),
                -1,
            )
        };

    let key = format!(
        "{}|{}|{}|{}|{}|{}",
        route.tag,
        phase,
        leg.from,
        leg.to,
        tick_key,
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
    }

    #[test]
    fn flags_woods_sawmill_tie_instead_of_guessing_scav_bunker() {
        let s1 = ts(10, 6, 0);
        let s2 = s1 + TimeDelta::seconds(175); // checkpoint -> sawmill (R1, R2, R5 모두 175초)
        let est = estimate_btr(BtrInput {
            map_id: "woods",
            ended: false,
            raid_started_at: Some(ts(10, 0, 0)),
            btr_spawned_at: Some(ts(10, 0, 5)),
            btr_ready_at: &[s1, s2],
            btr_taxi_at: &[],
            now: s2 + TimeDelta::seconds(20),
        })
        .unwrap();
        assert_eq!(est.phase, "waiting");
        assert_eq!(est.current_stop.as_deref(), Some("sawmill"));
        assert!(est.summary.contains("스캐브 벙커"));
        assert!(est.summary.contains("교차로"));
    }

    #[test]
    fn matches_observed_woods_r2_west_intervals_with_countdown() {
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
        assert_eq!(est.summary, "구 제재소 정차 중 · 출발까지 약 1:50");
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
        assert_eq!(est1.phase, "waiting");

        let s2 = s1 + TimeDelta::seconds(162);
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
        assert_eq!(est2.summary, "공사장 정차 중 · 출발까지 약 0:50");
        assert_eq!(est2.current_stop.as_deref(), Some("construction"));
    }

    #[test]
    fn tracks_streets_routes_and_stops() {
        let s1 = ts(20, 59, 36);
        let s2 = s1 + TimeDelta::seconds(138); // rodina -> tram (28 + 110)
        let s3 = s2 + TimeDelta::seconds(140); // tram -> pinewood (30 + 110)
        let est = estimate_btr(BtrInput {
            map_id: "streets-of-tarkov",
            ended: false,
            raid_started_at: Some(ts(20, 50, 0)),
            btr_spawned_at: Some(ts(20, 50, 5)),
            btr_ready_at: &[s1, s2, s3],
            btr_taxi_at: &[],
            now: s3 + TimeDelta::seconds(25),
        })
        .unwrap();
        assert_eq!(est.phase, "moving");
        assert_eq!(est.current_stop.as_deref(), Some("pinewoodHotel"));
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