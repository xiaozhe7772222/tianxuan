import assert from 'node:assert/strict';
import test from 'node:test';
import {scanTree} from './inventory.mjs';
const oid='a'.repeat(40);
const record=(mode,kind,path)=>mode+' '+kind+' '+oid+'\t'+path+'\0';
test('preserves source, symlink and submodule identity',()=>{
  const files=scanTree(record('100644','blob','core/src/sample\tfile.kt')+
    record('120000','blob','a link')+record('160000','commit','submodule'));
  assert.deepEqual(files.map(f=>[f.path,f.kind,f.mode,f.extension,f.systemHint]),[
    ['core/src/sample\tfile.kt','blob','100644','.kt','core'],
    ['a link','blob','120000','(none)','(root)'],
    ['submodule','commit','160000','(none)','(root)'],
  ]);
  assert.ok(files.every(f=>f.oid===oid&&f.mapping==='unreviewed'&&f.verification==='not-run'));
});
test('rejects duplicate paths and malformed records',()=>{
  const one=record('100644','blob','dup');
  assert.throws(()=>scanTree(one+one),/duplicate/);
  assert.throws(()=>scanTree('junk\0'),/Invalid/);
});
