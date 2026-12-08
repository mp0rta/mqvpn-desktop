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
  PathRole,
  PathSnapshot,
  PathUpdateEvent,
  ReconnectPendingEvent,
  RedundantEvent,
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
  | { type: 'reconnect-pending'; payload: ReconnectPendingEvent }
  | { type: 'backend-error'; payload: ApiError }
  | { type: 'engine-message'; payload: EngineMessage }
  | { type: 'server-scheduler'; payload: SchedulerStatus }
  | { type: 'redundant'; payload: RedundantEvent }
  | { type: 'backend-info'; payload: BackendInfoEvent };

const EVENTS: BackendEvent['type'][] = [
  'conn-state', 'path-update', 'stats-tick', 'reconnect-pending', 'backend-error', 'engine-message', 'server-scheduler', 'redundant', 'backend-info',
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

export const cmd = {
  connect: () => invoke<void>('connect'),
  disconnect: () => invoke<void>('disconnect'),
  setPathRole: (ifname: string, role: PathRole) => invoke<void>('set_path_role', { ifname, role }),
  pasteLink: () => invoke<Partial<AppSettings>>('paste_link'),
  // chained so patches reach the backend in call order; a failed save doesn't block later ones
  saveSettings: (patch: Partial<AppSettings>): Promise<AppSettings> => {
    const p = chain.then(() => invoke<AppSettings>('save_settings', { patch }));
    chain = p.catch(() => {});
    return p;
  },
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
      base: 0,
      rate: old?.rate ?? 0,
    };
  });
}
