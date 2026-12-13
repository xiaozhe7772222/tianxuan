// Node.js 22+, test harness only. No dependency install; never use real credentials or real prompts.
import { createServer } from 'node:http';
import { pathToFileURL } from 'node:url';
import { once } from 'node:events';
import { setImmediate as tick } from 'node:timers/promises';
import { cases, catalog, CHAT, chat, EMBED, embeddings, LIMIT, MARKER, responses, TOKEN } from './payloads.mjs';

const HOST = '127.0.0.1';
const MAX_INPUT = 64 * 1024;
const CATALOG = '/v1/models', CHAT_PATH = '/v1/chat/completions';
const RESPONSES = '/v1/responses', EMBEDDINGS = '/v1/embeddings';
const paths = new Set([CATALOG, CHAT_PATH, RESPONSES, EMBEDDINGS]);
const looksLikeJSON = /^application\/json(?:\s*;.*)?$/i;
const fixtureHeader = 'x-tianxuan-scenario';

function send(res, status, value, type = 'application/json; charset=utf-8') {
  const body = typeof value === 'string' ? value : JSON.stringify(value);
  res.writeHead(status, { 'Content-Type': type, 'Content-Length': Buffer.byteLength(body) });
  res.end(body);
}

function fail(res, code, reason = 'fixture_request_rejected') {
  send(res, code, { error: { type: 'fixture_error', message: reason, code } });
}

function readInput(req) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let size = 0;
    req.on('data', chunk => {
      size += chunk.byteLength;
      if (size > MAX_INPUT) { reject(413); return; }
      chunks.push(chunk);
    });
    req.once('end', () => {
      if (size > MAX_INPUT) return;
      try { resolve(JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(Buffer.concat(chunks)))); }
      catch { reject(400); }
    });
    req.once('error', () => reject(400));
  });
}

function lengthCase(res, scenario) {
  const [kind, size, chunked] = scenario.split('-');
  const count = LIMIT[kind] + (size === 'over' ? 1 : 0);
  const body = '{"data":[{"id":"chat"}]}'.padEnd(count);
  if (!chunked) return send(res, 200, body);
  res.writeHead(200, { 'Content-Type': 'application/json', 'Transfer-Encoding': 'chunked' });
  for (let i = 0; i < count; i += 8192) res.write(body.slice(i, i + 8192));
  res.end();
}

async function sse(res, events) {
  res.writeHead(200, { 'Content-Type': 'text/event-stream; charset=utf-8' });
  res.write(': synthetic fixture\r\n\r\n');
  for (const row of events) {
    if (res.destroyed) return;
    const data = typeof row === 'string' ? row : JSON.stringify(row);
    const event = row.type ? 'event: ' + row.type + '\r\n' : '';
    const buf = Buffer.from(event + 'data: ' + data + '\r\n\r\n');
    // Seed an explicit UTF-8 boundary split. Network coalescing is allowed;
    // tests also deterministically re-fragment the received bytes.
    const first = buf.findIndex(b => b >= 0xc0);
    const cut = first < 0 ? 6 : first + 1;
    res.write(buf.subarray(0, cut));
    await tick();
    if (!res.destroyed) res.write(buf.subarray(cut));
  }
  res.end();
}

function validCredential(headers) {
  return (!headers.authorization || headers.authorization === 'Bearer ' + TOKEN)
    && !['cookie', 'proxy-authorization', 'x-api-key', 'api-key'].some(h => h in headers);
}

function validOrigin(req) {
  return req.socket.remoteAddress === HOST &&
    req.headers.host === HOST + ':' + req.socket.localPort &&
    !('origin' in req.headers) && !('forwarded' in req.headers);
}

async function handle(req, res, selected, counts) {
  res.sendDate = false;
  res.setHeader('Cache-Control', 'no-store');
  res.setHeader('Connection', 'close');
  if (!validOrigin(req)) return fail(res, 403);
  if (!validCredential(req.headers)) return fail(res, 401);
  if (!paths.has(req.url)) return fail(res, 404);
  const isCatalog = req.url === CATALOG;
  if (req.method !== (isCatalog ? 'GET' : 'POST')) return fail(res, 405);
  const scenario = req.headers[fixtureHeader] ?? selected;
  if (!cases.includes(scenario)) return fail(res, 400);
  let body;
  if (isCatalog) {
    if (req.headers['transfer-encoding'] || Number(req.headers['content-length']) > 0) return fail(res, 400);
  } else {
    if (!looksLikeJSON.test(req.headers['content-type'] ?? '')) return fail(res, 415);
    if (Number(req.headers['content-length']) > MAX_INPUT) return fail(res, 413);
    try { body = await readInput(req); }
    catch (status) { return fail(res, status); }
    if (!body || typeof body !== 'object' || Array.isArray(body)) return fail(res, 400);
    if (body.stream !== undefined && typeof body.stream !== 'boolean') return fail(res, 400);
    if (req.url === EMBEDDINGS) {
      const samples = Array.isArray(body.input) ? body.input : [body.input];
      if (body.model !== EMBED || samples.length < 1 || samples.length > 64 ||
          samples.some(s => typeof s !== 'string') || body.stream) return fail(res, 400);
    } else {
      if (![CHAT, CHAT + '-plus'].includes(body.model)) return fail(res, 404, 'unknown_fixture_model');
      if (req.url === CHAT_PATH && (!Array.isArray(body.messages) || !body.messages.length ||
          body.messages.some(m => !['user', 'assistant', 'system', 'developer', 'tool'].includes(m?.role)))) {
        return fail(res, 400);
      }
      if (req.url === RESPONSES && typeof body.input !== 'string' &&
          !(Array.isArray(body.input) && body.input.length)) return fail(res, 400);
    }
  }
  // Counts are allowlisted route names only. No headers, prompts, model names, paths or documents retained.
  counts[req.url]++;
  if (scenario.startsWith('http-')) {
    const status = Number(scenario.slice(5));
    if (status === 429 || status === 503) res.setHeader('Retry-After', '1');
    return fail(res, status, 'HTTP 418 ' + MARKER);
  }
  switch (scenario) {
    case 'hold': {
      // Resolve on client cancellation. A watchdog prevents stuck manual sessions.
      const timer = setTimeout(() => res.destroy(), 15_000);
      timer.unref();
      res.once('close', () => clearTimeout(timer));
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.flushHeaders();
      return;
    }
    case 'disconnect': return res.destroy();
    case 'oversize-401': return send(res, 401, ('HTTP 418 ' + MARKER).padEnd(LIMIT.catalog + 1));
    case 'html': return send(res, 200, '<html>' + MARKER + '</html>', 'text/html; note=' + MARKER);
    case 'malformed': return send(res, 200, '{"data":["' + MARKER + '"');
    case 'non-object': return send(res, 200, [MARKER]);
    case 'bad-shape': return send(res, 200, { models: { name: MARKER } });
    case 'reject-stream-options':
      if (req.url === CHAT_PATH && body.stream && 'stream_options' in body) {
        return fail(res, 400, 'stream_options unsupported');
      }
      break;
  }
  if (/^(catalog|probe)-(over|limit)/.test(scenario)) return lengthCase(res, scenario);
  if (isCatalog) return send(res, 200, catalog(scenario));
  if (req.url === EMBEDDINGS) {
    return send(res, 200, embeddings(scenario, Array.isArray(body.input) ? body.input.length : 1));
  }
  const reply = (req.url === CHAT_PATH ? chat : responses)(scenario, body.stream, body.model);
  return Array.isArray(reply) ? sse(res, reply) : send(res, 200, reply);
}

export async function startFixture(scenario = 'ok') {
  if (!cases.includes(scenario)) throw Error('Unknown synthetic scenario');
  const counts = Object.fromEntries([...paths].map(p => [p, 0]));
  const server = createServer({
    maxHeaderSize: 8192, headersTimeout: 5_000, requestTimeout: 15_000, keepAliveTimeout: 1_000,
  }, (req, res) => {
    req.on('error', () => res.destroy());
    res.on('error', () => res.destroy());
    handle(req, res, scenario, counts).catch(() => {
      if (!res.headersSent) fail(res, 500);
      else res.destroy();
    });
  });
  server.maxConnections = 8;
  server.on('clientError', (_, socket) => socket.destroy());
  server.listen({ host: HOST, port: 0, exclusive: true });
  await once(server, 'listening');
  const { port } = server.address();
  return {
    baseUrl: 'http://' + HOST + ':' + port + '/v1', port,
    counts: () => ({ ...counts }),
    close: async () => {
      if (!server.listening) return;
      const closed = once(server, 'close');
      server.close();
      server.closeAllConnections();
      await closed;
    },
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [scenario = 'ok', ...extra] = process.argv.slice(2);
  if (scenario === '--list' && !extra.length) {
    console.log(cases.join('\n'));
  } else if (extra.length || !cases.includes(scenario)) {
    console.error('Usage: node server.mjs [--list|SCENARIO]');
    process.exitCode = 2;
  } else {
    const fixture = await startFixture(scenario);
    console.log(JSON.stringify({ baseUrl: fixture.baseUrl, model: CHAT, embeddingModel: EMBED, scenario }));
    for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => fixture.close());
  }
}
