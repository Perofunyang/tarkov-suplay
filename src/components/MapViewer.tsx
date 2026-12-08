import { useEffect, useMemo, useRef, useState } from "react";
import L from "leaflet";
import "leaflet/dist/leaflet.css";
import { MapConfig, MapExtent } from "../types/map";
import { AiMarker, MarkerFilters, ToastNotice } from "../types/raid";

interface MapViewerProps {
  mapConfig: MapConfig | null;
  svgContent: string;
  loading: boolean;
  error: string | null;
  clickThrough: boolean;
  markers: AiMarker[];
  filters: MarkerFilters;
  toasts: ToastNotice[];
}

interface SvgFloorLayer {
  key: string;
  label: string;
  rank: number;
  isMainGround: boolean;
  extents: MapExtent[];
  elements: SVGGElement[];
}

interface TileFloorLayer {
  key: string;
  label: string;
  tilePath: string;
  minHeight: number;
  isDefault: boolean;
  isMainGround: boolean;
  extents: MapExtent[];
}

interface MarkerCluster {
  key: string;
  representative: AiMarker;
  members: AiMarker[];
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function applyRotation(latLng: L.LatLng, rotation: number): L.LatLng {
  if (!latLng.lng && !latLng.lat) {
    return L.latLng(0, 0);
  }
  if (!rotation) {
    return latLng;
  }
  const rad = (rotation * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const { lng: x, lat: y } = latLng;
  return L.latLng(x * sin + y * cos, x * cos - y * sin);
}

function createTarkovCRS(mapConfig: MapConfig): L.CRS {
  const [scaleX, marginX, scaleYRaw, marginY] = mapConfig.transform;
  const scaleY = scaleYRaw * -1;
  const rotation = mapConfig.coordinateRotation || 0;

  return L.extend({}, L.CRS.Simple, {
    transformation: new L.Transformation(scaleX, marginX, scaleY, marginY),
    projection: L.extend({}, L.Projection.LonLat, {
      project: (latLng: L.LatLng) => {
        return L.Projection.LonLat.project(applyRotation(latLng, rotation));
      },
      unproject: (point: L.Point) => {
        return applyRotation(L.Projection.LonLat.unproject(point), rotation * -1);
      },
    }),
  });
}

function toLatLngBounds(bounds: [[number, number], [number, number]]): L.LatLngBounds {
  return L.latLngBounds(
    [bounds[0][1], bounds[0][0]],
    [bounds[1][1], bounds[1][0]]
  );
}

function decodeLayerId(el: Element): string {
  const raw =
    el.getAttribute("data-layer") ||
    el.getAttribute("data-name") ||
    el.getAttribute("id") ||
    "";
  return raw.replace(/_x5F_/gi, "_").trim();
}

function getSvgFloorRank(svgLayerName: string, displayName: string): number {
  const n = `${svgLayerName} ${displayName}`.toLowerCase();
  if (
    n.includes("basement") ||
    n.includes("underground") ||
    n.includes("bunker") ||
    n.includes("tunnel") ||
    n.includes("subway")
  ) {
    return -1;
  }
  if (n.includes("ground")) return 0;
  if (n.includes("1st") || n.includes("first")) return 1;
  if (n.includes("2nd") || n.includes("second")) return 2;
  if (n.includes("3rd") || n.includes("third")) return 3;
  if (n.includes("4th") || n.includes("fourth")) return 4;
  if (n.includes("5th") || n.includes("fifth")) return 5;
  if (n.includes("roof")) return 9;
  return 0;
}

function formatSvgFloorLabel(
  svgLayerName: string,
  displayName: string,
  hasGround: boolean,
  hasFirst: boolean
): string {
  const n = `${svgLayerName} ${displayName}`.toLowerCase();
  const offset = hasGround && hasFirst ? 1 : 0;

  if (n.includes("underground") || n.includes("basement") || n.includes("subway")) return "지하";
  if (n.includes("bunker")) return "지하(벙커)";
  if (n.includes("tunnel")) return "터널";
  if (n.includes("ground")) return "1층(지상)";
  if (n.includes("roof")) return "옥상";
  if (n.includes("1st") || n.includes("first")) return `${1 + offset}층`;
  if (n.includes("2nd") || n.includes("second")) return `${2 + offset}층`;
  if (n.includes("3rd") || n.includes("third")) return `${3 + offset}층`;
  if (n.includes("4th") || n.includes("fourth")) return `${4 + offset}층`;
  if (n.includes("5th") || n.includes("fifth")) return `${5 + offset}층`;
  return displayName;
}

function detectConfiguredSvgFloors(
  svgEl: SVGSVGElement,
  mapConfig: MapConfig
): SvgFloorLayer[] {
  const specs: {
    svgLayer: string;
    rawName: string;
    isMainGround: boolean;
    extents: MapExtent[];
  }[] = [];

  if (mapConfig.svgLayer) {
    specs.push({
      svgLayer: mapConfig.svgLayer,
      rawName: "Ground",
      isMainGround: true,
      extents: [],
    });
  }

  for (const layer of mapConfig.layers) {
    if (!layer.svgLayer) continue;
    if (specs.some((s) => s.svgLayer.toLowerCase() === layer.svgLayer!.toLowerCase())) {
      continue;
    }
    specs.push({
      svgLayer: layer.svgLayer,
      rawName: layer.name,
      isMainGround: false,
      extents: layer.extents ?? [],
    });
  }

  if (specs.length < 2) {
    return [];
  }

  const hasGround = specs.some((s) =>
    `${s.svgLayer} ${s.rawName}`.toLowerCase().includes("ground")
  );
  const hasFirst = specs.some((s) => {
    const n = `${s.svgLayer} ${s.rawName}`.toLowerCase();
    return n.includes("1st") || n.includes("first");
  });

  const allGroups = Array.from(svgEl.querySelectorAll<SVGGElement>("g"));
  const matched: SvgFloorLayer[] = [];

  for (const spec of specs) {
    const target = spec.svgLayer.toLowerCase();
    const elements = allGroups.filter((g) => {
      const id = decodeLayerId(g).toLowerCase();
      return id === target || id.startsWith(`${target}_`);
    });

    if (elements.length > 0) {
      const label = formatSvgFloorLabel(
        spec.svgLayer,
        spec.rawName,
        hasGround,
        hasFirst
      );
      matched.push({
        key: spec.svgLayer,
        label,
        rank: getSvgFloorRank(spec.svgLayer, spec.rawName),
        isMainGround: spec.isMainGround,
        extents: spec.extents,
        elements,
      });
    }
  }

  matched.sort((a, b) => a.rank - b.rank);
  return matched.length >= 2 ? matched : [];
}

function formatTileFloorLabel(name: string, tilePath: string): string {
  const numMatch = tilePath.match(/\/(\d{2})_[^/]+\//);
  const deckMap: Record<string, string> = {
    "Control Room": "00. 제어실",
    "Engine Room": "01. 기관실",
    "Engine Room (upper)": "02. 기관실 상층",
    "Fuel Pumps (lower)": "03. 연료펌프 하층",
    "Fuel Pumps": "04. 연료펌프",
    "Storage/Security": "05. 창고/보안",
    "Infirmary": "06. 의무실",
    "Helipad": "07. 헬리패드",
    "Gym/Canteen": "08. 체육관/식당",
    "Accommodation (lower)": "09. 선실(하)",
    "Accommodation (mid)": "10. 선실(중)",
    "Accommodation (upper)": "11. 선실(상)",
    "Officers' Deck": "12. 사관 갑판",
    "Stairs (blocked)": "13. 계단(봉쇄)",
    "Bridge": "14. 함교",
    "Bridge Roof": "15. 함교 옥상",
    "Technical": "지하 기술층",
    "1st Level": "1층",
    "Second Level": "2층",
  };
  if (deckMap[name]) return deckMap[name];
  if (numMatch) return `${numMatch[1]}. ${name}`;
  return name;
}

function buildTileFloors(mapConfig: MapConfig): TileFloorLayer[] {
  const result: TileFloorLayer[] = [];
  const seenPaths = new Set<string>();

  for (const layer of mapConfig.layers) {
    if (!layer.tilePath || seenPaths.has(layer.tilePath)) continue;
    seenPaths.add(layer.tilePath);
    result.push({
      key: layer.tilePath,
      label: formatTileFloorLabel(layer.name, layer.tilePath),
      tilePath: layer.tilePath,
      minHeight: layer.minHeight ?? 0,
      isDefault: layer.show,
      isMainGround: false,
      extents: layer.extents ?? [],
    });
  }

  if (mapConfig.tilePath && !seenPaths.has(mapConfig.tilePath)) {
    const mainMinH = mapConfig.heightRange ? mapConfig.heightRange[0] : 0;
    const defaultName = mapConfig.id === "the-lab" ? "1st Level" : "Main";
    result.push({
      key: mapConfig.tilePath,
      label: formatTileFloorLabel(defaultName, mapConfig.tilePath),
      tilePath: mapConfig.tilePath,
      minHeight: mainMinH,
      isDefault: true,
      isMainGround: true,
      extents: mapConfig.heightRange
        ? [{ height: mapConfig.heightRange, bounds: [] }]
        : [],
    });
  }

  result.sort((a, b) => a.minHeight - b.minHeight);
  return result;
}

function matchesExtents(
  pos: [number, number, number],
  extents: MapExtent[],
  tolerance = 0
): boolean {
  const [x, y, z] = pos;
  for (const ext of extents) {
    const [minH, maxH] = ext.height;
    if (y >= minH - tolerance && y < maxH + tolerance) {
      if (!ext.bounds || ext.bounds.length === 0) {
        return true;
      }
      for (const rect of ext.bounds) {
        const minX = Math.min(rect[0][0], rect[1][0]);
        const maxX = Math.max(rect[0][0], rect[1][0]);
        const minZ = Math.min(rect[0][1], rect[1][1]);
        const maxZ = Math.max(rect[0][1], rect[1][1]);
        if (x >= minX && x <= maxX && z >= minZ && z <= maxZ) {
          return true;
        }
      }
    }
  }
  return false;
}

function shouldShowMarker(marker: AiMarker, filters: MarkerFilters): boolean {
  if (!marker.alive && !filters.dead) return false;
  if (marker.category === "boss" || marker.category === "follower") return filters.boss;
  if (marker.category === "pmc") return filters.pmc;
  if (
    marker.category === "special" ||
    marker.category === "blackdiv" ||
    marker.category === "vsrf" ||
    marker.category === "civilian" ||
    marker.category === "btr"
  ) {
    return filters.special;
  }
  if (marker.category === "sniper") return filters.sniper;
  if (marker.category === "scav") return filters.scav;
  return true;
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

/// 같은 좌표(평면 1.2m, 높이 2.5m 이내) + 동일 상태/종류 핀을 하나의 숫자 배지 클러스터로 묶음
function clusterMarkers(markers: AiMarker[]): MarkerCluster[] {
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
      key: members.map((m) => m.id).sort().join("|"),
      representative,
      members,
    });
  }

  return clusters;
}

function buildClusterIcon(cluster: MarkerCluster): L.DivIcon {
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

  if (!marker.alive) {
    const cls = [
      "ai-pin-dead",
      `cat-${marker.category}`,
      diffCls,
      anyMyKill ? "my-kill" : "",
    ]
      .filter(Boolean)
      .join(" ");

    const deadLabelHtml = showTag
      ? `<span class="ai-pin-tag dead">${safeLabel} ✕</span>`
      : "";

    return L.divIcon({
      className: "ai-pin-wrapper",
      html: `<div class="${cls}">✕</div>${countBadge}${deadLabelHtml}`,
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
    html: `<div class="ai-pin-alive cat-${marker.category} ${diffCls}">${innerSymbol}</div>${countBadge}${labelHtml}`,
    iconSize: [18, 18],
    iconAnchor: [9, 9],
  });
}

export function MapViewer({
  mapConfig,
  svgContent,
  loading,
  error,
  clickThrough,
  markers,
  filters,
  toasts,
}: MapViewerProps) {
  const mapHostRef = useRef<HTMLDivElement>(null);
  const mapRef = useRef<L.Map | null>(null);
  const tileLayerRef = useRef<L.TileLayer | null>(null);
  const aiLayerRef = useRef<L.LayerGroup | null>(null);
  const boundsRef = useRef<L.LatLngBounds | null>(null);
  const lastClusterSigRef = useRef<string>("");
  const [mapVersion, setMapVersion] = useState(0);
  const [tileStatusError, setTileStatusError] = useState<string | null>(null);

  const isSvgMode = Boolean(mapConfig?.svgPath);

  const [svgFloors, setSvgFloors] = useState<SvgFloorLayer[]>([]);
  const [activeSvgFloor, setActiveSvgFloor] = useState<string>("ALL");
  const [soloSvgFloor, setSoloSvgFloor] = useState<boolean>(false);

  const tileFloors = useMemo(() => {
    if (!mapConfig || mapConfig.svgPath) return [];
    return buildTileFloors(mapConfig);
  }, [mapConfig]);

  const [activeTileKey, setActiveTileKey] = useState<string>("");
  const [tileShowAllPins, setTileShowAllPins] = useState<boolean>(false);

  useEffect(() => {
    if (!mapConfig || mapConfig.svgPath) {
      setActiveTileKey("");
      return;
    }
    const def = tileFloors.find((f) => f.isDefault) ?? tileFloors[0];
    setActiveTileKey(def ? def.key : "");
    setTileShowAllPins(false);
  }, [mapConfig, tileFloors]);

  const effectiveTileFloor = useMemo(() => {
    if (tileFloors.length === 0) return null;
    return (
      tileFloors.find((f) => f.key === activeTileKey) ??
      tileFloors.find((f) => f.isDefault) ??
      tileFloors[0]
    );
  }, [tileFloors, activeTileKey]);

  const readyKey = !mapConfig
    ? ""
    : mapConfig.svgPath
      ? !svgContent || loading || error
        ? ""
        : `svg:${mapConfig.id}:${svgContent.length}`
      : `tile:${mapConfig.id}`;

  const latestDataRef = useRef({ mapConfig, svgContent });
  latestDataRef.current = { mapConfig, svgContent };

  useEffect(() => {
    const host = mapHostRef.current;
    const { mapConfig: cfg, svgContent: svg } = latestDataRef.current;
    if (!host || !cfg || !readyKey) return;

    setTileStatusError(null);
    lastClusterSigRef.current = "";

    const crs = createTarkovCRS(cfg);
    const bounds = toLatLngBounds(cfg.bounds);
    boundsRef.current = bounds;

    const map = L.map(host, {
      crs,
      attributionControl: false,
      zoomControl: false,
      minZoom: -2,
      maxZoom: Math.max(cfg.maxZoom + 2, 7),
      zoomSnap: 0.25,
      zoomDelta: 0.5,
      wheelPxPerZoomLevel: 90,
      maxBounds: bounds.pad(0.8),
      fadeAnimation: false,
    });

    mapRef.current = map;
    aiLayerRef.current = L.layerGroup().addTo(map);

    if (cfg.svgPath && svg) {
      const parser = new DOMParser();
      const doc = parser.parseFromString(svg, "image/svg+xml");
      let svgEl = doc.querySelector("svg") as SVGSVGElement | null;

      if (!svgEl) {
        const tmp = document.createElement("div");
        tmp.innerHTML = svg;
        svgEl = tmp.querySelector("svg");
      }

      if (svgEl) {
        svgEl.removeAttribute("width");
        svgEl.removeAttribute("height");

        const svgBounds = cfg.svgBounds ? toLatLngBounds(cfg.svgBounds) : bounds;
        L.svgOverlay(svgEl, svgBounds, { interactive: false }).addTo(map);

        const detected = detectConfiguredSvgFloors(svgEl, cfg);
        setSvgFloors(detected);
        setActiveSvgFloor("ALL");
        setSoloSvgFloor(false);
      }
    } else {
      setSvgFloors([]);
      setSoloSvgFloor(false);
    }

    map.fitBounds(bounds, { animate: false });
    setMapVersion((v) => v + 1);

    const ro = new ResizeObserver(() => {
      if (host.clientWidth === 0 || host.clientHeight === 0) return;
      map.invalidateSize({ animate: false });
    });
    ro.observe(host);

    return () => {
      ro.disconnect();
      lastClusterSigRef.current = "";
      aiLayerRef.current = null;
      tileLayerRef.current = null;
      mapRef.current = null;
      map.remove();
    };
  }, [readyKey]);

  useEffect(() => {
    const map = mapRef.current;
    if (!map || !mapConfig || mapConfig.svgPath || !effectiveTileFloor) return;

    if (tileLayerRef.current) {
      map.removeLayer(tileLayerRef.current);
      tileLayerRef.current = null;
    }

    setTileStatusError(null);
    let loadedCount = 0;
    let errorCount = 0;

    const bounds = toLatLngBounds(mapConfig.bounds);
    const layer = L.tileLayer(effectiveTileFloor.tilePath, {
      tileSize: mapConfig.tileSize || 256,
      bounds,
      minZoom: -2,
      minNativeZoom: mapConfig.minZoom,
      maxZoom: Math.max(mapConfig.maxZoom + 2, 7),
      maxNativeZoom: mapConfig.maxZoom,
      noWrap: true,
    });

    layer.on("tileload", () => {
      loadedCount += 1;
      setTileStatusError(null);
    });

    layer.on("tileerror", () => {
      errorCount += 1;
      if (loadedCount === 0 && errorCount >= 2) {
        setTileStatusError(
          "타일 이미지를 불러오지 못했습니다. (네트워크/방화벽 상태를 확인해 주세요)"
        );
      }
    });

    layer.addTo(map);
    tileLayerRef.current = layer;
  }, [mapVersion, mapConfig, effectiveTileFloor]);

  const floorFilteredMarkers = useMemo(() => {
    const baseVisible = markers.filter((m) => shouldShowMarker(m, filters));

    if (isSvgMode) {
      if (svgFloors.length < 2 || activeSvgFloor === "ALL") {
        return baseVisible;
      }
      const selected = svgFloors.find((f) => f.key === activeSvgFloor);
      if (!selected) return baseVisible;

      if (selected.isMainGround) {
        const otherLayers = svgFloors.filter((f) => !f.isMainGround && f.extents.length > 0);
        return baseVisible.filter((m) =>
          !otherLayers.some((other) => matchesExtents(m.pos, other.extents))
        );
      }
      if (selected.extents.length === 0) return baseVisible;
      return baseVisible.filter((m) => matchesExtents(m.pos, selected.extents));
    }

    if (tileFloors.length < 2 || tileShowAllPins || !effectiveTileFloor) {
      return baseVisible;
    }
    if (effectiveTileFloor.isMainGround) {
      const otherLayers = tileFloors.filter((f) => !f.isMainGround && f.extents.length > 0);
      return baseVisible.filter((m) =>
        !otherLayers.some((other) => matchesExtents(m.pos, other.extents, 0.15))
      );
    }
    if (effectiveTileFloor.extents.length === 0) return baseVisible;
    return baseVisible.filter((m) =>
      matchesExtents(m.pos, effectiveTileFloor.extents, 0.15)
    );
  }, [
    markers,
    filters,
    isSvgMode,
    svgFloors,
    activeSvgFloor,
    tileFloors,
    tileShowAllPins,
    effectiveTileFloor,
  ]);

  useEffect(() => {
    const group = aiLayerRef.current;
    if (!group) return;

    const clusters = clusterMarkers(floorFilteredMarkers);
    const sig =
      `${mapVersion}|${clickThrough ? 1 : 0}|` +
      clusters
        .map((c) => {
          const r = c.representative;
          const myKillCount = c.members.filter((m) => m.killedByMe).length;
          return `${c.key}:${r.alive ? 1 : 0}:${r.pos[0].toFixed(2)},${r.pos[1].toFixed(2)},${r.pos[2].toFixed(2)}:${r.time}:${r.zone}:${myKillCount}`;
        })
        .join(";");

    if (sig === lastClusterSigRef.current) return;
    lastClusterSigRef.current = sig;

    group.clearLayers();

    for (const c of clusters) {
      const rep = c.representative;
      const latLng = L.latLng(rep.pos[2], rep.pos[0]);
      const icon = buildClusterIcon(c);
      const safeLabel = escapeHtml(rep.label);
      const safeTime = escapeHtml(rep.time);
      const safeZone = escapeHtml(rep.zone);

      let tip: string;
      if (c.members.length === 1) {
        const statusText = rep.alive
          ? "생존 추정 (스폰 좌표)"
          : rep.killedByMe
            ? "사망 확인 · 내 킬"
            : "사망 확인";
        const zoneText = safeZone ? `<br/>구역: ${safeZone}` : "";
        tip = `<b>${safeLabel}</b><br/>${statusText}<br/>시각: ${safeTime} · 고도 ${rep.pos[1].toFixed(1)}m${zoneText}`;
      } else {
        const lines = c.members
          .map((m) => `· ${escapeHtml(m.label)}${m.killedByMe ? " [내 킬]" : ""}`)
          .join("<br/>");
        const stateTitle = rep.alive ? "겹친 스폰" : "겹친 사망";
        tip = `<b>${stateTitle} (${c.members.length}명)</b><br/>${lines}<br/>고도 ${rep.pos[1].toFixed(1)}m`;
      }

      L.marker(latLng, { icon, interactive: !clickThrough })
        .bindTooltip(tip, { direction: "top", offset: [0, -8] })
        .addTo(group);
    }
  }, [mapVersion, floorFilteredMarkers, clickThrough]);

  useEffect(() => {
    if (!isSvgMode || svgFloors.length === 0) return;

    if (activeSvgFloor === "ALL") {
      svgFloors.forEach((f) => {
        f.elements.forEach((el) => {
          el.style.display = "";
          el.style.opacity = "1";
        });
      });
      return;
    }

    const selected = svgFloors.find((f) => f.key === activeSvgFloor);
    const selectedRank = selected ? selected.rank : 0;

    svgFloors.forEach((f) => {
      let display = "";
      let opacity = "1";

      if (f.key === activeSvgFloor) {
        display = "";
        opacity = "1";
      } else if (f.rank > selectedRank) {
        display = "none";
      } else if (selectedRank >= 0 && f.rank < 0) {
        display = "none";
      } else if (soloSvgFloor) {
        display = "none";
      } else {
        display = "";
        opacity = "0.2";
      }

      f.elements.forEach((el) => {
        el.style.display = display;
        el.style.opacity = opacity;
      });
    });
  }, [isSvgMode, svgFloors, activeSvgFloor, soloSvgFloor]);

  useEffect(() => {
    const map = mapRef.current;
    if (!map) return;
    if (clickThrough) {
      map.dragging.disable();
      map.scrollWheelZoom.disable();
      map.doubleClickZoom.disable();
    } else {
      map.dragging.enable();
      map.scrollWheelZoom.enable();
      map.doubleClickZoom.enable();
    }
  }, [clickThrough, mapVersion]);

  const stopEvent = (e: React.SyntheticEvent) => {
    e.stopPropagation();
  };

  const currentFloorBadge = isSvgMode
    ? activeSvgFloor === "ALL"
      ? null
      : svgFloors.find((f) => f.key === activeSvgFloor)?.label ?? null
    : tileFloors.length >= 2
      ? tileShowAllPins
        ? `${effectiveTileFloor?.label ?? ""} (전체 핀)`
        : effectiveTileFloor?.label ?? null
      : null;

  return (
    <div className="map-area-wrapper">
      {!clickThrough && isSvgMode && svgFloors.length >= 2 && (
        <div
          className="floor-bar"
          onPointerDown={stopEvent}
          onMouseDown={stopEvent}
        >
          <button
            type="button"
            className={`floor-btn ${activeSvgFloor === "ALL" ? "active" : ""}`}
            onClick={() => setActiveSvgFloor("ALL")}
          >
            전체
          </button>
          {svgFloors.map((f) => (
            <button
              key={f.key}
              type="button"
              className={`floor-btn ${activeSvgFloor === f.key ? "active" : ""}`}
              onClick={() => setActiveSvgFloor(f.key)}
              title={f.key}
            >
              {f.label}
            </button>
          ))}
          {activeSvgFloor !== "ALL" && (
            <button
              type="button"
              className={`floor-btn solo ${soloSvgFloor ? "active" : ""}`}
              onClick={() => setSoloSvgFloor((v) => !v)}
              title="아래층 흐린 배경까지 숨기고 선택한 층만 단독으로 봅니다"
            >
              이 층만
            </button>
          )}
        </div>
      )}

      {!clickThrough && !isSvgMode && tileFloors.length >= 2 && (
        <div
          className="floor-bar"
          onPointerDown={stopEvent}
          onMouseDown={stopEvent}
        >
          {tileFloors.map((f) => (
            <button
              key={f.key}
              type="button"
              className={`floor-btn ${effectiveTileFloor?.key === f.key ? "active" : ""}`}
              onClick={() => setActiveTileKey(f.key)}
            >
              {f.label}
            </button>
          ))}
          <button
            type="button"
            className={`floor-btn solo ${tileShowAllPins ? "active" : ""}`}
            onClick={() => setTileShowAllPins((v) => !v)}
            title="다른 층에 있는 AI 핀까지 모두 표시합니다"
          >
            전체 핀
          </button>
        </div>
      )}

      <div className="map-viewport">
        {clickThrough && currentFloorBadge && (
          <div className="play-floor-badge">{currentFloorBadge}</div>
        )}

        {toasts.length > 0 && (
          <div className="toast-stack">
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

        {loading && <div className="map-status">지도 불러오는 중...</div>}
        {error && !loading && <div className="map-status error">{error}</div>}
        {tileStatusError && !loading && (
          <div className="map-status error">{tileStatusError}</div>
        )}
        <div ref={mapHostRef} className="leaflet-host" />
      </div>

      {!clickThrough && (
        <div
          className="map-controls"
          onPointerDown={stopEvent}
          onMouseDown={stopEvent}
          onDoubleClick={stopEvent}
        >
          <button
            type="button"
            onClick={() => mapRef.current?.zoomIn(0.5)}
            title="확대"
          >
            +
          </button>
          <button
            type="button"
            onClick={() => mapRef.current?.zoomOut(0.5)}
            title="축소"
          >
            -
          </button>
          <button
            type="button"
            onClick={() => {
              if (mapRef.current && boundsRef.current) {
                mapRef.current.fitBounds(boundsRef.current, { animate: false });
              }
            }}
            title="화면 초기화"
          >
            Reset
          </button>
        </div>
      )}
    </div>
  );
}