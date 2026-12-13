export function explain_request(request,deps){
 const fail=m=>{throw Error(m)};
 const record=(x,keys)=>x&&typeof x==="object"&&!Array.isArray(x)&&Object.keys(x).length===keys.length&&keys.every(k=>Object.hasOwn(x,k));
 if(!record(request,["version","mode","previous","desired","workspace","inventory","budget"])||request.version!==1||!["fixed","topology"].includes(request.mode))fail("invalid plan request");
 if(!Number.isInteger(request.budget)||request.budget<1||request.budget>4096)fail("invalid search budget");
 const preview=(request.mode==="fixed"?deps.fixed:deps.topology)(request.previous,request.desired,request.workspace,request.inventory,request.budget);
 if(!preview||preview.deployment_authorized!==false||preview.plan?.deployment_authorized!==false||preview.rollout?.deployment_authorized!==false)fail("invalid advisory result");
 const rollout=preview.rollout, status=rollout.status;
 const exit_codes={FOUND:0,NO_ROUTE:3,INCOMPATIBLE_ENDPOINT:3,BUDGET_EXHAUSTED:4};
 if(!Object.hasOwn(exit_codes,status)||!Array.isArray(rollout.stages)||(status==="FOUND"?rollout.stages.length<1:rollout.stages.length!==0))fail("invalid rollout result");
 const operations=[];
 if(request.mode==="topology"&&status==="FOUND"){
  const mapping=new Map(preview.seam_mapping.map(s=>[s.id,s]));
  const members=s=>{
   const set=new Map();
   for(const c of s.cohorts)for(const artifact of c.artifacts){const value={kind:"artifact",component:c.id,artifact};set.set(JSON.stringify(value),value)}
   for(const id of s.active_seams){const seam=mapping.get(id);if(!seam)fail("unknown planned seam");const value={kind:"seam",id,from:seam.from,to:seam.to};set.set(JSON.stringify(value),value)}
   return set;
  };
  for(let i=1;i<rollout.stages.length;i++){
   const a=members(rollout.stages[i-1]),b=members(rollout.stages[i]);
   const added=[...b].filter(([k])=>!a.has(k)),removed=[...a].filter(([k])=>!b.has(k));
   if(added.length+removed.length!==1)fail("invalid topology transition");
   const [_,value]=(added.length?added:removed)[0];
   operations.push({stage:i,operation:added.length?"activate":"retire",...value});
  }
 }else if(request.mode==="fixed"&&status==="FOUND"){
  if(!Array.isArray(rollout.explanation?.operations)||rollout.explanation.operations.length!==rollout.stages.length-1)fail("missing fixed topology explanation");
  operations.push(...rollout.explanation.operations);
 }
 const reason=request.mode==="fixed"?rollout.explanation?.reason:({FOUND:"COMPATIBLE_TOPOLOGY_ROUTE_IN_MODEL",NO_ROUTE:"TOPOLOGY_GOAL_UNREACHABLE_IN_MODEL",INCOMPATIBLE_ENDPOINT:"ENDPOINT_INCOMPATIBLE",BUDGET_EXHAUSTED:"SEARCH_INCONCLUSIVE"})[status];
 if(typeof reason!=="string"||!reason)fail("missing explanation");
 return {exit_code:exit_codes[status],report:{version:1,mode:request.mode,status,reason,operations,preview,deployment_authorized:false,evidence:"ADVISORY_HOST_REFERENCE_ONLY"}};
}
