import {prepare_global_preview} from '../src/global-preview-core.mjs';
function test_global_preview(run){
 const h=i=>i.toString(16).padStart(64,"0");
 const components=["A","B","C"].map((id,i)=>({id,artifacts:[h(i*2+1),h(i*2+2)]}));
 const graph={architecture_id:"Shop",graph:{complete:true,components:components.map(({id})=>({id})),edges:[{from:"A",to:"B",kind:"communication"},{from:"B",to:"C",kind:"communication"}]}};
 const versions=i=>components[i].artifacts.map(artifact=>({artifact}));
 const seams=[{from:"A",to:"B",clients:versions(0),servers:versions(1)},{from:"B",to:"C",clients:versions(1),servers:versions(2)}];
 const inventory={components,seams,start:[],goal:[]};
 const deps={normalize:x=>x,fingerprint:x=>x.architecture_id,classify:()=>({deployment_authorized:false}),pair_check:([a],[b])=>({compatible:a.artifact!==h(2)||b.artifact!==h(3),deployment_authorized:false}),search:(x,budget)=>({status:budget===1?"BUDGET_EXHAUSTED":"FOUND",deployment_authorized:false,input:x})};
 let count=0;const check=(ok,m)=>{if(!ok)throw Error(m);count++};
 const call=(x=inventory,a=graph,b=graph,d=deps,budget=4096)=>run(a,b,null,x,d,budget);
 const r=call();
 check(r.global_model_route_found&&!r.deployment_authorized,"advisory");
 check(JSON.stringify(r.rollout.input.seams[0].pairs)===JSON.stringify([[true,true],[false,true]]),"derived pairs");
 check(r.rollout.input.components[1].artifacts.join()===components[1].artifacts.join(),"shared component");
 check(JSON.stringify(call({...inventory,components:[...components].reverse(),seams:[...seams].reverse()}))===JSON.stringify(r),"deterministic");
 check(!call(inventory,graph,graph,deps,1).global_model_route_found,"budget distinct");
 const rejects=f=>{let bad=false;try{f()}catch{bad=true}check(bad,"expected rejection")};
 for(const x of [{...inventory,seams:seams.slice(0,1)},{...inventory,seams:[seams[0],seams[0]]},{...inventory,seams:[seams[0],{...seams[1],clients:[{artifact:h(3)},{artifact:h(99)}]}]},{...inventory,components:[components[0],components[1],components[1]]},{...inventory,seams:[{...seams[0],servers:seams[0].servers.slice(0,1)},seams[1]]},{...inventory,components:Array(3)}])rejects(()=>call(x));
 rejects(()=>call(inventory,graph,{...graph,architecture_id:"Other"}));
 rejects(()=>call(inventory,graph,{...graph,graph:{...graph.graph,edges:[]}}));
 rejects(()=>call(inventory,graph,{...graph,graph:{...graph.graph,components:graph.graph.components.slice(1)}}));
 rejects(()=>call(inventory,graph,{...graph,graph:{...graph.graph,complete:false}}));
 rejects(()=>call(inventory,graph,graph,{...deps,pair_check:()=>({compatible:true,deployment_authorized:true})}));
 return count;
}
console.log('Global preview adapter assertions:',test_global_preview(prepare_global_preview));
