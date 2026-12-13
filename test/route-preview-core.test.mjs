import {preview_routes} from '../src/route-preview-core.mjs';
function test_route_adapter(run){
 let count=0;const check=(x,m)=>{if(!x)throw Error(m);count++};
 const seam=(from,to,status)=>({from,to,clients:[{status}],servers:[],start:{},goal:{}});
 const preview=(_a,_b,_w,inventory)=>{if(inventory.length===0)return {plan:{deployment_authorized:false},deployment_authorized:false,previous_fingerprint:"old",desired_fingerprint:"new"};if(inventory.some(x=>x.from==="unknown"))throw Error("unknown seam");return {plan:{deployment_authorized:false},deployment_authorized:false,previous_fingerprint:"old",desired_fingerprint:"new"}};
 const planner=(clients)=>({status:clients[0].status,stages:[],deployment_authorized:false});
 const call=s=>run(null,null,null,s,preview,planner);
 const states=["FOUND","NO_ROUTE","INCOMPATIBLE_ENDPOINT","BUDGET_EXHAUSTED","SEQUENCE_LIMIT"];
 for(const a of states)for(const b of states){
  const seams=[seam("A","B",a),seam("B","C",b)],r=call(seams);
  const expected=[a,b].some(s=>["NO_ROUTE","INCOMPATIBLE_ENDPOINT"].includes(s))?"LOCAL_ROUTE_BLOCKED":[a,b].some(s=>s!=="FOUND")?"LOCAL_ROUTE_UNRESOLVED":"LOCAL_ROUTES_FOUND";
  check(r.status===expected,"status");
  check(!r.global_schedule_verified&&!r.deployment_authorized&&r.shared_components.join()==="B","no global authority");
  check(JSON.stringify(r)===JSON.stringify(call([...seams].reverse())),"deterministic");
 }
 check(call([]).status==="NO_COMMUNICATION_SEAMS","empty");
 for(const s of [[seam("unknown","B","FOUND")],[seam("A","B","FOUND"),seam("A","B","FOUND")],Array(1),[{...seam("A","B","FOUND"),extra:true}],[{...seam("A","B","FOUND"),clients:Array(7)}],[seam("A","B","bogus")]]){let rejected=false;try{call(s)}catch{rejected=true}check(rejected,"rejection")}
 return count;
}
console.log('Route adapter assertions:',test_route_adapter(preview_routes));
