import test, { before, after } from 'node:test';
import assert from 'node:assert/strict';
import { request } from 'node:http';
import { Readable } from 'node:stream';
import { startFixture } from './server.mjs';
import { bytes, decode, decodeEmbeddings, discover } from './oracle.mjs';
import { cases } from './payloads.mjs';

let fixture;
const seen = new Set();
const MODEL = 'tx-synthetic-chat';
const EMBEDDING = 'tx-synthetic-embedding';
const MARK = 'TX_SYNTHETIC_DO_NOT_LOG';
const PATH = '/v1/chat/completions';
const OUT = '/v1/responses';
const CAT = '/v1/models';
const MSG = [{ role: 'user', content: 'Reply with OK' }];
const baseChat = { model: MODEL, messages: MSG };
const baseResponse = { model: MODEL, input: [{ role: 'user', content: [
  { type: 'input_text', text: 'Reply with OK' },
] }] };
const expectedCalls = [1, 2].map(i => ({ id: 'call_synthetic_' + i, name: 'fixture_echo',
  arguments: { text: '样本' + i } }));

before(async () => { fixture = await startFixture(); });
after(async () => { await fixture.close(); });

function wire(path, scenario = 'ok', options = {}) {
  seen.add(scenario);
  const headers = { 'X-Tianxuan-Scenario': scenario, ...options.headers };
  const raw = options.raw ?? (options.body ? JSON.stringify(options.body) : undefined);
  if (raw != null) {
    headers['Content-Type'] ??= 'application/json; charset=utf-8';
    if (!options.chunked) headers['Content-Length'] = Buffer.byteLength(raw);
  }
  return new Promise((resolve, reject) => {
    // No environment proxy or redirects. The literal host cannot be overridden.
    const req = request({ hostname: '127.0.0.1', port: (options.target ?? fixture).port,
      method: options.method ?? (raw != null ? 'POST' : 'GET'),
      agent: false, path, headers, signal: options.signal, timeout: 5000,
    }, incoming => {
      resolve(new Response(Readable.toWeb(incoming), {
        status: incoming.statusCode, headers: incoming.headers,
      }));
    });
    req.once('timeout', () => req.destroy(Error('test-timeout')));
    req.once('error', reject);
    if (options.chunked) { req.write(raw.slice(0, 1)); req.end(raw.slice(1)); }
    else req.end(raw);
  });
}

async function expectSafe(task, code) {
  await assert.rejects(task, err => {
    assert.equal(err.message, code);
    assert.equal(err.cause, undefined);
    assert.ok(!err.stack.includes(MARK));
    return true;
  });
}

test('ephemeral IPv4 loopback, only allowlisted routes/methods, no redirects or browser origins', async () => {
  assert.match(fixture.baseUrl, /^http:\/\/127\.0\.0\.1:[1-9]\d*\/v1$/);
  assert.ok(fixture.port > 0);
  for (const [path, options, expected] of [
    ['/not-a-route', {}, 404], [CAT + '?secret=synthetic', {}, 404],
    [CAT, { method: 'POST' }, 405], [PATH, {}, 405],
    [CAT, { headers: { Host: 'rejected.invalid' } }, 403],
    [CAT, { headers: { Origin: 'null' } }, 403],
    [CAT, { headers: { Authorization: 'Bearer ' + MARK } }, 401],
    [CAT, { headers: { 'x-api-key': MARK } }, 401],
    [CAT, { headers: { Cookie: MARK } }, 401],
    [CAT, { headers: { Authorization: 'Bearer tx-fixture-only' } }, 200],
  ]) {
    const res = await wire(path, 'ok', options);
    assert.equal(res.status, expected);
    assert.equal(res.headers.get('location'), null);
    assert.equal(res.headers.get('access-control-allow-origin'), null);
    assert.equal(res.headers.get('cache-control'), 'no-store');
    assert.ok(!(await res.text()).includes(MARK));
  }
  await assert.rejects(startFixture('invalid'), /Unknown synthetic scenario/);
});

test('scenario selected at launch, override limited to known cases, clean close', async () => {
  const target = await startFixture('http-429');
  try {
    assert.notEqual(target.port, fixture.port);
    const res = await new Promise((resolve, reject) => {
      request({ hostname: '127.0.0.1', port: target.port, path: CAT, agent: false },
        incoming => { incoming.resume(); resolve(incoming.statusCode); }).once('error', reject).end();
    });
    assert.equal(res, 429);
    assert.equal((await wire(CAT, 'ok', { target })).status, 200);
    assert.equal((await wire(CAT, 'invalid', { target })).status, 400);
    assert.equal(target.counts()[CAT], 2);
  } finally { await target.close(); await target.close(); }
});

test('invalid or oversized requests are rejected without echoing input', async () => {
  for (const [options, code] of [
    [{ raw: '{' + MARK }, 400], [{ raw: '[]' }, 400], [{ body: { ...baseChat, stream: 1 } }, 400],
    [{ body: { ...baseChat, messages: [] } }, 400], [{ body: { ...baseChat, model: MARK } }, 404],
    [{ raw: MARK.repeat(4000) }, 413], [{ raw: MARK.repeat(4000), chunked: true }, 413],
    [{ raw: MARK, headers: { 'Content-Type': 'text/plain' } }, 415],
  ]) {
    const response = await wire(PATH, 'ok', options);
    assert.equal(response.status, code);
    assert.ok(!(await response.text()).includes(MARK));
  }
  const reply = await wire(PATH, 'ok', { body: { ...baseChat, messages: [{ role: 'user', content: MARK }] } });
  assert.ok(!(await reply.text()).includes(MARK));
  assert.deepEqual(Object.keys(fixture.counts()).sort(), [CAT, PATH, OUT, '/v1/embeddings'].sort());
});

test('catalog filters media, sorts and deduplicates; alternate shape and empty list', async () => {
  assert.deepEqual(await discover(await wire(CAT)), [MODEL, MODEL + '-plus']);
  assert.deepEqual(await discover(await wire(CAT, 'alternate')), ['a', 'b']);
  assert.deepEqual(await discover(await wire(CAT, 'empty')), []);
});

for (const status of [400, 401, 402, 403, 404, 429, 500, 503]) {
  test('HTTP ' + status + ' takes precedence over synthetic error body; no automatic retries', async () => {
    const before = fixture.counts()[CAT];
    const reply = await wire(CAT, 'http-' + status);
    if ([429, 503].includes(status)) assert.equal(reply.headers.get('retry-after'), '1');
    await expectSafe(discover(reply), 'http-' + status);
    assert.equal(fixture.counts()[CAT], before + 1);
  });
}

for (const [name, code] of [
  ['html', 'html'], ['malformed', 'invalid-json'], ['bad-shape', 'bad-shape'],
  ['non-object', 'non-object'], ['oversize-401', 'http-401'],
]) {
  test('controlled catalog error: ' + name, async () => {
    await expectSafe(discover(await wire(CAT, name)), code);
  });
}

for (const [kind, max] of [['probe', 2097152], ['catalog', 4194304]]) {
  for (const chunk of ['', '-chunked']) {
    test(kind + ': exact byte limit and valid prefix + 1, ' + (chunk ? 'chunked' : 'fixed'), async () => {
      for (const size of ['limit', 'over']) {
        const res = await wire(CAT, kind + '-' + size + chunk);
        const length = max + (size === 'over' ? 1 : 0);
        assert.equal(res.headers.get('content-length'), chunk ? null : String(length));
        if (chunk) assert.equal(res.headers.get('transfer-encoding'), 'chunked');
        const task = kind === 'probe' ? bytes(res, max) : discover(res);
        if (size === 'over') await expectSafe(task, 'too-large');
        else if (kind === 'probe') assert.equal((await task).length, max);
        else assert.deepEqual(await task, ['chat']);
      }
    });
  }
}

test('disconnect, deliberate in-flight cancellation and pre-cancel do not trigger retries', async () => {
  const before = fixture.counts()[CAT];
  await assert.rejects(wire(CAT, 'disconnect'), { code: 'ECONNRESET' });
  const controller = new AbortController();
  const res = await wire(CAT, 'hold', { signal: controller.signal });
  await res.body.cancel();
  controller.abort();
  await assert.rejects(wire(CAT, 'ok', { signal: controller.signal }), { name: 'AbortError' });
  assert.equal(fixture.counts()[CAT], before + 2);
  assert.deepEqual(await discover(await wire(CAT)), [MODEL, MODEL + '-plus']);
});

for (const [kind, path, base] of [['chat', PATH, baseChat], ['responses', OUT, baseResponse]]) {
  for (const stream of [false, true]) {
    test(kind + ': ' + (stream ? 'SSE' : 'JSON') + ' text, reasoning, usage and UTF-8', async () => {
      const body = { ...base, stream };
      const result = await decode(await wire(path, 'ok', { body }), kind);
      assert.equal(result.content, '天玄 · OK 🌓');
      assert.equal(result.reasoning, '合成测试');
      assert.deepEqual(result.calls, []);
      assert.equal(result.usage.total_tokens, 17);
      if (kind === 'chat') {
        assert.equal(result.usage.prompt_tokens_details.cached_tokens, 3);
        assert.equal(result.usage.completion_tokens_details.reasoning_tokens, 2);
      } else {
        assert.equal(result.usage.input_tokens_details.cached_tokens, 3);
        assert.equal(result.usage.output_tokens_details.reasoning_tokens, 2);
      }
    });
    test(kind + ': ' + (stream ? 'SSE' : 'JSON') + ' exactly two inert calls, no output execution', async () => {
      const result = await decode(await wire(path, 'tool', { body: { ...base, stream } }), kind);
      assert.equal(result.content, '');
      assert.deepEqual(result.calls, expectedCalls);
    });
  }
  test(kind + ': aborted and failed streams never count as a completed response in the oracle', async () => {
    const body = { ...base, stream: true };
    await expectSafe(decode(await wire(path, 'incomplete', { body }), kind), 'incomplete');
    await expectSafe(decode(await wire(path, 'failed', { body }), kind), 'stream-failed');
  });
}

test('stream_options rejection allows exactly one explicit retry without that field', async () => {
  const before = fixture.counts()[PATH];
  const body = { ...baseChat, stream: true };
  const first = await wire(PATH, 'reject-stream-options', {
    body: { ...body, stream_options: { include_usage: true } },
  });
  assert.equal(first.status, 400);
  assert.equal((await first.json()).error.message, 'stream_options unsupported');
  const result = await decode(await wire(PATH, 'reject-stream-options', { body }));
  assert.equal(result.content, '天玄 · OK 🌓');
  assert.equal(fixture.counts()[PATH], before + 2);
});

test('indexless fragmented tool calls, split think tags, and whole JSON despite stream request', async () => {
  const body = { ...baseChat, stream: true };
  assert.deepEqual((await decode(await wire(PATH, 'tool-no-index', { body }))).calls, expectedCalls);
  for (const scenario of ['think', 'json-fallback']) {
    const result = await decode(await wire(PATH, scenario, { body }));
    assert.equal(result.reasoning, '合成测试');
    assert.equal(result.content, '天玄 · OK 🌓');
  }
});

test('embeddings have deterministic index ordering, missing items and mixed dimensions rejected', async () => {
  const body = { model: EMBEDDING, input: ['alpha', 'beta'] };
  const send = async scenario => decodeEmbeddings(await wire('/v1/embeddings', scenario, { body }), 2);
  const expected = [[1, 0.25, -0.125], [2, 0.25, -0.125]];
  assert.deepEqual(await send('ok'), expected);
  assert.deepEqual(await send('embedding-reversed'), expected);
  await expectSafe(send('embedding-missing'), 'embedding-count');
  await expectSafe(send('embedding-mixed'), 'embedding-shape');
});

test('identical request bodies yield identical response bytes; every advertised scenario was used', async () => {
  for (const [path, body] of [[CAT, undefined], [PATH, { ...baseChat, stream: true }],
    [OUT, { ...baseResponse, stream: true }]]) {
    const first = await bytes(await wire(path, 'ok', { body }));
    const next = await bytes(await wire(path, 'ok', { body }));
    assert.deepEqual(first, next);
  }
  assert.deepEqual(cases.filter(s => !seen.has(s)), []);
});
