import { test } from 'node:test';
import assert from 'node:assert/strict';
import { toPaths } from './backend.ts';
import type { NetInterface, PathSnapshot } from './api.ts';

const nif = (over: Partial<NetInterface> = {}): NetInterface => ({
  ifname: 'enp4s0', kind: 'ethernet', displayName: 'Ethernet', networkName: null, up: true, ...over,
});
const ps = (over: Partial<PathSnapshot> = {}): PathSnapshot => ({ ifname: 'enp4s0', role: 'use', status: null, ...over });

test('down interface is unavailable with "No cable"', () => {
  const [p] = toPaths([nif({ up: false })], [ps()], []);
  assert.equal(p.avail, false);
  assert.equal(p.net, 'No cable');
  assert.equal(p.kind, 'eth');
  assert.equal(p.id, 'enp4s0');
  assert.equal(p.dev, 'enp4s0');
  assert.equal(p.name, 'Ethernet');
});
test('up interface without a network name shows a dash; kinds map', () => {
  const [a, b, c] = toPaths(
    [nif(), nif({ ifname: 'wlan0', kind: 'wifi', networkName: 'HomeNet' }), nif({ ifname: 'wwan0', kind: 'cellular' })],
    [ps(), ps({ ifname: 'wlan0' }), ps({ ifname: 'wwan0', role: 'backup' })],
    [],
  );
  assert.equal(a.net, '—');
  assert.deepEqual([b.kind, b.net], ['wifi', 'HomeNet']);
  assert.deepEqual([c.kind, c.role], ['cell', 'backup']);
});
test('active sets wasActive, which survives a later non-active status', () => {
  const [p1] = toPaths([nif()], [ps({ status: 'active' })], []);
  assert.equal(p1.wasActive, true);
  const [p2] = toPaths([nif()], [ps({ status: 'closed' })], [p1]);
  assert.equal(p2.wasActive, true);
});
test('null status resets wasActive', () => {
  const [p1] = toPaths([nif()], [ps({ status: 'active' })], []);
  const [p2] = toPaths([nif()], [ps({ status: null })], [p1]);
  assert.equal(p2.wasActive, false);
});
test('rate is carried from prev by id', () => {
  const [prev] = toPaths([nif()], [ps({ status: 'active' })], []);
  const [p] = toPaths([nif()], [ps({ status: 'active' })], [{ ...prev, rate: 42 }]);
  assert.equal(p.rate, 42);
  assert.equal(toPaths([nif({ ifname: 'other' })], [ps({ ifname: 'other' })], [{ ...prev, rate: 42 }])[0].rate, 0);
});
