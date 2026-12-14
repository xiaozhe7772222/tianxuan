// Offline, static source checkpoint only. No Android calls, network, code loading,
// shell execution, or fixture documents. See README.zh-CN.md for pinned origins.
import { createHash } from 'node:crypto';
import { lstatSync, readFileSync, realpathSync } from 'node:fs';
import { resolve } from 'node:path';

const roots = { P: 'pr8', D: 'preview', F: 'flutter', A: 'aosp' };
const expected = '51228257c9facd840e835e40eca3f1245c26b9ef69cb60b4c5f3c78e3c3c7b16';

// ID, Git blob, path relative to the corresponding source root, 1-based inclusive ranges.
const rows = `P01 dbff8938975ebf2f0d8403e7f0d5b879fcddbccf ops/android_picker_channel_review/AndroidSelectionPlugin.java 34-99,101-177,180-243
P02 a9069cdf3a898591caa854d76a48926dd8cf8f7a ops/android_picker_channel_review/SelectionChannel.java 19-28,77-90,104-117,123-178,193-209,297-320
P03 20cc97dca045d00171ee013932eba27780f67593 tablet_app/lib/src/selected_text_gate.dart 3-16,23-42,44-105,107-166
P04 7142839eb3f52a526f0bc957267a186cf602f6eb tablet_app/lib/preview_text_action.dart 18-31,55-77,192-218,229-277,290-301
P05 68ac1e6a446d10a14ab495e288d891bb797ccea1 tablet_app/lib/src/selected_text_channel.dart 124-144,154-205,262-301
D01 409f98d8a4223a9faab735b9cde64ecd0707fab1 tablet_app/android/app/build.gradle.kts 7-12,19-39
D02 271d253bb952b3fe495657638011146afbce0e06 tablet_app/android/app/src/main/AndroidManifest.xml 1-33,40-46
D03 228e3669fbfbcccedde0a329917331cb272b27de tablet_app/lib/main.dart 1-35,50-91,94-141
F01 e384a1c0663fa59f13a04816a65e900c15b49081 embedding/android/FlutterActivity.java 917-929,991-995
F02 4f380c00f7a8915a426176b1ba35ff4772d46812 embedding/android/FlutterActivityAndFragmentDelegate.java 205-212,575-581,748-789,963-986
F03 659aa4631caeb3ca5a2394fdb0d47f0f274729f7 embedding/engine/FlutterEngineConnectionRegistry.java 129-162,209-237,273-277,317-400,421-434,755-780
F04 782fd501fc5dc76de6f0791151101f3aa957687a embedding/engine/systemchannels/LifecycleChannel.java 39-45,54-115,123-137
F05 bb4f622e395d324d9ec9910785091c5f971e9871 embedding/engine/FlutterEngine.java 419-435
F06 1dbb84a4fe19e8526549a6944164278d7abe0f79 plugin/text/ProcessTextPlugin.java 92-111,142-154,181-195
F07 6d5eacfe4c5cb22e3ddc93622cac5bad0b8b8713 embedding/engine/dart/DartMessenger.java 192-231
F08 e8552a78070f0363d9e2ccc006ffd19ba3ad2eb3 plugin/common/BinaryMessenger.java 110-141
F09 977b995ecf63af5859c6e79614dafdd382ad29c8 plugin/common/PluginRegistry.java 36-47
F10 359d38bb70bfe025a3efc0a91417efa03b84f19f Log.java 10-16,24-44
A01 7dcebdb65b6dc35a219b451d660fe0e9d66db6be core/java/android/app/Activity.java 4579-4595,7205-7227,7284-7307,7330-7359,7424-7454,7492-7511,7700-7755,9723-9752
A02 7e6a9ac9ff8e45f093065170e12c0fefcc8c08cf core/java/android/app/ComponentCaller.java 52-86,88-124,126-160
A03 4c2db7d366ebb8c56eac078779136875987344b9 core/java/android/app/ContextImpl.java 2666-2686
A04 f0bd86d90e1b38318e47060cb1ec14f8978dd01a core/java/android/content/Context.java 7691-7744
A05 5a9142dea8c2e357bd6e2383da4df697ee9b508a core/java/android/content/pm/PackageManager.java 1353-1359,7530-7550,7997-8026,8597-8615,11510-11534
A06 bd5c72a6e6225307ce096fba3a67b28dd9ed062d services/core/java/com/android/server/wm/ActivityRecord.java 1849-1865,3524-3571,4058-4080,4927-4943,4963-4999,5341-5346
A07 c3a27109b9df5c33fe60deb13596c28962db8be6 services/core/java/com/android/server/wm/ActivityClientController.java 768-824,830-892
A08 a333a4d4616271e9912ef5eed260c2ef89f4c4bf services/core/java/com/android/server/wm/ActivityCallerState.java 85-98,104-180
A09 895781c5d2b69e24835d66eb01e776ff7d95d4e9 services/core/java/com/android/server/uri/UriGrantsManagerService.java 955-1015,1553-1585,1596-1627,1814-1825
A10 88d4f3287f3e9936a4ff3c8931313651298d5d1c services/core/java/com/android/server/uri/UriPermission.java 103-105,121-154,266-304`.split('\n');

function check(mode) {
  const listing = mode === '--list';
  if (process.argv.length !== 3 || (!listing && mode !== '--verify')) {
    throw new Error('Usage: node verify-source.mjs --list | --verify');
  }
  const seen = new Set();
  const digest = createHash('sha256');
  let spans = 0;
  for (const row of rows) {
    const [id, oid, file, ranges] = row.split(' ');
    const path = roots[id[0]] + '/' + file;
    if (seen.has(id) || seen.has(path)) throw new Error('Duplicate: ' + id);
    seen.add(id);
    seen.add(path);
    if (listing) {
      console.log([id, oid, path, ranges].join('\t'));
      continue;
    }
    const target = resolve(path);
    let bytes;
    try {
      // Only the named files in a static staging tree of public sources.
      const stat = lstatSync(target);
      if (!stat.isFile() || stat.size > 1048576 || realpathSync(target) !== target) {
        throw new Error();
      }
      bytes = readFileSync(target);
    } catch {
      throw new Error(id + ': missing or invalid staged source');
    }
    const hash = createHash('sha1').update('blob ' + bytes.length + '\0')
      .update(bytes).digest('hex');
    if (hash !== oid) throw new Error(id + ': Git blob mismatch');
    const lines = bytes.toString('utf8').split('\n');
    if (lines.at(-1) === '') lines.pop();
    digest.update(row + '\n');
    let previous = 0;
    for (const range of ranges.split(',')) {
      const [first, last] = range.split('-').map(Number);
      if (!(first > previous && last >= first && last <= lines.length)) {
        throw new Error(id + ': invalid line range');
      }
      digest.update(lines.slice(first - 1, last).join('\n') + '\n');
      previous = last;
      spans++;
    }
  }
  if (listing) return;
  const value = digest.digest('hex');
  if (rows.length !== 28 || spans !== 87 || value !== expected) {
    throw new Error('Source range digest mismatch');
  }
  console.log('Verified 28 public source blobs, 87 line ranges, SHA-256 ' + value);
}

try {
  check(process.argv[2]);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
