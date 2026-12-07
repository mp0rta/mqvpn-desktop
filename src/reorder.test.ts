import { test } from 'node:test';
import assert from 'node:assert/strict';
import { percentileMs, pushReorder, reorderBars, waitBars } from './reorder.ts';
import type { ReorderStats } from './api.ts';

const st = (ms: number, filled: number, timeout: number, b: number[] | null = null): ReorderStats =>
  ({ epochMs: ms, delivered: 0, gap: 0, gapFilled: filled, gapTimeout: timeout, residenceBuckets: b });
const B = (o: Record<number, number>) => Array.from({ length: 12 }, (_, i) => o[i] ?? 0);

test('rates per second, baseline on first and on reset', () => {
  let h = pushReorder({ prev: null, samples: [] }, st(1000, 10, 2));
  assert.equal(h.samples.length, 0);
  h = pushReorder(h, st(2000, 15, 2));
  assert.deepEqual(h.samples.map((s) => [s.recovered, s.lost]), [[5, 0]]);
  h = pushReorder(h, st(3000, 1, 0)); // counters went down: new session
  assert.equal(h.samples.length, 1);
  h = pushReorder(h, st(40000, 2, 0));
  assert.deepEqual(h.samples.map((s) => s.ms), [40000]); // older than 30 s dropped
});
test('percentiles from bucket deltas', () => {
  const z = B({});
  assert.equal(percentileMs(z, B({ 0: 9, 2: 4 }), 0.5), 1.5);   // bucket 0 is excluded
  assert.ok(Math.abs(percentileMs(z, B({ 0: 9, 2: 4 }), 0.99)! - 1.99) < 1e-9);
  assert.equal(percentileMs(z, B({ 11: 1 }), 0.5), Infinity);
  assert.equal(percentileMs(z, B({ 0: 5 }), 0.5), null);
  assert.equal(percentileMs(null, z, 0.5), null);
});
test('chart geometry and labels', () => {
  const s = [{ ms: 30000, recovered: 5, lost: 0, p50: 1.5, p99: 1.99 }];
  const r = reorderBars(s, 30000, 300, 80);
  assert.equal(r.yMax, '5/s');
  assert.deepEqual(r.bars, [{ x: 300, green: 80, red: 0 }]);
  assert.deepEqual(r.legend, ['5.0/s', '0.0/s']);
  const w = waitBars(s, 30000, 300, 80);
  assert.equal(w.yMax, '2 ms');
  assert.deepEqual(w.legend, ['1.5 ms', '2.0 ms']);
  assert.deepEqual(waitBars([{ ...s[0], p50: null, p99: Infinity }], 30000, 300, 80).legend, ['-', '>512 ms']);
  assert.deepEqual(reorderBars([], 0, 300, 80), { yMax: '1/s', bars: [], legend: ['-', '-'] });
});
test('an event not newer than the last leaves the history unchanged', () => {
  const h = pushReorder(pushReorder({ prev: null, samples: [] }, st(1000, 10, 2)), st(2000, 15, 2));
  assert.equal(pushReorder(h, st(2000, 20, 2)), h);
  assert.equal(pushReorder(h, st(1500, 20, 2)), h);
});
test('a bucket going down alone is a reset: new baseline, no sample', () => {
  let h = pushReorder({ prev: null, samples: [] }, st(1000, 10, 2, B({ 2: 5 })));
  h = pushReorder(h, st(2000, 15, 2, B({ 2: 6 })));
  const next = st(3000, 20, 3, B({ 2: 1 }));
  h = pushReorder(h, next);
  assert.equal(h.samples.length, 1);
  assert.equal(h.prev, next);
});
test('buckets appearing after an event without them give no wait percentiles', () => {
  const h = pushReorder(pushReorder({ prev: null, samples: [] }, st(1000, 10, 2)), st(2000, 15, 2, B({ 2: 4 })));
  assert.deepEqual(h.samples.map((s) => [s.recovered, s.p50, s.p99]), [[5, null, null]]);
});
