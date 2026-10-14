export type ConnState = 'off' | 'connecting' | 'on';
export type Role = 'use' | 'backup' | 'off';
export type Screen = 'home' | 'paths' | 'stats' | 'settings';
export type Scheduler = 'wlb' | 'minrtt' | 'backup_fec';
export type BannerKind = 'warn' | 'ok' | 'error';
export type PathKind = 'wifi' | 'cell' | 'eth';

export interface Path {
  id: PathKind;
  name: string;
  dev: string;
  net: string;
  role: Role;
  avail: boolean;
  /** Nominal capacity in Mbps driving the demo traffic simulation. */
  base: number;
  rate: number;
}

export interface Banner {
  text: string;
  kind: BannerKind;
}

export interface Settings {
  serverAddr: string;
  authKey: string;
  insecure: boolean;
  killSwitch: boolean;
  autoRe: boolean;
  dnsOn: boolean;
  dns: string;
  sched: Scheduler;
  ipv6: boolean;
}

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
  totDl: number;
  totUl: number;
  latency: number;
  paths: Path[];
  settings: Settings;
  keyShown: boolean;
  advOpen: boolean;
}
