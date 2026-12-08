export interface LoggingStatus {
  gameRoot: string | null;
  logsDir: string | null;
  hasLoggingConfig: boolean;
  traceReady: boolean;
  gameRunning: boolean;
  hasBackupToRestore: boolean;
  aiDataLevel: string | null;
  logSizeGb: number;
}

export interface BossSummary {
  role: string;
  nameKo: string;
  status: "Confirmed" | "Planned" | "NotPlanned" | "Unknown" | string;
  spawnChance: number | null;
  zone: string;
  aliveCount: number;
  deadCount: number;
}

export interface AiMarker {
  id: string;
  category: "boss" | "follower" | "pmc" | "special" | "scav" | "btr" | string;
  role: string;
  label: string;
  alive: boolean;
  pos: [number, number, number]; // [x, y, z]
  time: string;
  zone: string;
  killedByMe: boolean;
}

export interface FeedEvent {
  id: string;
  time: string;
  kind: "spawn" | "death" | "plan" | "info" | string;
  category: string;
  text: string;
  killedByMe: boolean;
}

export interface ToastNotice {
  id: string;
  kind: string;
  category: string;
  text: string;
  time: string;
  killedByMe: boolean;
}

export interface RaidCounters {
  pmcAlive: number;
  pmcDead: number;
  pmcPlannedWaves: number;
  scavAlive: number;
  scavDead: number;
  specialAlive: number;
  specialDead: number;
  playerKills: number;
  sniperAlive: number;
  sniperDead: number;
}

export interface RaidSnapshot {
  mapId: string;
  raidStarted: boolean;
  raidEnded: boolean;
  hasAiData: boolean;
  diagnostic: string;
  bosses: BossSummary[];
  counters: RaidCounters;
  markers: AiMarker[];
  feed: FeedEvent[];
  poolMapId: string;
}

export interface MarkerFilters {
  boss: boolean;
  pmc: boolean;
  special: boolean;
  scav: boolean;
  dead: boolean;
  sniper: boolean;
}