import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {lstatSync,readFileSync,realpathSync} from 'node:fs';
import {join,resolve} from 'node:path';

export const REQUIRED=Object.freeze({
 'atto-lang/atto-arch':Object.freeze(['src/architecture.mjs','src/ir.mjs']),
 'atto-lang/atto-fleet':Object.freeze(['src/application-explain.mjs','src/application-plan.mjs','src/cohort-plan.mjs','src/plan-rollout.mjs','src/rollout.mjs','src/sequence.mjs','src/topology-plan.mjs']),
 'atto-lang/atto-protocol-registry':Object.freeze(['src/compatibility.mjs'])
});
const sha=x=>typeof x==='string'&&/^[a-f0-9]{40}$(?![\s\S])/.test(x);
const record=(x,keys)=>x&&typeof x==='object'&&!Array.isArray(x)&&Object.keys(x).length===keys.length&&keys.every(k=>Object.hasOwn(x,k));
const git=(dir,args)=>execFileSync('git',['-C',dir,...args],{encoding:'utf8',timeout:10000,stdio:['ignore','pipe','pipe']}).trimEnd();
export function verify_donors(workspace,lock) {
 if(!record(lock,['version','donors'])||lock.version!==1||!Array.isArray(lock.donors)||lock.donors.length!==Object.keys(REQUIRED).length)throw Error('invalid donor lock');
 const root=realpathSync(resolve(workspace)),seen=new Set(),receipt=[];
 for(const donor of lock.donors){
  if(!record(donor,['repository','commit','files'])||!Object.hasOwn(REQUIRED,donor.repository)||seen.has(donor.repository)||!sha(donor.commit)||!Array.isArray(donor.files))throw Error('invalid donor record');
  seen.add(donor.repository);
  const expected=REQUIRED[donor.repository];
  if(donor.files.length!==expected.length)throw Error('incomplete donor file closure');
  const dir=join(root,donor.repository.split('/')[1]);
  if(realpathSync(dir)!==dir||git(dir,['rev-parse','--show-toplevel'])!==dir||git(dir,['rev-parse','HEAD'])!==donor.commit)throw Error('donor checkout mismatch: '+donor.repository);
  const paths=new Set();
  for(const f of donor.files){
   if(!record(f,['path','blob'])||!expected.includes(f.path)||paths.has(f.path)||!sha(f.blob))throw Error('invalid donor file');
   paths.add(f.path);
   const path=join(dir,f.path);
   if(realpathSync(path)!==path||!lstatSync(path).isFile())throw Error('donor file is not regular');
   const tree=git(dir,['ls-tree','HEAD','--',f.path]);
   if(tree!=='100644 blob '+f.blob+'\t'+f.path)throw Error('donor tree blob mismatch: '+f.path);
   const bytes=readFileSync(path);
   const actual=createHash('sha1').update('blob '+bytes.length+'\0').update(bytes).digest('hex');
   if(actual!==f.blob)throw Error('donor working file mismatch: '+f.path);
   receipt.push({repository:donor.repository,commit:donor.commit,path:f.path,blob:f.blob});
  }
 }
 return receipt.sort((a,b)=>a.repository<b.repository?-1:a.repository>b.repository?1:a.path<b.path?-1:a.path>b.path?1:0);
}
