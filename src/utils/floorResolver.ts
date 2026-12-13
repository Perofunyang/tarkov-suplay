import { MapConfig, MapExtent } from "../types/map";

export interface SvgFloorLayer {
  key: string;
  label: string;
  rank: number;
  isMainGround: boolean;
  extents: MapExtent[];
  elements: SVGGElement[];
}

export interface TileFloorLayer {
  key: string;
  label: string;
  tilePath: string;
  minHeight: number;
  isDefault: boolean;
  isMainGround: boolean;
  extents: MapExtent[];
}

export function decodeLayerId(el: Element): string {
  const raw =
    el.getAttribute("data-layer") ||
    el.getAttribute("data-name") ||
    el.getAttribute("id") ||
    "";
  return raw.replace(/_x5F_/gi, "_").trim();
}

export function getSvgFloorRank(
  svgLayerName: string,
  displayName: string
): number {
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

export function formatSvgFloorLabel(
  svgLayerName: string,
  displayName: string,
  hasGround: boolean,
  hasFirst: boolean
): string {
  const n = `${svgLayerName} ${displayName}`.toLowerCase();
  const offset = hasGround && hasFirst ? 1 : 0;

  if (n.includes("underground") || n.includes("basement") || n.includes("subway")) {
    return "지하";
  }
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

export function detectConfiguredSvgFloors(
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
    if (
      specs.some(
        (s) => s.svgLayer.toLowerCase() === layer.svgLayer!.toLowerCase()
      )
    ) {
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

export function formatTileFloorLabel(name: string, tilePath: string): string {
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

export function buildTileFloors(mapConfig: MapConfig): TileFloorLayer[] {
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

export function matchesExtents(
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

export function filterBySvgFloor<T extends { pos: [number, number, number] }>(
  items: T[],
  svgFloors: SvgFloorLayer[],
  activeSvgFloor: string
): T[] {
  if (svgFloors.length < 2 || activeSvgFloor === "ALL") {
    return items;
  }
  const selected = svgFloors.find((f) => f.key === activeSvgFloor);
  if (!selected) return items;

  if (selected.isMainGround) {
    const otherLayers = svgFloors.filter(
      (f) => !f.isMainGround && f.extents.length > 0
    );
    return items.filter(
      (m) => !otherLayers.some((other) => matchesExtents(m.pos, other.extents))
    );
  }
  if (selected.extents.length === 0) return items;
  return items.filter((m) => matchesExtents(m.pos, selected.extents));
}

export function filterByTileFloor<T extends { pos: [number, number, number] }>(
  items: T[],
  tileFloors: TileFloorLayer[],
  effectiveTileFloor: TileFloorLayer | null,
  showAllPins: boolean
): T[] {
  if (tileFloors.length < 2 || showAllPins || !effectiveTileFloor) {
    return items;
  }
  if (effectiveTileFloor.isMainGround) {
    const otherLayers = tileFloors.filter(
      (f) => !f.isMainGround && f.extents.length > 0
    );
    return items.filter(
      (m) =>
        !otherLayers.some((other) => matchesExtents(m.pos, other.extents, 0.15))
    );
  }
  if (effectiveTileFloor.extents.length === 0) return items;
  return items.filter((m) =>
    matchesExtents(m.pos, effectiveTileFloor.extents, 0.15)
  );
}

export function resolveFloorKeyForPosition(
  pos: [number, number, number],
  floors: Array<{ key: string; isMainGround: boolean; extents: MapExtent[] }>,
  tolerance = 0
): string | null {
  for (const f of floors) {
    if (
      !f.isMainGround &&
      f.extents.length > 0 &&
      matchesExtents(pos, f.extents, tolerance)
    ) {
      return f.key;
    }
  }
  return floors.find((f) => f.isMainGround)?.key ?? null;
}

export interface FloorExtentRef {
  key: string;
  label: string;
  isMainGround: boolean;
  extents: MapExtent[];
  orderValue: number;
}

export function getFloorHintFromList(
  pos: [number, number, number],
  floors: FloorExtentRef[],
  baseFloorKey: string,
  tolerance = 0
): "up" | "down" | null {
  const actualKey = resolveFloorKeyForPosition(pos, floors, tolerance);
  if (!actualKey || actualKey === baseFloorKey) return null;
  const actual = floors.find((f) => f.key === actualKey);
  const base = floors.find((f) => f.key === baseFloorKey);
  if (!actual || !base || actual.orderValue === base.orderValue) return null;
  return actual.orderValue > base.orderValue ? "up" : "down";
}

export function getFloorLabelFromList(
  pos: [number, number, number],
  floors: FloorExtentRef[],
  tolerance = 0
): string | null {
  const actualKey = resolveFloorKeyForPosition(pos, floors, tolerance);
  if (!actualKey) return null;
  return floors.find((f) => f.key === actualKey)?.label ?? null;
}