import {readFileSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {verify_donors} from '../src/donor-lock.mjs';
const root=fileURLToPath(new URL('../../',import.meta.url));
const lock=JSON.parse(readFileSync(new URL('../donors.lock.json',import.meta.url),'utf8'));
const receipt=verify_donors(root,lock);
console.log(JSON.stringify({scope:'LOCAL_PINNED_DONOR_FILES',receipt}));
for(const name of ['rollout-preview.test.mjs','route-preview.integration.mjs','global-preview.integration.mjs','topology-preview.integration.mjs']){
 execFileSync(process.execPath,[fileURLToPath(new URL('../tests/'+name,import.meta.url))],{stdio:'inherit',timeout:120000});
}
