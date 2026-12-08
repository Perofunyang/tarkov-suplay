import { useState } from "react";
import { MarkerFilters, RaidSnapshot } from "../types/raid";

interface RaidHudProps {
  snapshot: RaidSnapshot | null;
  clickThrough: boolean;
  filters: MarkerFilters;
  onToggleFilter: (key: keyof MarkerFilters) => void;
  toastEnabled: boolean;
  onToggleToast: () => void;
}

export function RaidHud({
  snapshot,
  clickThrough,
  filters,
  onToggleFilter,
  toastEnabled,
  onToggleToast,
}: RaidHudProps) {
  const [showFeed, setShowFeed] = useState(false);

  if (!snapshot) return null;

  const { bosses, counters, feed } = snapshot;

  return (
    <div className="raid-hud" onPointerDown={(e) => e.stopPropagation()}>
      <div className="hud-summary-row">
        <div className="hud-counters">
          <span className="cnt-pill pmc" title="생존 추정 PMC / 사망 확인 PMC">
            PMC {counters.pmcAlive}
            {counters.pmcDead > 0 ? ` (✕${counters.pmcDead})` : ""}
          </span>
          <span className="cnt-pill scav" title="생존 추정 스캐브 / 사망 확인 스캐브">
            스캐브 {counters.scavAlive}
            {counters.scavDead > 0 ? ` (✕${counters.scavDead})` : ""}
          </span>
          {(counters.sniperAlive > 0 || counters.sniperDead > 0) && (
            <span className="cnt-pill sniper" title="저격 스캐브 (Marksman)">
              저격 {counters.sniperAlive}
              {counters.sniperDead > 0 ? ` (✕${counters.sniperDead})` : ""}
            </span>
          )}
          {(counters.specialAlive > 0 || counters.specialDead > 0) && (
            <span className="cnt-pill special" title="로그 / 레이더 / 블랙 디비전">
              특수AI {counters.specialAlive}
              {counters.specialDead > 0 ? ` (✕${counters.specialDead})` : ""}
            </span>
          )}
          <span className="cnt-pill kills" title="내 킬 수">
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
            <button
              type="button"
              className={`hud-feed-btn ${showFeed ? "active" : ""}`}
              onClick={() => setShowFeed((v) => !v)}
            >
              피드 {feed.length > 0 ? `(${feed.length})` : ""}
            </button>
          </div>
        )}
      </div>

      {/* 보스 상태 배지 (확정 / 예정·대기 / 스폰 없음 / 확인 대기) */}
      {bosses.length > 0 && (
        <div className="hud-boss-row">
          {bosses.map((b) => {
            const allDead =
              b.status === "Confirmed" && b.aliveCount === 0 && b.deadCount > 0;

            let cls = "unknown";
            let stateLabel = "대기";

            if (allDead) {
              cls = "dead";
              stateLabel = "사망 ✕";
            } else if (b.status === "Confirmed") {
              cls = "confirmed";
              stateLabel = `확정${b.aliveCount > 1 ? ` ×${b.aliveCount}` : ""}`;
            } else if (b.status === "Planned") {
              cls = "planned";
              stateLabel = `예정${b.spawnChance != null ? ` ${b.spawnChance}%` : ""}`;
            } else if (b.status === "NotPlanned") {
              cls = "not-planned";
              stateLabel = `없음${b.spawnChance != null ? ` ${b.spawnChance}%` : ""}`;
            }

            return (
              <span
                key={b.role}
                className={`boss-chip ${cls}`}
                title={b.zone ? `구역: ${b.zone}` : b.role}
              >
                {b.nameKo} · {stateLabel}
                {b.zone ? ` (${b.zone})` : ""}
              </span>
            );
          })}
        </div>
      )}

      {!clickThrough && (
        <div className="hud-filter-row">
          <span className="filter-label">표시:</span>
          {(
            [
              ["boss", "보스"],
              ["pmc", "PMC"],
              ["special", "특수AI"],
              ["sniper", "저격"],
              ["scav", "스캐브"],
              ["dead", "사망✕"],
            ] as [keyof MarkerFilters, string][]
          ).map(([k, label]) => (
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

      {!clickThrough && showFeed && (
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