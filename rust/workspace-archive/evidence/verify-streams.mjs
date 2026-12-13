// Independent synthetic verification with Node 24's zlib. No ZIP parsing or disk staging.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { crc32 } from 'node:zlib';
await import('./verify-layout.mjs');

const raw = readFileSync(new URL('./streams.tsv', import.meta.url),'utf8').replaceAll('\r\n','\n');
assert.equal(createHash('sha256').update(raw).digest('hex'),
  '69629653ae3752ca52daaad379c0cf99534da65225f25083e534e3bd63709d81');
const singles = new Set();
const lengths = new Set();
for (const line of raw.trimEnd().split('\n').slice(1)) {
  const [kind,arg,expected] = line.split('\t');
  const n = Number(arg);
  let bytes;
  if (kind === 'single') {
    assert.ok(Number.isInteger(n) && n >= 0 && n < 256);
    assert.ok(!singles.has(n));
    singles.add(n);
    bytes = Buffer.from([n]);
  } else {
    assert.equal(kind,'pattern');
    assert.ok(Number.isInteger(n) && n >= 0 && n <= 1048579);
    assert.ok(!lengths.has(n));
    lengths.add(n);
    bytes = Buffer.alloc(n);
    for (let i=0; i<n; i++) bytes[i] = (73*i + (i>>>8) + 17) & 255;
  }
  assert.equal(crc32(bytes),Number(expected));
  for (const width of [7,8191,8192,8193]) {
    let state = 0;
    for (let offset=0; offset<bytes.length; offset+=width) {
      state = crc32(bytes.subarray(offset,offset+width),state);
    }
    assert.equal(state,Number(expected));
  }
}
assert.deepEqual([singles.size,lengths.size],[256,38]);
console.log(JSON.stringify({jdkNodeCrc32:singles.size + lengths.size,positiveBlockWidths:4,status:'ok'}));
