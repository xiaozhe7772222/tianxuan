import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { plan, names, compare } from './budget.mjs';
import { names as before } from '../post018-budget/budget.mjs';

// In-memory shapes only. Synthetic 'pass' rows are never saved or evidence of product execution.
const render = (kind, rows) => Buffer.from([
  kind === 'flutter' ? 'suite\tfile\ttest\tresult' : 'crate\ttarget\ttest\tresult',
  ...rows.map(s => s + '\tpass'), ''
].join('\n'));
test('no release, tests, application or device claimed', () => {
  const p = plan();
  assert.deepEqual(p.flutter, {ui:400, app:106, diagnostics:2, total:508});
  assert.deepEqual(p.rustDeclarations, {agentCore:380, bridge:9, archive:164, total:553,
    includedExampleCases:3, separateCompileFailFences:4});
  assert.equal(p.testsExecuted || p.logsVerified || p.deviceVerified, false);
  assert.equal(p.newReleaseVersion, null);
  assert.equal(p.apk, null);
});
for (const kind of ['flutter','rust']) {
  test(kind + ': prior baseline is only a subset', () => {
    const state = compare(kind, render(kind, before[kind]));
    assert.equal(state.missing.length, kind === 'flutter' ? 45 : 381);
    assert.equal(state.extra, 0);
    assert.equal(state.state, 'review-required');
  });
  test(kind + ': same names in any order are not an execution receipt', () => {
    const outcome = compare(kind, render(kind, [...names[kind]].reverse()));
    assert.equal(outcome.state, 'row-set-only');
    assert.equal(outcome.testsExecuted, false);
    assert.equal(outcome.logsVerified, false);
  });
  test(kind + ': wrong title even at the expected count', () => {
    const all = [...names[kind]];
    all[0] += ' changed';
    const state = compare(kind, render(kind, all));
    assert.equal(state.missing.length, 1);
    assert.equal(state.extra, 1);
  });
  test(kind + ': reject duplicates, failures, truncation, malformed UTF-8', () => {
    const valid = render(kind, names[kind]);
    assert.throws(() => compare(kind, render(kind, [...names[kind], names[kind][0]])));
    assert.throws(() => compare(kind, Buffer.from(valid.toString().replace('\tpass\n','\tfail\n'))));
    assert.throws(() => compare(kind, valid.subarray(0,-1)));
    assert.throws(() => compare(kind, Buffer.concat([Buffer.of(0xff), valid])));
  });
}
test('an identical suffix in the wrong package is not a UI test', () => {
  const rows = names.flutter.map(s => s.replace('flutter/tianxuan_flutter_ui/', 'rewrite/flutter-ui/'));
  assert.throws(() => compare('flutter', render('flutter', rows)));
});
test('a plain Rust test run omitting the example needs separate proof', () => {
  const plain = names.rust.filter(s => !s.includes('\texample:session_probe\t'));
  const result = compare('rust', render('rust', plain));
  assert.equal(plain.length, 550);
  assert.equal(result.missing.length, 3);
});
test('old or invented input digests never count as current source', () => {
  const stale = readFileSync(new URL('../../build-attempts/ide-preview-ac98835/source.sha256',import.meta.url));
  for (const kind of ['source','tree']) {
    assert.equal(compare(kind, stale).state, 'review-required');
    assert.equal(compare(kind, Buffer.alloc(0)).state, 'review-required');
  }
  assert.throws(() => compare('__proto__', stale));
});
