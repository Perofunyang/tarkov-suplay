import L from "leaflet";
import { AiMarker, MarkerFilters } from "../types/raid";

export interface MarkerCluster {
  key: string;
  representative: AiMarker;
  members: AiMarker[];
}

export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function extractProfileFromMarkerId(markerId: string): string {
  const idx = markerId.indexOf("_");
  return idx >= 0 ? markerId.slice(idx + 1) : markerId;
}

export function shouldShowMarker(
  marker: AiMarker,
  filters: MarkerFilters
): boolean {
  if (!marker.alive && !filters.dead) return false;
  switch (marker.category) {
    case "boss":
    case "follower":
      return filters.boss;
    case "pmc":
      return filters.pmc;
    case "blackdiv":
      return filters.blackdiv;
    case "vsrf":
      return filters.vsrf;
    case "rogue":
      return filters.rogue;
    case "raider":
      return filters.raider;
    case "civilian":
      return filters.civilian;
    case "sniper":
      return filters.sniper;
    case "scav":
      return filters.scav;
    case "special":
      return filters.special;
    default:
      return true;
  }
}

function difficultyRank(diff: string): number {
  switch (diff) {
    case "impossible":
      return 4;
    case "hard":
      return 3;
    case "normal":
      return 2;
    case "easy":
      return 1;
    default:
      return 0;
  }
}

export function clusterMarkers(markers: AiMarker[]): MarkerCluster[] {
  const clusters: MarkerCluster[] = [];
  const used = new Array<boolean>(markers.length).fill(false);

  for (let i = 0; i < markers.length; i++) {
    if (used[i]) continue;
    used[i] = true;
    const members: AiMarker[] = [markers[i]];

    for (let j = i + 1; j < markers.length; j++) {
      if (used[j]) continue;
      if (markers[i].alive !== markers[j].alive) continue;
      if (markers[i].category !== markers[j].category) continue;
      const dx = markers[i].pos[0] - markers[j].pos[0];
      const dy = markers[i].pos[1] - markers[j].pos[1];
      const dz = markers[i].pos[2] - markers[j].pos[2];
      if (Math.abs(dy) <= 2.5 && dx * dx + dz * dz <= 1.2 * 1.2) {
        used[j] = true;
        members.push(markers[j]);
      }
    }

    const representative = [...members].sort((a, b) => {
      if (a.killedByMe !== b.killedByMe) return a.killedByMe ? -1 : 1;
      return difficultyRank(b.difficulty) - difficultyRank(a.difficulty);
    })[0];

    clusters.push({
      key: members
        .map((m) => m.id)
        .sort()
        .join("|"),
      representative,
      members,
    });
  }

  return clusters;
}

export function buildClusterSignature(
  clusters: MarkerCluster[],
  mapVersion: number,
  clickThrough: boolean,
  recentDeathSet: Set<string>,
  floorTagPrefix: string
): string {
  return (
    `${mapVersion}|${clickThrough ? 1 : 0}|${floorTagPrefix}|` +
    clusters
      .map((c) => {
        const r = c.representative;
        const myKillCount = c.members.filter((m) => m.killedByMe).length;
        const recent =
          !r.alive &&
          c.members.some((m) =>
            recentDeathSet.has(extractProfileFromMarkerId(m.id))
          );
        return `${c.key}:${r.alive ? 1 : 0}:${r.pos[0].toFixed(2)},${r.pos[1].toFixed(2)},${r.pos[2].toFixed(2)}:${r.time}:${r.zone}:${myKillCount}:${recent ? 1 : 0}`;
      })
      .join(";")
  );
}

export function buildClusterIcon(
  cluster: MarkerCluster,
  isRecentDeath = false,
  floorHint: "up" | "down" | null = null
): L.DivIcon {
  const marker = cluster.representative;
  const count = cluster.members.length;
  const anyMyKill = cluster.members.some((m) => m.killedByMe);
  const safeLabel = escapeHtml(marker.label);

  const diffCls =
    marker.category === "pmc" && marker.difficulty
      ? `diff-${marker.difficulty}`
      : "";

  const showTag = marker.category === "boss" || marker.category === "btr";
  const countBadge =
    count >= 2 ? `<span class="pin-count-badge">${count}</span>` : "";
  const floorBadge = floorHint
    ? `<span class="pin-floor-hint ${floorHint}">${floorHint === "up" ? "▲" : "▼"}</span>`
    : "";

  if (!marker.alive) {
    const cls = [
      "ai-pin-dead",
      `cat-${marker.category}`,
      diffCls,
      anyMyKill ? "my-kill" : "",
      isRecentDeath ? "recent-death" : "",
    ]
      .filter(Boolean)
      .join(" ");

    const deadLabelHtml = showTag
      ? `<span class="ai-pin-tag dead">${safeLabel} ✕</span>`
      : "";

    return L.divIcon({
      className: "ai-pin-wrapper",
      html: `<div class="${cls}">✕</div>${floorBadge}${countBadge}${deadLabelHtml}`,
      iconSize: [18, 18],
      iconAnchor: [9, 9],
    });
  }

  const labelHtml = showTag
    ? `<span class="ai-pin-tag">${safeLabel}</span>`
    : "";

  const innerSymbol =
    marker.category === "pmc" && marker.difficulty === "impossible" ? "!" : "";

  return L.divIcon({
    className: "ai-pin-wrapper",
    html: `<div class="ai-pin-alive cat-${marker.category} ${diffCls}">${innerSymbol}</div>${floorBadge}${countBadge}${labelHtml}`,
    iconSize: [18, 18],
    iconAnchor: [9, 9],
  });
}

export function buildClusterTooltip(
  cluster: MarkerCluster,
  floorLabel: string | null = null
): string {
  const rep = cluster.representative;
  const safeLabel = escapeHtml(rep.label);
  const safeTime = escapeHtml(rep.time);
  const safeZone = escapeHtml(rep.zone);
  const floorText = floorLabel ? ` · ${escapeHtml(floorLabel)}` : "";

  if (cluster.members.length === 1) {
    const statusText = rep.alive
      ? "생존 추정 (스폰 좌표)"
      : rep.killedByMe
        ? "사망 확인 · 내 킬"
        : "사망 확인";
    const zoneText = safeZone ? `<br/>구역: ${safeZone}` : "";
    return `<b>${safeLabel}</b><br/>${statusText}<br/>시각: ${safeTime} · 고도 ${rep.pos[1].toFixed(1)}m${floorText}${zoneText}`;
  }

  const lines = cluster.members
    .map((m) => `· ${escapeHtml(m.label)}${m.killedByMe ? " [내 킬]" : ""}`)
    .join("<br/>");
  const stateTitle = rep.alive ? "겹친 스폰" : "겹친 사망";
  return `<b>${stateTitle} (${cluster.members.length}명)</b><br/>${lines}<br/>고도 ${rep.pos[1].toFixed(1)}m${floorText}`;
}