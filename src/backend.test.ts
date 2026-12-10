import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cmd, toPaths } from './backend.ts';
import type { NetInterface, PathSnapshot } from './api.ts';

const nif = (over: Partial<NetInterface> = {}): NetInterface => ({
  ifname: 'enp4s0', kind: 'ethernet', displayName: 'Ethernet', networkName: null, up: true, ...over,
});
const ps = (over: Partial<PathSnapshot> = {}): PathSnapshot => ({ ifname: 'enp4s0', role: 'use', status: null, wasActive: false, backup: false, ...over });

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
    [ps(), ps({ ifname: 'wlan0' }), ps({ ifname: 'wwan0', role: 'off' })],
    [],
  );
  assert.equal(a.net, '—');
  assert.deepEqual([b.kind, b.net], ['wifi', 'HomeNet']);
  assert.deepEqual([c.kind, c.role], ['cell', 'off']);
});
test('wasActive comes from the backend, not from earlier paths', () => {
  const [p1] = toPaths([nif()], [ps({ status: 'closed', wasActive: true })], []);
  assert.equal(p1.wasActive, true);
  assert.equal(toPaths([nif()], [ps({ status: 'closed' })], [p1])[0].wasActive, false);
});
test('rate is carried from prev by id', () => {
  const [prev] = toPaths([nif()], [ps({ status: 'active' })], []);
  const [p] = toPaths([nif()], [ps({ status: 'active' })], [{ ...prev, rate: 42 }]);
  assert.equal(p.rate, 42);
  assert.equal(toPaths([nif({ ifname: 'other' })], [ps({ ifname: 'other' })], [{ ...prev, rate: 42 }])[0].rate, 0);
});
test('backup is carried from the snapshot', () => {
  assert.deepEqual(toPaths([nif(), nif({ ifname: 'wwan0' })], [ps({ backup: true }), ps({ ifname: 'wwan0' })], []).map((p) => p.backup), [true, false]);
});

// Stub Tauri's invoke: each call is recorded on entry and settles when the test says so.
const calls: { cmd: string; args: unknown; settle: (ok: boolean) => void }[] = [];
(globalThis as any).window = {
  __TAURI_INTERNALS__: {
    invoke: (cmd: string, args: unknown) =>
      new Promise((res, rej) => calls.push({ cmd, args, settle: (ok) => (ok ? res(undefined) : rej({ code: 'invalid-settings' })) })),
  },
};
const tick = () => new Promise((r) => setTimeout(r, 0));
for (const [name, first] of [
  ['saveSettings', () => cmd.saveSettings({ insecure: false })],
  ['setPathRole', () => cmd.setPathRole('wwan0', 'use', true)],
] as const) {
  for (const ok of [true, false]) {
    test(`connect waits for an earlier ${name} that ${ok ? 'resolves' : 'rejects'}`, async () => {
      calls.length = 0;
      const a = first().catch(() => {});
      const c = cmd.connect();
      await tick();
      assert.deepEqual(calls.map((x) => x.cmd), [name === 'saveSettings' ? 'save_settings' : 'set_path_role']);
      calls[0].settle(ok);
      await a;
      await tick();
      assert.deepEqual(calls.map((x) => x.cmd).slice(1), ['connect']);
      calls[1].settle(true);
      await c;
    });
  }
}
test('setPathRole sends backup only when given (JSON, as on the wire)', async () => {
  calls.length = 0;
  const a = cmd.setPathRole('en0', 'off');
  await tick();
  calls[0].settle(true);
  await a;
  const b = cmd.setPathRole('wwan0', 'use', true);
  await tick();
  calls[1].settle(true);
  await b;
  assert.deepEqual(calls.map((x) => JSON.parse(JSON.stringify(x.args))), [{ ifname: 'en0', role: 'off' }, { ifname: 'wwan0', role: 'use', backup: true }]);
});
