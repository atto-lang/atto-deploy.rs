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
 const chain=[{from:"A",to:"B",kind:"build"},{from:"B",to:"C",kind:"build"},{from:"D",to:"C",kind:"communication"}];
 const initial=ir(["A","B","C","D"].map(id=>c(id)),chain);
 const desired=ir([c("A"),c("B"),c("C",{implementation:"new"}),c("D")],chain);
 r=plan(initial,desired,workspace);
 check(r.actions.filter(x=>x.build).map(x=>x.id).join(",")==="A,B,C","semantic seed transitive closure");
 check(r.actions[0].reasons.includes("transitive_build_impact"),"explanation");
 r=plan(initial,initial,{...workspace,rebuild:["C"]});
 check(r.actions.filter(x=>x.build).map(x=>x.id).join(",")==="A,B,C","workspace seed transitive closure");
 r=plan(initial,ir([c("A"),c("B"),c("C",{placement:"new"}),c("D")],chain),workspace);
 check(r.actions.every(x=>!x.build),"placement does not propagate build");
 for(const bad of [{from:"A",to:"missing",kind:"build"},{from:"A",to:"B",kind:"invalid"}]){let rejected=false;try{plan(initial,ir(initial.components,[bad]),workspace)}catch{rejected=true}check(rejected,"invalid edge")}
 return n;
}
console.log('Plan checks passed:',test_plan(classify_plan));
