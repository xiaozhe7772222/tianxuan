#!/usr/bin/env node
// Check only the pinned test inputs. No staging, subprocess, device or network.
import { createHash } from 'node:crypto';
import { lstatSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const REVISION = '5edcdc0e342a4a1d804b4ac64fcf599199ae45df';
const files = {
  'flutter/tianxuan_flutter_ui/lib/src/destinations.dart': '3ea5be544d3161975f60044cfe190aad82769382',
  'flutter/tianxuan_flutter_ui/lib/src/draft_comparison.dart': 'f6a27612e0c2f7d5244fee2f493171336d9de049',
  'flutter/tianxuan_flutter_ui/lib/src/draft_panel.dart': 'e86246fe44c0eb9107eded947a3651826c61d990',
  'flutter/tianxuan_flutter_ui/lib/src/editor_viewport.dart': '8fe4395bc9cb429532d5a6b99323fe8e3bc8eb22',
  'flutter/tianxuan_flutter_ui/lib/src/ide_shell.dart': '651c347fca303a5f7f5cf8a9a45240de682d4ecb',
  'flutter/tianxuan_flutter_ui/lib/src/quick_open.dart': '2c6f7cc982f5953aad477ea2ff1cf27c678aca8b',
  'flutter/tianxuan_flutter_ui/lib/src/runtime_capabilities.dart': 'e252dafd7e9437bd69ac2a300a635ec798b92763',
  'flutter/tianxuan_flutter_ui/lib/src/runtime_status.dart': '2c6f92f6f65ddff47bbc702da0bdaaf5b07e332e',
  'flutter/tianxuan_flutter_ui/lib/src/workspace.dart': '7bf7f3cb41f871c90d554a1fb81df6d9a08680c0',
  'flutter/tianxuan_flutter_ui/lib/src/workspace_views.dart': 'ac6fa160204ad2e37ca1d79b54c231addd5766e6',
  'flutter/tianxuan_flutter_ui/lib/tianxuan_flutter_ui.dart': 'b9f68672c788b847c0cc12bf29821b4db2fc7393',
  'flutter/tianxuan_flutter_ui/pubspec.yaml': 'f4f070b12819ab79c457d133d0c80ec5ce8a9005',
  'tablet_app/analysis_options.yaml': 'ae2e3eaac1e1c4b05b5be0a9efc77dc49481848b',
  'tablet_app/lib/fixture_workspace.dart': '7aec20a5af5abba722f315b54a62bb733cf18044',
  'tablet_app/lib/main.dart': '5eb09191e0c8e4f7be58bcce76f3e98ff0404e8c',
  'tablet_app/lib/task_bridge.dart': '17ff45ebfab0954b17cb44b6894ae8b1e7417dc6',
  'tablet_app/pubspec.lock': '93e24f86a00d71b90b8be31bb068c48d54d55903',
  'tablet_app/pubspec.yaml': '2d3eae9c99bf9da3bf909d201643fb221746240e',
  'tablet_app/test/fixture_workspace_regression_test.dart': '99687ce9501a16c367b2bdcb991c5932e5b00e66',
  'tablet_app/test/widget_test.dart': '82404e27edb18109936bdbd75dc11e2d9ef98dbf',
};

function check(root, path, expected) {
  let data;
  try {
    if (!lstatSync(root).isDirectory()) throw new Error();
    const parts = path.split('/');
    let target = root;
    for (const part of parts.slice(0, -1)) {
      target = join(target, part);
      if (!lstatSync(target).isDirectory()) throw new Error();
    }
    target = join(target, parts.at(-1));
    const entry = lstatSync(target);
    if (!entry.isFile() || entry.size > 512 * 1024) throw new Error();
    data = readFileSync(target);
  } catch {
    throw new Error('missing or invalid local input: ' + path);
  }
  const actual = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  if (actual !== expected) throw new Error('expected 0.1.3 input: ' + path);
}

try {
  if (process.argv.length !== 3) throw new Error('usage: node verify_inputs.mjs <isolated-preview-root>');
  for (const [path, blob] of Object.entries(files)) check(process.argv[2], path, blob);
  console.log(JSON.stringify({ revision: REVISION, checked: Object.keys(files).length, executedApp: false }));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
