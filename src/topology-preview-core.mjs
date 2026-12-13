export function prepare_topology_preview(before,after,workspace,inventory,deps,budget=4096){
 const {normalize,fingerprint,classify,pair_check,search}=deps;
 const fail=m=>{throw Error(m)};
 const record=(x,ks)=>{if(!x||typeof x!=="object"||Array.isArray(x)||Object.keys(x).length!==ks.length||ks.some(k=>!Object.hasOwn(x,k)))fail("invalid record")};
 const dense=(xs,max)=>{if(!Array.isArray(xs)||xs.length>max||Object.keys(xs).length!==xs.length)fail("invalid array");for(let i=0;i<xs.length;i++)if(!Object.hasOwn(xs,i))fail("sparse array")};
 const cmp=(a,b)=>a<b?-1:a>b?1:0, key=(a,b)=>JSON.stringify([a,b]);
 const old=normalize(before),next=normalize(after);
 if(old.architecture_id!==next.architecture_id||old.graph.complete!==true||next.graph.complete!==true)fail("incomplete or changed architecture identity");
 const ids=g=>new Set(g.components.map(c=>c.id)),old_ids=ids(old.graph),new_ids=ids(next.graph),all_ids=[...new Set([...old_ids,...new_ids])].sort(cmp);
 const edges=g=>new Set(g.edges.filter(e=>e.kind==="communication").map(e=>key(e.from,e.to)));
 const old_edges=edges(old.graph),new_edges=edges(next.graph),all_edges=[...new Set([...old_edges,...new_edges])].sort(cmp);
 if(!all_ids.length||all_ids.length>12||all_edges.length>12)fail("unsupported topology size");
 const seam_ids=new Map(all_edges.map((k,i)=>[k,"Seam."+String(i).padStart(2,"0")]));
 const has_capacity=inventory!==null&&typeof inventory==="object"&&Object.hasOwn(inventory,"capacity");
 record(inventory,["components","seams","start","goal","continuity",...(has_capacity?["capacity"]:[])]);
 dense(inventory.components,12);dense(inventory.seams,12);
 if(inventory.components.length!==all_ids.length||inventory.seams.length!==all_edges.length)fail("incomplete union inventory");
 const catalogs=new Map();let width=all_edges.length;
 for(const c of inventory.components){
  record(c,["id","artifacts"]);dense(c.artifacts,6);
  if(!all_ids.includes(c.id)||catalogs.has(c.id)||!c.artifacts.length||c.artifacts.some(a=>typeof a!=="string"||!/^[a-f0-9]{64}$(?![\s\S])/.test(a))||new Set(c.artifacts).size!==c.artifacts.length)fail("invalid component catalog");
  width+=c.artifacts.length;if(width>12)fail("state width");catalogs.set(c.id,[...c.artifacts].sort(cmp));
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
  if(!seam_ids.has(k)||matrices.has(k)||s.from===s.to)fail("unknown, duplicate or self seam");
  const a=versions(s.clients,s.from),b=versions(s.servers,s.to);
  const pairs=a.map(c=>b.map(d=>{const r=pair_check([c],[d]);if(!r||typeof r.compatible!=="boolean"||r.deployment_authorized!==false)fail("invalid pair result");return r.compatible}));
  matrices.set(k,{id:seam_ids.get(k),from:s.from,to:s.to,pairs});
 }
 const stage=(xs,present,active)=>{
  dense(xs,12);if(xs.length!==all_ids.length)fail("missing endpoint cohort");
  const by=new Map();
  for(const c of xs){record(c,["id","artifacts"]);if(!catalogs.has(c.id)||by.has(c.id))fail("unknown or duplicate endpoint cohort");dense(c.artifacts,6);
   if((c.artifacts.length>0)!==present.has(c.id)||new Set(c.artifacts).size!==c.artifacts.length||c.artifacts.some(a=>!catalogs.get(c.id).includes(a)))fail("endpoint membership differs from architecture");
   by.set(c.id,[...c.artifacts].sort(cmp));
  }
  return {cohorts:all_ids.map(id=>({id,artifacts:by.get(id)})),active_seams:[...active].sort(cmp).map(k=>seam_ids.get(k))};
 };
 dense(inventory.continuity,12);
 const group_keys=new Set(),continuity=[];
 for(const g of inventory.continuity){
  dense(g,12);if(!g.length)fail("empty continuity group");
  const out=g.map(e=>{record(e,["from","to"]);const id=seam_ids.get(key(e.from,e.to));if(!id)fail("unknown continuity seam");return id}).sort(cmp);
  if(new Set(out).size!==out.length)fail("duplicate continuity seam");
  const k=JSON.stringify(out);if(group_keys.has(k))fail("duplicate continuity group");group_keys.add(k);continuity.push(out);
 }
 continuity.sort((a,b)=>cmp(JSON.stringify(a),JSON.stringify(b)));
 const input={components:all_ids.map(id=>({id,artifacts:catalogs.get(id)})),seams:all_edges.map(k=>matrices.get(k)),start:stage(inventory.start,old_ids,old_edges),goal:stage(inventory.goal,new_ids,new_edges)};
 let capacity=null;
 if(has_capacity){
  const c=inventory.capacity;record(c,["limit","artifacts","seams"]);
  dense(c.artifacts,12);dense(c.seams,12);
  const artifacts=c.artifacts.map(a=>{record(a,["component","artifact","cost"]);return {component:a.component,artifact:a.artifact,cost:a.cost}}).sort((a,b)=>cmp(a.component,b.component)||cmp(a.artifact,b.artifact));
  const seam_costs=c.seams.map(e=>{record(e,["from","to","cost"]);const id=seam_ids.get(key(e.from,e.to));if(!id)fail("unknown capacity seam");return {id,cost:e.cost}}).sort((a,b)=>cmp(a.id,b.id));
  capacity={limit:c.limit,artifacts,seams:seam_costs};
 }
 const plan=classify(old.graph,next.graph,workspace),result=search(input,budget,continuity,capacity);
 if(has_capacity&&result.evidence!=="MONOTONE_TOPOLOGY_CAPACITY_ABSTRACT_ONLY")fail("capacity was not evaluated");
 if(plan.deployment_authorized!==false||result.deployment_authorized!==false||!["FOUND","NO_ROUTE","INCOMPATIBLE_ENDPOINT","BUDGET_EXHAUSTED"].includes(result.status))fail("invalid advisory result");
 return {plan,previous_fingerprint:fingerprint(old),desired_fingerprint:fingerprint(next),seam_mapping:all_edges.map(k=>{const [from,to]=JSON.parse(k);return {id:seam_ids.get(k),from,to}}),continuity,...(has_capacity?{capacity}:{}),rollout:result,deployment_authorized:false,requires_authenticated_live_inventory:true,evidence:"TOPOLOGY_HOST_REFERENCE_ONLY"};
}
