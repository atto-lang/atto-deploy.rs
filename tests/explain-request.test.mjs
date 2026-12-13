import {explain_request} from '../src/explain-request.mjs';
function test_explain(run){
 const h="a".repeat(64),a={cohorts:[{id:"A",artifacts:[h]},{id:"B",artifacts:[]}],active_seams:[]},b={cohorts:[{id:"A",artifacts:[h]},{id:"B",artifacts:[h]}],active_seams:[]},c={...b,active_seams:["Seam.00"]};
 const request={version:1,mode:"topology",previous:{},desired:{},workspace:{},inventory:{},budget:4096};
 const preview=(status,stages=[])=>({plan:{deployment_authorized:false},deployment_authorized:false,seam_mapping:[{id:"Seam.00",from:"A",to:"B"}],rollout:{status,stages,deployment_authorized:false,explanation:{reason:"TEST_REASON",operations:[]}}});
 let count=0;const check=(x,m)=>{if(!x)throw Error(m);count++};
 const deps=x=>({fixed:()=>x,topology:()=>x});
 const good=run(request,deps(preview("FOUND",[a,b,c])));
 check(good.exit_code===0&&!good.report.deployment_authorized,"advisory");
 check(good.report.operations.length===2&&good.report.operations[0].component==="B"&&good.report.operations[1].to==="B","operation translation");
 check(good.report.reason==="COMPATIBLE_TOPOLOGY_ROUTE_IN_MODEL","explanation");
 for(const [status,code] of [["NO_ROUTE",3],["INCOMPATIBLE_ENDPOINT",3],["BUDGET_EXHAUSTED",4]])for(const mode of ["topology","fixed"]){const r=run({...request,mode},deps(preview(status)));check(r.exit_code===code&&r.report.operations.length===0&&!r.report.deployment_authorized,"failure semantics")}
 const fixed=run({...request,mode:"fixed"},deps(preview("FOUND",[a])));check(fixed.report.operations.length===0&&fixed.report.reason==="TEST_REASON","fixed pass through");
 const rejects=f=>{let rejected=false;try{f()}catch{rejected=true}check(rejected,"expected rejection")};
 for(const x of [{...request,mode:"apply"},{...request,budget:0},{...request,budget:4097},{...request,version:2},{...request,extra:true}])rejects(()=>run(x,deps(preview("FOUND",[a]))));
 for(const p of [preview("BOGUS"),preview("FOUND",[]),preview("NO_ROUTE",[a]),{...preview("FOUND",[a]),deployment_authorized:true},preview("FOUND",[a,c]),preview("FOUND",[b,{...b,active_seams:["Unknown"]}])])rejects(()=>run(request,deps(p)));
 return count;
}
console.log('Explain request assertions:',test_explain(explain_request));
