import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  ApiError,
  AppSettings,
  BackendInfoEvent,
  ConnStateEvent,
  EngineMessage,
  IfKind,
  NetInterface,
  ParsedLink,
  PathRole,
  PathSnapshot,
  PathUpdateEvent,
  ReconnectPendingEvent,
  RedundantEvent,
  ReorderStats,
  SchedulerStatus,
  Snapshot,
  StatsTick,
} from './api';
import type { Path, PathKind } from './types';

// Tauri adapter for docs/ipc/gui-backend-api.md §4/§5. No store import: the store wires it.

export type BackendEvent =
  | { type: 'conn-state'; payload: ConnStateEvent }
  | { type: 'path-update'; payload: PathUpdateEvent }
  | { type: 'stats-tick'; payload: StatsTick }
  | { type: 'reorder-stats'; payload: ReorderStats }
  | { type: 'reconnect-pending'; payload: ReconnectPendingEvent }
  | { type: 'backend-error'; payload: ApiError }
  | { type: 'engine-message'; payload: EngineMessage }
  | { type: 'server-scheduler'; payload: SchedulerStatus }
  | { type: 'redundant'; payload: RedundantEvent }
  | { type: 'backend-info'; payload: BackendInfoEvent };

const EVENTS: BackendEvent['type'][] = [
  'conn-state', 'path-update', 'stats-tick', 'reorder-stats', 'reconnect-pending', 'backend-error', 'engine-message', 'server-scheduler', 'redundant', 'backend-info',
];

/** §1.2 startup: subscribe, buffer, snapshot, replay, then live. Resolves to the unlisten-all fn. */
export async function start(
  onSnapshot: (s: Snapshot, settings: AppSettings) => void,
  onEvent: (e: BackendEvent) => void,
): Promise<UnlistenFn> {
  let buffer: BackendEvent[] | null = [];
  const deliver = (e: BackendEvent) => (buffer ? buffer.push(e) : onEvent(e));
  const unlistens = await Promise.all(
    EVENTS.map((type) => listen(type, (ev) => deliver({ type, payload: ev.payload } as BackendEvent))),
  );
  const unlisten = () => unlistens.forEach((u) => u());
  try {
    const [snap, settings] = await Promise.all([invoke<Snapshot>('get_snapshot'), invoke<AppSettings>('get_settings')]);
    onSnapshot(snap, settings);
  } catch (e) {
    unlisten();
    throw e;
  }
  const pending = buffer;
  buffer = null;
  pending.forEach(onEvent);
  return unlisten;
}

let chain: Promise<unknown> = Promise.resolve();

// Runs fn after every call chained before it, so saves, role changes and connect reach the backend
// in call order; a failed call doesn't block later ones.
function sequenced<T>(fn: () => Promise<T>): Promise<T> {
  const p = chain.then(fn);
  chain = p.catch(() => {});
  return p;
}

export const cmd = {
  connect: () => sequenced(() => invoke<void>('connect')),
  disconnect: () => invoke<void>('disconnect'),
  // backup undefined is dropped on the wire: the stored flag stays (§4)
  setPathRole: (ifname: string, role: PathRole, backup?: boolean) => sequenced(() => invoke<void>('set_path_role', { ifname, role, backup })),
  // rejects with a bare LinkReject string (§4)
  parseLink: (text: string) => invoke<ParsedLink>('parse_link', { text }),
  saveSettings: (patch: Partial<AppSettings>) => sequenced(() => invoke<AppSettings>('save_settings', { patch })),
};

const KIND: Record<IfKind, PathKind> = { wifi: 'wifi', cellular: 'cell', ethernet: 'eth', other: 'eth' };

/** Joins interfaces and path snapshots by ifname (§3.1) into the view model, carrying session-local fields. */
export function toPaths(ifs: NetInterface[], ps: PathSnapshot[], prev: Path[]): Path[] {
  return ifs.map((i) => {
    const s = ps.find((p) => p.ifname === i.ifname);
    const old = prev.find((p) => p.id === i.ifname);
    const status = s?.status ?? null;
    return {
      id: i.ifname,
      kind: KIND[i.kind],
      name: i.displayName,
      dev: i.ifname,
      net: i.networkName ?? (i.up ? '—' : 'No cable'),
      role: s?.role ?? 'off',
      avail: i.up,
      status,
      wasActive: s?.wasActive ?? false,
      backup: s?.backup ?? false,
      base: 0,
      rate: old?.rate ?? 0,
    };
  });
}
