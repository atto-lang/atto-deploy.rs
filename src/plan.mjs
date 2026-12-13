export function classify_plan(previous,desired,workspace) {
 const validate=x=>{if(x.version!==1||x.complete!==true)throw Error("incomplete IR");const map=new Map(x.components.map(c=>[c.id,c]));if(map.size!==x.components.length)throw Error("duplicate id");return map};
 const old=validate(previous),next=validate(desired);
 if(!workspace||!Array.isArray(workspace.rebuild)||!Array.isArray(workspace.retirement_candidates))throw Error("missing workspace impact evidence");
 const rebuild=new Set(workspace.rebuild),retire=new Set(workspace.retirement_candidates);
 if(rebuild.size!==workspace.rebuild.length||retire.size!==workspace.retirement_candidates.length)throw Error("duplicate impact id");
 for(const n of rebuild)if(!next.has(n))throw Error("unknown rebuild id");
 for(const n of retire)if(!old.has(n)||next.has(n))throw Error("invalid retirement id");
 const canonical_edges=x=>JSON.stringify(x.edges.map(e=>JSON.stringify([e.from,e.to,e.kind])).sort());
 const graph_changed=canonical_edges(previous)!==canonical_edges(desired)||old.size!==next.size||[...old.keys()].some(n=>!next.has(n));
 // Reconcile independent semantic seeds with the existing workspace planner's conservative output.
 // Build edges point from consumer to dependency. Propagate only build impacts, not placement.
 const impacted=new Set(rebuild), consumers=new Map([...next.keys()].map(id=>[id,[]]));
 for(const e of desired.edges){
  if(!next.has(e.from)||!next.has(e.to)||!["build","communication","startup"].includes(e.kind))throw Error("invalid desired edge");
  if(e.kind==="build")consumers.get(e.to).push(e.from);
 }
 for(const e of previous.edges)if(!old.has(e.from)||!old.has(e.to)||!["build","communication","startup"].includes(e.kind))throw Error("invalid previous edge");
 for(const [id,c] of next){const p=old.get(id);if(graph_changed||!p||p.implementation!==c.implementation||p.contract!==c.contract||p.state!==c.state)impacted.add(id);}
 const queue=[...impacted];
 for(let i=0;i<queue.length;i++)for(const consumer of consumers.get(queue[i]))if(!impacted.has(consumer)){impacted.add(consumer);queue.push(consumer);}
 const actions=[];
 for(const [id,c] of next){
  const p=old.get(id),reasons=[];
  if(!p||p.implementation!==c.implementation)reasons.push("implementation");
  if(!p||p.contract!==c.contract)reasons.push("contract");
  if(!p||p.state!==c.state)reasons.push("state");
  if(!p||p.placement!==c.placement)reasons.push("placement");
  if(rebuild.has(id))reasons.push("workspace_impact");
  if(graph_changed)reasons.push("graph_changed");
  if(impacted.has(id)&&!graph_changed&&!rebuild.has(id)&&!reasons.some(x=>["implementation","contract","state"].includes(x)))reasons.push("transitive_build_impact");
  const build=impacted.has(id);
  actions.push({id,build,verify:reasons.length>0,review_migration:!!p&&p.state!==c.state,review_protocol:!!p&&p.contract!==c.contract,reconcile_placement:!p||p.placement!==c.placement,reasons});
 }
 const removed=[...old.keys()].filter(id=>!next.has(id));
 return {actions:actions.sort((a,b)=>a.id<b.id?-1:a.id>b.id?1:0),retirement_candidates:removed.sort(),deployment_authorized:false,requires_verified_artifact_inventory:true,workspace_graph_evidence:workspace.graph_evidence==="DECLARED_ONLY"?"DECLARED_ONLY":"UNVERIFIED"};
}
