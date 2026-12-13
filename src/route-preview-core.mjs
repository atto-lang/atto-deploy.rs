export function preview_routes(previous,desired,workspace,seams,preview,plan_route,max_states=4096) {
 const fail=m=>{throw Error(m)};
 if(!Number.isInteger(max_states)||max_states<1||max_states>4096)fail("invalid state budget");
 if(!Array.isArray(seams)||seams.length>65536||Object.keys(seams).length!==seams.length)fail("invalid seam inventory");
 const by_key=new Map();
 const key=(from,to)=>JSON.stringify([from,to]);
 const inventory=[];
 for(let i=0;i<seams.length;i++){
  if(!Object.hasOwn(seams,i))fail("sparse seam inventory");
  const s=seams[i],fields=["from","to","clients","servers","start","goal"];
  if(!s||typeof s!=="object"||Array.isArray(s)||Object.keys(s).length!==fields.length||fields.some(k=>!Object.hasOwn(s,k))||typeof s.from!=="string"||typeof s.to!=="string")fail("invalid seam route");
  if(!Array.isArray(s.clients)||s.clients.length>6||!Array.isArray(s.servers)||s.servers.length>6)fail("catalog limit");
  const id=key(s.from,s.to);
  if(by_key.has(id))fail("duplicate seam");
  by_key.set(id,s);
  inventory.push({from:s.from,to:s.to,clients:s.clients,servers:s.servers});
 }
 // Reuse the old/desired union and architecture identity checks. This check
 // evaluates the whole candidate catalog, not just the ultimately live cohorts.
 const base=preview(previous,desired,workspace,inventory);
 if(base.deployment_authorized!==false||base.plan.deployment_authorized!==false)fail("invalid advisory preview");
 const routes=[];
 const incidence=new Map();
 for(const s of [...by_key.values()].sort((a,b)=>key(a.from,a.to)<key(b.from,b.to)?-1:key(a.from,a.to)>key(b.from,b.to)?1:0)){
  const result=plan_route(s.clients,s.servers,s.start,s.goal,max_states);
  if(!result||!["FOUND","NO_ROUTE","INCOMPATIBLE_ENDPOINT","BUDGET_EXHAUSTED","SEQUENCE_LIMIT"].includes(result.status)||result.deployment_authorized!==false)fail("invalid advisory route");
  for(const n of new Set([s.from,s.to]))incidence.set(n,(incidence.get(n)??0)+1);
  routes.push({from:s.from,to:s.to,result});
 }
 const shared_components=[...incidence].filter(([,count])=>count>1).map(([n])=>n).sort();
 const status=routes.some(r=>["NO_ROUTE","INCOMPATIBLE_ENDPOINT"].includes(r.result.status))?"LOCAL_ROUTE_BLOCKED":routes.some(r=>r.result.status!=="FOUND")?"LOCAL_ROUTE_UNRESOLVED":routes.length?"LOCAL_ROUTES_FOUND":"NO_COMMUNICATION_SEAMS";
 return {plan:base.plan,previous_fingerprint:base.previous_fingerprint,desired_fingerprint:base.desired_fingerprint,status,routes,shared_components,global_schedule_verified:false,deployment_authorized:false,requires_authenticated_live_inventory:true,evidence:"SEAM_LOCAL_HOST_REFERENCE_ONLY"};
}
