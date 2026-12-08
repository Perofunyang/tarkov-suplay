export interface MapExtent {
  height: [number, number];
  bounds: [[number, number], [number, number]][];
}

export interface MapLayerConfig {
  name: string;
  svgLayer: string | null;
  tilePath: string | null;
  show: boolean;
  minHeight: number | null;
  maxHeight: number | null;
  extents: MapExtent[];
}

export interface MapConfig {
  id: string;
  nameKo: string;
  aliases: string[];
  tileSize: number;
  minZoom: number;
  maxZoom: number;
  transform: [number, number, number, number];
  coordinateRotation: number;
  bounds: [[number, number], [number, number]];
  svgBounds: [[number, number], [number, number]] | null;
  svgPath: string | null;
  svgLayer: string | null;
  tilePath: string | null;
  heightRange: [number, number] | null;
  layers: MapLayerConfig[];
}