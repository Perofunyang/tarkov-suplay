import { EndingType } from "../types/quest";

export interface StoryStep {
  id: string;
  label: string;
  detail?: string;
}

export interface StoryChapter {
  id: string;
  titleKo: string;
  titleEn: string;
  category: "main" | "side";
  maps: string[];
  summary: string;
  needsSummary: string[];
  steps: StoryStep[];
}

export interface EndingGoalSpec {
  id: Exclude<EndingType, "none">;
  titleKo: string;
  titleEn: string;
  summary: string;
  requiredChapterIds: string[];
  requiredHideout: { normalizedName: string; level: number }[];
  checklist: StoryStep[];
}

export interface PrestigeExtraSpec {
  prestigeLevel: number;
  requiredChapterIds: string[];
  newBeginningNote: string | null;
}

export const STORY_CHAPTERS: StoryChapter[] = [
  {
    id: "tour",
    titleKo: "투어",
    titleEn: "Tour",
    category: "main",
    maps: [
      "ground-zero",
      "customs",
      "factory",
      "woods",
      "shoreline",
      "reserve",
      "lighthouse",
      "streets-of-tarkov",
    ],
    summary: "메인 스토리 시작 챕터. 맵 순차 개방 및 주요 상인 해금",
    needsSummary: ["보안 시설 Lv.1", "정보 센터 Lv.1", "20,000 USD", "250,000 루블"],
    steps: [
      { id: "tour_start", label: "그라운드 제로 · 세관 · 공장 · 삼림 순차 탈출" },
      { id: "tour_money", label: "라그맨/스키어/메카닉 비용 납부 (25만 루블 · 20,000 USD)" },
      { id: "tour_shoreline", label: "해안선 항구 접선 → 리저브·등대·시내 해금 완료" },
    ],
  },
  {
    id: "falling_skies",
    titleKo: "추락한 하늘",
    titleEn: "Falling Skies",
    category: "main",
    maps: ["woods", "shoreline", "lighthouse"],
    summary: "추락 항공기 블랙박스 및 장갑 케이스 확보 (엔딩 분기점)",
    needsSummary: ["프라퍼 우호도", "플래시드라이브/전자부품", "분기: 케이스 처리"],
    steps: [
      { id: "fs_plane", label: "삼림 추락 항공기 조사 및 블랙박스 회수" },
      { id: "fs_case", label: "장갑 케이스 확보 후 분기 선택 (케르만 vs 프라퍼)" },
      { id: "fs_done", label: "추락한 하늘 챕터 완료" },
    ],
  },
  {
    id: "the_ticket",
    titleKo: "티켓",
    titleEn: "The Ticket",
    category: "main",
    maps: ["the-lab", "customs", "terminal"],
    summary: "최종 탈출(터미널) 진입 챕터. 선택한 엔딩 루트로 진행",
    needsSummary: ["정보 센터 Lv.1~3", "연구소(Labs) 실험용 재머", "크루거 키/키카드", "터미널 진입"],
    steps: [
      { id: "ticket_rfid", label: "정보 센터 작업 · RFID 카드/실험용 신호 재머 확보" },
      { id: "ticket_route", label: "엔딩 루트 조건 충족 (케르만 / 프라퍼)" },
      { id: "ticket_terminal", label: "터미널(Terminal) 탈출 완료" },
    ],
  },
  {
    id: "batya",
    titleKo: "바탸",
    titleEn: "Batya",
    category: "side",
    maps: ["woods", "customs", "interchange", "lighthouse", "reserve"],
    summary: "보가티르 특수부대 흔적 추적 (구원자 엔딩 증거)",
    needsSummary: ["정보 센터 Lv.2", "정찰 센터 Lv.1", "각 맵 보가티르 단서"],
    steps: [
      { id: "batya_camps", label: "삼림/세관/인터체인지 보가티르 전초기지 단서 수집" },
      { id: "batya_evidence", label: "주요 증거 확보 및 케르만 보고" },
    ],
  },
  {
    id: "blue_fire",
    titleKo: "푸른 불꽃",
    titleEn: "Blue Fire",
    category: "side",
    maps: ["interchange", "reserve", "streets-of-tarkov", "the-lab"],
    summary: "테라그룹 실험 장치 추적 (구원자 엔딩 증거)",
    needsSummary: ["연구소(Labs) 단서", "실험 기록/증거"],
    steps: [
      { id: "bf_trace", label: "인터체인지·리저브·시내 현장 조사" },
      { id: "bf_evidence", label: "연구소(Labs) 블루 파이어 증거 확보" },
    ],
  },
  {
    id: "they_are_already_here",
    titleKo: "그들은 이미 여기에",
    titleEn: "They Are Already Here",
    category: "side",
    maps: ["lighthouse", "streets-of-tarkov", "woods", "shoreline", "the-lab"],
    summary: "컬티스트/ARRS 이상 현상 추적 (구원자 엔딩 증거)",
    needsSummary: ["ARRS 신호/단서", "연구소 구역 조사"],
    steps: [
      { id: "taah_sites", label: "등대·시내·삼림 컬티스트/관측 지점 조사" },
      { id: "taah_evidence", label: "주요 증거 확보 완료" },
    ],
  },
  {
    id: "accidental_witness",
    titleKo: "우연한 목격자",
    titleEn: "Accidental Witness",
    category: "side",
    maps: ["customs", "streets-of-tarkov"],
    summary: "기숙사 110호 및 아나스타샤 행적 추적 (구원자 엔딩 증거)",
    needsSummary: ["세관 기숙사 110호 열쇠", "시내 코즐로프/아나스타샤 단서"],
    steps: [
      { id: "aw_dorm", label: "세관 기숙사 110호 · 파샤 차량 조사" },
      { id: "aw_evidence", label: "시내 단서 및 주요 증거 확보" },
    ],
  },
  {
    id: "the_unheard",
    titleKo: "언허드",
    titleEn: "The Unheard",
    category: "side",
    maps: ["streets-of-tarkov", "the-lab", "reserve", "customs"],
    summary: "테라그룹 흑막 진실 추적 (구원자 엔딩 증거)",
    needsSummary: ["테라그룹 문서/키카드", "연구소 내 상세 조사"],
    steps: [
      { id: "tu_docs", label: "시내·리저브 테라그룹 단서 확보" },
      { id: "tu_evidence", label: "연구소(Labs) 최종 증거 회수" },
    ],
  },
  {
    id: "the_labyrinth",
    titleKo: "미궁",
    titleEn: "The Labyrinth",
    category: "side",
    maps: ["shoreline", "the-labyrinth"],
    summary: "해안선 지하 미궁 조사 (구원자 엔딩 증거)",
    needsSummary: ["Labrys 출입 키카드", "크노소스 열쇠", "섀도우 오브 타길라 주의"],
    steps: [
      { id: "lab_enter", label: "미궁(Labyrinth) 진입 및 탐사" },
      { id: "lab_evidence", label: "미궁 주요 증거 확보" },
    ],
  },
  {
    id: "boreas",
    titleKo: "보레아스 (쇄빙선)",
    titleEn: "Boreas",
    category: "side",
    maps: ["icebreaker"],
    summary: "쇄빙선 지역 스토리 챕터",
    needsSummary: ["쇄빙선(Icebreaker) 구역 탐색"],
    steps: [
      { id: "boreas_1", label: "쇄빙선 지역 조사 진행" },
      { id: "boreas_2", label: "보레아스 챕터 완료" },
    ],
  },
];

export const ENDING_SPECS: EndingGoalSpec[] = [
  {
    id: "survivor",
    titleKo: "생존자",
    titleEn: "Survivor",
    summary: "케르만 협력 거부 · 프라퍼와 거래해 탈출하는 루트",
    requiredChapterIds: ["tour", "falling_skies", "the_ticket"],
    requiredHideout: [{ normalizedName: "intelligence-center", level: 1 }],
    checklist: [
      { id: "end_surv_kerman", label: "케르만 협력 거절 (프라퍼 루트 진입)" },
      { id: "end_surv_money", label: "프라퍼 자금 납부 (케이스 인도 시 3억 / 보관 시 5억 루블)" },
      { id: "end_surv_term", label: "터미널(Terminal) 최종 탈출" },
    ],
  },
  {
    id: "savior",
    titleKo: "구원자",
    titleEn: "Savior",
    summary: "케르만 완전 협력 · 모든 주요 증거 확보 후 진실 폭로 탈출",
    requiredChapterIds: [
      "tour",
      "falling_skies",
      "the_ticket",
      "batya",
      "blue_fire",
      "they_are_already_here",
      "accidental_witness",
      "the_unheard",
      "the_labyrinth",
    ],
    requiredHideout: [
      { normalizedName: "intelligence-center", level: 3 },
      { normalizedName: "solar-power", level: 1 },
    ],
    checklist: [
      { id: "end_sav_evid", label: "사이드 6개 챕터 주요 증거 전부 확보" },
      { id: "end_sav_btc", label: "물리 비트코인 (Physical Bitcoin) ×40 납부" },
      { id: "end_sav_rep", label: "펜스 우호도 4.0 · BTR 운전사 우호도 0.4 달성" },
      { id: "end_sav_term", label: "Alpha-1 재머 지참 후 터미널(Terminal) 탈출" },
    ],
  },
  {
    id: "debtor",
    titleKo: "채무자",
    titleEn: "Debtor",
    summary: "케르만 협력 후 일부 증거만 제출하고 등대지기/채무 루트로 탈출",
    requiredChapterIds: ["tour", "falling_skies", "the_ticket"],
    requiredHideout: [{ normalizedName: "intelligence-center", level: 3 }],
    checklist: [
      { id: "end_debt_evid", label: "사이드 챕터 주요 증거 2개 이상 제출 후 분기" },
      { id: "end_debt_btc", label: "물리 비트코인 ×40 · PMC 인식표 ×100 확보" },
      { id: "end_debt_lk", label: "등대지기(Lightkeeper) 연계 조건 달성" },
      { id: "end_debt_term", label: "터미널(Terminal) 최종 탈출" },
    ],
  },
  {
    id: "fallen",
    titleKo: "타락자",
    titleEn: "Fallen",
    summary: "케르만 배신/증거 미제출 후 프라퍼·거액 달러로 탈출",
    requiredChapterIds: ["tour", "falling_skies", "the_ticket"],
    requiredHideout: [{ normalizedName: "intelligence-center", level: 3 }],
    checklist: [
      { id: "end_fall_betray", label: "케르만 증거 제출 거부 (프라퍼/블랙 디비전 루트)" },
      { id: "end_fall_usd", label: "1,000,000 USD 확보" },
      { id: "end_fall_term", label: "터미널(Terminal) 최종 탈출" },
    ],
  },
];

export const PRESTIGE_EXTRAS: Record<number, PrestigeExtraSpec> = {
  1: {
    prestigeLevel: 1,
    requiredChapterIds: ["tour"],
    newBeginningNote: null,
  },
  2: {
    prestigeLevel: 2,
    requiredChapterIds: ["tour"],
    newBeginningNote: "펜스 퀘스트 'New Beginning' 완료 (P2 기준)",
  },
  3: {
    prestigeLevel: 3,
    requiredChapterIds: ["tour", "the_ticket"],
    newBeginningNote: "펜스 퀘스트 'New Beginning' 완료 (P3 기준)",
  },
  4: {
    prestigeLevel: 4,
    requiredChapterIds: ["tour", "the_ticket"],
    newBeginningNote: "펜스 퀘스트 'New Beginning' 완료 (P4 기준)",
  },
  5: {
    prestigeLevel: 5,
    requiredChapterIds: ["tour", "the_ticket"],
    newBeginningNote: "펜스 퀘스트 'New Beginning' 완료 (P5 기준)",
  },
  6: {
    prestigeLevel: 6,
    requiredChapterIds: ["tour", "the_ticket"],
    newBeginningNote: "펜스 퀘스트 'New Beginning' 완료 (P6 기준)",
  },
};

export function isChapterCompleted(
  chapterId: string,
  storyDoneSet: Set<string>
): boolean {
  const ch = STORY_CHAPTERS.find((c) => c.id === chapterId);
  if (!ch) return false;
  return ch.steps.every((s) => storyDoneSet.has(s.id));
}

export function getEndingSpec(ending: EndingType): EndingGoalSpec | null {
  if (ending === "none") return null;
  return ENDING_SPECS.find((e) => e.id === ending) ?? null;
}