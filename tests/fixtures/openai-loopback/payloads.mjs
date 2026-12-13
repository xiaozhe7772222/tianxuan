// Standalone test data. Nothing here invokes tools, evaluates input, or contacts a provider.
export const CHAT = 'tx-synthetic-chat';
export const EMBED = 'tx-synthetic-embedding';
export const TOKEN = 'tx-fixture-only';
export const MARKER = 'TX_SYNTHETIC_DO_NOT_LOG';
export const LIMIT = Object.freeze({ probe: 2 * 1024 ** 2, catalog: 4 * 1024 ** 2 });
const NOW = 1700000000;
const usage = { prompt_tokens: 12, completion_tokens: 5, total_tokens: 17,
  prompt_tokens_details: { cached_tokens: 3 }, completion_tokens_details: { reasoning_tokens: 2 } };
const resultUsage = { input_tokens: 12, output_tokens: 5, total_tokens: 17,
  input_tokens_details: { cached_tokens: 3 }, output_tokens_details: { reasoning_tokens: 2 } };
const text = ['天玄', ' · ', 'OK 🌓'];
const reasoning = '合成测试';
const tools = [1, 2].map(n => ({
  id: 'call_synthetic_' + n, type: 'function',
  function: { name: 'fixture_echo', arguments: JSON.stringify({ text: '样本' + n }) },
}));
const terminal = new Set(['tool', 'tool-no-index']);

export const statuses = Object.freeze([400, 401, 402, 403, 404, 429, 500, 503]);
export const cases = Object.freeze([
  'ok', 'alternate', 'empty', 'html', 'malformed', 'non-object', 'bad-shape',
  'catalog-limit', 'catalog-over', 'catalog-limit-chunked', 'catalog-over-chunked',
  'probe-limit', 'probe-over', 'probe-limit-chunked', 'probe-over-chunked',
  'oversize-401', 'disconnect', 'hold', 'json-fallback', 'reject-stream-options',
  'tool', 'tool-no-index', 'think', 'incomplete', 'failed', 'embedding-reversed',
  'embedding-missing', 'embedding-mixed', ...statuses.map(s => 'http-' + s),
]);

export function catalog(scenario) {
  if (scenario === 'alternate') return { models: [
    { name: 'b' }, { model: 'a' }, { name: 'a' }, { name: EMBED },
  ] };
  const ids = scenario === 'empty' ? [] : [CHAT + '-plus', EMBED, CHAT, CHAT, 'tx-audio'];
  return { object: 'list', data: ids.map(id =>
    ({ id, object: 'model', created: NOW, owned_by: 'fixture' })) };
}

export function embeddings(scenario, count) {
  const data = Array.from({ length: count }, (_, index) => ({
    object: 'embedding', index, embedding: [index + 1, 0.25, -0.125],
  }));
  if (scenario === 'embedding-reversed') data.reverse();
  if (scenario === 'embedding-missing') data.pop();
  if (scenario === 'embedding-mixed') data.at(-1).embedding.pop();
  return { object: 'list', model: EMBED, data,
    usage: { prompt_tokens: count * 3, total_tokens: count * 3 } };
}

function* toolDeltas(noIndex) {
  const first = n => ({
    ...(noIndex ? {} : { index: n }), id: tools[n].id, type: 'function',
    function: { name: tools[n].function.name, arguments: tools[n].function.arguments.slice(0, 10) },
  });
  const tail = n => ({
    ...(noIndex ? {} : { index: n }),
    function: { arguments: tools[n].function.arguments.slice(10) },
  });
  // Explicit indices may be interleaved. Indexless continuations need an active slot.
  if (noIndex) {
    for (const n of [0, 1]) { yield first(n); yield tail(n); }
  } else {
    yield first(0); yield first(1); yield tail(1); yield tail(0);
  }
}

export function chat(scenario, stream, model) {
  const hasCalls = terminal.has(scenario);
  const finish = hasCalls ? 'tool_calls' : 'stop';
  const base = { id: 'chatcmpl_fixture', created: NOW, model };
  const message = hasCalls ? { role: 'assistant', content: null, tool_calls: tools } :
    { role: 'assistant', content: text.join(''), reasoning_content: reasoning };
  if (!stream || scenario === 'json-fallback') {
    return { ...base, object: 'chat.completion', choices: [
      { index: 0, message, finish_reason: finish },
    ], usage };
  }
  const chunk = { ...base, object: 'chat.completion.chunk' };
  const delta = (changes, reason = null) =>
    ({ ...chunk, choices: [{ index: 0, delta: changes, finish_reason: reason }] });
  const events = [delta({ role: 'assistant' })];
  if (hasCalls) {
    for (const d of toolDeltas(scenario === 'tool-no-index')) events.push(delta({ tool_calls: [d] }));
  } else if (scenario === 'think') {
    for (const part of ['<th', 'ink>', reasoning, '</thi', 'nk>', ...text]) {
      events.push(delta({ content: part }));
    }
  } else {
    events.push(delta({ reasoning_content: '合成' }), delta({ reasoning: '测试' }));
    for (const content of text) events.push(delta({ content }));
  }
  if (scenario === 'incomplete') return events;
  if (scenario === 'failed') return [...events, { error: { type: 'fixture_error', message: MARKER } }];
  events.push(delta({}, finish), { ...chunk, choices: [], usage }, '[DONE]');
  return events;
}

export function responses(scenario, stream, model) {
  const hasCalls = terminal.has(scenario);
  const msg = { id: 'msg_fixture', type: 'message', status: 'completed', role: 'assistant',
    content: [{ type: 'output_text', text: text.join(''), annotations: [] }] };
  const reason = { id: 'rs_fixture', type: 'reasoning',
    summary: [{ type: 'summary_text', text: reasoning }] };
  const output = hasCalls ? tools.map((tool, i) => ({
    id: 'fc_fixture_' + i, type: 'function_call', status: 'completed', call_id: tool.id,
    ...tool.function,
  })) : [reason, msg];
  const base = { id: 'resp_fixture', object: 'response', model, created_at: NOW };
  const response = { ...base, status: 'completed', output, usage: resultUsage, error: null };
  if (!stream) return response;
  const events = [];
  const emit = (type, fields) => events.push({ type, sequence_number: events.length, ...fields });
  emit('response.created', { response: { ...base, status: 'in_progress', output: [] } });
  for (const [output_index, item] of output.entries()) {
    const item_id = item.id;
    const start = { ...item, status: 'in_progress' };
    if (hasCalls) start.arguments = '';
    else if (item.type === 'reasoning') start.summary = [];
    else start.content = [];
    emit('response.output_item.added', { output_index, item: start });
    if (hasCalls) {
      for (const delta of [item.arguments.slice(0, 10), item.arguments.slice(10)]) {
        emit('response.function_call_arguments.delta', { output_index, item_id, delta });
      }
      emit('response.function_call_arguments.done', { output_index, item_id, arguments: item.arguments });
    } else if (item.type === 'reasoning') {
      emit('response.reasoning_summary_text.delta',
        { output_index, item_id, summary_index: 0, delta: reasoning });
    } else {
      for (const delta of text) {
        emit('response.output_text.delta', { output_index, item_id, content_index: 0, delta });
      }
      emit('response.output_text.done', { output_index, item_id, content_index: 0, text: text.join('') });
    }
    emit('response.output_item.done', { output_index, item });
  }
  if (scenario === 'failed') {
    emit('response.failed', { response: { ...base, status: 'failed', error: { message: MARKER } } });
  } else if (scenario !== 'incomplete') emit('response.completed', { response });
  return events;
}
