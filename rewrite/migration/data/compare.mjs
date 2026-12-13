// Compares metadata only. Do NOT pass a backup, database, preferences file or credentials.
import { readFileSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { resolve } from 'node:path';

const pinned = JSON.parse(readFileSync(new URL('baseline.json', import.meta.url), 'utf8'));
const kind = x => x === null ? 'null' : Array.isArray(x) ? 'array' : typeof x;
const provenance = (parent, field) =>
  (/^\/room\/migrations\/\d+$/.test(parent) && ['source', 'line'].includes(field)) ||
  (/^\/dataStore\/keys\/[^/]+$/.test(parent) && field === 'locations');

// Only paths from the PUBLIC reference appear in diagnostics. Never print a candidate value or name.
export function compare(candidate) {
  const differences = [];
  function walk(expected, actual, path) {
    if (kind(expected) !== kind(actual)) {
      differences.push({ path, issue: 'wrong_type' });
      return;
    }
    if (Array.isArray(expected)) {
      if (expected.length !== actual.length) differences.push({ path, issue: 'array_length' });
      for (let i = 0; i < expected.length; i++) {
        if (!Object.hasOwn(actual, i)) differences.push({ path: path + '/' + i, issue: 'missing' });
        else walk(expected[i], actual[i], path + '/' + i);
      }
    } else if (expected && typeof expected === 'object') {
      for (const name of Object.keys(expected)) {
        if (provenance(path, name)) continue;
        const next = path + '/' + name.replaceAll('~', '~0').replaceAll('/', '~1');
        if (!Object.hasOwn(actual, name)) differences.push({ path: next, issue: 'missing' });
        else walk(expected[name], actual[name], next);
      }
      const extras = Object.keys(actual).filter(name => !Object.hasOwn(expected, name)).length;
      if (extras) differences.push({ path, issue: 'unexpected_keys', count: extras });
    } else if (actual !== expected) {
      differences.push({ path, issue: 'value_mismatch' });
    }
  }
  walk(pinned, candidate, '');
  return {
    contract: pinned.format, commit: pinned.commit,
    scope: 'contract declarations only; not implementation, behavior, APK or device parity',
    match: differences.length === 0, differences,
  };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const [input, ...extra] = process.argv.slice(2);
    if (!input || extra.length) throw Error();
    const info = statSync(input);
    if (!info.isFile() || info.size > 4 * 1024 * 1024) throw Error();
    const candidate = JSON.parse(readFileSync(input, 'utf8'));
    const result = compare(candidate);
    console.log(JSON.stringify(result, null, 2));
    process.exitCode = result.match ? 0 : 1;
  } catch {
    console.error('Expected: node compare.mjs candidate-contract.json (regular JSON file up to 4 MiB; metadata only)');
    process.exitCode = 2;
  }
}
