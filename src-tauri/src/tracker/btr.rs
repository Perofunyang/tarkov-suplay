use chrono::NaiveDateTime;

#[derive(Clone, Debug, PartialEq)]
pub struct BtrEstimate {
    pub summary: String,
    pub detail: String,
    pub phase: String,
    pub current_stop: Option<String>,
    pub next_stop: Option<String>,
    pub progress: f64,
    pub spawn_side: String,
    pub key: String,
}

pub struct BtrInput<'a> {
    pub map_id: &'a str,
    pub ended: bool,
    pub raid_started_at: Option<NaiveDateTime>,
    pub btr_spawned_at: Option<NaiveDateTime>,
    pub btr_ready_at: &'a [NaiveDateTime],
    pub btr_taxi_at: &'a [NaiveDateTime],
    pub spawn_side_override: &'a str,
    pub now: NaiveDateTime,
}

#[derive(Clone, Copy)]
struct RouteLeg {
    from: &'static str,
    to: &'static str,
    drive_secs: i64,
}

#[derive(Clone, Copy)]
struct WoodsRoute {
    side: &'static str,
    legs: &'static [RouteLeg],
}

const STOP_DURATION_SECS: i64 = 120;
const READY_BEFORE_DEPART_SECS: i64 = 10;

const R1_WEST_LEGS: &[RouteLeg] = &[
    RouteLeg { from: "checkpoint", to: "sawmill", drive_secs: 47 },
    RouteLeg { from: "sawmill", to: "scavBunker", drive_secs: 110 },
    RouteLeg { from: "scavBunker", to: "sunkenVillage", drive_secs: 65 },
    RouteLeg { from: "sunkenVillage", to: "oldSawmill", drive_secs: 100 },
    RouteLeg { from: "oldSawmill", to: "trainDepot", drive_secs: 50 },
    RouteLeg { from: "trainDepot", to: "checkpoint", drive_secs: 110 },
];

const R2_WEST_LEGS: &[RouteLeg] = &[
    RouteLeg { from: "checkpoint", to: "sawmill", drive_secs: 47 },
    RouteLeg { from: "sawmill", to: "junction", drive_secs: 57 },
    RouteLeg { from: "junction", to: "oldSawmill", drive_secs: 90 },
    RouteLeg { from: "oldSawmill", to: "trainDepot", drive_secs: 50 },
    RouteLeg { from: "trainDepot", to: "emercomBase", drive_secs: 100 },
    RouteLeg { from: "emercomBase", to: "checkpoint", drive_secs: 90 },
];

const R5_WEST_LEGS: &[RouteLeg] = &[
    RouteLeg { from: "checkpoint", to: "sawmill", drive_secs: 47 },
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
    RouteLeg { from: "checkpoint", to: "sawmill", drive_secs: 47 },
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

const WOODS_ROUTES: &[WoodsRoute] = &[
    WoodsRoute { side: "west", legs: R1_WEST_LEGS },
    WoodsRoute { side: "west", legs: R2_WEST_LEGS },
    WoodsRoute { side: "west", legs: R5_WEST_LEGS },
    WoodsRoute { side: "east", legs: R3_EAST_LEGS },
    WoodsRoute { side: "east", legs: R4_EAST_LEGS },
];

fn woods_stop_ko(id: &str) -> &'static str {
    match id {
        "checkpoint" => "검문소",
        "sawmill" => "제재소",
        "junction" => "교차로",
        "scavBunker" => "스캐브 벙커",
        "sunkenVillage" => "침수 마을",
        "oldSawmill" => "구 제재소",
        "trainDepot" => "기차 차량기지",
        "emercomBase" => "에머컴 기지",
        _ => "정류장",
    }
}

fn select_woods_route(signals: &[NaiveDateTime], side_override: &str) -> &'static WoodsRoute {
    let candidates: Vec<&WoodsRoute> = WOODS_ROUTES
        .iter()
        .filter(|r| match side_override {
            "west" => r.side == "west",
            "east" => r.side == "east",
            _ => true,
        })
        .collect();

    if signals.len() <= 1 {
        return candidates
            .iter()
            .copied()
            .find(|r| std::ptr::eq(*r, &WOODS_ROUTES[1]))
            .unwrap_or(candidates[0]);
    }

    let mut best = candidates[0];
    let mut best_err = i64::MAX;

    for route in candidates {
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
        spawn_side_override,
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
            spawn_side: "unknown".to_string(),
            key: "ended".to_string(),
        });
    }

    let mut signals: Vec<NaiveDateTime> = btr_ready_at
        .iter()
        .copied()
        .filter(|t| btr_spawned_at.is_none_or(|a| *t >= a))
        .collect();
    signals.sort();

    if map_id != "woods" {
        let summary = if signals.is_empty() {
            "순찰·진입 대기 중".to_string()
        } else {
            format!("순찰 중 · 출발 신호 {}회", signals.len())
        };
        let detail = signals
            .last()
            .map(|t| format!("마지막 출발 신호 {}", t.format("%H:%M:%S")))
            .unwrap_or_else(|| "첫 출발 신호 대기 중".to_string());
        let key = format!("patrol|{}", signals.len());
        return Some(BtrEstimate {
            summary,
            detail,
            phase: if signals.is_empty() {
                "waiting".to_string()
            } else {
                "patrol".to_string()
            },
            current_stop: None,
            next_stop: None,
            progress: 0.0,
            spawn_side: "unknown".to_string(),
            key,
        });
    }

    if signals.is_empty() {
        let ref_time = raid_started_at.or(btr_spawned_at);
        let secs = ref_time.map(|a| (now - a).num_seconds().max(0)).unwrap_or(0);
        let summary = if secs < 240 {
            "진입 대기 중 (보통 4~7분 내 첫 출발)".to_string()
        } else {
            "첫 정류장 접근/정차 중 (신호 대기)".to_string()
        };
        return Some(BtrEstimate {
            summary,
            detail: "첫 출발 신호 수신 시 지도에 핀을 표시합니다.".to_string(),
            phase: "waiting".to_string(),
            current_stop: None,
            next_stop: None,
            progress: 0.0,
            spawn_side: "unknown".to_string(),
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

    if let Some(taxi_at) = taxi_after_start {
        return Some(BtrEstimate {
            summary: "택시 이용 감지 · 자유 경로 운행 중".to_string(),
            detail: format!(
                "택시 탑승 {} · 이후 순환 추정 보류",
                taxi_at.format("%H:%M:%S")
            ),
            phase: "taxi".to_string(),
            current_stop: None,
            next_stop: None,
            progress: 0.0,
            spawn_side: "unknown".to_string(),
            key: format!("taxi|{}", latest.format("%H:%M:%S")),
        });
    }

    let route = select_woods_route(&signals, spawn_side_override);
    let leg = route.legs[(signals.len() - 1) % route.legs.len()];
    let elapsed = (now - latest).num_seconds().max(0);

    let (summary, phase, progress, current_stop, next_stop) = if elapsed < READY_BEFORE_DEPART_SECS
    {
        (
            format!("{} 출발 준비", woods_stop_ko(leg.from)),
            "ready",
            0.0,
            Some(leg.from.to_string()),
            Some(leg.to.to_string()),
        )
    } else if elapsed < READY_BEFORE_DEPART_SECS + leg.drive_secs {
        let p = ((elapsed - READY_BEFORE_DEPART_SECS) as f64 / leg.drive_secs as f64)
            .clamp(0.05, 0.95);
        (
            format!(
                "{} → {} 이동 중 (추정)",
                woods_stop_ko(leg.from),
                woods_stop_ko(leg.to)
            ),
            "moving",
            p,
            Some(leg.from.to_string()),
            Some(leg.to.to_string()),
        )
    } else {
        (
            format!("{} 정차 중 (추정)", woods_stop_ko(leg.to)),
            "stopped",
            1.0,
            Some(leg.to.to_string()),
            Some(leg.to.to_string()),
        )
    };

    let side_hint = if signals.len() == 1 && spawn_side_override == "auto" {
        " · 동쪽 시작이면 전환"
    } else {
        ""
    };
    let detail = format!("마지막 출발 신호 {}{side_hint}", latest.format("%H:%M:%S"));
    let progress_bucket = (progress * 10.0).round() as i32;
    let key = format!(
        "{}|{}|{}|{}|{progress_bucket}|{}",
        route.side,
        phase,
        leg.from,
        leg.to,
        latest.format("%H:%M:%S")
    );

    Some(BtrEstimate {
        summary,
        detail,
        phase: phase.to_string(),
        current_stop,
        next_stop,
        progress,
        spawn_side: route.side.to_string(),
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
                spawn_side_override: "auto",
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
            spawn_side_override: "auto",
            now: ts(10, 0, 30),
        })
        .unwrap();
        assert_eq!(wait.phase, "waiting");
        assert!(wait.current_stop.is_none());
    }

    #[test]
    fn matches_observed_woods_r2_west_intervals_and_east_override() {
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
            spawn_side_override: "auto",
            now: s3 + TimeDelta::seconds(110),
        })
        .unwrap();
        assert_eq!(est.phase, "stopped");
        assert_eq!(est.current_stop.as_deref(), Some("oldSawmill"));

        let east = estimate_btr(BtrInput {
            map_id: "woods",
            ended: false,
            raid_started_at: Some(ts(9, 58, 46)),
            btr_spawned_at: Some(ts(9, 58, 50)),
            btr_ready_at: &[s1],
            btr_taxi_at: &[],
            spawn_side_override: "east",
            now: s1 + TimeDelta::seconds(3),
        })
        .unwrap();
        assert_eq!(east.spawn_side, "east");
        assert_eq!(east.current_stop.as_deref(), Some("oldSawmill"));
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
            spawn_side_override: "auto",
            now: s4 + TimeDelta::seconds(20),
        })
        .unwrap();
        assert_eq!(est.phase, "taxi");
        assert!(est.current_stop.is_none());
    }
}