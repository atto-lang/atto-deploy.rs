// Advisory seam check; live cohort completeness and provenance are external obligations.
import { verify_rollout } from '../../atto-fleet/src/rollout.mjs';
import { normalize_architecture, architecture_fingerprint } from '../../atto-arch/src/architecture.mjs';
import { classify_plan } from './plan.mjs';

export function preview_rollout(previous, desired, workspace, seams) {
  const before = normalize_architecture(previous), after = normalize_architecture(desired);
  if (before.architecture_id !== after.architecture_id) throw Error('architecture identity changed');
  const plan = classify_plan(before.graph, after.graph, workspace);
  const key = (from,to) => JSON.stringify([from,to]);
  const required = new Map();
  for (const g of [before.graph,after.graph]) for (const e of g.edges) {
    if (e.kind === 'communication') required.set(key(e.from,e.to), e);
  }
  if (!Array.isArray(seams) || seams.length !== required.size || Object.keys(seams).length !== seams.length) throw Error('incomplete seam inventory');
  const supplied = new Map();
  for (let i=0;i<seams.length;i++) {
    if (!Object.hasOwn(seams,i)) throw Error('sparse seam inventory');
    const s=seams[i];
    if (!s || typeof s !== 'object' || Array.isArray(s) || Object.keys(s).length!==4 || !['from','to','clients','servers'].every(k=>Object.hasOwn(s,k))) throw Error('invalid seam');
    const id=key(s.from,s.to);
    if (!required.has(id) || supplied.has(id)) throw Error('unknown or duplicate seam');
    supplied.set(id,s);
  }
  const checks=[];
  for (const id of [...required.keys()].sort()) {
    const s=supplied.get(id);
    if (!s) throw Error('missing seam');
    checks.push({from:s.from,to:s.to,result:verify_rollout(s.clients,s.servers)});
  }
  return {plan,previous_fingerprint:architecture_fingerprint(before),desired_fingerprint:architecture_fingerprint(after),checks,
    supplied_cohorts_compatible:checks.every(c=>c.result.compatible),
    deployment_authorized:false,requires_authenticated_live_inventory:true,evidence:'HOST_REFERENCE_ONLY'};
}
