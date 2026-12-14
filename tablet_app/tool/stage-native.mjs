import { cpSync, mkdirSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const project = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const bridge = resolve(project, '..', 'rust', 'android-bridge');
const target = 'aarch64-linux-android';
const linker = process.env.CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER;
if (!linker) throw new Error('Set CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER to the NDK aarch64-linux-android29-clang.');
const out = resolve(project, '.dart_tool/tianxuan-native');
const result = spawnSync('cargo', ['build', '--locked', '--offline', '--release',
  '--target', target, '--target-dir', out], {cwd: bridge, stdio: 'inherit'});
if (result.error) throw result.error;
if (result.status !== 0) process.exit(result.status ?? 1);
const libs = resolve(project, 'android/app/src/main/jniLibs/arm64-v8a');
mkdirSync(libs, {recursive:true});
cpSync(resolve(out, target, 'release/libtianxuan_android_bridge.so'),
  resolve(libs, 'libtianxuan_android_bridge.so'));
