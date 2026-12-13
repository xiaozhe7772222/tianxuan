// Independent test-side decoding. Do not import this file in production.
// Errors intentionally contain no underlying parser, transport, header or body text.
const POLICY = ['embedding','embed-','rerank','whisper','tts','speech','audio','image',
  'imagen','dall-e','flux','stable-diffusion','recraft','video','veo','sora','moderation',
  'guard','classifier'];
const obj = x => x && typeof x === 'object' && !Array.isArray(x);
function reject(code) { throw Error(code); }
const check = (condition, code) => { if (!condition) reject(code); };
function json(data) {
  try { return JSON.parse(data); }
  catch { reject('invalid-json'); }
}

export async function bytes(response, max = 1024 * 1024) {
  if (!response.ok || Number(response.headers.get('content-length')) > max) {
    await response.body?.cancel().catch(() => {});
    reject(response.ok ? 'too-large' : 'http-' + response.status);
  }
  const parts = [];
  let total = 0;
  try {
    for await (const chunk of response.body) {
      total += chunk.length;
      if (total > max) break;
      parts.push(chunk);
    }
  } catch (err) {
    reject(err.name === 'AbortError' ? 'cancelled' : 'transport');
  }
  check(total <= max, 'too-large');
  return Buffer.concat(parts);
}

export async function discover(response) {
  const raw = (await bytes(response, 4 * 1024 ** 2)).toString('utf8');
  check(!/^\s*(?:<!doctype html|<html)/i.test(raw), 'html');
  const root = json(raw);
  check(obj(root), 'non-object');
  const list = root.data ?? root.models ?? [];
  check(Array.isArray(list) && list.every(obj), 'bad-shape');
  const ids = list.map(row => root.data ? row.id : row.name ?? row.model);
  check(!ids.some(id => id != null && typeof id !== 'string'), 'bad-shape');
  return [...new Set(ids.filter(id =>
    typeof id === 'string' && !POLICY.some(token => id.toLowerCase().includes(token))))].sort();
}

function* frames(buffer) {
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let pending = '';
  // Arbitrary transport chunks, including split multibyte code points and split CRLF.
  for (let pos = 0, step = 1; pos < buffer.length; pos += step, step = step % 7 + 1) {
    pending += decoder.decode(buffer.subarray(pos, pos + step), { stream: true });
    let end;
    while ((end = pending.indexOf('\n')) >= 0) {
      const line = pending.slice(0, end).trimEnd();
      pending = pending.slice(end + 1);
      if (!line.startsWith('data:')) continue;
      const payload = line.slice(5).trim();
      yield payload === '[DONE]' ? payload : json(payload);
    }
  }
  check((pending + decoder.decode()).trim() === '', 'incomplete');
}

function aggregate(state) {
  const tagged = state.content.match(/^<think>(.*?)<\/think>(.*)$/s);
  if (tagged) { state.reasoning += tagged[1]; state.content = tagged[2]; }
  if (state.slots) {
    state.calls = [...state.slots.values()].map(call => ({
      id: call.id, name: call.name, arguments: json(call.arguments),
    }));
    delete state.slots;
  }
  check(state.content || state.calls.length, 'empty');
  return state;
}

function parseChat(rows) {
  const state = { content: '', reasoning: '', slots: new Map(), usage: null };
  let active, done = false;
  const ids = new Map();
  for (const row of rows) {
    if (row === '[DONE]') { done = true; break; }
    if (row.error) reject('stream-failed');
    if (row.usage) state.usage = row.usage;
    const choice = row.choices?.[0];
    const part = choice?.delta ?? choice?.message;
    if (!part) continue;
    state.content += part.content ?? '';
    state.reasoning += part.reasoning_content ?? part.reasoning ?? '';
    for (const call of part.tool_calls ?? []) {
      const index = call.index ?? (call.id ? ids.get(call.id) ?? state.slots.size : active);
      check(index !== undefined, 'unknown-tool-slot');
      if (call.id) ids.set(call.id, index);
      active = index;
      const current = state.slots.get(index) ?? { id: call.id, name: '', arguments: '' };
      current.name += call.function.name ?? '';
      current.arguments += call.function.arguments ?? '';
      state.slots.set(index, current);
    }
    if (choice.message) done = true;
  }
  check(done, 'incomplete');
  return aggregate(state);
}

function parseResponses(rows) {
  const state = { content: '', reasoning: '', slots: new Map(), usage: null };
  let done = false;
  for (const event of rows) {
    switch (event.type) {
      case 'response.reasoning_summary_text.delta':
      case 'response.reasoning_text.delta': state.reasoning += event.delta; break;
      case 'response.output_text.delta': state.content += event.delta; break;
      case 'response.output_item.added':
      case 'response.output_item.done': {
        const item = event.item;
        if (item.type === 'function_call') {
          const slot = state.slots.get(item.id) ?? { id: item.call_id, name: item.name, arguments: '' };
          if (!slot.arguments) slot.arguments = item.arguments ?? '';
          state.slots.set(item.id, slot);
        }
        break;
      }
      case 'response.function_call_arguments.delta': {
        const slot = state.slots.get(event.item_id);
        check(slot, 'unknown-tool-slot');
        slot.arguments += event.delta;
        break;
      }
      case 'response.completed': done = true; state.usage = event.response.usage; break;
      case 'response.failed':
      case 'error': reject('stream-failed'); break;
    }
  }
  check(done, 'incomplete');
  return aggregate(state);
}

export async function decode(response, kind = 'chat') {
  const raw = await bytes(response);
  if (response.headers.get('content-type')?.startsWith('text/event-stream')) {
    return (kind === 'chat' ? parseChat : parseResponses)(frames(raw));
  }
  const data = json(raw.toString('utf8'));
  if (kind === 'chat') return parseChat([data]);
  check(data.status === 'completed', 'response-failed');
  const result = { content: '', reasoning: '', slots: new Map(), usage: data.usage };
  for (const item of data.output) {
    if (item.type === 'message') result.content += item.content.map(c => c.text).join('');
    if (item.type === 'reasoning') result.reasoning += item.summary.map(s => s.text).join('');
    if (item.type === 'function_call') result.slots.set(item.id, {
      id: item.call_id, name: item.name, arguments: item.arguments,
    });
  }
  return aggregate(result);
}

export async function decodeEmbeddings(response, count) {
  const { data } = json((await bytes(response, 16 * 1024 ** 2)).toString('utf8'));
  check(Array.isArray(data) && data.length === count, 'embedding-count');
  data.sort((a, b) => a.index - b.index);
  const dimension = data[0]?.embedding.length;
  check(dimension > 0 && data.every((row, i) =>
    row.index === i && row.embedding.length === dimension && row.embedding.every(Number.isFinite)),
  'embedding-shape');
  return data.map(row => row.embedding);
}
