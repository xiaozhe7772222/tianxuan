// Run with: node acceptance.mjs /path/to/v0.46.0
// Only hash-verified SQL, fixed synthetic labels and private in-memory SQLite are used.
import { strict as assert } from 'node:assert';
import test from 'node:test';
import { readFileSync } from 'node:fs';
if (process.argv.length !== 3) throw Error('Usage: node acceptance.mjs /path/to/v0.46.0');
const { open, migrate } = await import('./probe.mjs');
const baseline = JSON.parse(readFileSync(new URL('baseline.json', import.meta.url), 'utf8'));

function fixture(t, version) {
  const db = open(version);
  t.after(() => db.close());
  return db;
}
function insert(db, table, data) {
  // Supply even the non-null columns whose defaults differ across database histories.
  const cols = db.prepare('PRAGMA table_info(' + table + ')').all();
  for (const name of Object.keys(data)) assert.ok(cols.some(c => c.name === name), name);
  const needed = cols.filter(c => c.notnull || Object.hasOwn(data,c.name));
  const values = needed.map(c => Object.hasOwn(data,c.name) ? data[c.name] : c.type === 'TEXT' ? '' : 0);
  const sql = 'INSERT INTO ' + table + ' (' + needed.map(c => '"' + c.name + '"') +
    ') VALUES (' + needed.map(() => '?') + ')';
  db.prepare(sql).run(...values);
}

test('30→57: preserve unbounded legacy expiry as an exact signed 64-bit value', t => {
  const db = fixture(t,30);
  insert(db,'agent_approval_requests',{ id:'a', status:'pending', createdAt:9007199254740993n });
  migrate(db,30);
  const stmt = db.prepare('SELECT createdAt, expiresAt, operationId, argsHash FROM agent_approval_requests');
  stmt.setReadBigInts(true);
  assert.deepEqual({...stmt.get()}, { createdAt:9007199254740993n, expiresAt:9223372036854775807n, operationId:null, argsHash:'' });
});

for (const isBuiltin of [0,1]) test('35→57: only the matching built-in preset is disabled; builtin=' + isBuiltin, t => {
  const db = fixture(t,35);
  insert(db,'mcp_servers',{ id:'mcp_codegraph', isBuiltin, isEnabled:1 });
  insert(db,'mcp_servers',{ id:'other', isBuiltin, isEnabled:1 });
  migrate(db,35);
  assert.deepEqual(db.prepare('SELECT isEnabled FROM mcp_servers ORDER BY id').all().map(r => r.isEnabled),[1-isBuiltin,1]);
});

test('37→57: non-global memory remains quarantined and subjectKey is backfilled', t => {
  const db = fixture(t,37);
  for (const scope of ['global','project','session']) insert(db,'agent_memories',{ id:scope, scope, key:'  中文🌌\n', value:'fixture' });
  migrate(db,37);
  const got = db.prepare('SELECT * FROM agent_memories ORDER BY id').all();
  assert.equal(got.length,3);
  for (const row of got) {
    assert.equal(row.ownerId,row.scope === 'global' ? '' : 'legacy-unscoped');
    assert.equal(row.key,row.subjectKey);
    assert.equal(row.subjectKey,'  中文🌌\n');
    assert.equal(row.revision,1);
    assert.equal(row.pinned,0);
    assert.equal(row.expiresAt,null);
    assert.equal(row.volatility,'reference');
  }
});

test('40→57: preserve recovery intent and distinguish legacy task states', t => {
  const db = fixture(t,40);
  const mapping = { IDLE:'SUSPENDED', SUSPENDED:'SUSPENDED', ERROR:'FAILED', RUNNING:'RUNNING', COMPLETED:'COMPLETED' };
  for (const id of Object.keys(mapping)) insert(db,'agent_tasks',{ id, status:id, progress:0.75 });
  migrate(db,40);
  const states = db.prepare('SELECT * FROM agent_tasks').all();
  assert.equal(states.length,Object.keys(mapping).length);
  for (const row of states) {
    assert.equal(row.status,mapping[row.id]);
    assert.equal(row.progress,0.75);
    assert.equal(row.sessionId,'');
    assert.equal(row.maxAttempts,2);
    assert.equal(row.autoResume,1);
    assert.equal(!!row.statusDetail, row.status === 'SUSPENDED');
  }
});

for (const mask of [0,1,2,3]) test('45→57: subagent model columns initially present mask=' + mask, t => {
  const db = fixture(t,45);
  const fields = ['defaultModelId','defaultModelVariant'];
  const data = { id:'a' };
  fields.forEach((col,i) => {
    if (mask & (1<<i)) data[col] = 'keep-' + i;
    else db.exec('ALTER TABLE agent_subagents DROP COLUMN ' + col);
  });
  insert(db,'agent_subagents',data);
  migrate(db,45);
  const row = db.prepare('SELECT defaultModelId,defaultModelVariant FROM agent_subagents').get();
  for (const col of fields) assert.equal(row[col],data[col] ?? null);
});

for (const mask of [0,1,2,3]) test('52→57: independent runMode column presence mask=' + mask, t => {
  const db = fixture(t,52);
  const names = ['agent_approval_settings', 'harness_sessions'];
  for (const [i, table] of names.entries()) {
    const has = mask & (1<<i);
    if (has) db.exec('ALTER TABLE ' + table + " ADD COLUMN runMode TEXT NOT NULL DEFAULT 'build'");
    insert(db,table,has ? {runMode:'plan'} : {});
  }
  migrate(db,52);
  for (const [i,table] of names.entries()) {
    assert.equal(db.prepare('SELECT runMode FROM ' + table).get().runMode,mask & (1<<i) ? 'plan' : 'build');
    const cols = db.prepare('PRAGMA table_info(' + table + ')').all().filter(c => c.name === 'runMode');
    assert.equal(cols.length,1);
    assert.equal(cols[0].dflt_value,"'build'");
  }
});

test('53→57: prompts, queued text, external workspace ownership and paired session modes remain intact', t => {
  const db = fixture(t,53);
  const prompt = "  测试🌌\r\n{{PROJECT}} 'quoted'\n\t";
  const path = '/fixture/工作区';
  const queued = JSON.stringify({ text:'继续 📚', mode:'plan' });
  insert(db,'agent_skills',{ id:'prompt', systemPrompt:prompt });
  insert(db,'harness_sessions',{ id:'s', workspace:path, approvalMode:'ask', runMode:'plan' });
  insert(db,'harness_queue_items',{ id:'q', sessionId:'s', payloadJson:queued });
  insert(db,'terminal_sessions',{ id:'t', workingDirectory:path, distributionId:'debian' });
  insert(db,'workspaces',{ name:'external', path, ownsDirectory:0 });
  migrate(db,53);
  assert.equal(db.prepare('SELECT systemPrompt FROM agent_skills').get().systemPrompt,prompt);
  assert.equal(db.prepare('SELECT payloadJson FROM harness_queue_items').get().payloadJson,queued);
  assert.deepEqual({...db.prepare('SELECT workingDirectory,distributionId FROM terminal_sessions').get()}, {workingDirectory:path,distributionId:'debian'});
  assert.deepEqual({...db.prepare('SELECT path,ownsDirectory FROM workspaces').get()}, {path,ownsDirectory:0});
  const session = db.prepare('SELECT approvalMode,runMode,parentSessionId,isSeeded,origin,delegationDepth FROM harness_sessions').get();
  assert.deepEqual({...session},{approvalMode:'ask',runMode:'plan',parentSessionId:null,isSeeded:0,origin:null,delegationDepth:null});
});

test('56→57: byte-exact opaque vectors, disabled schedules, subagent step and all 3 cascades', t => {
  const db = fixture(t,56);
  const vector = Uint8Array.from([0,255,42,7,128,0]);
  insert(db,'kb_documents',{id:'doc'});
  insert(db,'kb_chunks',{id:'part',docId:'doc',embedding:vector,text:'正文'});
  insert(db,'workflows',{id:'wf'});
  insert(db,'workflow_schedules',{id:'clock',workflowId:'wf',enabled:0,repeatType:'CRON',cronExpression:'0 7 * * 1'});
  insert(db,'workflow_execution_logs',{executionId:'run',workflowId:'wf',status:'RUNNING'});
  insert(db,'subagent_tasks',{id:'task',currentStep:3,status:'pending'});
  migrate(db,56);
  assert.deepEqual(db.prepare('SELECT embedding FROM kb_chunks').get().embedding,vector);
  assert.deepEqual({...db.prepare('SELECT enabled,cronExpression FROM workflow_schedules').get()}, {enabled:0,cronExpression:'0 7 * * 1'});
  assert.deepEqual({...db.prepare('SELECT currentStep,status FROM subagent_tasks').get()},{currentStep:3,status:'pending'});
  assert.equal(db.prepare('SELECT status FROM workflow_execution_logs').get().status,'RUNNING');
  db.exec("DELETE FROM workflows WHERE id='wf'; DELETE FROM kb_documents WHERE id='doc'");
  for (const table of ['kb_chunks','workflow_execution_logs','workflow_schedules']) {
    assert.equal(db.prepare('SELECT COUNT(*) AS n FROM ' + table).get().n,0);
  }
  assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(),[]);
});

// Throw immediately after each statement, one fresh in-memory database per boundary.
// This exercises SQL transaction rollback, NOT physical process death or cross-file atomicity.
test('all 121 migration SQL boundaries roll back schema and prior synthetic records on exceptions', () => {
  let checks = 0;
  for (const { from, statements } of baseline.room.migrations) {
    for (let cut = 1; cut <= statements; cut++) {
      const db = open(from);
      try {
        // Both guarded v45 additions must be executable in this pass.
        if (from === 45) db.exec('ALTER TABLE agent_subagents DROP COLUMN defaultModelId; ALTER TABLE agent_subagents DROP COLUMN defaultModelVariant');
        insert(db,'harness_sessions',{id:'s',title:'保留🌌'});
        if (from === 29) insert(db,'harness_messages',{ id:'m',sessionId:'s',payloadJson:'{}' });
        if (from === 45) insert(db,'agent_tasks',{ id:'keep',status:'RUNNING' });
        const snapshot = () => ({
          ddl: db.prepare('SELECT type,name,tbl_name,sql FROM sqlite_master ORDER BY type,name').all(),
          session: db.prepare('SELECT * FROM harness_sessions').all(),
          moved: from === 29 ? db.prepare('SELECT * FROM harness_messages').all() :
            from === 45 ? db.prepare('SELECT * FROM agent_tasks').all() : [],
        });
        const before = snapshot();
        let done = 0;
        const injected = new Error('synthetic interruption');
        const wrapped = {
          prepare: sql => db.prepare(sql),
          exec(sql) {
            db.exec(sql);
            if (!['BEGIN','COMMIT','ROLLBACK'].includes(sql) && ++done === cut) throw injected;
          },
        };
        assert.throws(() => migrate(wrapped,from), error => error === injected);
        assert.equal(done,cut);
        assert.deepEqual(snapshot(), before, from + ':' + cut);
        assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check,'ok');
        assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(),[]);
        checks++;
      } finally { db.close(); }
    }
  }
  assert.equal(checks,121);
});
