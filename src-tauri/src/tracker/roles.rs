pub fn korean_role_name(role: &str) -> String {
    match role.to_ascii_lowercase().as_str() {
        "bosskilla" => "킬라".to_string(),
        "bosskillaagro" => "킬라 (미궁)".to_string(),
        "bosstagilla" => "타길라".to_string(),
        "bosstagillaagro" => "섀도우 오브 타길라".to_string(),
        "bossbully" => "르샬라".to_string(),
        "bossbullyblackdiv" => "블랙 디비전 (보스)".to_string(),
        "followerbullyblackdiv" => "블랙 디비전 호위".to_string(),
        "blackdivision" | "pmcbotblackdiv" | "pmcbotblackdivseason" => "블랙 디비전".to_string(),
        "bosswedge" | "bosswedgelab" => "웻지 (Wedge)".to_string(),
        "followerwedgelab" => "웻지 호위".to_string(),
        "bosskojaniy" => "쉬트르만".to_string(),
        "bossgluhar" => "글루하".to_string(),
        "bosssanitar" => "새니타".to_string(),
        "bossknight" => "나이트".to_string(),
        "followerbigpipe" => "빅 파이프".to_string(),
        "followerbirdeye" => "버드아이".to_string(),
        "bosszryachiy" => "즈랴치".to_string(),
        "ravangezryachiyevent" => "광폭 즈랴치".to_string(),
        "peacefullzryachiyevent" => "평화 즈랴치".to_string(),
        "bossboar" => "카반".to_string(),
        "bosskolontay" => "콜론타이".to_string(),
        "bosspartisan" => "파르티잔".to_string(),
        "sectantpriest" => "컬티스트 사제".to_string(),
        "bossscourgeeventlab" => "스커지".to_string(),
        "infectedtagilla" => "감염된 타길라".to_string(),
        "infectedscreamer" => "감염자".to_string(),
        "crazyassaultevent" => "광폭 스캐브".to_string(),
        "arenafighter" => "아레나 파이터".to_string(),
        "civilian" => "민간인".to_string(),
        "pmcbear" => "PMC (BEAR)".to_string(),
        "pmcusec" => "PMC (USEC)".to_string(),
        "exusec" | "exusecfree" => "로그".to_string(),
        "pmcbot" => "레이더".to_string(),
        "assault" | "assaultgroup" => "스캐브".to_string(),
        "marksman" => "저격 스캐브".to_string(),
        "shooterbtr" => "BTR".to_string(),
        "vsrf" | "vsrffight" => "러시아군".to_string(),
        "vsrfsniper" => "러시아군 저격수".to_string(),
        r if r.starts_with("follower") => format!("보스 부하 ({role})"),
        r if r.starts_with("sectant") => format!("컬티스트 ({role})"),
        _ => role.to_string(),
    }
}

pub fn korean_difficulty(diff: &str) -> &'static str {
    match diff {
        "impossible" => "임파서블",
        "hard" => "하드",
        "normal" => "노멀",
        "easy" => "이지",
        _ => "",
    }
}

pub fn is_pmc(role: &str) -> bool {
    role.eq_ignore_ascii_case("pmcBEAR") || role.eq_ignore_ascii_case("pmcUSEC")
}

pub fn is_follower(role: &str) -> bool {
    let r = role.to_ascii_lowercase();
    r == "followerbully"
        || r == "followerbullyblackdiv"
        || r == "followerwedgelab"
        || r == "followerkojaniy"
        || r.starts_with("followergluhar")
        || r == "followersanitar"
        || r == "followerzryachiy"
        || r.starts_with("followerboar")
        || r == "bossboarsniper"
        || r.starts_with("followerkolontay")
        || r == "followertagilla"
        || r == "followerscourgeeventlab"
        || r == "sectantwarrior"
        || r == "sectantoni"
        || r == "sectantpredvestnik"
        || r == "sectantprizrak"
}

pub fn is_boss(role: &str) -> bool {
    let r = role.to_ascii_lowercase();
    if is_follower(role) {
        return false;
    }
    matches!(
        r.as_str(),
        "bosskilla"
            | "bosskillaagro"
            | "bosstagilla"
            | "bosstagillaagro"
            | "bossbully"
            | "bossbullyblackdiv"
            | "bosswedge"
            | "bosswedgelab"
            | "bosskojaniy"
            | "bossgluhar"
            | "bosssanitar"
            | "bossknight"
            | "followerbigpipe"
            | "followerbirdeye"
            | "bosszryachiy"
            | "bossboar"
            | "bosskolontay"
            | "bosspartisan"
            | "sectantpriest"
            | "bossscourgeeventlab"
    ) || r.starts_with("boss")
}

pub fn is_special_ai(role: &str) -> bool {
    let r = role.to_ascii_lowercase();
    r == "exusec"
        || r == "exusecfree"
        || r == "pmcbot"
        || r == "blackdivision"
        || r == "pmcbotblackdiv"
        || r == "pmcbotblackdivseason"
        || r == "vsrf"
        || r == "vsrfsniper"
        || r == "vsrffight"
        || r == "civilian"
        || r == "arenafighter"
        || (r.contains("blackdiv") && !is_boss(role) && !is_follower(role))
}

pub fn special_category_and_group(role: &str) -> (&'static str, String, String) {
    let r = role.to_ascii_lowercase();
    if r == "blackdivision" || r.contains("blackdiv") {
        ("blackdiv", "blackdiv".to_string(), "블랙 디비전".to_string())
    } else if r == "vsrf" || r == "vsrfsniper" || r == "vsrffight" {
        ("vsrf", "vsrf".to_string(), "러시아군".to_string())
    } else if r == "civilian" {
        ("civilian", "civilian".to_string(), "민간인".to_string())
    } else if r == "exusec" || r == "exusecfree" {
        ("rogue", "rogue".to_string(), "로그".to_string())
    } else if r == "pmcbot" {
        ("raider", "raider".to_string(), "레이더".to_string())
    } else {
        ("special", r, korean_role_name(role))
    }
}

pub fn canonical_special_role(role: &str) -> String {
    if role.eq_ignore_ascii_case("exUsecFree") {
        "exUsec".to_string()
    } else {
        role.to_string()
    }
}

pub fn default_bosses_for_map(map_id: &str) -> &'static [&'static str] {
    match map_id {
        "customs" => &[
            "bossBully",
            "bossPartisan",
            "bossKnight",
            "followerBigPipe",
            "followerBirdEye",
            "sectantPriest",
        ],
        "woods" => &[
            "bossKojaniy",
            "bossPartisan",
            "bossKnight",
            "followerBigPipe",
            "followerBirdEye",
            "sectantPriest",
        ],
        "shoreline" => &[
            "bossSanitar",
            "bossPartisan",
            "bossKnight",
            "followerBigPipe",
            "followerBirdEye",
            "sectantPriest",
        ],
        "interchange" => &["bossKilla", "bossTagilla"],
        "reserve" => &["bossGluhar"],
        "lighthouse" => &[
            "bossZryachiy",
            "bossPartisan",
            "bossKnight",
            "followerBigPipe",
            "followerBirdEye",
        ],
        "streets-of-tarkov" => &[
            "bossBoar",
            "bossKolontay",
            "bossPartisan",
            "sectantPriest",
        ],
        "factory" => &["bossTagilla", "sectantPriest"],
        "the-labyrinth" => &["bossTagillaAgro", "bossKillaAgro"],
        _ => &[],
    }
}

pub fn follower_parent_boss(role: &str) -> Option<&'static str> {
    let r = role.to_ascii_lowercase();
    if r == "followerbully" {
        Some("bossBully")
    } else if r == "followerbullyblackdiv" {
        Some("bossBullyBlackDiv")
    } else if r == "followerwedgelab" {
        Some("bossWedgeLab")
    } else if r == "followerkojaniy" {
        Some("bossKojaniy")
    } else if r.starts_with("followergluhar") {
        Some("bossGluhar")
    } else if r == "followersanitar" {
        Some("bossSanitar")
    } else if r == "followerzryachiy" {
        Some("bossZryachiy")
    } else if r.starts_with("followerboar") || r == "bossboarsniper" {
        Some("bossBoar")
    } else if r.starts_with("followerkolontay") {
        Some("bossKolontay")
    } else if r == "followertagilla" {
        Some("bossTagilla")
    } else if r == "followerscourgeeventlab" {
        Some("bossScourgeEventLab")
    } else if matches!(
        r.as_str(),
        "sectantwarrior" | "sectantoni" | "sectantpredvestnik" | "sectantprizrak"
    ) {
        Some("sectantPriest")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_classification_works() {
        assert!(is_boss("bossBully"));
        assert!(is_boss("bossKnight"));
        assert!(is_boss("followerBigPipe"));
        assert!(!is_boss("followerBully"));
        assert!(is_follower("followerBully"));
        assert!(is_follower("followerBullyBlackDiv"));
        assert!(is_special_ai("pmcBotBlackDiv"));
        assert!(is_special_ai("vsrf"));
        assert!(is_pmc("pmcUSEC"));
        assert!(!is_pmc("pmcBot"));
        assert_eq!(follower_parent_boss("followerKojaniy"), Some("bossKojaniy"));
    }

    #[test]
    fn special_group_mapping_works() {
        assert_eq!(
            special_category_and_group("pmcBotBlackDiv"),
            ("blackdiv", "blackdiv".to_string(), "블랙 디비전".to_string())
        );
        assert_eq!(
            special_category_and_group("vsrfSniper"),
            ("vsrf", "vsrf".to_string(), "러시아군".to_string())
        );
        assert_eq!(canonical_special_role("exUsecFree"), "exUsec");
        assert_eq!(special_category_and_group("exUsecFree").0, "rogue");
        assert_eq!(special_category_and_group("pmcBot").0, "raider");
    }
}