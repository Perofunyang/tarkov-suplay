import { useState } from "react";
import "./RaidHud.css";
import {
  FactionFilterKey,
  MarkerFilters,
  RaidSnapshot,
  ToastNotice,
} from "../types/raid";

interface RaidHudProps {
  snapshot: RaidSnapshot | null;
  clickThrough: boolean;
  compactMode: boolean;
  filters: MarkerFilters;
  onToggleFilter: (key: keyof MarkerFilters) => void;
  toastEnabled: boolean;
  onToggleToast: () => void;
  toasts: ToastNotice[];
  hasQuestPins: boolean;
}

export function RaidHud({
  snapshot,
  hasQuestPins,
  clickThrough,
  compactMode,
  filters,
  onToggleFilter,
  toastEnabled,
  onToggleToast,
  toasts,
}: RaidHudProps) {
  const [showFeed, setShowFeed] = useState(false);

  if (!snapshot) {
    if (!hasQuestPins || clickThrough || compactMode) return null;
    return (
      <div className="raid-hud" onPointerDown={(e) => e.stopPropagation()}>
        <div className="hud-filter-row">
          <span className="filter-label">표시:</span>
          <button
            type="button"
            className={`filter-chip ${filters.quest ? "on" : ""}`}
            onClick={() => onToggleFilter("quest")}
          >
            퀘스트
          </button>
        </div>
      </div>
    );
  }

  const { bosses, counters, specialGroups, btr, markers, feed } = snapshot;

  const diffParts: { key: string; label: string; count: number }[] = [
    { key: "imp", label: "임파", count: counters.pmcImpossibleAlive },
    { key: "hard", label: "하", count: counters.pmcHardAlive },
    { key: "norm", label: "노", count: counters.pmcNormalAlive },
    { key: "easy", label: "이", count: counters.pmcEasyAlive },
  ].filter((d) => d.count > 0);

  const visibleBosses = clickThrough
    ? bosses.filter(
        (b) =>
          b.status === "Confirmed" ||
          b.status === "Planned" ||
          b.guardAlive > 0
      )
    : bosses;

  const hasCat = (cat: string) => markers.some((m) => m.category === cat);
  const hasGroup = (gkey: string) => specialGroups.some((g) => g.key === gkey);

  const dynamicFilterItems: Array<[FactionFilterKey, string]> = [];
  if (
    hasCat("boss") ||
    hasCat("follower") ||
    bosses.some((b) => b.status === "Confirmed" || b.guardAlive > 0 || b.guardDead > 0)
  ) {
    dynamicFilterItems.push(["boss", "보스"]);
  }
  if (counters.pmcAlive + counters.pmcDead > 0 || hasCat("pmc")) {
    dynamicFilterItems.push(["pmc", "PMC"]);
  }
  if (hasGroup("blackdiv") || hasCat("blackdiv")) {
    dynamicFilterItems.push(["blackdiv", "블랙 디비전"]);
  }
  if (hasGroup("vsrf") || hasCat("vsrf")) {
    dynamicFilterItems.push(["vsrf", "러시아군"]);
  }
  if (hasGroup("rogue") || hasCat("rogue")) {
    dynamicFilterItems.push(["rogue", "로그"]);
  }
  if (hasGroup("raider") || hasCat("raider")) {
    dynamicFilterItems.push(["raider", "레이더"]);
  }
  if (hasCat("special")) {
    dynamicFilterItems.push(["special", "특수AI"]);
  }
  if (counters.sniperAlive + counters.sniperDead > 0 || hasCat("sniper")) {
    dynamicFilterItems.push(["sniper", "저격"]);
  }
  if (counters.scavAlive + counters.scavDead > 0 || hasCat("scav")) {
    dynamicFilterItems.push(["scav", "스캐브"]);
  }
  if (hasGroup("civilian") || hasCat("civilian")) {
    dynamicFilterItems.push(["civilian", "민간인"]);
  }
  if (btr?.currentStop) {
    dynamicFilterItems.push(["btr", "BTR"]);
  }
  if (markers.some((m) => !m.alive)) {
    dynamicFilterItems.push(["dead", "사망핀"]);
  }
  if (hasQuestPins) {
    dynamicFilterItems.push(["quest", "퀘스트"]);
  }

  return (
    <div className="raid-hud" onPointerDown={(e) => e.stopPropagation()}>
      <div className="hud-summary-row">
        <div className="hud-counters">
          {(counters.pmcAlive > 0 ||
            counters.pmcDead > 0 ||
            counters.pmcPlannedWaves > 0) && (
            <span
              className="cnt-pill pmc"
              title="생존 추정 PMC / 난이도별 분포 / 사망"
            >
              <span>
                PMC {counters.pmcAlive}
                {counters.pmcDead > 0 ? ` (✕${counters.pmcDead})` : ""}
              </span>
              {diffParts.map((d) => (
                <span key={d.key} className={`pmc-diff-tag diff-${d.key}`}>
                  {d.label}
                  {d.count}
                </span>
              ))}
            </span>
          )}

          <span
            className="cnt-pill scav"
            title="생존 추정 스캐브 / 사망 확인 스캐브"
          >
            스캐브 {counters.scavAlive}
            {counters.scavDead > 0 ? ` (✕${counters.scavDead})` : ""}
          </span>

          {(counters.sniperAlive > 0 || counters.sniperDead > 0) && (
            <span className="cnt-pill sniper" title="저격 스캐브 (Marksman)">
              저격 {counters.sniperAlive}
              {counters.sniperDead > 0 ? ` (✕${counters.sniperDead})` : ""}
            </span>
          )}

          {specialGroups.map((g) => (
            <span
              key={g.key}
              className={`cnt-pill faction-${g.key}`}
              title={`${g.label} 생존 추정 / 사망`}
            >
              {g.label} {g.alive}
              {g.dead > 0 ? ` (✕${g.dead})` : ""}
            </span>
          ))}

          <span className="cnt-pill kills" title="내 킬">
            내 킬 {counters.playerKills}
          </span>
        </div>

        {!clickThrough && (
          <div className="hud-actions">
            <button
              type="button"
              className={`hud-feed-btn ${toastEnabled ? "active" : ""}`}
              onClick={onToggleToast}
              title="사망/보스 스폰 실시간 팝업 알림 켜기/끄기"
            >
              알림
            </button>
            {!compactMode && (
              <button
                type="button"
                className={`hud-feed-btn ${showFeed ? "active" : ""}`}
                onClick={() => setShowFeed((v) => !v)}
              >
                피드 {feed.length > 0 ? `(${feed.length})` : ""}
              </button>
            )}
          </div>
        )}
      </div>

      {btr && (
        <div className={`btr-bar phase-${btr.phase}`}>
          <span className="btr-badge">BTR</span>
          <span className="btr-text">{btr.summary}</span>
        </div>
      )}

      {visibleBosses.length > 0 && (
        <div className="hud-boss-row">
          {visibleBosses.map((b) => {
            const bossDead =
              b.status === "Confirmed" &&
              b.aliveCount === 0 &&
              b.deadCount > 0;
            const hasLivingGuards = b.guardAlive > 0;

            let cls = "unknown";
            let stateLabel = "대기";

            if (bossDead && !hasLivingGuards) {
              cls = "dead";
              stateLabel = b.guardDead > 0 ? "전멸 ✕" : "사망 ✕";
            } else if (bossDead && hasLivingGuards) {
              cls = "guards-alive";
              stateLabel = `보스 사망 · 가드 ${b.guardAlive}`;
            } else if (b.status === "Confirmed") {
              cls = "confirmed";
              const guardPart = hasLivingGuards
                ? ` · 가드 ${b.guardAlive}`
                : b.guardDead > 0
                  ? " · 가드 전멸"
                  : "";
              stateLabel = `확정${b.aliveCount > 1 ? ` ×${b.aliveCount}` : ""}${guardPart}`;
            } else if (b.status === "Planned") {
              cls = "planned";
              const guardPart = hasLivingGuards ? ` · 가드 ${b.guardAlive}` : "";
              stateLabel = `예정${b.spawnChance != null ? ` ${b.spawnChance}%` : ""}${guardPart}`;
            } else if (b.status === "NotPlanned") {
              cls = "not-planned";
              stateLabel = `없음${b.spawnChance != null ? ` ${b.spawnChance}%` : ""}`;
            } else if (hasLivingGuards) {
              stateLabel = `대기 · 가드 ${b.guardAlive}`;
            }

            return (
              <span
                key={b.role}
                className={`boss-chip ${cls}`}
                title={b.zone ? `구역: ${b.zone}` : undefined}
              >
                {b.nameKo} · {stateLabel}
              </span>
            );
          })}
        </div>
      )}

      {!clickThrough && !compactMode && dynamicFilterItems.length > 0 && (
        <div className="hud-filter-row">
          <span className="filter-label">표시:</span>
          {dynamicFilterItems.map(([k, label]) => (
            <button
              key={k}
              type="button"
              className={`filter-chip ${filters[k] ? "on" : ""}`}
              onClick={() => onToggleFilter(k)}
            >
              {label}
            </button>
          ))}
        </div>
      )}

      {compactMode && toasts.length > 0 && (
        <div className="compact-toast-stack">
          {toasts.map((t) => (
            <div
              key={t.id}
              className={`toast-item kind-${t.kind} cat-${t.category} ${
                t.killedByMe ? "my-kill" : ""
              }`}
            >
              <span className="toast-time">{t.time}</span>
              <span className="toast-text">{t.text}</span>
            </div>
          ))}
        </div>
      )}

      {!clickThrough && !compactMode && showFeed && (
        <div className="hud-feed-list">
          {feed.length === 0 ? (
            <div className="feed-empty">기록된 스폰/사망 이벤트가 없습니다.</div>
          ) : (
            feed.map((ev) => (
              <div
                key={ev.id}
                className={`feed-item ${ev.kind} ${ev.killedByMe ? "my-kill" : ""}`}
              >
                <span className="feed-time">{ev.time}</span>
                <span className="feed-text">{ev.text}</span>
              </div>
            ))
          )}
        </div>
      )}
    </div>
  );
}