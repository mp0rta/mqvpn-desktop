import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  connEffects, dirtyPatch, linkPatch, withLink, downPaths, engineBanner, failoverBanner, fieldErrors, fmtClock, gatePatch, pathStatus, RATE_CHART_H, rateChart,
  redundantBanner, redundantPortsOk, reorderCaption, rolePatch, scanReorderPorts, schedulerApplied, schedulerBanner, schedulerLabel,
  settingsLocked, shownRole, SPLIT_PATCH, splitOf, titleDotColor,
} from './derive.ts';
import type { EngineMessage, SchedulerStatus } from './api.ts';
import type { AppState, Banner, Path, Settings } from './types.ts';

const mk = (over: Partial<Path> = {}): Path => ({
  id: 'en0', kind: 'wifi', name: 'Wi-Fi', dev: 'en0', net: 'Net', role: 'use',
  avail: true, status: null, wasActive: false, backup: false, base: 10, rate: 0, ...over,
});
const state = (over: Partial<AppState>): AppState => ({ conn: 'on', paths: [], ...over }) as AppState;

test('§11 rows in order', () => {
  assert.equal(pathStatus('on', mk({ avail: false, status: 'active' })).label, 'Not connected');
  assert.equal(pathStatus('on', mk({ role: 'off', status: 'active' })).label, 'Off');
  assert.equal(pathStatus('on', mk({ status: 'closed' })).label, 'Lost');
  assert.equal(pathStatus('on', mk({ status: 'degraded' })).label, 'Lost');
  assert.equal(pathStatus('on', mk({ status: 'standby' })).label, 'Standby');
  assert.equal(pathStatus('on', mk({ status: 'active' })).label, 'Active');
  assert.equal(pathStatus('on', mk({ status: 'pending' })).label, 'Ready');
  assert.equal(pathStatus('off', mk({ status: null })).label, 'Ready');
});
test('never-active down path does not degrade a fresh session', () => {
  const s = state({ paths: [mk({ id: 'enp4s0', status: 'active', wasActive: true }), mk({ id: 'enp6s0', avail: false, wasActive: false })] });
  assert.equal(titleDotColor(s), 'var(--green)');
});
test('unplugged path that was active degrades', () => {
  const s = state({ paths: [mk({ id: 'enp4s0', avail: false, status: 'active', wasActive: true }), mk({ id: 'enp5s0', status: 'active', wasActive: true })] });
  assert.equal(titleDotColor(s), 'var(--orange)');
});
test('title dot: one colour per state, same as the tray', () => {
  assert.equal(titleDotColor(state({ conn: 'connecting' })), 'var(--accent)');
  assert.equal(titleDotColor(state({ conn: 'reconnecting' })), 'var(--red)');
  assert.equal(titleDotColor(state({ conn: 'off' })), 'var(--t2)');
  assert.equal(titleDotColor(state({ conn: 'error' })), 'var(--t2)');
});
test('lost banner names remaining, ifname on name clash', () => {
  const a = mk({ id: 'enp4s0', dev: 'enp4s0', name: 'Ethernet', status: 'active', wasActive: true });
  const b = mk({ id: 'enp5s0', dev: 'enp5s0', name: 'Ethernet', status: 'active', wasActive: true });
  assert.deepEqual(failoverBanner([a, b], [{ ...a, avail: false }, b], false), { kind: 'warn', text: 'enp4s0 lost — traffic continues on enp5s0.' });
  assert.deepEqual(failoverBanner([{ ...a, avail: false }, b], [a, b], false), { kind: 'ok', text: 'enp4s0 is back — sharing traffic across both connections again.' });
});
test('no remaining path → null; no change → undefined', () => {
  const a = mk({ id: 'a', status: 'active', wasActive: true });
  const b = mk({ id: 'b', status: 'active', wasActive: true });
  const lost = (p: Path) => ({ ...p, status: 'closed' as const });
  assert.equal(failoverBanner([a, b], [lost(a), lost(b)], false), null);
  assert.equal(failoverBanner([a, b], [a, b], false), undefined);
});
test('fresh connect raises no banner', () => {
  const a = mk({ id: 'a' });
  const b = mk({ id: 'b' });
  const up = (p: Path) => ({ ...p, status: 'active' as const, wasActive: true });
  assert.equal(failoverBanner([a, b], [up(a), up(b)], false), undefined);
});
test('plural back copy', () => {
  const a = mk({ id: 'a', name: 'Wi-Fi', status: 'active', wasActive: true });
  const b = mk({ id: 'b', name: 'Cellular', status: 'active', wasActive: true });
  const down = (p: Path) => ({ ...p, avail: false });
  assert.equal(failoverBanner([down(a), down(b)], [a, b], false)?.text, 'Wi-Fi and Cellular are back — sharing traffic across both connections again.');
});

// Stats: per-direction rate charts (total + one line per path in use)
const wifi = mk({ id: 'en0', kind: 'wifi', name: 'Wi-Fi' });
const cell = mk({ id: 'pdp0', kind: 'cell', name: 'Cellular' });
const eth = mk({ id: 'en1', kind: 'eth', name: 'Ethernet' });
const rates = state({
  paths: [wifi, cell, eth],
  dl: [10, 30],
  ul: [2, 3],
  perPath: [
    { en0: { dl: 6, ul: 1.5 }, pdp0: { dl: 4, ul: 0.5 }, en1: { dl: 0, ul: 0 } },
    { en0: { dl: 20, ul: 2 }, pdp0: { dl: 10, ul: 1 }, en1: { dl: 0, ul: 0 } },
  ],
});
test('rate chart: a line per path in use plus the total, in app path order', () => {
  const c = rateChart(rates, 'dl');
  assert.deepEqual(c.paths.map((p) => p.color), ['var(--accent)', 'var(--green)', 'var(--orange)']);
  assert.deepEqual(c.legend.map((l) => [l.label, l.value]), [['Total', 30], ['Wi-Fi', 20], ['Cellular', 10], ['Ethernet', 0]]);
});
test('upload chart reads the ul side', () => {
  assert.deepEqual(rateChart(rates, 'ul').legend.map((l) => l.value), [3, 2, 1, 0]);
});
test('a path missing from a sample plots at zero', () => {
  const c = rateChart({ ...rates, perPath: [{ en0: { dl: 6, ul: 1 } }, rates.perPath[1]] }, 'dl');
  assert.equal(Number(c.paths[1].pts.split(' ')[0].split(',')[1]), RATE_CHART_H - 4);
});
test('y max covers a path peak above the total', () => {
  const s = { ...rates, dl: [10, 5], perPath: [{ en0: { dl: 40, ul: 0 } }, { en0: { dl: 5, ul: 0 } }] };
  assert.equal(rateChart(s, 'dl').yMaxLabel, '48 Mbps max');
});
test('an idle path in use is drawn; an idle path that is off or unplugged, and an unknown one, are not', () => {
  const off = (p: Path) => (p.id === 'en1' ? { ...p, role: 'off' as const } : p.id === 'pdp0' ? { ...p, avail: false } : p);
  const s = { ...rates, paths: rates.paths.map(off), perPath: rates.perPath.map((p) => ({ en0: { dl: 0, ul: 0 }, ghost: { dl: 9, ul: 9 } })) };
  assert.deepEqual(rateChart(s, 'dl').paths.map((p) => p.id), ['en0']);
  assert.deepEqual(rateChart({ ...rates, paths: rates.paths.map(off) }, 'dl').paths.map((p) => p.id), ['en0', 'pdp0']); // carried something: kept
});

// Settings lock, server scheduler status, engine messages
test('settings are locked exactly while a session is live', () => {
  assert.deepEqual((['off', 'error', 'connecting', 'on', 'reconnecting'] as const).map(settingsLocked), [false, false, true, true, true]);
});
test('scheduler labels: known names friendly, others raw', () => {
  assert.deepEqual(['wlb', 'minrtt', 'wlb_udp_pin', 'backup_fec'].map(schedulerLabel), ['Throughput', 'Low latency', 'wlb_udp_pin', 'backup_fec']);
});
const sch = (server: string | null, requested: SchedulerStatus['requested'] = 'wlb'): SchedulerStatus => ({ requested, server });
test('scheduler banner: unreported, mismatch, match', () => {
  assert.deepEqual(schedulerBanner(sch(null), false), { kind: 'warn', soft: true, text: "The server doesn't report its traffic mode — your choice may only affect uploads." });
  assert.deepEqual(schedulerBanner(sch('minrtt'), false), { kind: 'warn', soft: true, text: "The server kept Low latency — your Throughput setting isn't applied. Check AllowClientScheduler on the server." });
  assert.equal(schedulerBanner(sch('backup_fec', 'minrtt'), false)?.text, "The server kept backup_fec — your Low latency setting isn't applied. Check AllowClientScheduler on the server.");
  assert.equal(schedulerBanner(sch('wlb'), false), null);
  assert.equal(schedulerBanner(null, false), null);
});
test('scheduler banner names Redundant when that mode was chosen (it requests minrtt)', () => {
  assert.equal(schedulerBanner(sch('wlb', 'minrtt'), true)?.text, "The server kept Throughput — your Redundant setting isn't applied. Check AllowClientScheduler on the server.");
  assert.equal(schedulerBanner(sch('minrtt', 'minrtt'), true), null);
});
test('scheduler applied note: true / false / unknown', () => {
  assert.deepEqual([sch('wlb'), sch('minrtt'), sch(null), null].map(schedulerApplied), [true, false, null, null]);
});
const msg = (over: Partial<EngineMessage> = {}): EngineMessage => ({ epochMs: 0, level: 'warn', text: 't', notify: true, ...over });
const shown: Banner = { kind: 'ok', text: 'x' };
test('redundant banner follows the level', () => {
  assert.equal(redundantBanner(true, 'on')?.kind, 'warn');
  assert.equal(redundantBanner(false, 'on')?.kind, 'ok');
  assert.equal(redundantBanner(false, 'reconnecting'), undefined);
});
test('engine messages without notify stay list-only', () => {
  assert.equal(engineBanner({ epochMs: 1, level: 'warn', text: 't', notify: false }, null), null);
});
test('scheduler banner names an unknown requested scheduler as it is', () => {
  assert.match(schedulerBanner({ requested: 'rap', server: 'minrtt' }, false)!.text, /rap/);
});
test('generic engine banners: by level; warnings are soft (replaceable), errors are not', () => {
  assert.deepEqual(engineBanner(msg(), null), { kind: 'warn', soft: true, text: 'mqvpn reported a warning — see Engine messages in Settings.' });
  assert.deepEqual(engineBanner(msg({ level: 'error' }), null), { kind: 'error', text: 'mqvpn reported an error — see Engine messages in Settings.' });
  assert.equal(engineBanner(msg({ notify: false }), null), null);
  assert.equal(engineBanner(msg({ level: 'info' }), null), null);
});
test('generic priority: nothing generic replaces a hard banner; an error replaces a soft one', () => {
  const failover: Banner = { kind: 'warn', text: 'Wi-Fi lost — traffic continues on Cellular.' };
  const reconnect: Banner = { kind: 'error', text: 'Server unreachable — retrying in 3s' };
  const genericErr = engineBanner(msg({ level: 'error' }), null)!;
  const genericWarn = engineBanner(msg(), null)!;
  const scheduler = schedulerBanner(sch(null), false)!;
  for (const hard of [shown, failover, reconnect, genericErr]) {
    assert.equal(engineBanner(msg(), hard), null);
    assert.equal(engineBanner(msg({ level: 'error' }), hard), null);
  }
  for (const soft of [genericWarn, scheduler]) {
    assert.equal(engineBanner(msg(), soft), null);
    assert.deepEqual(engineBanner(msg({ level: 'error' }), soft), genericErr);
  }
});
test('clock is local HH:MM:SS, zero padded', () => {
  assert.equal(fmtClock(new Date(2026, 9, 19, 3, 5, 9).getTime()), '03:05:09');
});

test('conn-state: a new session clears charts, messages, scheduler and the last banner', () => {
  const e = { conn: 'connecting' as const, phase: null, connectedAtMs: null, sessionSeq: 2 };
  assert.deepEqual(connEffects('off', 1, e), { newSession: true, clearBanner: true, clearScheduler: true });
  // the same session going off -> connecting keeps what is shown (e.g. a refused start's error)
  assert.deepEqual(connEffects('off', 2, e), { newSession: false, clearBanner: false, clearScheduler: false });
});
test('conn-state: a snapshot (its own sessionSeq) is not a new session, so its messages stay', () => {
  const e = { conn: 'on' as const, phase: null, connectedAtMs: 5, sessionSeq: 7 };
  assert.equal(connEffects('off', e.sessionSeq, e).newSession, false);
  assert.equal(connEffects('off', undefined, e).newSession, true);
});
test('conn-state: leaving reconnecting, on or error drops the banner; staying or leaving off does not', () => {
  const ev = (conn: 'off' | 'connecting' | 'on' | 'reconnecting' | 'error') => ({ conn, phase: null, connectedAtMs: null, sessionSeq: 1 });
  assert.equal(connEffects('reconnecting', 1, ev('on')).clearBanner, true);
  assert.equal(connEffects('on', 1, ev('reconnecting')).clearBanner, true);
  assert.equal(connEffects('error', 1, ev('off')).clearBanner, true);
  assert.equal(connEffects('on', 1, ev('on')).clearBanner, false);
  assert.equal(connEffects('connecting', 1, ev('off')).clearBanner, false);
  assert.deepEqual(['off', 'error', 'on'].map((c) => connEffects('on', 1, ev(c as 'off')).clearScheduler), [true, true, false]);
});

// Mobile parity: split choice, Use / Backup / Off, port fields, save rule
const up = (p: Path): Path => ({ ...p, status: 'active', wasActive: true });
const defaults = (): Settings => ({
  serverAddr: '', tlsServerName: '', authKey: '', insecure: false, killSwitch: true, autoReconnect: true, dnsOn: true, dns: '1.1.1.1',
  scheduler: 'wlb', redundant: false, ipv6: true, traySpeed: true, redundantPorts: '', reorderEnabled: false, reorderProfile: 'cellular_bond',
  reorderPorts: '443', hybridEnabled: false, hybridTcpMode: 'auto', pmtud: false, serverPin: '',
});
test('split choice', () => {
  assert.equal(splitOf({ scheduler: 'failover', redundant: false }), 'backup');
  assert.equal(splitOf({ scheduler: 'failover', redundant: true }), 'redundant');
  assert.deepEqual(SPLIT_PATCH.backup, { scheduler: 'failover', redundant: false });
  assert.equal(schedulerLabel('failover'), 'Backup');
});
test('shown role and its patch', () => {
  assert.equal(shownRole({ role: 'use', backup: true }, true), 'backup');
  assert.equal(shownRole({ role: 'use', backup: true }, false), 'use');
  assert.equal(shownRole({ role: 'off', backup: true }, true), 'off');
  assert.deepEqual(rolePatch('backup', true), { role: 'use', backup: true });
  assert.deepEqual(rolePatch('use', true), { role: 'use', backup: false });
  assert.deepEqual(rolePatch('use', false), { role: 'use' }); // keeps the backup flag
  assert.deepEqual(rolePatch('off', true), { role: 'off' });
});
test('standby is not down', () => {
  assert.deepEqual(downPaths(state({ paths: [{ ...up(wifi), status: 'standby' }] })), []);
  assert.equal(downPaths(state({ paths: [{ ...up(wifi), status: 'closed' }] })).length, 1);
});
test('port fields', () => {
  assert.deepEqual(scanReorderPorts('443, 4500,443,abc,70000'), { valid: [443, 4500], invalid: ['abc', '70000'] });
  assert.deepEqual(scanReorderPorts('4500\ufeff,443'), { valid: [443], invalid: ['4500\ufeff'] });
  assert.equal(redundantPortsOk(''), true);
  assert.equal(redundantPortsOk('4200,'), false);
  const base = { ...defaults(), reorderPorts: 'abc', redundantPorts: 'x' };
  assert.deepEqual(fieldErrors(base), {});
  assert.deepEqual(fieldErrors({ ...base, reorderEnabled: true, redundant: true }), {
    reorderPorts: 'Enter at least one valid port',
    redundantPorts: 'Enter ports as a comma-separated list (1-65535)',
  });
  assert.equal(reorderCaption({ ...defaults(), reorderPorts: ' 443,4500 ' }),
    'Re-order packets that arrive mixed-up across connections (UDP ports 443,4500)');
});
// the same table as `redundant_ports_shared_vectors` in src-tauri/src/settings.rs: keep both in step
test('redundant ports shared vectors', () => {
  const n = (k: number) => Array.from({ length: k }, (_, i) => String(i + 1)).join(',');
  const pad = (len: number) => [...Array(15).fill('1'), '1'.padStart(len - 30, '0')].join(',');
  // UTF-16 length under 255, UTF-8 length over it
  const ideo = '1' + '\u3000'.repeat(200) + n(16).slice(1);
  const cases: [string, boolean][] = [
    ['', true], [' 4200, 9000,4200 ', true], ['+443', true], ['0443', true],
    ['4200,', false], ['0', false], ['65536', false], ['abc', false], ['4200;9000', false],
    [n(16), true], [n(17), false], [Array(16).fill('443').join(','), true], [pad(254), true], [pad(255), false],
    ['4200\ufeff', false], ['\ufeff', false], ['\u00854200', false], ['\u00a04200\u00a0', true], ['\u001c4200\u001f', false],
    [ideo, true],
  ];
  assert.deepEqual([pad(254).length, pad(255).length], [254, 255]);
  assert.deepEqual([ideo.length < 255, new TextEncoder().encode(ideo).length > 255], [true, true]);
  for (const [text, ok] of cases) assert.equal(redundantPortsOk(text), ok, JSON.stringify(text));
});
test('a field is held back only by an error in its own group', () => {
  const patch = { insecure: false, reorderPorts: '', ...SPLIT_PATCH.backup };
  assert.deepEqual(gatePatch(patch, { reorderPorts: 'x' }),
    { now: { insecure: false, scheduler: 'failover', redundant: false }, held: { reorderPorts: '' } });
  assert.deepEqual(gatePatch(patch, { redundantPorts: 'x' }),
    { now: { insecure: false, reorderPorts: '' }, held: { scheduler: 'failover', redundant: false } });
  assert.deepEqual(gatePatch(patch, {}), { now: patch, held: {} });
});
test('unsaved edits are the difference from what the backend confirmed', () => {
  const saved = { ...defaults(), reorderPorts: '4' };
  assert.deepEqual(dirtyPatch(saved, saved), {});
  // an edit made while an older save of the same key was in flight is still unsaved after that save lands
  assert.deepEqual(dirtyPatch({ ...saved, reorderPorts: '', insecure: true }, saved), { reorderPorts: '', insecure: true });
});
test('under Backup only a lost primary raises the failover banner', () => {
  const [w, c] = [up(wifi), up(cell)];
  const lost: Path = { ...w, status: 'closed' };
  assert.equal(failoverBanner([w, c], [lost, c], false)?.kind, 'warn');
  // under Backup: a lost primary is announced, its return clears the notice, a backup's changes are silent
  const [sb, cb] = [{ ...c, backup: true, status: 'standby' as const }, { ...c, backup: true }];
  assert.deepEqual(failoverBanner([w, sb], [lost, sb], true), { kind: 'warn', text: 'Wi-Fi lost — traffic continues on Cellular.' });
  assert.equal(failoverBanner([lost, cb], [w, cb], true), null);
  assert.equal(failoverBanner([lost, sb], [lost, cb], true), undefined);
  assert.equal(failoverBanner([w, cb], [w, sb], true), undefined);
  assert.equal(failoverBanner([w, cb], [w, { ...cb, status: 'closed' }], true), undefined);
  assert.equal(failoverBanner([w, sb], [lost, { ...sb, status: 'closed' }], true), null);
});
test('a link replaces the server part and nothing else', () => {
  const l = { serverAddr: 'vpn.example.com:443', authKey: 'k', serverPin: 'p' };
  assert.deepEqual(Object.keys(linkPatch(l)).sort(), ['authKey', 'insecure', 'serverAddr', 'serverPin', 'tlsServerName']);
  assert.deepEqual(withLink({ ...defaults(), insecure: true, tlsServerName: 'x', killSwitch: false }, l), {
    ...defaults(), serverAddr: 'vpn.example.com:443', authKey: 'k', serverPin: 'p', insecure: false, tlsServerName: '', killSwitch: false,
  });
});
test('port-list dedupe stays linear on a full port range', () => {
  const t0 = performance.now();
  const r = scanReorderPorts(Array.from({ length: 65535 }, (_, i) => i + 1).join(','));
  const ms = performance.now() - t0;
  assert.equal(r.valid.length, 65535);
  assert.equal(r.valid[0], 1);
  assert.equal(r.valid[65534], 65535);
  assert.equal(r.invalid.length, 0);
  assert.ok(ms < 200, `took ${ms} ms`);
});
test('port-list trimming stays linear on a long whitespace run', () => {
  const t0 = performance.now();
  const r = scanReorderPorts('443,1' + ' '.repeat(50000) + 'x');
  const ok = redundantPortsOk('1' + ' '.repeat(50000) + 'x');
  const ms = performance.now() - t0;
  assert.deepEqual(r, { valid: [443], invalid: ['1' + ' '.repeat(50000) + 'x'] });
  assert.equal(ok, false);
  assert.ok(ms < 200, `took ${ms} ms`);
});
