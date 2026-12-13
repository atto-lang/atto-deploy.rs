import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {verify_donors} from '../src/donor-lock.mjs';
import {explain_request} from '../src/explain-request.mjs';

async function main(args){
 if(args.length===1&&args[0]==='--help'){
  console.log('Experimental: node tools/atto-deploy.mjs plan --explain < request.json');
  return 0;
 }
 if(args.length!==2||args[0]!=='plan'||args[1]!=='--explain')throw Error('only plan --explain is supported');
 const chunks=[];let length=0;
 for await(const chunk of process.stdin){
  length+=chunk.length;if(length>1048576)throw Error('request exceeds 1 MiB');
  chunks.push(chunk);
 }
 const input=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(Buffer.concat(chunks)));
 const root=fileURLToPath(new URL('../../',import.meta.url));
 const lock=JSON.parse(readFileSync(new URL('../donors.lock.json',import.meta.url),'utf8'));
 verify_donors(root,lock);
 // Do not load any donor before the local checkout preflight.
 const {preview_application_rollout:fixed}=await import('../src/global-preview.mjs');
 const {preview_topology_rollout:topology}=await import('../src/topology-preview.mjs');
 const result=explain_request(input,{fixed,topology});
 console.log(JSON.stringify(result.report));
 return result.exit_code;
}
try{process.exitCode=await main(process.argv.slice(2))}
catch{console.error('E_DEPLOY_PREVIEW: invalid request, unavailable pinned dependencies, or planner rejection');process.exitCode=2}
