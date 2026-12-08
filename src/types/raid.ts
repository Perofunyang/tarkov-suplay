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
  category: "boss" | "follower" | "pmc" | "special" | "sniper" | "scav" | "btr" | string;
  role: string;
  label: string;
  difficulty: string;
  alive: boolean;
  pos: [number, number, number];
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
  pmcEasyAlive: number;
  pmcNormalAlive: number;
  pmcHardAlive: number;
  pmcImpossibleAlive: number;
  scavAlive: number;
  scavDead: number;
  sniperAlive: number;
  sniperDead: number;
  specialAlive: number;
  specialDead: number;
  playerKills: number;
}

export interface RaidSnapshot {
  mapId: string;
  poolMapId: string;
  raidStarted: boolean;
  raidEnded: boolean;
  hasAiData: boolean;
  diagnostic: string;
  bosses: BossSummary[];
  counters: RaidCounters;
  markers: AiMarker[];
  feed: FeedEvent[];
}

export interface MarkerFilters {
  boss: boolean;
  pmc: boolean;
  special: boolean;
  sniper: boolean;
  scav: boolean;
  dead: boolean;
}