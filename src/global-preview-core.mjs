export function prepare_global_preview(before,after,workspace,inventory,dependencies,budget=4096) {
 const {normalize,fingerprint,classify,pair_check,search}=dependencies;
 const fail=m=>{throw Error(m)};
 const record=(x,ks)=>{if(!x||typeof x!=="object"||Array.isArray(x)||Object.keys(x).length!==ks.length||ks.some(k=>!Object.hasOwn(x,k)))fail("invalid record")};
 const dense=(xs,max)=>{if(!Array.isArray(xs)||xs.length>max||Object.keys(xs).length!==xs.length)fail("invalid array");for(let i=0;i<xs.length;i++)if(!Object.hasOwn(xs,i))fail("sparse array")};
 const cmp=(a,b)=>a<b?-1:a>b?1:0;
 const old=normalize(before),next=normalize(after);
 if(old.architecture_id!==next.architecture_id||old.graph.complete!==true||next.graph.complete!==true)fail("incomplete or changed architecture identity");
 const ids=g=>g.components.map(c=>c.id).sort(cmp);
 const component_ids=ids(next.graph);
 if(JSON.stringify(ids(old.graph))!==JSON.stringify(component_ids))fail("component topology changed");
 const key=(a,b)=>JSON.stringify([a,b]);
 const seams=g=>g.edges.filter(e=>e.kind==="communication").map(e=>key(e.from,e.to)).sort(cmp);
 const required=seams(next.graph);
 if(JSON.stringify(seams(old.graph))!==JSON.stringify(required))fail("communication topology changed");
 record(inventory,["components","seams","start","goal"]);
 dense(inventory.components,12);dense(inventory.seams,132);
 if(inventory.components.length!==component_ids.length||inventory.seams.length!==required.length)fail("incomplete inventory");
 const catalogs=new Map();let width=0;
 for(const c of inventory.components){
  record(c,["id","artifacts"]);dense(c.artifacts,6);
  if(!component_ids.includes(c.id)||catalogs.has(c.id)||!c.artifacts.length||c.artifacts.some(a=>typeof a!=="string"||!/^[a-f0-9]{64}$(?![\s\S])/.test(a))||new Set(c.artifacts).size!==c.artifacts.length)fail("invalid component catalog");
  width+=c.artifacts.length;if(width>12)fail("artifact budget");
  catalogs.set(c.id,[...c.artifacts].sort(cmp));
 }
 const versions=(xs,id)=>{
  const expected=catalogs.get(id);if(!expected)fail("unknown component");
  dense(xs,6);if(xs.length!==expected.length)fail("incomplete seam catalog");
  const sorted=[...xs].sort((a,b)=>cmp(a?.artifact,b?.artifact));
  if(sorted.some((v,i)=>!v||v.artifact!==expected[i]))fail("inconsistent seam catalog");
  return sorted;
 };
 const matrices=new Map();
 for(const s of inventory.seams){
  record(s,["from","to","clients","servers"]);
  const k=key(s.from,s.to);
  if(!required.includes(k)||matrices.has(k)||s.from===s.to)fail("unknown, duplicate or self seam");
  const clients=versions(s.clients,s.from),servers=versions(s.servers,s.to);
  const pairs=clients.map(a=>servers.map(b=>{
   const r=pair_check([a],[b]);
   if(!r||typeof r.compatible!=="boolean"||r.deployment_authorized!==false)fail("invalid pair result");
   return r.compatible;
  }));
  matrices.set(k,{from:s.from,to:s.to,pairs});
 }
 const input={components:component_ids.map(id=>({id,artifacts:catalogs.get(id)})),seams:required.map(k=>matrices.get(k)),start:inventory.start,goal:inventory.goal};
 const plan=classify(old.graph,next.graph,workspace),result=search(input,budget);
 if(plan.deployment_authorized!==false||result.deployment_authorized!==false||!["FOUND","NO_ROUTE","INCOMPATIBLE_ENDPOINT","BUDGET_EXHAUSTED"].includes(result.status))fail("invalid advisory result");
 return {plan,previous_fingerprint:fingerprint(old),desired_fingerprint:fingerprint(next),rollout:result,global_model_route_found:result.status==="FOUND",deployment_authorized:false,requires_authenticated_live_inventory:true,evidence:"FIXED_TOPOLOGY_HOST_REFERENCE_ONLY"};
}
