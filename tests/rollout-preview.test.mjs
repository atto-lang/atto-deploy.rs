import assert from 'node:assert/strict';
import {test} from 'node:test';
import {preview_rollout} from '../src/rollout-preview.mjs';
const hash=n=>n.toString(16).padStart(64,'0');
const component=(id,n)=>({id,implementation:hash(n),contract:hash(n),state:hash(n),placement:hash(n)});
const arch=(edges,complete=true,id='Shop')=>({version:1,architecture_id:id,graph:{version:1,complete,components:[component('A',1),component('B',2),component('C',3)],edges}});
const edge=(from,to,kind='communication')=>({from,to,kind});
const schema=type=>({version:1,fields:[{name:'x',type,required:true}]});
const version=(n,type)=>({artifact:hash(n),request:schema(type),reply:schema(type),reader_policy:'reject'});
const seam=(from,to,clients=[version(1,'i64')],servers=[version(2,'i64')])=>({from,to,clients,servers});
const work={rebuild:[],retirement_candidates:[],graph_evidence:'DECLARED_ONLY'};
test('union of old and desired communication seams, never deployment authority',()=>{
 const a=arch([edge('A','B'),edge('B','C','build')]),b=arch([edge('A','C')]);
 const s=[seam('A','B'),seam('A','C')];
 const r=preview_rollout(a,b,work,s);
 assert.equal(r.checks.length,2);assert.equal(r.supplied_cohorts_compatible,true);assert.equal(r.deployment_authorized,false);assert.equal(r.plan.deployment_authorized,false);assert.equal(r.requires_authenticated_live_inventory,true);
 assert.deepEqual(preview_rollout(a,b,work,[...s].reverse()),r);assert.notEqual(r.previous_fingerprint,r.desired_fingerprint);
 for(const bad of [[],[s[0]],[s[0],s[0]],[s[0],seam('C','A')],Array(2),[s[0],{...s[1],extra:true}]])assert.throws(()=>preview_rollout(a,b,work,bad));
});
test('mixed versions fail even when endpoint-only checks pass',()=>{
 const a=arch([edge('A','B')]);const i=version(1,'i64'),b=version(2,'bool');
 const r=preview_rollout(a,a,work,[seam('A','B',[i,b],[i,b])]);
 assert.equal(r.supplied_cohorts_compatible,false);assert.equal(r.checks[0].result.pairs,4);assert.equal(r.checks[0].result.failures.length,4);assert.equal(r.deployment_authorized,false);
});
test('reject incomplete graphs and wrong architecture; empty graph not authorization',()=>{
 assert.throws(()=>preview_rollout(arch([],false),arch([]),work,[]));
 assert.throws(()=>preview_rollout(arch([]),arch([],true,'Other'),work,[]));
 const r=preview_rollout(arch([]),arch([]),work,[]);assert.equal(r.checks.length,0);assert.equal(r.deployment_authorized,false);assert.equal(r.requires_authenticated_live_inventory,true);
});
