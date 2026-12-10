// Contract types of the GUI–backend contract, §3/§5/§7 (shapes verbatim). The § numbers in this code refer to that document, which is kept outside the repository.
// Scheduler is narrowed to what the GUI exposes; the backend also accepts 'backup_fec'.

export type ConnState = 'off' | 'connecting' | 'on' | 'reconnecting' | 'error';
export type ConnPhase = 'contacting' | 'authenticating' | 'tunnelSetup';
export type PathRole = 'use' | 'off';
export type PathStatus = 'pending' | 'active' | 'degraded' | 'standby' | 'closed';
export type IfKind = 'wifi' | 'cellular' | 'ethernet' | 'other';
export type Scheduler = 'wlb' | 'minrtt' | 'failover';
export type ReorderProfile = 'cellular_bond' | 'fiber_lte';
export type HybridTcpMode = 'auto' | 'stream' | 'raw';

export interface NetInterface {
  ifname: string;
  kind: IfKind;
  displayName: string;
  networkName: string | null;
  up: boolean;
}

export interface PathSnapshot {
  ifname: string;
  role: PathRole;
  status: PathStatus | null;
  wasActive: boolean; // carried traffic this session (backend-owned)
  backup: boolean; // a backup under the Backup split
}

export interface StatsTick {
  epochMs: number;
  dlMbps: number;
  ulMbps: number;
  perPath: { ifname: string; dlMbps: number; ulMbps: number }[];
  totalRxBytes: number;
  totalTxBytes: number;
  latencyMs: number | null;
  lossPct: number | null;
}

/** §5 / §9.6: the service's cumulative `stats.reorder` counters for the current connection. */
export interface ReorderStats {
  epochMs: number;
  delivered: number;
  gap: number;
  gapFilled: number;
  gapTimeout: number;
  /** 12 cumulative wait-histogram counts; null from a service without them. */
  residenceBuckets: number[] | null;
}

export type ErrorCode =
  | 'invalid-settings'
  | 'no-path'
  | 'service-unavailable'
  | 'service-denied'
  | 'unreachable'
  | 'tls-failed'
  | 'auth-failed'
  | 'protocol'
  | 'engine'
  | 'ipc-lost'
  | 'config-io';

export interface ApiError {
  code: ErrorCode;
  message: string;
  detail?: string;
}

export interface ConnStateEvent {
  conn: ConnState;
  phase: ConnPhase | null;
  connectedAtMs: number | null;
  sessionSeq: number;
  error?: ApiError;
}

export interface RedundantEvent {
  paused: boolean;
}

export interface BackendInfoEvent {
  mqvpnVersion: string | null;
  ipc: 'cmp' | null;
}

export interface PathUpdateEvent {
  paths: PathSnapshot[];
  interfaces: NetInterface[];
}

export interface ReconnectPendingEvent {
  delaySec: number;
  attempt: number;
}

/** parse_link's result; goes only to the settings form (it carries the key). */
export interface ParsedLink {
  serverAddr: string;
  authKey: string;
  serverPin: string; // '' when the link has no pin
}

/** parse_link's error (a bare string, not an ApiError). */
export type LinkReject = 'invalid' | 'unusableKey';

export interface AppSettings {
  serverAddr: string;
  tlsServerName: string; // '' = verify against serverAddr's host
  authKey?: string; // only present in get_settings responses
  insecure: boolean;
  killSwitch: boolean;
  autoReconnect: boolean;
  dnsOn: boolean;
  dns: string;
  scheduler: Scheduler;
  redundant: boolean;
  ipv6: boolean;
  traySpeed: boolean; // ↓↑ Mbps beside the tray icon; tray only, not in the mqvpn config
  redundantPorts: string; // '' = all UDP
  reorderEnabled: boolean;
  reorderProfile: ReorderProfile;
  reorderPorts: string;
  hybridEnabled: boolean;
  hybridTcpMode: HybridTcpMode;
  pmtud: boolean;
  serverPin: string; // '' = none; from a connection link
  pathRoles: Record<string, PathRole>;
  pathBackup: Record<string, boolean>; // ifname → backup; absent = cellular
}

export interface EngineMessage {
  epochMs: number;
  level: 'info' | 'warn' | 'error';
  text: string;
  notify: boolean;
}

export interface SchedulerStatus {
  requested: string;
  server: string | null; // the server's scheduler name; null = it did not report one
}

export type Negotiation = 'on' | 'refused' | 'off';

export interface Negotiated {
  reorder: Negotiation | null; // null = the service does not say (an engine before 0.23.0)
  hybrid: Negotiation | null;
}

export interface Snapshot {
  conn: ConnState;
  phase: ConnPhase | null;
  connectedAtMs: number | null;
  sessionSeq: number;
  interfaces: NetInterface[];
  paths: PathSnapshot[];
  settings: AppSettings;
  backend: { mqvpnVersion: string | null; ipc: 'cmp' | null };
  messages: EngineMessage[];
  serverScheduler: SchedulerStatus | null;
  negotiated: Negotiated | null;
  redundantPaused: boolean;
  error: ApiError | null;
}
