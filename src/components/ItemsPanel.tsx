import { useMemo, useState } from "react";
import "./QuestPanel.css";
import { QuestCatalog, QuestProgress } from "../types/quest";
import { GoalRequirements } from "../utils/goalHelpers";
import { buildItemNeedsSummary, matchesItemSearch } from "../utils/itemHelpers";

interface ItemsPanelProps {
  catalog: QuestCatalog | null;
  progress: QuestProgress;
  goalReqs: GoalRequirements;
  error: string | null;
}

type ItemSourceFilter = "all" | "fir" | "in_progress" | "collector" | "hideout";
type ItemSortKey = "fir" | "total" | "name";

export function ItemsPanel({
  catalog,
  progress,
  goalReqs,
  error,
}: ItemsPanelProps) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<ItemSourceFilter>("all");
  const [sortBy, setSortBy] = useState<ItemSortKey>("fir");
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [limit, setLimit] = useState(80);

  const summary = useMemo(
    () => buildItemNeedsSummary(catalog, progress, goalReqs),
    [catalog, progress, goalReqs]
  );

  const filtered = useMemo(() => {
    const list = summary.filter((it) => {
      if (filter === "fir" && it.firNeeded <= 0) return false;
      if (
        filter === "in_progress" &&
        it.inProgressQuestFir + it.inProgressQuestNonFir <= 0
      ) {
        return false;
      }
      if (filter === "collector" && it.collectorFir <= 0) return false;
      if (filter === "hideout" && it.hideoutFir + it.hideoutNonFir <= 0) {
        return false;
      }
      return matchesItemSearch(it.itemId, catalog?.items[it.itemId], query);
    });

    const sorted = [...list];
    if (sortBy === "total") {
      sorted.sort(
        (a, b) =>
          b.totalNeeded - a.totalNeeded ||
          b.firNeeded - a.firNeeded ||
          a.label.localeCompare(b.label, "ko")
      );
    } else if (sortBy === "name") {
      sorted.sort((a, b) => a.label.localeCompare(b.label, "ko"));
    }
    return sorted;
  }, [summary, filter, sortBy, query, catalog]);

  const visible = filtered.slice(0, limit);

  return (
    <div className="quest-panel" onPointerDown={(e) => e.stopPropagation()}>
      <div className="quest-panel-top">
        <span className="quest-section-title">
          필요 아이템 검색 ({summary.length}종)
        </span>
        <span className={`q-pill ${goalReqs.filterOnly ? "kappa" : ""}`}>
          {goalReqs.filterOnly
            ? "목표 필요분만 합산"
            : "퀘스트 · 카파템 · 하이드아웃 합산"}
        </span>
      </div>

      {error && <div className="quest-banner error">{error}</div>}

      <div className="quest-panel-body">
        {!catalog ? (
          <div className="quest-empty">카탈로그를 불러오는 중입니다...</div>
        ) : (
          <>
            <div className="quest-section">
              <div className="quest-search-bar">
                <input
                  type="text"
                  className="quest-search-input"
                  value={query}
                  onChange={(e) => {
                    setQuery(e.target.value);
                    setLimit(80);
                  }}
                  placeholder="아이템 검색 (한글명 / 영문명 / 약어)"
                />

                <div className="quest-filter-row-fixed">
                  {(
                    [
                      ["all", "전체"],
                      ["fir", "FIR만"],
                      ["in_progress", "진행퀘"],
                      ["collector", "카파"],
                      ["hideout", "하이드"],
                    ] as [ItemSourceFilter, string][]
                  ).map(([k, label]) => (
                    <button
                      key={k}
                      type="button"
                      className={`filter-chip ${filter === k ? "on" : ""}`}
                      onClick={() => {
                        setFilter(k);
                        setLimit(80);
                      }}
                    >
                      {label}
                    </button>
                  ))}
                  <span className="quest-result-count">{filtered.length}종</span>
                </div>

                <div className="quest-filter-row-fixed">
                  <span className="filter-label">정렬:</span>
                  {(
                    [
                      ["fir", "FIR 많은 순"],
                      ["total", "총량 많은 순"],
                      ["name", "이름 순"],
                    ] as [ItemSortKey, string][]
                  ).map(([k, label]) => (
                    <button
                      key={k}
                      type="button"
                      className={`filter-chip ${sortBy === k ? "on" : ""}`}
                      onClick={() => setSortBy(k)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>
            </div>

            <div className="quest-section">
              {visible.length === 0 ? (
                <div className="quest-empty">필요한 아이템이 없습니다.</div>
              ) : (
                <div className="packing-grid">
                  {visible.map((it) => {
                    const expanded = expandedId === it.itemId;
                    const tags: string[] = [];
                    if (it.inProgressQuestFir + it.inProgressQuestNonFir > 0) {
                      tags.push(
                        `진행퀘 ${it.inProgressQuestFir + it.inProgressQuestNonFir}`
                      );
                    }
                    if (it.futureQuestFir + it.futureQuestNonFir > 0) {
                      tags.push(
                        `예정퀘 ${it.futureQuestFir + it.futureQuestNonFir}`
                      );
                    }
                    if (it.collectorFir > 0) tags.push("카파");
                    if (it.hideoutFir + it.hideoutNonFir > 0) {
                      tags.push(`하이드 ${it.hideoutFir + it.hideoutNonFir}`);
                    }

                    return (
                      <div
                        key={it.itemId}
                        className="packing-row"
                        style={{
                          cursor: "pointer",
                          flexDirection: "column",
                          alignItems: "stretch",
                          gap: 4,
                        }}
                        onClick={() =>
                          setExpandedId(expanded ? null : it.itemId)
                        }
                      >
                        <div
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "flex-start",
                            gap: 8,
                          }}
                        >
                          <div className="packing-main">
                            <span className="packing-label">
                              {it.label}
                              {it.shortLabel ? ` [${it.shortLabel}]` : ""}
                            </span>
                            <span className="packing-sub">
                              {tags.join(" · ")}
                            </span>
                          </div>
                          <div style={{ display: "flex", gap: 4, flexShrink: 0 }}>
                            {it.firNeeded > 0 && (
                              <span className="packing-badge">
                                FIR ×{it.firNeeded}
                              </span>
                            )}
                            {it.nonFirNeeded > 0 && (
                              <span className="packing-badge choice">
                                일반 ×{it.nonFirNeeded}
                              </span>
                            )}
                          </div>
                        </div>

                        {expanded && (
                          <div
                            style={{
                              borderTop: "1px solid rgba(255,255,255,0.08)",
                              paddingTop: 4,
                              display: "flex",
                              flexDirection: "column",
                              gap: 2,
                            }}
                          >
                            {it.sources.map((src, i) => (
                              <span key={i} className="packing-sub">
                                · {src}
                              </span>
                            ))}
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            {filtered.length > limit && (
              <button
                type="button"
                className="tool-btn"
                onClick={() => setLimit((n) => n + 80)}
              >
                더 보기 ({filtered.length - limit}종 남음)
              </button>
            )}
          </>
        )}
      </div>
    </div>
  );
}