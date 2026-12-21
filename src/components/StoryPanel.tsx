import { useMemo, useState } from "react";
import "./QuestPanel.css";
import { MapConfig } from "../types/map";
import { EndingType, GoalConfig, QuestProgress } from "../types/quest";
import {
  ENDING_SPECS,
  getEndingSpec,
  STORY_CHAPTERS,
} from "../data/storyEndings";
import { GoalRequirements } from "../utils/goalHelpers";

interface StoryPanelProps {
  maps: MapConfig[];
  progress: QuestProgress;
  goalReqs: GoalRequirements;
  clickThrough: boolean;
  error: string | null;
  onSetGoalConfig: (goals: GoalConfig) => void;
  onToggleStoryStep: (stepId: string, done: boolean) => void;
}

type ChapterFilter = "all" | "goal" | "main" | "side";

export function StoryPanel({
  maps,
  progress,
  goalReqs,
  clickThrough,
  error,
  onSetGoalConfig,
  onToggleStoryStep,
}: StoryPanelProps) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<ChapterFilter>("all");

  const doneSet = useMemo(
    () => new Set(progress.storyDoneIds),
    [progress.storyDoneIds]
  );

  const shortMapById = useMemo(() => {
    const rec: Record<string, string> = {};
    for (const m of maps) {
      rec[m.id] = m.nameKo.split(" (")[0];
    }
    return rec;
  }, [maps]);

  const activeEnding = getEndingSpec(progress.goals.ending);

  const filteredChapters = useMemo(() => {
    const q = query.trim().toLowerCase();
    return STORY_CHAPTERS.filter((ch) => {
      if (!q) {
        if (
          filter === "goal" &&
          goalReqs.requiredStoryChapterIds.size > 0 &&
          !goalReqs.requiredStoryChapterIds.has(ch.id)
        ) {
          return false;
        }
        if (filter === "main" && ch.category !== "main") return false;
        if (filter === "side" && ch.category !== "side") return false;
        return true;
      }
      const hay = [
        ch.titleKo,
        ch.titleEn,
        ch.summary,
        ...ch.needsSummary,
        ...ch.steps.map((s) => s.label),
      ]
        .join(" ")
        .toLowerCase();
      return hay.includes(q);
    });
  }, [query, filter, goalReqs.requiredStoryChapterIds]);

  const handleEndingChange = (ending: EndingType) => {
    onSetGoalConfig({
      ...progress.goals,
      ending,
    });
  };

  return (
    <div className="quest-panel" onPointerDown={(e) => e.stopPropagation()}>
      <div className="quest-panel-top">
        <span className="quest-section-title">스토리 챕터 · 엔딩 목표</span>
        {!clickThrough && (
          <select
            className="quest-filter-select"
            style={{ flex: "none", width: 145 }}
            value={progress.goals.ending}
            onChange={(e) => handleEndingChange(e.target.value as EndingType)}
            title="목표로 삼을 엔딩을 선택하세요"
          >
            <option value="none">엔딩 목표: 미지정</option>
            {ENDING_SPECS.map((ed) => (
              <option key={ed.id} value={ed.id}>
                엔딩: {ed.titleKo} ({ed.titleEn})
              </option>
            ))}
          </select>
        )}
      </div>

      {error && <div className="quest-banner error">{error}</div>}

      <div className="quest-panel-body">
        {activeEnding && (
          <div
            className="quest-section"
            style={{ borderColor: "rgba(212, 168, 83, 0.55)" }}
          >
            <div className="quest-section-head">
              <span className="quest-section-title">
                목표 엔딩: {activeEnding.titleKo} ({activeEnding.titleEn})
              </span>
              <span className="q-pill kappa">
                필수 챕터 {activeEnding.requiredChapterIds.length}개
              </span>
            </div>
            <span className="packing-sub">{activeEnding.summary}</span>

            <div className="quest-obj-list">
              {activeEnding.checklist.map((st) => {
                const done = doneSet.has(st.id);
                return (
                  <label
                    key={st.id}
                    className={`quest-obj-row ${done ? "done" : ""}`}
                  >
                    <input
                      type="checkbox"
                      checked={done}
                      disabled={clickThrough}
                      onChange={(e) =>
                        onToggleStoryStep(st.id, e.target.checked)
                      }
                    />
                    <div className="quest-obj-content">
                      <span>{st.label}</span>
                    </div>
                  </label>
                );
              })}
            </div>
          </div>
        )}

        <div className="quest-section">
          <div className="quest-search-bar">
            <input
              type="text"
              className="quest-search-input"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="스토리 챕터명(한/영), 필요 조건, 아이템 검색"
            />
            <div className="quest-filter-row-fixed">
              {(
                [
                  ["all", "전체"],
                  ["goal", "엔딩 필수"],
                  ["main", "메인"],
                  ["side", "사이드"],
                ] as [ChapterFilter, string][]
              ).map(([k, label]) => (
                <button
                  key={k}
                  type="button"
                  className={`filter-chip ${filter === k ? "on" : ""}`}
                  onClick={() => setFilter(k)}
                >
                  {label}
                </button>
              ))}
              <span className="quest-result-count">
                {filteredChapters.length}개
              </span>
            </div>
          </div>
        </div>

        {filteredChapters.map((ch) => {
          const isReqForEnding = goalReqs.requiredStoryChapterIds.has(ch.id);
          const doneCount = ch.steps.filter((s) => doneSet.has(s.id)).length;
          const allDone = doneCount === ch.steps.length;

          return (
            <div
              key={ch.id}
              className={`quest-card ${
                allDone
                  ? "completed"
                  : isReqForEnding
                    ? "in-progress"
                    : ""
              }`}
            >
              <div className="quest-card-head">
                <div>
                  <div className="quest-card-title">
                    {ch.titleKo} ({ch.titleEn})
                  </div>
                  <div className="quest-card-meta">
                    <span
                      className={`q-pill ${ch.category === "main" ? "kappa" : ""}`}
                    >
                      {ch.category === "main" ? "메인" : "사이드"}
                    </span>
                    {isReqForEnding && (
                      <span className="q-pill faction">선택 엔딩 필수</span>
                    )}
                    <span className="q-pill">
                      {doneCount}/{ch.steps.length}
                    </span>
                  </div>
                </div>
              </div>

              <span className="packing-sub">{ch.summary}</span>

              <div className="quest-card-meta">
                {ch.maps.map((m) => (
                  <span key={m} className="q-pill">
                    {shortMapById[m] ?? m}
                  </span>
                ))}
                {ch.needsSummary.map((need, i) => (
                  <span key={i} className="q-pill warn">
                    {need}
                  </span>
                ))}
              </div>

              <div className="quest-obj-list">
                {ch.steps.map((st) => {
                  const done = doneSet.has(st.id);
                  return (
                    <label
                      key={st.id}
                      className={`quest-obj-row ${done ? "done" : ""}`}
                    >
                      <input
                        type="checkbox"
                        checked={done}
                        disabled={clickThrough}
                        onChange={(e) =>
                          onToggleStoryStep(st.id, e.target.checked)
                        }
                      />
                      <div className="quest-obj-content">
                        <span>{st.label}</span>
                      </div>
                    </label>
                  );
                })}
              </div>
            </div>
          );
        })}

        <div className="quest-section">
          <span className="packing-sub">
            ※ 스토리/엔딩 조건은 EFT 1.0~1.3.x 기준 요약이며, 패치에 따라 일부 수치·요구 조건이 달라질 수 있습니다.
          </span>
        </div>
      </div>
    </div>
  );
}