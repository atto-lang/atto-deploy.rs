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
 // Exhaust all directed three-node communication graphs and changed-contract subsets.
 const ids=["A","B","C"],pairs=ids.flatMap(from=>ids.filter(to=>to!==from).map(to=>({from,to,kind:"communication"})));
 for(let mask=0;mask<2**pairs.length;mask++){
  const edges=pairs.filter((_,i)=>mask&(1<<i)),old=ir(ids.map(id=>c(id)),edges);
  for(let seed=0;seed<2**ids.length;seed++){
   const changed=ids.filter((_,i)=>seed&(1<<i)),next=ir(ids.map(id=>c(id,changed.includes(id)?{contract:"new"}:{})),edges);
   const result=plan(old,next,workspace);
   for(const a of result.actions){
    const expected=changed.includes(a.id)||edges.some(e=>(e.from===a.id&&changed.includes(e.to))||(e.to===a.id&&changed.includes(e.from)));
    check(a.review_protocol===expected&&a.build===changed.includes(a.id)&&a.verify===expected,"communication review oracle");
   }
  }
 }
 const old_seam=ir([c("A"),c("B")],[{from:"A",to:"B",kind:"communication"}]);
 r=plan(old_seam,base,workspace);check(r.actions.every(a=>a.review_protocol&&a.reasons.includes("communication_topology_impact")),"removed seam");
 r=plan(base,old_seam,workspace);check(r.actions.every(a=>a.review_protocol),"added seam");
 r=plan(old_seam,ir([c("A")]),workspace);check(r.actions[0].review_protocol&&r.retirement_candidates[0]==="B","removed peer");
 // Build impact is the reverse reachability of seeds; independent fixed point oracle.
 const four=["A","B","C","D"],build_pairs=four.flatMap(from=>four.filter(to=>to!==from).map(to=>({from,to,kind:"build"})));
 for(let mask=0;mask<2**build_pairs.length;mask++){
  const edges=build_pairs.filter((_,i)=>mask&(1<<i)),old=ir(four.map(id=>c(id)),edges);
  for(let seed=0;seed<2**four.length;seed++){
   const changed=four.filter((_,i)=>seed&(1<<i)),expected=new Set(changed);
   for(let i=0;i<four.length;i++)for(const e of edges)if(expected.has(e.to))expected.add(e.from);
   const result=plan(old,old,{...workspace,rebuild:changed});
   check(result.actions.every(a=>a.build===expected.has(a.id)),"build closure oracle");
  }
 }
 return n;
}
console.log('Plan checks passed:',test_plan(classify_plan));
