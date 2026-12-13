// Node 24. Check the original JVM's synthetic STORED-archive inventory, never real ZIP input.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { crc32 } from 'node:zlib';
await import('./verify-marker.mjs');
const raw = readFileSync(new URL('./layouts.tsv',import.meta.url),'utf8').replaceAll('\r\n','\n');
assert.equal(createHash('sha256').update(raw).digest('hex'),
  'c232fe0bbe6b561b4883e8d9cee75ec8fa9862da5482f7ce56147aa7614e1a8e');
const names = new Set();
let accepted = 0;
let rejected = 0;
function decode(hex) {
  assert.match(hex,/^(?:[0-9a-f]{2})+$/);
  const bytes=Buffer.from(hex,'hex');
  assert.equal(Buffer.from(bytes.toString('utf8')).toString('hex'),hex);
  return bytes;
}
for (const line of raw.trimEnd().split('\n').slice(1)) {
  const fields = line.split('\t');
  assert.equal(fields.length,6);
  const [name,file,comment,length,entries,result] = fields;
  assert.ok(!names.has(name));
  names.add(name);
  decode(file);
  // Fixture-only: local and central headers with no extras, no descriptors, no compression.
  let size = 22 + (comment === '-' ? 0 : decode(comment).length);
  for (const member of entries === '-' ? [] : entries.split(',')) {
    const parts = member.split(':');
    assert.equal(parts.length,3);
    const [rawName,declared,crc] = parts;
    assert.ok(declared === '0' || declared === '1');
    const data = declared === '1' ? Buffer.from('X') : Buffer.alloc(0);
    assert.equal(Number(crc),crc32(data));
    size += 30 + 46 + 2 * decode(rawName).length + data.length;
  }
  assert.equal(size,Number(length),name);
  if (result === 'ERR') {
    rejected++;
  } else {
    accepted++;
    for (const leaf of result === 'EMPTY' ? [] : result.split(',')) {
      assert.match(leaf,/^[FD]:[0-9a-f]+$/);
      decode(leaf.slice(2));
    }
  }
}
assert.deepEqual([accepted,rejected],[29,27]);
console.log(JSON.stringify({ archiveFixtures:names.size,accepted,rejected,status:'ok' }));
