import test from 'node:test';
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';

const load = file => JSON.parse(readFileSync(new URL(file, import.meta.url), 'utf8'));
const { dataStore, commit } = load('baseline.json');
const spec = load('preference-rules.json');
const keys = spec.keys;
const entries = Object.entries(keys);

test('accessor rule coverage: all 89 literal and 13 dynamic keys; storage types and source ranges', () => {
  assert.equal(commit, spec.commit);
  assert.deepEqual(Object.keys(keys).sort(), Object.keys(dataStore.keys).sort());
  const files = { 'SettingsDataStore.kt': 1025, 'SessionsPanePreferences.kt': 46, 'ChatRoundCollapsePreferences.kt': 28 };
  for (const [name, key] of entries) {
    assert.equal(key.type, dataStore.keys[name].type, name);
    assert.ok(key.read && key.write && key.storage && key.facades.length && Object.hasOwn(key, 'defaultRead'), name);
    const [source, lines] = key.source.split(':');
    assert.ok(Object.hasOwn(files, source));
    for (const part of lines.split(',')) {
      const [a, b = a] = part.split('-').map(Number);
      assert.ok(a >= 1 && a <= b && b <= files[source], name);
    }
    if (key.type === 'boolean') assert.equal(typeof key.defaultRead, 'boolean');
    if (key.type === 'int') assert.ok(Number.isInteger(key.defaultRead));
    if (key.type === 'float') assert.ok(Number.isFinite(key.defaultRead));
    if (key.type === 'stringSet') assert.ok(Array.isArray(key.defaultRead));
    if (key.range) assert.ok(key.range[0] <= key.defaultRead && key.defaultRead <= key.range[1]);
  }
  assert.equal(entries.filter(([name]) => name.includes('$')).length, 13);
});

test('sensitive storage families and clear semantics are distinct', () => {
  assert.equal(entries.filter(([, k]) => k.storage !== 'plain').length, 8);
  assert.equal(entries.filter(([, k]) => k.storage === 'enc:v1:').length, 4);
  assert.equal(keys.agent_server_token.write, 'removeBlankElseProtectUntrimmed');
  assert.equal(keys['tool_' + '$' + '{distroId}_' + '$' + '{toolId}_access_token'].write, 'removeNullElseProtect');
  assert.equal(keys['model_api_key_$secretRef'].storage, 'encryptedJsonListOrLegacyEncryptedScalar');
  assert.equal(keys.workshop_keystores_ciphertext.write, 'ifPriorDecryptFailsRefuseElseRemoveEmptyOrEncryptList');
  assert.equal(keys.workshop_keystores_ciphertext.excludeFromReset, true);
  assert.equal(entries.filter(([, k]) => k.resetGroup === 'workshopEnvironment').length, 11);
  assert.equal(entries.filter(([, k]) => k.resetGroup === 'workshopScripts').length, 2);
});

test('accessor defaults preserve distinctions between unset, blank, selected and effective', () => {
  assert.equal(keys.preferred_execution_mode.fallbackKey, 'execution_mode');
  assert.equal(keys.execution_mode.defaultRead, 'PROOT');
  assert.equal(keys.theme_style.aliases.chengming, 'liquid_glass');
  assert.equal(keys.theme_style.aliases.xuantong, 'material_you');
  assert.equal(keys.custom_system_prompt.write, 'replace');
  assert.equal(keys.app_launch_count.defaultRead, 1);
  assert.equal(keys.app_launch_count.write, 'incrementAbsentFromZero');
  assert.equal(keys.agent_enabled_plugin_ids.defaultRead.length, 3);
  assert.equal(keys.agent_enabled_plugin_ids.read, 'missingUsesEnabledPresetsStoredEmptyIsExplicit');
  assert.equal(keys.agent_server_allow_remote.defaultRead, false);
  assert.equal(keys.agent_server_allow_write_tools.defaultRead, false);
  assert.equal(keys.browser_allow_eval_js.defaultRead, false);
  assert.equal(keys.browser_co_browsing_enabled.defaultRead, true);
  assert.equal(keys.mount_shared_storage_enabled.defaultRead, false);
});

test('distinguish a read clamp, a setter clamp and rejected input', () => {
  const ranged = entries.filter(([, k]) => k.range);
  assert.equal(ranged.length, 13);
  for (const [name, key] of ranged) {
    if (name.startsWith('ssh_') || name.startsWith('ftp_')) {
      assert.equal(key.read, 'clamp');
      assert.equal(key.write, 'rejectOutsideRange');
      assert.deepEqual(key.range, [1024, 65535]);
    } else {
      assert.equal(key.write, 'clamp');
      assert.equal(key.read, ['app_font_scale','agent_base_command_timeout_seconds'].includes(name) ? 'clamp' : 'storedOrDefault');
    }
  }
  assert.equal(keys.chat_sessions_pane_width_dp.write, 'replaceRawWidthUiClampsOnly');
});
