import { test } from 'node:test';
import assert from 'node:assert/strict';
import { failoverBanner, pathStatus, RATE_CHART_H, rateChart, titleDotColor } from './derive.ts';
import type { AppState, Path } from './types.ts';

const mk = (over: Partial<Path> = {}): Path => ({
  id: 'en0', kind: 'wifi', name: 'Wi-Fi', dev: 'en0', net: 'Net', role: 'use',
  avail: true, status: null, wasActive: false, base: 10, rate: 0, ...over,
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
test('lost banner names remaining, ifname on name clash', () => {
  const a = mk({ id: 'enp4s0', dev: 'enp4s0', name: 'Ethernet', status: 'active', wasActive: true });
  const b = mk({ id: 'enp5s0', dev: 'enp5s0', name: 'Ethernet', status: 'active', wasActive: true });
  assert.deepEqual(failoverBanner([a, b], [{ ...a, avail: false }, b]), { kind: 'warn', text: 'enp4s0 lost — traffic continues on enp5s0.' });
  assert.deepEqual(failoverBanner([{ ...a, avail: false }, b], [a, b]), { kind: 'ok', text: 'enp4s0 is back — sharing traffic across both connections again.' });
});
test('no remaining path → null; no change → undefined', () => {
  const a = mk({ id: 'a', status: 'active', wasActive: true });
  const b = mk({ id: 'b', status: 'active', wasActive: true });
  const lost = (p: Path) => ({ ...p, status: 'closed' as const });
  assert.equal(failoverBanner([a, b], [lost(a), lost(b)]), null);
  assert.equal(failoverBanner([a, b], [a, b]), undefined);
});
test('fresh connect raises no banner', () => {
  const a = mk({ id: 'a' });
  const b = mk({ id: 'b' });
  const up = (p: Path) => ({ ...p, status: 'active' as const, wasActive: true });
  assert.equal(failoverBanner([a, b], [up(a), up(b)]), undefined);
});
test('plural back copy', () => {
  const a = mk({ id: 'a', name: 'Wi-Fi', status: 'active', wasActive: true });
  const b = mk({ id: 'b', name: 'Cellular', status: 'active', wasActive: true });
  const down = (p: Path) => ({ ...p, avail: false });
  assert.equal(failoverBanner([down(a), down(b)], [a, b])?.text, 'Wi-Fi and Cellular are back — sharing traffic across both connections again.');
});

// Stats: per-direction rate charts (total + one line per carrying path)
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
test('rate chart: a line per carrying path plus the total, in app path order', () => {
  const c = rateChart(rates, 'dl');
  assert.deepEqual(c.paths.map((p) => p.color), ['var(--accent)', 'var(--green)']);
  assert.deepEqual(c.legend.map((l) => [l.label, l.value]), [['Total', 30], ['Wi-Fi', 20], ['Cellular', 10]]);
});
test('upload chart reads the ul side', () => {
  assert.deepEqual(rateChart(rates, 'ul').legend.map((l) => l.value), [3, 2, 1]);
});
test('a path missing from a sample plots at zero', () => {
  const c = rateChart({ ...rates, perPath: [{ en0: { dl: 6, ul: 1 } }, rates.perPath[1]] }, 'dl');
  assert.equal(Number(c.paths[1].pts.split(' ')[0].split(',')[1]), RATE_CHART_H - 4);
});
test('y max covers a path peak above the total', () => {
  const s = { ...rates, dl: [10, 5], perPath: [{ en0: { dl: 40, ul: 0 } }, { en0: { dl: 5, ul: 0 } }] };
  assert.equal(rateChart(s, 'dl').yMaxLabel, '48 Mbps max');
});
test('idle and unknown paths are not drawn', () => {
  const s = { ...rates, perPath: rates.perPath.map((p) => ({ ...p, ghost: { dl: 9, ul: 9 } })) };
  assert.deepEqual(rateChart(s, 'dl').paths.map((p) => p.id), ['en0', 'pdp0']);
});
