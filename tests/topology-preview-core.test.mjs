import {prepare_topology_preview} from '../src/topology-preview-core.mjs';
function test_topology_preview(run){
 const h=i=>i.toString(16).padStart(64,"0");
 const graph=(ids,edges)=>({architecture_id:"Shop",graph:{complete:true,components:ids.map(id=>({id})),edges:edges.map(([from,to])=>({from,to,kind:"communication"}))}});
 const old=graph(["A","B"],[["A","B"]]),next=graph(["A","C"],[["A","C"]]);
 const components=["A","B","C"].map((id,i)=>({id,artifacts:[h(i+1)]}));
 const v=i=>[{artifact:h(i)}],seams=[{from:"A",to:"B",clients:v(1),servers:v(2)},{from:"A",to:"C",clients:v(1),servers:v(3)}];
 const state=ids=>components.map(c=>({id:c.id,artifacts:ids.includes(c.id)?c.artifacts:[]}));
 const inventory={components,seams,start:state(["A","B"]),goal:state(["A","C"]),continuity:[[{from:"A",to:"B"},{from:"A",to:"C"}]]};
 const deps={normalize:x=>x,fingerprint:x=>x.graph.components.map(c=>c.id).join(),classify:()=>({deployment_authorized:false}),pair_check:()=>({compatible:true,deployment_authorized:false}),search:(input,budget,groups)=>({status:"FOUND",deployment_authorized:false,input,groups,budget})};
 const call=(x=inventory,a=old,b=next,d=deps)=>run(a,b,{},x,d);
 let n=0;const check=(v,m)=>{if(!v)throw Error(m);n++};
 const r=call();check(r.rollout.input.start.active_seams.join()==="Seam.00","derived start");check(r.rollout.input.goal.active_seams.join()==="Seam.01","derived goal");check(r.rollout.groups[0].join()==="Seam.00,Seam.01","bound continuity");check(r.rollout.input.start.cohorts[2].artifacts.length===0,"absent new");check(r.rollout.input.goal.cohorts[1].artifacts.length===0,"retired old");check(!r.deployment_authorized&&r.requires_authenticated_live_inventory,"advisory");
 check(JSON.stringify(call({...inventory,components:[...components].reverse(),seams:[...seams].reverse(),start:[...inventory.start].reverse(),continuity:[[...inventory.continuity[0]].reverse()]}))===JSON.stringify(r),"canonical inputs");
 const rejects=f=>{let bad=false;try{f()}catch{bad=true}check(bad,"expected rejection")};
 for(const x of [{...inventory,seams:seams.slice(1)},{...inventory,seams:[seams[0],seams[0]]},{...inventory,components:components.slice(1)},{...inventory,start:state(["A","B","C"])},{...inventory,goal:state(["A"])},{...inventory,continuity:[[{from:"B",to:"C"}]]},{...inventory,continuity:[[]]},{...inventory,continuity:[inventory.continuity[0],inventory.continuity[0]]},{...inventory,seams:[{...seams[0],clients:v(99)},seams[1]]},{...inventory,start:Array(3)}])rejects(()=>call(x));
 rejects(()=>call(inventory,old,{...next,architecture_id:"Other"}));rejects(()=>call(inventory,{...old,graph:{...old.graph,complete:false}}));rejects(()=>call(inventory,old,next,{...deps,pair_check:()=>({compatible:true,deployment_authorized:true})}));
 return n;
}
console.log('Topology preview adapter assertions:',test_topology_preview(prepare_topology_preview));
