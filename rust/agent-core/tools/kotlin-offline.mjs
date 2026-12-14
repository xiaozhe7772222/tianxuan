// Offline, pinned source checks for isolated pure-function differential tests.
// Do not use arbitrary repository build scripts, annotations processors, task
// hooks, plugins or a Gradle daemon. Only the listed local jars are used.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';

const jars = {
  'kotlin-compiler-embeddable-2.3.20.jar': '976f989d0b5f5d80e8e8a8ad4b73da0bfc27fdd965b9fa38362b2be79ecc1337',
  'kotlin-stdlib-2.3.20.jar': '0ae12504a5040ebaf37703908483420d1a5624dd1d93f357665f8c77c848a01e',
  'kotlinx-coroutines-core-jvm-1.10.2.jar': '5ca175b38df331fd64155b35cd8cae1251fa9ee369709b36d42e0a288ccce3fd',
  'annotations-24.0.1.jar': '61666dbce7e42e6c85b43c04fcfb8293a21dcb55b3c80e869270ce42c01a6b35',
  'kotlin-script-runtime-2.3.20.jar': '6fcdb7da6e65cf8cc43e5aabab94bdcc48825e7933686f8a1bf694eb88f8e00e',
  'kotlin-reflect-2.3.20.jar': 'e346fa3c3ff4451f5f707a312887fd4c8555da48cc15fa9db2ba93c33f89f813',
  'kotlinx-serialization-core-jvm-1.9.0.jar': '1f0afa172110e45a7231ef1b44ae8fd84c1ebaff96f3fc3ad68ef8c48120b59c',
  'kotlinx-serialization-json-jvm-1.9.0.jar': 'd94cc34cae39246a1af74fda63f9c4812ce12216ef641d5fa3bbbb539a6922d8',
};

export function pinned(root, name, oid) {
  const scope = name.endsWith('Test') ? 'test' : 'main';
  return pinnedAt(root, join('harness/src', scope, 'java/top/wkbin/tianxuan/harness', name + '.kt'), oid);
}

export function pinnedAt(root, name, oid) {
  const path = join(root, name);
  const src = readFileSync(path);
  const digest = createHash('sha1').update('blob ' + src.length + '\0').update(src).digest('hex');
  assert.equal(digest, oid, name + ' is not the expected v0.46.0 blob');
  return src.toString('utf8');
}

export function lines(src, start, end) {
  return src.split('\n').slice(start - 1, end).join('\n') + '\n';
}

// The input is supplied only by the checked-in finite oracle scripts.
export function kotlin(lib, source) {
  return runKotlin(lib, source);
}

// The two pinned files are stdin data for a fixed PSI reader. Do not
// compile or execute those files, load project plugins or invoke Gradle.
export function contextPsi(lib, policy, tests) {
  assert(!policy.includes('\0') && !tests.includes('\0'));
  const program = readFileSync(new URL('./context-inventory.kt', import.meta.url), 'utf8');
  return runKotlin(lib, program, policy + '\0' + tests);
}

function runKotlin(lib, source, inventory) {
  const paths = Object.entries(jars).map(([name, expected]) => {
    const path = resolve(lib, name);
    assert(!path.includes(delimiter));
    const digest = createHash('sha256').update(readFileSync(path)).digest('hex');
    assert.equal(digest, expected, name + ' does not match the pinned local dependency');
    return path;
  });
  const runtime = inventory === undefined ? paths.filter(path => /(?:kotlin-stdlib-|kotlinx-serialization-)/.test(path)) : paths;
  const dir = mkdtempSync(join(tmpdir(), 'tx-pure-kotlin-'));
  const env = { PATH: process.env.PATH, HOME: dir, LANG: 'C.UTF-8' };
  const run = (args, input) => execFileSync('java', ['-Xmx320m', '-Dfile.encoding=UTF-8', '-Djava.io.tmpdir=' + dir, ...args],
    { cwd: dir, env, input, encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 });
  try {
    writeFileSync(join(dir, 'Oracle.kt'), source);
    run(['-cp', paths.join(delimiter), 'org.jetbrains.kotlin.cli.jvm.K2JVMCompiler',
      '-no-stdlib', '-no-reflect', '-classpath', runtime.join(delimiter),
      '-d', 'classes', 'Oracle.kt']);
    return run(['-cp', ['classes', ...runtime].join(delimiter), 'OracleKt'], inventory);
  } finally {
    // Only the newly created private compilation directory.
    rmSync(dir, { recursive: true, force: true });
  }
}
