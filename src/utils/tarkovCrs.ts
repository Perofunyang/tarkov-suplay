import L from "leaflet";
import { MapConfig } from "../types/map";

export function applyRotation(latLng: L.LatLng, rotation: number): L.LatLng {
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

export function createTarkovCRS(mapConfig: MapConfig): L.CRS {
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

export function toLatLngBounds(
  bounds: [[number, number], [number, number]]
): L.LatLngBounds {
  return L.latLngBounds(
    [bounds[0][1], bounds[0][0]],
    [bounds[1][1], bounds[1][0]]
  );
}

export function gamePosToLatLng(pos: [number, number, number]): L.LatLng {
  return L.latLng(pos[2], pos[0]);
}