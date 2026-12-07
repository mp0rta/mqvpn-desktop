import type { ConnState, EngineMessage, HybridTcpMode, PathStatus, ReorderProfile, ReorderStats, Scheduler, SchedulerStatus } from './api';
import type { ReorderHist } from './reorder';

export type { ConnState, PathStatus, Scheduler };
export type Role = 'use' | 'off';
/** Role as Paths shows it: Backup only under the Backup split. */
export type ShownRole = 'use' | 'backup' | 'off';
export type Screen = 'home' | 'paths' | 'stats' | 'settings';
export type BannerKind = 'warn' | 'ok' | 'error';
export type PathKind = 'wifi' | 'cell' | 'eth';

export interface Path {
  /** Interface name (join key), e.g. en0. */
  id: string;
  kind: PathKind;
  name: string;
  dev: string;
  net: string;
  role: Role;
  avail: boolean;
  /** Engine path status; null when no session path exists. */
  status: PathStatus | null;
  /** Was ok (active) at some point this session — gates the degraded rule. */
  wasActive: boolean;
  /** A backup under the Backup split (backend-owned). */
  backup: boolean;
  /** Nominal capacity in Mbps driving the demo traffic simulation. */
  base: number;
  rate: number;
}

export interface Banner {
  text: string;
  kind: BannerKind;
  /** Auto-dismissing notice (generic warning, scheduler): a generic error may replace it. */
  soft?: boolean;
  /** Technical detail of an error, shown as the banner's tooltip. */
  detail?: string;
}

export interface Settings {
  serverAddr: string;
  tlsServerName: string;
  authKey: string;
  insecure: boolean;
  killSwitch: boolean;
  autoReconnect: boolean;
  dnsOn: boolean;
  dns: string;
  scheduler: Scheduler;
  redundant: boolean;
  ipv6: boolean;
  traySpeed: boolean;
  redundantPorts: string;
  reorderEnabled: boolean;
  reorderProfile: ReorderProfile;
  reorderPorts: string;
  hybridEnabled: boolean;
  hybridTcpMode: HybridTcpMode;
  pmtud: boolean;
  serverPin: string;
}

/** The connection-link dialog. Never holds the key: the parsed link stays in the store. */
export type LinkPrompt =
  | { kind: 'confirm'; server: string; pinned: boolean; busy: boolean; error: string | null }
  | { kind: 'rejected'; message: string };

export interface AppState {
  screen: Screen;
  setupDone: boolean;
  obStep: number;
  conn: ConnState;
  connStep: string;
  elapsed: number;
  wifiDown: boolean;
  banner: Banner | null;
  dl: number[];
  ul: number[];
  /** Per-path Mbps for each sample of dl/ul (same index), keyed by path id. */
  perPath: Record<string, { dl: number; ul: number }>[];
  totDl: number;
  totUl: number;
  latency: number | null;
  loss: number | null;
  /** `reorder-stats` of this session: the chart history and the last counters (null = none yet). */
  reorder: { hist: ReorderHist; last: ReorderStats | null };
  mqvpnVersion: string | null;
  messages: EngineMessage[];
  serverScheduler: SchedulerStatus | null;
  paths: Path[];
  settings: Settings;
  keyShown: boolean;
  linkPrompt: LinkPrompt | null;
  advOpen: boolean;
  msgsOpen: boolean;
}
