import { useMemo, useState } from "react";
import "./QuestPanel.css";
import { HideoutStation, QuestCatalog, QuestProgress } from "../types/quest";
import { GoalRequirements } from "../utils/goalHelpers";
import {
  formatDurationKo,
  formatItemFull,
  matchesItemSearch,
} from "../utils/itemHelpers";
import { formatBilingual } from "../utils/questHelpers";

interface HideoutPanelProps {
  catalog: QuestCatalog | null;
  progress: QuestProgress;
  goalReqs: GoalRequirements;
  clickThrough: boolean;
  error: string | null;
  onSetHideoutLevel: (stationId: string, level: number) => void;
}

type HideoutFilter = "incomplete" | "ready" | "complete" | "all";
type ReqScope = "next" | "remaining";

function formatStationTitle(st: HideoutStation): string {
  return formatBilingual({ ko: st.nameKo, en: st.nameEn }, st.id);
}

export function HideoutPanel({
  catalog,
  progress,
  goalReqs,
  clickThrough,
  error,
  onSetHideoutLevel,
}: HideoutPanelProps) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<HideoutFilter>("incomplete");
  const [scope, setScope] = useState<ReqScope>("next");

  const stationById = useMemo(() => {
    const map: Record<string, HideoutStation> = {};
    if (catalog) {
      for (const st of catalog.hideout) map[st.id] = st;
    }
    return map;
  }, [catalog]);

  const stationsWithState = useMemo(() => {
    if (!catalog) return [];
    return catalog.hideout
      .map((st) => {
        const levels = st.levels.filter((lv) => lv.level > 0);
        const maxLevel = levels.reduce((m, l) => Math.max(m, l.level), 0);
        const curLevel = Math.min(progress.hideoutLevels[st.id] ?? 0, maxLevel);
        const goalCap = goalReqs.requiredStationLevels[st.id] ?? 0;
        const effectiveTarget =
          goalReqs.filterOnly && goalCap > 0
            ? Math.min(goalCap, maxLevel)
            : maxLevel;

        const remainingLevels = levels.filter(
          (lv) => lv.level > curLevel && lv.level <= effectiveTarget
        );
        const nextLevel = remainingLevels[0] ?? null;
        const stationReqsMet = nextLevel
          ? nextLevel.stationRequirements.every(
              (sr) => (progress.hideoutLevels[sr.stationId] ?? 0) >= sr.level
            )
          : false;
        return {
          station: st,
          levels,
          maxLevel,
          curLevel,
          goalCap,
          remainingLevels,
          nextLevel,
          isMax: curLevel >= effectiveTarget && effectiveTarget > 0,
          stationReqsMet,
        };
      })
      .filter((row) => !goalReqs.filterOnly || row.goalCap > 0);
  }, [catalog, progress.hideoutLevels, goalReqs]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return stationsWithState.filter((row) => {
      if (!q) {
        if (filter === "incomplete" && row.isMax) return false;
        if (filter === "ready" && (row.isMax || !row.stationReqsMet)) return false;
        if (filter === "complete" && !row.isMax) return false;
        return true;
      }
      const stHit = `${row.station.nameKo} ${row.station.nameEn}`
        .toLowerCase()
        .includes(q);
      if (stHit) return true;
      return row.remainingLevels.some((lv) =>
        lv.itemRequirements.some((ir) =>
          matchesItemSearch(ir.itemId, catalog?.items[ir.itemId], q)
        )
      );
    });
  }, [stationsWithState, filter, query, catalog]);

  const totalCur = stationsWithState.reduce((s, r) => s + r.curLevel, 0);
  const totalMax = stationsWithState.reduce((s, r) => s + r.maxLevel, 0);

  return (
    <div className="quest-panel" onPointerDown={(e) => e.stopPropagation()}>
      <div className="quest-panel-top">
        <span className="quest-section-title">
          하이드아웃 · {totalCur}/{totalMax}
        </span>
        <div
          className="faction-toggle"
          title="바로 다음 레벨 1개만 볼지, 목표 레벨까지 남은 모든 단계를 펼쳐 볼지 선택"
        >
          <button
            type="button"
            className={scope === "next" ? "active" : ""}
            onClick={() => setScope("next")}
          >
            다음 1단계만
          </button>
          <button
            type="button"
            className={scope === "remaining" ? "active" : ""}
            onClick={() => setScope("remaining")}
          >
            최종까지 전체
          </button>
        </div>
      </div>

      {error && <div className="quest-banner error">{error}</div>}

      <div className="quest-panel-body">
        {!catalog ? (
          <div className="quest-empty">카탈로그를 불러오는 중입니다...</div>
        ) : stationsWithState.length === 0 ? (
          <div className="quest-empty">
            {goalReqs.filterOnly
              ? "현재 설정한 목표에 필요한 하이드아웃 시설이 없습니다."
              : "하이드아웃 데이터가 없습니다. [퀘스트] 탭에서 [DB 갱신]을 눌러 주세요."}
          </div>
        ) : (
          <>
            <div className="quest-section">
              <div className="quest-search-bar">
                <input
                  type="text"
                  className="quest-search-input"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder="시설명 또는 필요 아이템(한/영/약어) 검색"
                />
                <div className="quest-filter-row-fixed">
                  {(
                    [
                      ["incomplete", "미완성"],
                      ["ready", "선행충족"],
                      ["complete", "완성"],
                      ["all", "전체"],
                    ] as [HideoutFilter, string][]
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
                  <span className="quest-result-count">{filtered.length}개</span>
                </div>
              </div>
            </div>

            {filtered.length === 0 ? (
              <div className="quest-empty">조건에 맞는 시설이 없습니다.</div>
            ) : (
              filtered.map((row) => {
                const shownLevels =
                  scope === "next"
                    ? row.nextLevel
                      ? [row.nextLevel]
                      : []
                    : row.remainingLevels;

                return (
                  <div
                    key={row.station.id}
                    className={`quest-card ${row.isMax ? "completed" : "in-progress"}`}
                  >
                    <div className="quest-card-head">
                      <div>
                        <div className="quest-card-title">
                          {formatStationTitle(row.station)}
                        </div>
                        <div className="quest-card-meta">
                          <span className="q-pill">
                            Lv.{row.curLevel}/{row.maxLevel}
                          </span>
                          {row.goalCap > 0 && (
                            <span className="q-pill faction">
                              목표 Lv.{row.goalCap}
                            </span>
                          )}
                          {row.isMax && (
                            <span className="q-pill kappa">완성</span>
                          )}
                          {!row.isMax &&
                            scope === "next" &&
                            row.remainingLevels.length > 1 && (
                              <span className="q-pill">
                                이후 {row.remainingLevels.length - 1}단계 더 있음
                              </span>
                            )}
                        </div>
                      </div>

                      {!clickThrough && (
                        <div className="faction-toggle" title="현재 건설된 레벨 선택">
                          <button
                            type="button"
                            className={row.curLevel === 0 ? "active" : ""}
                            onClick={() => onSetHideoutLevel(row.station.id, 0)}
                          >
                            0
                          </button>
                          {row.levels.map((lv) => (
                            <button
                              key={lv.level}
                              type="button"
                              className={row.curLevel === lv.level ? "active" : ""}
                              onClick={() =>
                                onSetHideoutLevel(row.station.id, lv.level)
                              }
                            >
                              {lv.level}
                            </button>
                          ))}
                        </div>
                      )}
                    </div>

                    {shownLevels.map((lv) => (
                      <div key={lv.id || lv.level} className="quest-obj-list">
                        <div className="quest-card-meta">
                          <span className="q-pill kappa">
                            Lv.{lv.level} 요구 조건
                          </span>
                          <span className="q-pill">
                            건설 {formatDurationKo(lv.constructionTime)}
                          </span>
                          {lv.stationRequirements.map((sr, i) => {
                            const reqSt = stationById[sr.stationId];
                            const curSr = progress.hideoutLevels[sr.stationId] ?? 0;
                            const ok = curSr >= sr.level;
                            const sName = reqSt ? reqSt.nameKo || reqSt.nameEn : sr.stationId;
                            return (
                              <span
                                key={`sr_${i}`}
                                className={`q-pill ${ok ? "" : "warn"}`}
                              >
                                {ok ? "✓" : "✕"} {sName} Lv.{sr.level}
                              </span>
                            );
                          })}
                          {lv.traderRequirements.map((tr, i) => {
                            const trLoc = catalog.traders[tr.traderId];
                            const tName = trLoc ? trLoc.ko || trLoc.en : tr.traderId;
                            return (
                              <span key={`tr_${i}`} className="q-pill">
                                {tName}{" "}
                                {tr.requirementType === "level"
                                  ? `LL${tr.value}`
                                  : `${tr.compareMethod}${tr.value}`}
                              </span>
                            );
                          })}
                          {lv.skillRequirements.map((sk, i) => {
                            const curSk = progress.skills[sk.skill];
                            const ok = curSk !== undefined && curSk >= sk.level;
                            return (
                              <span
                                key={`sk_${i}`}
                                className={`q-pill ${curSk !== undefined && !ok ? "warn" : ""}`}
                              >
                                {curSk !== undefined ? (ok ? "✓ " : "✕ ") : ""}
                                {sk.skill} Lv.{sk.level}
                              </span>
                            );
                          })}
                        </div>

                        {lv.itemRequirements.length > 0 && (
                          <div className="packing-grid">
                            {lv.itemRequirements.map((ir, i) => {
                              const loc = catalog.items[ir.itemId];
                              return (
                                <div key={`ir_${i}`} className="packing-row">
                                  <div className="packing-main">
                                    <span className="packing-label">
                                      {formatItemFull(loc, ir.itemId)}
                                    </span>
                                  </div>
                                  <div style={{ display: "flex", gap: 4, flexShrink: 0 }}>
                                    {ir.foundInRaid && (
                                      <span className="packing-badge">FIR</span>
                                    )}
                                    <span className="packing-badge choice">
                                      ×{ir.count.toLocaleString()}
                                    </span>
                                  </div>
                                </div>
                              );
                            })}
                          </div>
                        )}
                      </div>
                    ))}
                  </div>
                );
              })
            )}
          </>
        )}
      </div>
    </div>
  );
}