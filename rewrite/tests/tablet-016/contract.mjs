// Observation vocabulary only; no Android connection, input dispatch or image intake.
import {APP, STEPS as prior, STOP_GATES, ORIGINAL, FILE, ready} from '../tablet-015/contract.mjs';
export {APP, STOP_GATES, ORIGINAL, FILE, ready};
export const SCHEMA='tianxuan.tablet.preview-016.v1';
export const BUILD=Object.freeze({
  commit:'a99442fafe6ebd22ba3c7df84490cd64cc01891f',
  package:APP, versionName:'0.1.6', versionCode:7,
  apkSha256:'5499c69268a147d1e357f483eafa890fc7fc911a9b044c6732c4045f7f259aa2',
  signerSha256:'82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250',
  apkBytes:17975050,
  inputCheckSha256:'bdf291ea9d22d90ac39a4713c3863632e6c63bbb777c53e0a157056a55a5805f',
  sourceSha256:'919aae4ca262e47a3f9cdc775fe8cbed650c53f7a080342d1d8310ab4129e472',
  receiptsSha256:'9660fbe2051c0256bde81993ac9384d81533975d69812ae48abec3ab18b6f5c1',
});
export const IDENTITY=Object.fromEntries(Object.keys(prior[0].observation).map(k=>[k,BUILD[k]]));
export const VISUAL=['beforeFind','afterFind'];
// Qualitative judgments only. Anti-aliasing and selection overlays are not exact pixel probes.
export const COLORS={fn:'bold-red',main:'purple',TianXuan:'dark-blue',println:'base'};
export function view(method) {
  return {file:FILE, region:'isolated-seed-glyphs-only',method,colors:method==='ui-automator'?null:COLORS};
}
const visual=step=>({step,operation:null,observation:view('fixture'),footer:null});
export const STEPS=[
  {...prior[0],observation:IDENTITY},
  {...prior[1],observation:{...prior[1].observation,activity:'io.flutter.embedding.android.FlutterActivity'}},
  ...prior.slice(2,5), visual('beforeFind'),
  ...prior.slice(5,13), visual('afterFind'),
  {step:'options',operation:{kind:'tap',control:'编辑器选项'},
   observation:{statusLabel:'语法着色：明亮',actionable:false},footer:null},
];
