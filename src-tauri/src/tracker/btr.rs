use chrono::NaiveDateTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BtrEstimate {
    pub summary: String,
    pub detail: String,
    pub phase: String,
    pub key: String,
}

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

fn woods_leg(
    from: &str,
    to: &str,
    travel_secs: i64,
    signal: NaiveDateTime,
    now: NaiveDateTime,
    key_prefix: &str,
) -> BtrEstimate {
    let elapsed = (now - signal).num_seconds().max(0);
    let ready_secs = 8;
    let (summary, phase) = if elapsed < ready_secs {
        (format!("{} 출발 준비", woods_stop_ko(from)), "ready")
    } else if elapsed < ready_secs + travel_secs {
        (
            format!("{} → {} 이동 중 (추정)", woods_stop_ko(from), woods_stop_ko(to)),
            "moving",
        )
    } else {
        (format!("{} 정차 중 (추정)", woods_stop_ko(to)), "stopped")
    };
    let detail = format!("마지막 출발 신호 {}", signal.format("%H:%M:%S"));
    let key = format!("{key_prefix}|{phase}|{}", signal.format("%H:%M:%S"));

    BtrEstimate {
        summary,
        detail,
        phase: phase.to_string(),
        key,
    }
}

pub fn estimate_btr(
    map_id: &str,
    ended: bool,
    btr_spawned_at: Option<NaiveDateTime>,
    btr_zone: &str,
    btr_ready_at: &[NaiveDateTime],
    btr_taxi_at: &[NaiveDateTime],
    now: NaiveDateTime,
) -> Option<BtrEstimate> {
    let has_btr_entity = btr_spawned_at.is_some();
    if !has_btr_entity && btr_ready_at.is_empty() {
        return None;
    }

    if ended {
        return Some(BtrEstimate {
            summary: "레이드 종료".to_string(),
            detail: String::new(),
            phase: "ended".to_string(),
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
            "순찰 확인 대기".to_string()
        } else {
            format!("순찰 중 · 출발 신호 {}회", signals.len())
        };
        let detail = signals
            .last()
            .map(|t| format!("마지막 출발 신호 {}", t.format("%H:%M:%S")))
            .unwrap_or_default();
        let key = format!("patrol|{}", signals.len());
        return Some(BtrEstimate {
            summary,
            detail,
            phase: "patrol".to_string(),
            key,
        });
    }

    if signals.is_empty() {
        let secs = btr_spawned_at
            .map(|a| (now - a).num_seconds().max(0))
            .unwrap_or(0);
        let is_checkpoint = matches!(
            btr_zone.to_ascii_lowercase().as_str(),
            "zonehouse" | "zoneminihouse" | "zoneroad"
        );
        let stop_label = if is_checkpoint { "검문소" } else { "첫 정류장" };
        let phase = if secs < 260 { "moving" } else { "stopped" };
        let summary = if secs < 260 {
            format!("{stop_label} 방면 이동 중 (추정)")
        } else {
            format!("{stop_label} 정차 중 (추정)")
        };
        return Some(BtrEstimate {
            summary,
            detail: "아직 출발 준비 신호가 없습니다.".to_string(),
            phase: phase.to_string(),
            key: format!("init|{is_checkpoint}|{phase}"),
        });
    }

    let latest = *signals.last().unwrap();
    let taxi_hit = btr_taxi_at
        .iter()
        .copied()
        .filter(|t| (*t - latest).num_seconds().abs() <= 15)
        .max();

    if let Some(taxi_at) = taxi_hit {
        return Some(BtrEstimate {
            summary: "승객 지정 경로 이동 중 (목적지 확인 불가)".to_string(),
            detail: format!(
                "택시 이용 {} · 자동 순환 추정 일시 중지",
                taxi_at.format("%H:%M:%S")
            ),
            phase: "taxi".to_string(),
            key: format!("taxi|{}", latest.format("%H:%M:%S")),
        });
    }

    let is_route2 = signals.len() >= 3 && (signals[2] - signals[1]).num_seconds() < 210;
    if is_route2 {
        let stops = [
            "checkpoint",
            "sawmill",
            "junction",
            "oldSawmill",
            "trainDepot",
            "emercomBase",
        ];
        let travel = [40, 30, 90, 55, 110, 90];
        let idx = (signals.len() - 1) % stops.len();
        let next_idx = (idx + 1) % stops.len();
        return Some(woods_leg(
            stops[idx],
            stops[next_idx],
            travel[idx],
            latest,
            now,
            "r2",
        ));
    }

    if signals.len() == 1 {
        return Some(woods_leg("checkpoint", "sawmill", 40, latest, now, "n1"));
    }
    if signals.len() == 2 {
        return Some(BtrEstimate {
            summary: "제재소 출발 · 교차로/스캐브 벙커 방면 (추정)".to_string(),
            detail: format!("마지막 출발 신호 {}", latest.format("%H:%M:%S")),
            phase: "moving".to_string(),
            key: format!("n2|{}", latest.format("%H:%M:%S")),
        });
    }
    if signals.len() == 3 {
        return Some(woods_leg("scavBunker", "sunkenVillage", 65, latest, now, "n3"));
    }
    if signals.len() == 4 {
        return Some(BtrEstimate {
            summary: "침수 마을 출발 · 구 제재소/기차 차량기지 방면 (추정)".to_string(),
            detail: format!("마지막 출발 신호 {}", latest.format("%H:%M:%S")),
            phase: "moving".to_string(),
            key: format!("n4|{}", latest.format("%H:%M:%S")),
        });
    }

    Some(BtrEstimate {
        summary: format!("북부 순환 노선 이동 중 · 신호 {}회 (추정)", signals.len()),
        detail: format!("마지막 출발 신호 {}", latest.format("%H:%M:%S")),
        phase: "moving".to_string(),
        key: format!("nm|{}", signals.len()),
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
    fn returns_none_when_no_btr_present() {
        assert!(estimate_btr("woods", false, None, "", &[], &[], ts(21, 0, 0)).is_none());
    }

    #[test]
    fn estimates_woods_leg_phases_and_taxi() {
        let spawn = ts(21, 0, 0);
        let sig1 = ts(21, 5, 0);

        let ready = estimate_btr(
            "woods",
            false,
            Some(spawn),
            "ZoneHouse",
            &[sig1],
            &[],
            sig1 + TimeDelta::seconds(3),
        )
        .unwrap();
        assert_eq!(ready.phase, "ready");
        assert!(ready.summary.contains("검문소"));

        let moving = estimate_btr(
            "woods",
            false,
            Some(spawn),
            "ZoneHouse",
            &[sig1],
            &[],
            sig1 + TimeDelta::seconds(20),
        )
        .unwrap();
        assert_eq!(moving.phase, "moving");
        assert!(moving.summary.contains("제재소"));

        let stopped = estimate_btr(
            "woods",
            false,
            Some(spawn),
            "ZoneHouse",
            &[sig1],
            &[],
            sig1 + TimeDelta::seconds(60),
        )
        .unwrap();
        assert_eq!(stopped.phase, "stopped");
        assert!(stopped.summary.contains("제재소"));

        let taxi = estimate_btr(
            "woods",
            false,
            Some(spawn),
            "ZoneHouse",
            &[sig1],
            &[sig1 + TimeDelta::seconds(5)],
            sig1 + TimeDelta::seconds(20),
        )
        .unwrap();
        assert_eq!(taxi.phase, "taxi");
    }

    #[test]
    fn detects_woods_route2_and_streets_patrol() {
        let spawn = ts(21, 0, 0);
        let s1 = ts(21, 5, 0);
        let s2 = ts(21, 7, 0);
        let s3 = ts(21, 9, 30); // s3 - s2 = 150s (< 210s -> route2)

        let r2 = estimate_btr(
            "woods",
            false,
            Some(spawn),
            "",
            &[s1, s2, s3],
            &[],
            s3 + TimeDelta::seconds(15),
        )
        .unwrap();
        assert_eq!(r2.phase, "moving");
        assert!(r2.key.starts_with("r2|"));

        let streets = estimate_btr(
            "streets-of-tarkov",
            false,
            Some(spawn),
            "",
            &[s1, s2],
            &[],
            s2 + TimeDelta::seconds(10),
        )
        .unwrap();
        assert_eq!(streets.phase, "patrol");
        assert!(streets.summary.contains("2회"));
    }
}