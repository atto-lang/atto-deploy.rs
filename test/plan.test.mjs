import {classify_plan} from '../src/plan.mjs';
function test_plan(plan) {
 const c=(id,x={})=>({id,implementation:"i",contract:"c",state:"s",placement:"p",...x});
 const ir=(components,edges=[])=>({version:1,complete:true,components,edges});
 const base=ir([c("A"),c("B")]);const workspace={rebuild:[],retirement_candidates:[],graph_evidence:"DECLARED_ONLY"};
 let n=0;const check=(v,m)=>{if(!v)throw Error(m);n++};
 let r=plan(base,base,workspace);check(r.actions.every(a=>!a.build&&!a.verify)&&!r.deployment_authorized,"noop advisory");
 r=plan(base,ir([c("A",{implementation:"x"}),c("B")]),workspace);check(r.actions[0].build&&!r.actions[1].build,"internal isolated");
 r=plan(base,ir([c("A",{contract:"x"}),c("B")]),{...workspace,rebuild:["B"]});check(r.actions[0].review_protocol&&r.actions.every(a=>a.build),"contract/build evidence");
 r=plan(base,ir([c("A",{placement:"x"}),c("B")]),workspace);check(r.actions[0].reconcile_placement&&!r.actions[0].build,"placement only");
 r=plan(base,ir([c("A",{state:"x"}),c("B")]),workspace);check(r.actions[0].review_migration&&r.actions[0].build,"state migration");
 r=plan(base,ir([c("B")]),workspace);check(r.retirement_candidates[0]==="A"&&r.actions[0].build&&!r.deployment_authorized,"retirement advisory");
 r=plan(base,ir([c("B"),c("A")]),workspace);check(r.actions.every(a=>!a.build),"permutation");
 r=plan(base,ir([c("A"),c("B")],[{from:"A",to:"B",kind:"build"}]),workspace);check(r.actions.every(a=>a.build),"graph conservative");
 for(const [a,b,w] of [[{...base,complete:false},base,workspace],[base,base,{...workspace,rebuild:["Z"]}],[base,base,{...workspace,retirement_candidates:["A"]}],[base,base,null]]){let err=false;try{plan(a,b,w)}catch{err=true}check(err,"reject bad metadata")}
 return n;
}
console.log('Plan checks passed:',test_plan(classify_plan));
