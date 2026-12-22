import { useEffect, useMemo, useRef, useState } from "react";
import L from "leaflet";
import "leaflet/dist/leaflet.css";
import "./MapViewer.css";
import { BtrStop, MapConfig } from "../types/map";
import { QuestPinItem, QuestPolygonItem } from "../types/quest";
import {
  AiMarker,
  BtrStatus,
  MarkerFilters,
  PlayerPosition,
  ToastNotice,
} from "../types/raid";
import {
  computeScreenHeadingDeg,
  createTarkovCRS,
  gamePosToLatLng,
  toLatLngBounds,
} from "../utils/tarkovCrs";
import {
  buildTileFloors,
  detectConfiguredSvgFloors,
  filterBySvgFloor,
  filterByTileFloor,
  FloorExtentRef,
  getFloorHintFromList,
  getFloorLabelFromList,
  resolveFloorKeyForPosition,
  SvgFloorLayer,
} from "../utils/floorResolver";
import {
  buildClusterIcon,
  buildClusterSignature,
  buildClusterTooltip,
  clusterMarkers,
  escapeHtml,
  extractProfileFromMarkerId,
  shouldShowMarker,
} from "../utils/markerIcons";

interface MapViewerProps {
  mapConfig: MapConfig | null;
  svgContent: string;
  loading: boolean;
  error: string | null;
  clickThrough: boolean;
  markers: AiMarker[];
  recentDeathProfiles: string[];
  playerPosition: PlayerPosition | null;
  btr: BtrStatus | null;
  btrStops: BtrStop[];
  questPins: QuestPinItem[];
  questPolygons: QuestPolygonItem[];
  filters: MarkerFilters;
  toasts: ToastNotice[];
}

function normalizeBtrStopKey(name: string): string {
  const s = name.toLowerCase();
  // Streets of Tarkov
  if (s.includes("old") && s.includes("scav")) return "oldScavCheckpoint";
  if (s.includes("pinewood")) return "pinewoodHotel";
  if (s.includes("tram")) return "tram";
  if (s.includes("rodina") || s.includes("cinema")) return "rodinaCinema";
  if (s.includes("crane")) return "collapsedCrane";
  if (s.includes("city center") || s.includes("citycenter")) return "cityCenter";
  // Woods
  if ((s.includes("old") && s.includes("sawmill")) || s.includes("abandoned")) {
    return "oldSawmill";
  }
  if (s.includes("sawmill") || s.includes("lumber")) return "sawmill";
  if (s.includes("scav") && s.includes("bunker")) return "scavBunker";
  if (s.includes("bunker")) return "scavBunker";
  if (s.includes("sunken")) return "sunkenVillage";
  if (s.includes("depot") || s.includes("train")) return "trainDepot";
  if (s.includes("emercom")) return "emercomBase";
  if (s.includes("junction")) return "junction";
  // Lighthouse
  if (s.includes("northern") && s.includes("checkpoint")) {
    return "northernCheckpoint";
  }
  if (s.includes("un") && s.includes("checkpoint")) return "unCheckpoint";
  if (s.includes("building 1") || s.includes("wtp 1") || s.includes("wtp1")) {
    return "wtpBuilding1";
  }
  if (s.includes("building 2") || s.includes("wtp 2") || s.includes("wtp2")) {
    return "wtpBuilding2";
  }
  if (s.includes("construction")) return "construction";
  if (s.includes("road to lighthouse")) return "roadToLighthouse";
  if (s.includes("southern road")) return "southernRoad";
  if (s.includes("village") && s.includes("crossroad")) {
    return "villageCrossroads";
  }
  if (s.includes("checkpoint")) return "checkpoint";
  if (s.includes("village")) return "sunkenVillage";
  return s;
}

function findStopByKey(key: string, btrStops: BtrStop[]): BtrStop | null {
  return btrStops.find((s) => normalizeBtrStopKey(s.name) === key) ?? null;
}

export function MapViewer({
  mapConfig,
  svgContent,
  loading,
  error,
  clickThrough,
  markers,
  recentDeathProfiles,
  playerPosition,
  btr,
  btrStops,
  questPins,
  questPolygons,
  filters,
  toasts,
}: MapViewerProps) {
  const mapHostRef = useRef<HTMLDivElement>(null);
  const mapRef = useRef<L.Map | null>(null);
  const tileLayerRef = useRef<L.TileLayer | null>(null);
  const aiLayerRef = useRef<L.LayerGroup | null>(null);
  const btrLayerRef = useRef<L.LayerGroup | null>(null);
  const questLayerRef = useRef<L.LayerGroup | null>(null);
  const playerLayerRef = useRef<L.LayerGroup | null>(null);
  const boundsRef = useRef<L.LatLngBounds | null>(null);
  const lastClusterSigRef = useRef<string>("");
  const lastAutoFloorFileRef = useRef<string>("");
  const needsFitRef = useRef<boolean>(false);
  const lastViewportSizeRef = useRef<{ w: number; h: number } | null>(null);
  const [mapVersion, setMapVersion] = useState(0);
  const [tileStatusError, setTileStatusError] = useState<string | null>(null);

  const isSvgMode = Boolean(mapConfig?.svgPath);

  const [svgFloors, setSvgFloors] = useState<SvgFloorLayer[]>([]);
  const [activeSvgFloor, setActiveSvgFloor] = useState<string>("ALL");
  const [soloSvgFloor, setSoloSvgFloor] = useState<boolean>(false);
  const [autoFloor, setAutoFloor] = useState<boolean>(true);

  const tileFloors = useMemo(() => {
    if (!mapConfig || mapConfig.svgPath) return [];
    return buildTileFloors(mapConfig);
  }, [mapConfig]);

  const [activeTileKey, setActiveTileKey] = useState<string>("");

  useEffect(() => {
    if (!mapConfig || mapConfig.svgPath) {
      setActiveTileKey("");
      return;
    }
    if (mapConfig.id === "the-lab") {
      setActiveTileKey("ALL");
      return;
    }
    const def = tileFloors.find((f) => f.isDefault) ?? tileFloors[0];
    setActiveTileKey(def ? def.key : "");
  }, [mapConfig, tileFloors]);

  const effectiveTileFloor = useMemo(() => {
    if (tileFloors.length === 0) return null;
    if (activeTileKey === "ALL") {
      return tileFloors.find((f) => f.isDefault) ?? tileFloors[0];
    }
    return (
      tileFloors.find((f) => f.key === activeTileKey) ??
      tileFloors.find((f) => f.isDefault) ??
      tileFloors[0]
    );
  }, [tileFloors, activeTileKey]);

  const floorExtentList = useMemo<FloorExtentRef[]>(() => {
    if (isSvgMode) {
      return svgFloors.map((f) => ({
        key: f.key,
        label: f.label,
        isMainGround: f.isMainGround,
        extents: f.extents,
        orderValue: f.rank,
      }));
    }
    return tileFloors.map((f) => ({
      key: f.key,
      label: f.label,
      isMainGround: f.isMainGround,
      extents: f.extents,
      orderValue: f.minHeight,
    }));
  }, [isSvgMode, svgFloors, tileFloors]);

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
    lastAutoFloorFileRef.current = "";
    needsFitRef.current = false;
    lastViewportSizeRef.current = null;

    const crs = createTarkovCRS(cfg);
    const bounds = toLatLngBounds(cfg.bounds);
    boundsRef.current = bounds;

    const map = L.map(host, {
      crs,
      attributionControl: false,
      zoomControl: false,
      minZoom: -4,
      maxZoom: Math.max(cfg.maxZoom + 2, 7),
      zoomSnap: 0,
      zoomDelta: 0.35,
      wheelPxPerZoomLevel: 90,
      maxBounds: bounds.pad(0.8),
      fadeAnimation: false,
    });

    mapRef.current = map;

    const clampTooltip = (e: L.TooltipEvent) => {
      const el = e.tooltip.getElement();
      if (!el) return;
      el.style.marginLeft = "0px";
      el.style.marginTop = "0px";
      requestAnimationFrame(() => {
        const hostRect = host.getBoundingClientRect();
        const rect = el.getBoundingClientRect();
        const pad = 6;
        let dx = 0;
        if (rect.left < hostRect.left + pad) {
          dx = hostRect.left + pad - rect.left;
        } else if (rect.right > hostRect.right - pad) {
          dx = hostRect.right - pad - rect.right;
        }
        let dy = 0;
        if (rect.top < hostRect.top + pad) {
          dy = hostRect.top + pad - rect.top;
        } else if (rect.bottom > hostRect.bottom - pad) {
          dy = hostRect.bottom - pad - rect.bottom;
        }
        if (dx !== 0) el.style.marginLeft = `${Math.round(dx)}px`;
        if (dy !== 0) el.style.marginTop = `${Math.round(dy)}px`;
      });
    };
    map.on("tooltipopen", clampTooltip);

    aiLayerRef.current = L.layerGroup().addTo(map);
    btrLayerRef.current = L.layerGroup().addTo(map);
    questLayerRef.current = L.layerGroup().addTo(map);
    playerLayerRef.current = L.layerGroup().addTo(map);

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

    if (host.clientWidth > 0 && host.clientHeight > 0) {
      map.fitBounds(bounds, { animate: false });
      needsFitRef.current = false;
      lastViewportSizeRef.current = {
        w: host.clientWidth,
        h: host.clientHeight,
      };
    } else {
      needsFitRef.current = true;
      lastViewportSizeRef.current = null;
    }
    setMapVersion((v) => v + 1);

    const ro = new ResizeObserver(() => {
      const w = host.clientWidth;
      const h = host.clientHeight;
      if (w === 0 || h === 0) return;

      map.invalidateSize({ animate: false });

      if (needsFitRef.current && boundsRef.current) {
        map.fitBounds(boundsRef.current, { animate: false });
        needsFitRef.current = false;
        lastViewportSizeRef.current = { w, h };
        return;
      }

      const prev = lastViewportSizeRef.current;
      if (prev && prev.h > 0 && Math.abs(h - prev.h) >= 4) {
        const ratio =
          prev.w > 0 && Math.abs(w - prev.w) >= 4
            ? Math.min(w / prev.w, h / prev.h)
            : h / prev.h;
        const deltaZoom = Math.log2(ratio);
        if (Number.isFinite(deltaZoom) && Math.abs(deltaZoom) > 0.005) {
          const targetZoom = Math.max(
            -4,
            Math.min(map.getMaxZoom(), map.getZoom() + deltaZoom)
          );
          map.setView(map.getCenter(), targetZoom, { animate: false });
        }
      }
      lastViewportSizeRef.current = { w, h };
    });
    ro.observe(host);

    return () => {
      ro.disconnect();
      lastClusterSigRef.current = "";
      needsFitRef.current = false;
      lastViewportSizeRef.current = null;
      playerLayerRef.current = null;
      questLayerRef.current = null;
      btrLayerRef.current = null;
      aiLayerRef.current = null;
      tileLayerRef.current = null;
      mapRef.current = null;
      map.off("tooltipopen", clampTooltip);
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
      minZoom: -4,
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

  // PrintScreen 새 좌표 수신 시 현재 고도에 맞는 층으로 자동 전환
  useEffect(() => {
    if (!autoFloor || !playerPosition || floorExtentList.length < 2) return;
    if (lastAutoFloorFileRef.current === playerPosition.fileName) return;

    const targetKey = resolveFloorKeyForPosition(
      playerPosition.pos,
      floorExtentList,
      isSvgMode ? 0 : 0.15
    );
    if (!targetKey) return;

    lastAutoFloorFileRef.current = playerPosition.fileName;
    if (isSvgMode) {
      setActiveSvgFloor(targetKey);
    } else {
      setActiveTileKey(targetKey);
    }
  }, [autoFloor, playerPosition, floorExtentList, isSvgMode]);

  const floorFilteredMarkers = useMemo(() => {
    const baseVisible = markers.filter((m) => shouldShowMarker(m, filters));
    if (isSvgMode) {
      return filterBySvgFloor(baseVisible, svgFloors, activeSvgFloor);
    }
    return filterByTileFloor(
      baseVisible,
      tileFloors,
      effectiveTileFloor,
      activeTileKey === "ALL"
    );
  }, [
    markers,
    filters,
    isSvgMode,
    svgFloors,
    activeSvgFloor,
    tileFloors,
    activeTileKey,
    effectiveTileFloor,
  ]);

  useEffect(() => {
    const group = aiLayerRef.current;
    if (!group) return;

    const recentSet = new Set(recentDeathProfiles);
    const showFloorHints = isSvgMode
      ? activeSvgFloor === "ALL" && svgFloors.length >= 2
      : activeTileKey === "ALL" &&
        tileFloors.length >= 2 &&
        Boolean(effectiveTileFloor);

    const baseFloorKey = isSvgMode
      ? (svgFloors.find((f) => f.isMainGround) ?? svgFloors[0])?.key ?? ""
      : effectiveTileFloor?.key ?? "";
    const hintTolerance = isSvgMode ? 0 : 0.15;
    const floorTagPrefix = showFloorHints ? `ALL:${baseFloorKey}` : "SINGLE";

    const clusters = clusterMarkers(floorFilteredMarkers);
    const sig = buildClusterSignature(
      clusters,
      mapVersion,
      clickThrough,
      recentSet,
      floorTagPrefix
    );

    if (sig === lastClusterSigRef.current) return;
    lastClusterSigRef.current = sig;

    group.clearLayers();

    for (const c of clusters) {
      const rep = c.representative;
      const latLng = gamePosToLatLng(rep.pos);
      const isRecentDeath =
        !rep.alive &&
        c.members.some((m) => recentSet.has(extractProfileFromMarkerId(m.id)));
      const floorHint = showFloorHints
        ? getFloorHintFromList(
            rep.pos,
            floorExtentList,
            baseFloorKey,
            hintTolerance
          )
        : null;
      const floorLabel = showFloorHints
        ? getFloorLabelFromList(rep.pos, floorExtentList, hintTolerance)
        : null;

      const icon = buildClusterIcon(c, isRecentDeath, floorHint);
      const tip = buildClusterTooltip(c, floorLabel);

      L.marker(latLng, { icon, interactive: !clickThrough })
        .bindTooltip(tip, { direction: "auto", offset: [0, -8] })
        .addTo(group);
    }
  }, [
    mapVersion,
    floorFilteredMarkers,
    clickThrough,
    recentDeathProfiles,
    isSvgMode,
    activeSvgFloor,
    svgFloors,
    activeTileKey,
    tileFloors,
    effectiveTileFloor,
    floorExtentList,
  ]);

  useEffect(() => {
    const group = btrLayerRef.current;
    if (!group) return;
    group.clearLayers();

    if (!filters.btr || !btr || !btr.currentStop || btrStops.length === 0) {
      return;
    }

    const fromStop = findStopByKey(btr.currentStop, btrStops);
    if (!fromStop) return;
    const toStop = btr.nextStop ? findStopByKey(btr.nextStop, btrStops) : null;

    const p = Math.max(0, Math.min(1, btr.progress || 0));
    const pos: [number, number, number] =
      toStop && btr.phase === "moving"
        ? [
            fromStop.pos[0] + (toStop.pos[0] - fromStop.pos[0]) * p,
            fromStop.pos[1] + (toStop.pos[1] - fromStop.pos[1]) * p,
            fromStop.pos[2] + (toStop.pos[2] - fromStop.pos[2]) * p,
          ]
        : fromStop.pos;

    for (const stop of btrStops) {
      L.marker(gamePosToLatLng(stop.pos), {
        icon: L.divIcon({
          className: "btr-stop-dot",
          iconSize: [6, 6],
          iconAnchor: [3, 3],
        }),
        interactive: false,
      }).addTo(group);
    }

    const icon = L.divIcon({
      className: "ai-pin-wrapper",
      html: `<div class="ai-pin-alive cat-btr"></div>`,
      iconSize: [18, 18],
      iconAnchor: [9, 9],
    });

    const tip = `<b>BTR (추정 위치)</b><br/>${escapeHtml(btr.summary)}`;

    L.marker(gamePosToLatLng(pos), { icon, interactive: !clickThrough })
      .bindTooltip(tip, { direction: "auto", offset: [0, -8] })
      .addTo(group);
  }, [mapVersion, btr, btrStops, filters.btr, clickThrough]);

  // 퀘스트 핀 & zone outline 폴리곤
  useEffect(() => {
    const group = questLayerRef.current;
    if (!group) return;
    group.clearLayers();

    if (!filters.quest) return;

    const pinGlyph = (kind: QuestPinItem["kind"]): string => {
      switch (kind) {
        case "plant":
          return "▼";
        case "mark":
          return "M";
        case "use":
          return "✦";
        case "shoot":
          return "⌖";
        case "extract":
          return "→";
        default:
          return "";
      }
    };

    for (const poly of questPolygons) {
      const latLngs = poly.outline.map(([x, z]) => L.latLng(z, x));
      const isShoot = poly.kind === "shoot";
      const tip = `<b>${escapeHtml(poly.taskTitle)}</b><br/>${escapeHtml(
        poly.objectiveDesc
      )}`;
      L.polygon(latLngs, {
        color: isShoot ? "#f87171" : "#fbbf24",
        weight: 1.5,
        dashArray: "5 4",
        fillColor: isShoot ? "#ef4444" : "#f59e0b",
        fillOpacity: 0.14,
        interactive: !clickThrough,
      })
        .bindTooltip(tip, { direction: "top" })
        .addTo(group);
    }

    for (const pin of questPins) {
      const glyph = pinGlyph(pin.kind);
      const icon = L.divIcon({
        className: "quest-pin-wrapper",
        html: `<div class="quest-pin-dot kind-${pin.kind}">${glyph}</div>`,
        iconSize: [18, 18],
        iconAnchor: [9, 9],
      });

      const extraLines = [
        pin.itemLabel ? `아이템/지점: ${escapeHtml(pin.itemLabel)}` : "",
        pin.keyHint ? `열쇠: ${escapeHtml(pin.keyHint)}` : "",
      ]
        .filter(Boolean)
        .join("<br/>");

      const tip = `<b>${escapeHtml(pin.taskTitle)}</b><br/>${escapeHtml(
        pin.objectiveDesc
      )}${extraLines ? `<br/>${extraLines}` : ""}`;

      L.marker(gamePosToLatLng(pin.pos), {
        icon,
        interactive: !clickThrough,
        zIndexOffset: 500,
      })
        .bindTooltip(tip, { direction: "top", offset: [0, -8] })
        .addTo(group);
    }
  }, [mapVersion, questPins, questPolygons, filters.quest, clickThrough]);

  useEffect(() => {
    const group = playerLayerRef.current;
    const map = mapRef.current;
    if (!group || !map) return;

    group.clearLayers();
    if (!playerPosition) return;

    const headingDeg = computeScreenHeadingDeg(
      map,
      playerPosition.pos,
      playerPosition.forward
    );

    const coneHtml =
      headingDeg !== null
        ? `<svg class="player-fov-svg" viewBox="0 0 64 64" style="transform: rotate(${headingDeg.toFixed(1)}deg)">
             <defs>
               <linearGradient id="playerFovGrad" x1="0" y1="1" x2="0" y2="0">
                 <stop offset="0%" stop-color="#10b981" stop-opacity="0.55" />
                 <stop offset="100%" stop-color="#10b981" stop-opacity="0.04" />
               </linearGradient>
             </defs>
             <path d="M32,32 L14,4 A28,28 0 0,1 50,4 Z" fill="url(#playerFovGrad)" />
             <line x1="32" y1="32" x2="32" y2="6" stroke="#6ee7b7" stroke-width="1.6" stroke-linecap="round" />
           </svg>`
        : "";

    const icon = L.divIcon({
      className: "player-pin-wrapper",
      html: `${coneHtml}<div class="player-pin-dot"></div>`,
      iconSize: [64, 64],
      iconAnchor: [32, 32],
    });

    const floorLabel =
      floorExtentList.length >= 2
        ? getFloorLabelFromList(
            playerPosition.pos,
            floorExtentList,
            isSvgMode ? 0 : 0.15
          )
        : null;
    const floorPart = floorLabel ? ` · ${escapeHtml(floorLabel)}` : "";
    const tip = `<b>내 위치 (PrintScreen)</b><br/>시각: ${escapeHtml(
      playerPosition.time
    )} · 고도 ${playerPosition.pos[1].toFixed(1)}m${floorPart}<br/>좌표: (${playerPosition.pos[0].toFixed(
      1
    )}, ${playerPosition.pos[2].toFixed(1)})`;

    L.marker(gamePosToLatLng(playerPosition.pos), {
      icon,
      interactive: !clickThrough,
      zIndexOffset: 900,
    })
      .bindTooltip(tip, { direction: "auto", offset: [0, -10] })
      .addTo(group);
  }, [mapVersion, playerPosition, clickThrough, floorExtentList, isSvgMode]);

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
    ? svgFloors.length >= 2
      ? activeSvgFloor === "ALL"
        ? "전체"
        : svgFloors.find((f) => f.key === activeSvgFloor)?.label ?? null
      : null
    : tileFloors.length >= 2
      ? activeTileKey === "ALL"
        ? "전체 (1층 기반)"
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
          <div className="floor-bar-right">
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
            <button
              type="button"
              className={`floor-btn solo ${autoFloor ? "active" : ""}`}
              onClick={() => setAutoFloor((v) => !v)}
              title="PrintScreen 입력 시 내 고도에 맞는 층으로 자동 전환합니다"
            >
              자동층
            </button>
          </div>
        </div>
      )}

      {!clickThrough && !isSvgMode && tileFloors.length >= 2 && (
        <div
          className="floor-bar"
          onPointerDown={stopEvent}
          onMouseDown={stopEvent}
        >
          <button
            type="button"
            className={`floor-btn ${activeTileKey === "ALL" ? "active" : ""}`}
            onClick={() => setActiveTileKey("ALL")}
            title="1층 지도 위에 모든 층의 스폰/사망 핀을 함께 표시합니다"
          >
            전체
          </button>
          {tileFloors.map((f) => (
            <button
              key={f.key}
              type="button"
              className={`floor-btn ${activeTileKey === f.key ? "active" : ""}`}
              onClick={() => setActiveTileKey(f.key)}
            >
              {f.label}
            </button>
          ))}
          <div className="floor-bar-right">
            <button
              type="button"
              className={`floor-btn solo ${autoFloor ? "active" : ""}`}
              onClick={() => setAutoFloor((v) => !v)}
              title="PrintScreen 입력 시 내 고도에 맞는 층으로 자동 전환합니다"
            >
              자동층
            </button>
          </div>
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