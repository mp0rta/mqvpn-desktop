import { test } from 'node:test';
import assert from 'node:assert/strict';
import { failoverBanner, pathStatus, titleDotColor } from './derive.ts';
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
  assert.equal(pathStatus('on', mk({ role: 'backup', status: 'active' })).label, 'Standby');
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
