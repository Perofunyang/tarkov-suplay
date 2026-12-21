import { useMemo, useState } from "react";
import "./QuestPanel.css";
import { QuestCatalog, QuestProgress } from "../types/quest";
import {
  formatItemFull,
  formatShortBadge,
  matchesItemSearch,
} from "../utils/itemHelpers";

interface CollectorPanelProps {
  catalog: QuestCatalog | null;
  progress: QuestProgress;
  clickThrough: boolean;
  error: string | null;
  onToggleItem: (itemId: string, found: boolean) => void;
}

type CollectorFilter = "all" | "missing" | "found";

export function CollectorPanel({
  catalog,
  progress,
  clickThrough,
  error,
  onToggleItem,
}: CollectorPanelProps) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<CollectorFilter>("all");

  const foundSet = useMemo(
    () => new Set(progress.collectorFoundIds),
    [progress.collectorFoundIds]
  );

  const allItems = useMemo(() => {
    if (!catalog) return [];
    return catalog.collectorItemIds.map((id) => {
      const loc = catalog.items[id];
      return {
        id,
        label: formatItemFull(loc, id),
        shortLabel: formatShortBadge(loc),
        found: foundSet.has(id),
        loc,
      };
    });
  }, [catalog, foundSet]);

  const foundCount = useMemo(
    () => allItems.filter((it) => it.found).length,
    [allItems]
  );

  const filtered = useMemo(() => {
    return allItems.filter((it) => {
      if (filter === "missing" && it.found) return false;
      if (filter === "found" && !it.found) return false;
      return matchesItemSearch(it.id, it.loc, query);
    });
  }, [allItems, filter, query]);

  const collectorTaskDone =
    progress.taskStatuses["5c51aac186f77432ea65c552"] === "completed";

  return (
    <div className="quest-panel" onPointerDown={(e) => e.stopPropagation()}>
      <div className="quest-panel-top">
        <span className="quest-section-title">
          카파템 (Collector) · {foundCount}/{allItems.length}
          {collectorTaskDone ? " · 완료됨" : ""}
        </span>
        <span className="q-pill kappa">전부 인레이드(FIR) 필요</span>
      </div>

      {error && <div className="quest-banner error">{error}</div>}

      <div className="quest-panel-body">
        {!catalog ? (
          <div className="quest-empty">카탈로그를 불러오는 중입니다...</div>
        ) : allItems.length === 0 ? (
          <div className="quest-empty">
            Collector 퀘스트 아이템 목록이 비어 있습니다. [퀘스트] 탭에서 [DB 갱신]을 눌러 주세요.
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
                  placeholder="카파템 검색 (한글명 / 영문명 / 약어)"
                />
                <div className="quest-filter-row-fixed">
                  {(
                    [
                      ["all", "전체"],
                      ["missing", "미획득"],
                      ["found", "획득"],
                    ] as [CollectorFilter, string][]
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

            <div className="quest-section">
              {filtered.length === 0 ? (
                <div className="quest-empty">조건에 맞는 카파템이 없습니다.</div>
              ) : (
                <div className="packing-grid">
                  {filtered.map((it) => (
                    <label
                      key={it.id}
                      className="packing-row"
                      style={{
                        cursor: clickThrough ? "default" : "pointer",
                        opacity: it.found ? 0.55 : 1,
                      }}
                    >
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          gap: 7,
                          minWidth: 0,
                        }}
                      >
                        <input
                          type="checkbox"
                          checked={it.found}
                          disabled={clickThrough}
                          onChange={(e) => onToggleItem(it.id, e.target.checked)}
                          style={{ accentColor: "#d4a853" }}
                        />
                        <span
                          className="packing-label"
                          style={{
                            textDecoration: it.found ? "line-through" : "none",
                          }}
                        >
                          {it.label}
                        </span>
                      </div>
                      {it.shortLabel && (
                        <span className="packing-badge choice">
                          {it.shortLabel}
                        </span>
                      )}
                    </label>
                  ))}
                </div>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}