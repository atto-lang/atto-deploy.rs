import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync,readFileSync,unlinkSync,symlinkSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,dirname} from 'node:path';
import {verify_donors,REQUIRED} from '../src/donor-lock.mjs';
const root=mkdtempSync(join(tmpdir(),'atto-donor-test-'));
const git=(dir,...args)=>execFileSync('git',['-C',dir,...args],{encoding:'utf8',stdio:['ignore','pipe','pipe']}).trimEnd();
try{
 const donors=[];
 for(const [repository,paths] of Object.entries(REQUIRED)){
  const dir=join(root,repository.split('/')[1]);mkdirSync(dir);
  git(dir,'init','-q','--object-format=sha1');
  const files=paths.map(path=>{
   const full=join(dir,path);mkdirSync(dirname(full),{recursive:true});
   writeFileSync(full,'// '+repository+' '+path+'\n');
   git(dir,'add','--',path);
   return {path,blob:git(dir,'hash-object',path)};
  });
  git(dir,'-c','user.name=Fixture','-c','user.email=fixture@example.invalid','-c','commit.gpgsign=false','commit','-qm','fixture');
  donors.push({repository,commit:git(dir,'rev-parse','HEAD'),files});
 }
 const lock={version:1,donors};
 const good=verify_donors(root,lock);
 assert.equal(good.length,10);
 assert.deepEqual(verify_donors(root,{version:1,donors:[...donors].reverse()}),good);
 for(const bad of [{...lock,version:2},{...lock,donors:donors.slice(1)},{...lock,donors:[donors[0],donors[0],donors[2]]},{...lock,donors:[{...donors[0],commit:'0'.repeat(40)},...donors.slice(1)]},{...lock,donors:[{...donors[0],files:donors[0].files.slice(1)},...donors.slice(1)]},{...lock,donors:[{...donors[0],files:[donors[0].files[0],donors[0].files[0]]},...donors.slice(1)]},{...lock,donors:[{...donors[0],files:[{...donors[0].files[0],path:'../outside'},donors[0].files[1]]},...donors.slice(1)]},{...lock,donors:[{...donors[0],files:[{...donors[0].files[0],blob:'0'.repeat(40)},donors[0].files[1]]},...donors.slice(1)]}])assert.throws(()=>verify_donors(root,bad));
 const path=join(root,'atto-arch',donors[0].files[0].path),bytes=readFileSync(path);
 writeFileSync(path,'modified');assert.throws(()=>verify_donors(root,lock));
 unlinkSync(path);assert.throws(()=>verify_donors(root,lock));
 const target=join(root,'other');writeFileSync(target,bytes);
 symlinkSync(target,path);assert.throws(()=>verify_donors(root,lock));
 unlinkSync(path);writeFileSync(path,bytes);assert.deepEqual(verify_donors(root,lock),good);
 console.log('Donor lock controls passed: 14');
}finally{rmSync(root,{recursive:true,force:true})}
