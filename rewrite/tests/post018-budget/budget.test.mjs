import {test} from 'node:test';
import assert from 'node:assert/strict';
import {compare, names, plan} from './budget.mjs';
function data(group, rows) {
  const head = group === 'flutter' ? 'suite\tfile\ttest\tresult\n' : 'crate\ttarget\ttest\tresult\n';
  return Buffer.from(head + rows.map(s=>s+'\tpass\n').join(''));
}

test('separate preflight groups, no result claim', () => {
  const p=plan();
  assert.deepEqual(p.flutter,{ui:367,app:94,diagnostics:2,total:463});
  assert.deepEqual(p.rustDeclarations,{'agent-core':3,'android-bridge':5,'workspace-archive':164});
  assert.equal(p.testsExecuted,false);
  assert.equal(p.logsVerified,false);
  assert.equal(p.apk,null);
  assert.equal(p.deviceVerified,false);
});
for (const group of ['flutter','rust']) {
  const rows=names[group];
  test(group+': order is irrelevant and a table alone is not a test run', ()=>{
    const r=compare(group,data(group,[...rows].reverse()));
    assert.equal(r.state,'row-set-only');
    assert.equal(r.logsVerified,false);
    assert.equal(r.testsExecuted,false);
  });
  test(group+': every individual omission fails, including same-size substitution', ()=>{
    for (let i=0;i<rows.length;i++) {
      const swap=[...rows];
      swap[i]+='_unreviewed';
      const result=compare(group,data(group,swap));
      assert.equal(result.state,'review-required');
      assert.deepEqual(result.missing,[rows[i]]);
      assert.equal(result.extra,1);
    }
  });
  test(group+': duplicates, failures, altered UTF-8, and wrong schema rejected', ()=>{
    const b=data(group,rows);
    for(const invalid of [data(group,[...rows,rows[0]]), Buffer.from(b.toString().replace('\tpass\n','\tfail\n')),
      Buffer.concat([b,Buffer.from([0xff,10])]),data(group==='flutter'?'rust':'flutter',rows)]) {
      assert.throws(()=>compare(group,invalid));
    }
  });
}
