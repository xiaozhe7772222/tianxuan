import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { extname } from 'node:path';
import { pathToFileURL } from 'node:url';
export function scanTree(input) {
  const seen = new Set();
  return input.split('\0').filter(Boolean).map(record => {
    const tab = record.indexOf('\t');
    const [mode, kind, oid] = record.slice(0, tab).split(' ');
    const path = record.slice(tab + 1);
    if (tab < 1 || !/^\d{6}$/.test(mode) || !['blob','commit'].includes(kind) ||
        !/^(?:[a-f\d]{40}|[a-f\d]{64})$/.test(oid) || !path || seen.has(path)) {
      throw new Error('Invalid or duplicate path in tracked tree');
    }
    seen.add(path);
    return {path, oid, mode, kind, extension:extname(path).toLowerCase() || '(none)',
      systemHint:path.includes('/') ? path.split('/')[0] : '(root)',
      mapping:'unreviewed', implementation:'unstarted', verification:'not-run'};
  });
}
export function buildInventory(repo, ref) {
  function git(args) { return execFileSync('git', ['-C',repo,...args], {
    encoding:'utf8', maxBuffer:32*1024*1024, env:{...process.env, GIT_NO_LAZY_FETCH:'1'}
  }); }
  const baselineCommit=git(['rev-parse','--verify',ref+'^{commit}']).trim();
  const gitTree=git(['rev-parse',baselineCommit+'^{tree}']).trim();
  const files=scanTree(git(['ls-tree','-r','-z',baselineCommit]));
  const extensions={};
  for(const {extension} of files) extensions[extension]=(extensions[extension]??0)+1;
  return {schema:1,baselineCommit,gitTree,fileCount:files.length,extensions,
    parityClaim:false,scope:'Tracked paths only. Behavior, fields, contracts and tests still need verified mappings.',files};
}
if (process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) {
  const [repo,ref,out]=process.argv.slice(2);
  if(!repo||!ref||!out) throw new Error('usage: node inventory.mjs REPO REF OUTPUT.json');
  const {files,...summary}=buildInventory(repo,ref);
  writeFileSync(out,JSON.stringify({...summary,files},null,2)+'\n');
  console.log(JSON.stringify(summary,null,2));
}
