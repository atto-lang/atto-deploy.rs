import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {mkdtempSync,mkdirSync,copyFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,dirname} from 'node:path';
// Copy only the three verified local entry modules. No donor checkout is supplied.
const root=mkdtempSync(join(tmpdir(),'atto-explain-smoke-'));
try{
 for(const path of ['tools/atto-deploy.mjs','src/explain-request.mjs','src/donor-lock.mjs']){
  const target=join(root,'atto-deploy',path);mkdirSync(dirname(target),{recursive:true});
  copyFileSync(fileURLToPath(new URL('../'+path,import.meta.url)),target);
 }
 const cli=join(root,'atto-deploy','tools','atto-deploy.mjs');
 for(const [args,input,code] of [
  [['--help'],'',0],[['apply'],'',2],[['plan','--explain'],'{',2],
  [['plan','--explain'],Buffer.from([255]),2],
  [['plan','--explain'],' '.repeat(1048577),2],
  [['plan','--explain'],'{}',2]
 ]){
  const r=spawnSync(process.execPath,[cli,...args],{input,encoding:'utf8',timeout:10000});
  assert.equal(r.status,code);
  if(code===2){assert.equal(r.stdout,'');assert.match(r.stderr,/E_DEPLOY_PREVIEW/)}
 }
 console.log('CLI process smoke cases: 6');
}finally{rmSync(root,{recursive:true,force:true})}
